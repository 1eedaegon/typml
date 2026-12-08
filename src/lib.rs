//! Typst to MathML Core: Typst math, rewritten lightweight from the Typst
//! compiler. Of its crates only the parser (`typst-syntax`) and small data
//! crates remain; the MathML is the same as `typst compile` writes.
//!
//! [`to_mathml`] converts the source of one equation to the `<math>` element
//! that `typst compile --format html` writes for it, and [`convert`] returns
//! the warnings as well. A [`Converter`] puts a preamble of `#set`, `#show`
//! and `#let` before every equation it converts, and with a [`Document`] the
//! equations of a page share their numbers and `state`, as in one Typst
//! document.
//!
//! ```
//! use typml::MathDisplay;
//!
//! let mathml = typml::to_mathml("a^2 + b^2 = c^2", MathDisplay::Block).unwrap();
//! assert!(mathml.starts_with("<math display=\"block\">"));
//! ```
//!
//! Multi-line equations, matrices and `cases` are aligned by the classes in
//! [`CSS`], so a page that shows them has to include that stylesheet.
//!
//! No input makes a conversion panic or run without bound. [`convert`] lists
//! the limits past which it returns an error.
//!
//! Two features are off by default to keep the crate small: `regex` for
//! regular expressions and `lorem` for blind text. Without them, an equation
//! that uses either is an error that names the feature.

mod calc;
mod carry;
mod color;
mod content;
mod data;
mod elem;
mod eval;
mod fields;
mod ir;
mod library;
mod lorem;
mod mathml;
mod methods;
mod numbering;
mod ops;
mod padded;
mod pattern;
mod process;
mod quotes;
mod resolve;
mod strings;
mod tables;
mod value;

use std::fmt;
use std::path::PathBuf;

use typst_syntax::{SyntaxNode, ast};

/// Sources up to this many bytes are parsed on the caller's stack.
const INLINE_LEN: usize = 4096;
/// Syntax trees up to this depth are converted on the caller's stack.
const INLINE_DEPTH: usize = 32;
/// Longer sources are rejected.
const MAX_LEN: usize = 256 * 1024;
/// How many bytes `eval` may parse in one equation, all calls together.
const EVAL_LEN: usize = 8 * 1024;
/// Deeper syntax trees, evaluations and values are rejected.
const MAX_DEPTH: usize = 512;
/// Longer imported files are rejected.
const MAX_IMPORT_LEN: usize = 256 * 1024;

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
    /// The number of the equation, from [`Converter::convert_in`],
    /// formatted as `set math.equation(numbering: ..)` asks: `(1)` for the
    /// pattern `"(1)"`. `None` for an equation that is not numbered.
    pub number: Option<String>,
}

/// The equations of one document so far, for [`Converter::convert_in`]:
/// how many were numbered, and the states that updates changed, which the
/// next equation sees. Start a new one for each document.
#[derive(Clone, Default)]
pub struct Document {
    numbered: u64,
    /// Whether an equation was converted, so the preamble ran once.
    started: bool,
    states: Vec<(String, carry::CarriedTrack)>,
}

impl Document {
    /// How many equations it numbered so far.
    pub fn count(&self) -> u64 {
        self.numbered
    }
}

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Document")
            .field("numbered", &self.numbered)
            .field(
                "states",
                &self.states.iter().map(|(key, _)| key).collect::<Vec<_>>(),
            )
            .finish()
    }
}

/// The former name of [`Document`].
#[deprecated(since = "0.6.0", note = "renamed to `Document`")]
pub type EquationCounter = Document;

/// Settings that apply to every equation a [`Converter`] converts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    /// Typst markup that comes before every equation, like the top of a
    /// document: `#set` rules for the elements of math and `#let`
    /// definitions. What it would show in a document is dropped.
    ///
    /// ```
    /// use typml::{Config, Converter, MathDisplay};
    ///
    /// let preamble = r#"
    ///     #set math.mat(delim: "[")
    ///     #let ket(x) = $lr(| #x chevron.r)$
    /// "#;
    /// let config = Config { preamble: preamble.into(), ..Config::default() };
    /// let converter = Converter::new(config).unwrap();
    /// let mathml = converter.to_mathml("mat(1, 2) ket(psi)", MathDisplay::Inline).unwrap();
    /// assert!(mathml.contains("<mo>[</mo>"));
    /// ```
    pub preamble: String,
    /// Writes what Typst's MathML leaves out or breaks, in typml's own way.
    /// Off by default, and then the output is Typst's.
    ///
    /// - `overline` and `underline` draw their line, and `cancel` a line
    ///   through its body.
    /// - A skewed fraction is written on one line.
    /// - A matrix gets the lines of its `augment`, and a matrix, a vector
    ///   and `cases` their gaps.
    /// - Text markup such as `*strong*`, a link, raw text or a value shown
    ///   as code goes inside an `mtext`, and so does a smart quote. Typst
    ///   writes these where they end the equation in a browser.
    ///
    /// ```
    /// use typml::{Config, Converter, MathDisplay};
    ///
    /// let config = Config { extensions: true, ..Config::default() };
    /// let converter = Converter::new(config).unwrap();
    /// let mathml = converter.to_mathml("overline(x + y)", MathDisplay::Inline).unwrap();
    /// assert!(mathml.contains("border-top"));
    /// ```
    pub extensions: bool,
    /// The directory that `import` and `include` read files from, like the
    /// root of a Typst project. A path that starts with `/` is relative to
    /// it, and no path leaves it. Without a root, reading a file is an
    /// error.
    ///
    /// An equation can read any file below the root, so the root should
    /// hold nothing that its authors may not see.
    pub root: Option<PathBuf>,
    /// The directories that `import "@namespace/name:version"` reads
    /// packages from, laid out as Typst lays them out:
    /// `namespace/name/version/typst.toml`. typml downloads nothing: a
    /// directory where the Typst compiler keeps the packages it downloaded
    /// works. Without one, importing a package is an error.
    pub packages: Vec<PathBuf>,
}

