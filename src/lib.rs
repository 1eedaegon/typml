//! Typst math to MathML Core, without the Typst compiler.
//!
//! ```
//! use typml::MathDisplay;
//!
//! let mathml = typml::to_mathml("a^2 + b^2 = c^2", MathDisplay::Block).unwrap();
//! assert!(mathml.starts_with("<math display=\"block\">"));
//! ```

mod calc;
mod content;
mod eval;
mod ir;
mod library;
mod mathml;
mod methods;
mod ops;
mod process;
mod resolve;
mod tables;
mod value;

use std::fmt;

use typst_syntax::{SyntaxNode, ast};

/// Sources up to this many bytes are parsed on the caller's stack.
const INLINE_LEN: usize = 4096;
/// Syntax trees up to this depth are converted on the caller's stack.
const INLINE_DEPTH: usize = 32;
/// Longer sources are rejected.
const MAX_LEN: usize = 256 * 1024;
/// Deeper syntax trees, evaluations and values are rejected.
const MAX_DEPTH: usize = 512;

/// Stack reserved per byte of source, for parsing and for dropping the tree.
/// Parsing was measured to use at most 0.1 KB per byte.
const STACK_PER_BYTE: usize = 512;
/// Stack reserved per level of nesting, for the conversion. It was measured
/// to use up to 12 KB per level in a build without optimization. Code can
/// nest a value twice as deep as the limit on the syntax tree.
const STACK_PER_LEVEL: usize = 16 * 1024;
/// Stack reserved on top of that.
const STACK_BASE: usize = 256 * 1024;

/// Why an equation could not be converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl Error {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    fn unsupported(what: impl fmt::Display) -> Self {
        Self::new(format!("not supported: {what}"))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// The stylesheet the output relies on.
///
/// MathML Core has no attributes for the alignment of table cells and a few
/// other details, so the output carries classes that these rules give their
/// meaning. Include it once in every page that shows converted equations.
/// It is the stylesheet Typst writes into its own HTML export.
pub const CSS: &str = include_str!("style.css");

/// How an equation is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MathDisplay {
    /// Within a line of text, like `$x$` in Typst.
    Inline,
    /// On a line of its own and in display style, like `$ x $` in Typst.
    Block,
}

/// A converted equation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// The `<math>` element.
    pub mathml: String,
    /// What was left out or is deprecated, in the words of the Typst
    /// compiler where it has a warning for the same thing.
    pub warnings: Vec<String>,
}

/// Converts the source of a Typst equation, without its dollar signs, to a
/// MathML `<math>` element.
///
/// Typst tells a block equation from an inline one by the spaces inside the
/// dollar signs. Here the dollar signs are gone, so `display` says which.
pub fn to_mathml(source: &str, display: MathDisplay) -> Result<String, Error> {
    convert(source, display).map(|output| output.mathml)
}

/// Converts an equation like [`to_mathml`] and also returns the warnings.
///
/// The conversion is recursive. An equation that is long, deeply nested or
/// contains code is converted on a thread of its own with a stack that is
/// large enough. One beyond 256 KiB or 512 levels of nesting is an error, and
/// so is code that runs for too long or builds values that are too large.
pub fn convert(source: &str, display: MathDisplay) -> Result<Output, Error> {
    let block = display == MathDisplay::Block;
    let source = source.trim();
    if source.len() > MAX_LEN {
        return Err(Error::new(format!(
            "the equation is longer than {MAX_LEN} bytes"
        )));
    }

    // Without code, the conversion is as deep as the syntax tree.
    if source.len() <= INLINE_LEN && !source.contains('#') {
        let root = typst_syntax::parse_math(source);
        if depth(&root) <= INLINE_DEPTH {
            return convert_tree(&root, block);
        }
    }

    let stack = STACK_BASE + source.len() * STACK_PER_BYTE + 2 * MAX_DEPTH * STACK_PER_LEVEL;
    on_large_stack(stack, || {
        let root = typst_syntax::parse_math(source);
        if depth(&root) > MAX_DEPTH {
            return Err(too_deep());
        }
        convert_tree(&root, block)
    })
}

fn too_deep() -> Error {
    Error::new(format!(
        "the equation is nested more than {MAX_DEPTH} levels deep"
    ))
}

fn convert_tree(root: &SyntaxNode, block: bool) -> Result<Output, Error> {
    if let Some(error) = root.errors_and_warnings().0.into_iter().next() {
        return Err(Error::new(error.message.to_string()));
    }
    let math = root
        .cast::<ast::Math>()
        .ok_or_else(|| Error::new("the source is not an equation"))?;

    let mut vm = eval::Vm::new();
    let content = vm.eval_equation(math)?;
    if content.depth() > 2 * MAX_DEPTH {
        return Err(too_deep());
    }

    let (item, resolved) = resolve::resolve_equation(&content, ir::Style::new(block));
    let (mathml, written) = mathml::write_equation(&item, block)?;
    let mut warnings = vm.warnings;
    warnings.extend(resolved);
    warnings.extend(written);
    Ok(Output { mathml, warnings })
}

/// The depth of a syntax tree, computed without recursion.
fn depth(root: &SyntaxNode) -> usize {
    let mut deepest = 0;
    let mut pending = vec![(root, 1)];
    while let Some((node, level)) = pending.pop() {
        deepest = deepest.max(level);
        pending.extend(node.children().map(|child| (child, level + 1)));
    }
    deepest
}

/// Runs the conversion on a new thread with a stack of the given size.
#[cfg(not(target_family = "wasm"))]
fn on_large_stack(
    stack: usize,
    convert: impl FnOnce() -> Result<Output, Error> + Send,
) -> Result<Output, Error> {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(stack)
            .spawn_scoped(scope, convert)
            .map_err(|error| {
                Error::new(format!(
                    "could not start a thread for the equation: {error}"
                ))
            })?;
        thread
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// There are no threads to give a larger stack to.
#[cfg(target_family = "wasm")]
fn on_large_stack(
    _stack: usize,
    _convert: impl FnOnce() -> Result<Output, Error> + Send,
) -> Result<Output, Error> {
    Err(Error::unsupported(
        "equations with code, and equations this long or deeply nested, on this platform",
    ))
}
