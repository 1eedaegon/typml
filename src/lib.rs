//! Typst math to MathML Core, without the Typst compiler.
//!
//! ```
//! let mathml = typml::to_mathml("a^2 + b^2 = c^2", true).unwrap();
//! assert!(mathml.starts_with("<math display=\"block\">"));
//! ```

mod content;
mod eval;
mod ir;
mod mathml;
mod process;
mod resolve;

use std::fmt;

use typst_syntax::{SyntaxNode, ast};

/// Sources up to this many bytes are parsed on the caller's stack.
const INLINE_LEN: usize = 4096;
/// Syntax trees up to this depth are converted on the caller's stack.
const INLINE_DEPTH: usize = 32;
/// Longer sources are rejected.
const MAX_LEN: usize = 256 * 1024;
/// Deeper syntax trees are rejected.
const MAX_DEPTH: usize = 512;

/// Stack reserved per byte of source, for parsing and for dropping the tree.
/// Parsing was measured to use at most 0.1 KB per byte.
const STACK_PER_BYTE: usize = 512;
/// Stack reserved per level of the syntax tree, for the conversion. It was
/// measured to use up to 12 KB per level in a build without optimization.
const STACK_PER_LEVEL: usize = 16 * 1024;
/// Stack reserved on top of that.
const STACK_BASE: usize = 256 * 1024;

/// The stylesheet the output relies on.
///
/// MathML Core has no attributes for the alignment of table cells and a few
/// other details, so the output carries classes that these rules give their
/// meaning. Include it once in every page that shows converted equations.
/// It is the stylesheet Typst writes into its own HTML export.
pub const CSS: &str = include_str!("style.css");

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
        Self::new(format!("not supported yet: {what}"))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// Converts the source of a Typst equation, without its dollar signs, to a
/// MathML `<math>` element.
///
/// `block` selects display style, which Typst uses for `$ x $` as opposed to
/// `$x$`.
///
/// The conversion is recursive. An equation that is long or deeply nested is
/// converted on a thread of its own with a stack that is large enough, and
/// one beyond 256 KiB or 512 levels of nesting is an error.
pub fn to_mathml(source: &str, block: bool) -> Result<String, Error> {
    let source = source.trim();
    if source.len() > MAX_LEN {
        return Err(Error::new(format!(
            "the equation is longer than {MAX_LEN} bytes"
        )));
    }

    if source.len() <= INLINE_LEN {
        let root = typst_syntax::parse_math(source);
        if depth(&root) <= INLINE_DEPTH {
            return convert(&root, block);
        }
    }

    let stack = STACK_BASE + source.len() * STACK_PER_BYTE + MAX_DEPTH * STACK_PER_LEVEL;
    on_large_stack(stack, || {
        let root = typst_syntax::parse_math(source);
        if depth(&root) > MAX_DEPTH {
            return Err(Error::new(format!(
                "the equation is nested more than {MAX_DEPTH} levels deep"
            )));
        }
        convert(&root, block)
    })
}

fn convert(root: &SyntaxNode, block: bool) -> Result<String, Error> {
    if let Some(error) = root.errors_and_warnings().0.into_iter().next() {
        return Err(Error::new(error.message.to_string()));
    }
    let math = root
        .cast::<ast::Math>()
        .ok_or_else(|| Error::new("the source is not an equation"))?;

    let content = eval::eval_math(math)?;
    let item = resolve::resolve_equation(&content, ir::Style::new(block));
    Ok(mathml::write_equation(&item, block))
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
    convert: impl FnOnce() -> Result<String, Error> + Send,
) -> Result<String, Error> {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(stack)
            .spawn_scoped(scope, convert)
            .map_err(|error| {
                Error::new(format!(
                    "could not start a thread for a large equation: {error}"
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
    _convert: impl FnOnce() -> Result<String, Error> + Send,
) -> Result<String, Error> {
    Err(Error::unsupported(
        "equations this long or deeply nested on this platform",
    ))
}