/// Converts equations with a [`Config`].
///
/// With a preamble, every equation is converted on a thread of its own,
/// because the preamble is code. That takes tens of microseconds more per
/// equation than [`convert`] does.
#[derive(Debug, Clone, Default)]
pub struct Converter {
    preamble: String,
    extensions: bool,
    root: Option<PathBuf>,
    packages: Vec<PathBuf>,
}

impl Converter {
    /// Checks the preamble by evaluating it once.
    pub fn new(config: Config) -> Result<Self, Error> {
        let converter = Self {
            preamble: config.preamble.trim().to_string(),
            extensions: config.extensions,
            root: config.root,
            packages: config.packages,
        };
        converter.convert("", MathDisplay::Inline)?;
        Ok(converter)
    }

    /// Converts an equation like [`to_mathml`], after the preamble.
    pub fn to_mathml(&self, source: &str, display: MathDisplay) -> Result<String, Error> {
        self.convert(source, display).map(|output| output.mathml)
    }

    /// Converts an equation like [`convert`], after the preamble.
    pub fn convert(&self, source: &str, display: MathDisplay) -> Result<Output, Error> {
        convert_with(self, source, display, None)
    }

    /// Converts the next equation of a document, which sees the states
    /// that the equations before it updated, as in one Typst document. The
    /// preamble comes once, before the first equation.
    ///
    /// When the preamble sets `math.equation(numbering: ..)`, a block
    /// equation takes the next number, in [`Output::number`]. Typst's
    /// MathML has no equation numbers, so the MathML stays Typst's unless
    /// extensions are on: then the number is written at the end of the line.
    pub fn convert_in(
        &self,
        source: &str,
        display: MathDisplay,
        document: &mut Document,
    ) -> Result<Output, Error> {
        convert_with(self, source, display, Some(document))
    }

    /// The former name of [`Converter::convert_in`].
    #[deprecated(since = "0.6.0", note = "renamed to `convert_in`")]
    pub fn convert_numbered(
        &self,
        source: &str,
        display: MathDisplay,
        document: &mut Document,
    ) -> Result<Output, Error> {
        self.convert_in(source, display, document)
    }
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
    convert_with(&Converter::default(), source, display, None)
}

/// What an equation of a document starts from: the states so far, and
/// whether the preamble already ran.
struct Carry {
    states: Vec<(String, carry::CarriedTrack)>,
    started: bool,
}

/// Converts an equation. `number` is the number it takes if it is numbered.
fn convert_with(
    converter: &Converter,
    source: &str,
    display: MathDisplay,
    document: Option<&mut Document>,
) -> Result<Output, Error> {
    let carry = document.as_ref().map(|document| Carry {
        states: document.states.clone(),
        started: document.started,
    });
    let number = document.as_ref().map(|document| document.numbered + 1);
    let (output, states) = convert_source(converter, source, display, number, carry)?;
    if let Some(document) = document {
        if output.number.is_some() {
            document.numbered += 1;
        }
        document.states = states.unwrap_or_default();
        document.started = true;
    }
    Ok(output)
}

/// The states after an equation of a document, if it is one.
type Converted = (Output, Option<Vec<(String, carry::CarriedTrack)>>);

fn convert_source(
    converter: &Converter,
    source: &str,
    display: MathDisplay,
    number: Option<u64>,
    carry: Option<Carry>,
) -> Result<Converted, Error> {
    let preamble = converter.preamble.as_str();
    let block = display == MathDisplay::Block;
    let source = source.trim();
    if source.len() > MAX_LEN || preamble.len() > MAX_LEN {
        return Err(Error::new(format!(
            "the source is longer than {MAX_LEN} bytes"
        )));
    }

    // Without code, the conversion is as deep as the syntax tree.
    if preamble.is_empty() && source.len() <= INLINE_LEN && !source.contains('#') {
        let root = typst_syntax::parse_math(source);
        if depth(&root) <= INLINE_DEPTH {
            return convert_tree(converter, None, &root, block, number, carry);
        }
    }

    // An imported file is parsed while the equation is being evaluated.
    // WebAssembly has no file system to import from.
    let reads_files = converter.root.is_some() || !converter.packages.is_empty();
    let imported = if reads_files && cfg!(not(target_family = "wasm")) {
        MAX_IMPORT_LEN
    } else {
        0
    };
    let evaluated = if reads_files || source.contains("eval") || preamble.contains("eval") {
        EVAL_LEN
    } else {
        0
    };
    let stack = STACK_BASE
        + (preamble.len() + source.len() + imported + evaluated) * STACK_PER_BYTE
        + 2 * MAX_DEPTH * STACK_PER_LEVEL;
    on_large_stack(stack, || {
        let preamble = (!preamble.is_empty()).then(|| typst_syntax::parse(preamble));
        let root = typst_syntax::parse_math(source);
        if depth(&root) > MAX_DEPTH || preamble.as_ref().is_some_and(|p| depth(p) > MAX_DEPTH) {
            return Err(too_deep());
        }
        convert_tree(converter, preamble.as_ref(), &root, block, number, carry)
    })
}

fn too_deep() -> Error {
    Error::new(format!(
        "the equation is nested more than {MAX_DEPTH} levels deep"
    ))
}

fn convert_tree(
    converter: &Converter,
    preamble: Option<&SyntaxNode>,
    root: &SyntaxNode,
    block: bool,
    number: Option<u64>,
    carry: Option<Carry>,
) -> Result<Converted, Error> {
    let extensions = converter.extensions;
    let mut vm = eval::Vm::new(converter.root.as_deref(), &converter.packages);
    let in_document = carry.is_some();
    let started = carry.as_ref().is_some_and(|carry| carry.started);
    if let Some(carry) = &carry {
        vm.states = carry::thaw(&carry.states);
    }
    let rules = match preamble {
        Some(preamble) => {
            eval_preamble(&mut vm, preamble)
                .and_then(|(rules, shown)| {
                    // In a document the preamble updates states once.
                    if !started {
                        vm.introspect(shown)?;
                    }
                    Ok(rules)
                })
                .map_err(|error| Error::new(format!("in the preamble: {error}")))?
        }
        None => Vec::new(),
    };
    // Only block equations are numbered, as set by the preamble.
    let number = match number {
        Some(n) if block => vm
            .equation_number(n)
            .map_err(|error| Error::new(format!("in the equation numbering: {error}")))?,
        _ => None,
    };

    if let Some(error) = root.errors_and_warnings().0.into_iter().next() {
        return Err(Error::new(error.message.to_string()));
    }
    let math = root
        .cast::<ast::Math>()
        .ok_or_else(|| Error::new("the source is not an equation"))?;

    let content = vm.eval_equation(math)?;
    let content = vm.apply_rules(rules, content)?;
    let content = vm.realize(content)?;
    if content.depth() > 2 * MAX_DEPTH {
        return Err(too_deep());
    }

    // Typst writes these in a way that breaks the equation.
    if !extensions && let Some(foreign) = content.foreign() {
        return Err(Error::unsupported(foreign));
    }

    let (item, resolved) = resolve::resolve_equation(&content, ir::Style::new(block), extensions);
    let shown = number.as_deref().filter(|_| extensions);
    let (mathml, written) = mathml::write_equation(&item, block, shown);
    let mut warnings = vm.warnings;
    warnings.extend(resolved);
    warnings.extend(written);
    let states = in_document
        .then(|| carry::freeze(std::mem::take(&mut vm.states)))
        .transpose()?;
    Ok((
        Output {
            mathml,
            warnings,
            number,
        },
        states,
    ))
}

/// Runs the preamble for its definitions and returns its rules.
fn eval_preamble(
    vm: &mut eval::Vm,
    preamble: &SyntaxNode,
) -> Result<(Vec<eval::Rule>, content::Content), Error> {
    if let Some(error) = preamble.errors_and_warnings().0.into_iter().next() {
        return Err(Error::new(error.message.to_string()));
    }
    let markup = preamble
        .cast::<ast::Markup>()
        .ok_or_else(|| Error::new("the preamble is not markup"))?;
    vm.eval_preamble(markup)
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
fn on_large_stack<T: Send>(
    stack: usize,
    convert: impl FnOnce() -> Result<T, Error> + Send,
) -> Result<T, Error> {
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

/// The stack a WebAssembly module that uses this crate has to be linked
/// with, for example with `-C link-arg=-zstack-size=33554432`. WebAssembly
/// has no threads to give a larger stack to, so the conversion runs on this
/// one, and an equation that could need more is an error.
pub const WASM_STACK_SIZE: usize = 32 * 1024 * 1024;

#[cfg(target_family = "wasm")]
fn on_large_stack<T>(stack: usize, convert: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    if stack > WASM_STACK_SIZE {
        return Err(Error::unsupported(
            "an equation this long on WebAssembly, where the stack cannot grow",
        ));
    }
    convert()
}
