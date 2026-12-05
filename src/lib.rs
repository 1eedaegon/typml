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

use typst_syntax::ast;

/// Why an equation could not be converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl Error {
    fn new(message: impl Into<String>) -> Self {
        Self { message: message.into() }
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
pub fn to_mathml(source: &str, block: bool) -> Result<String, Error> {
    let root = typst_syntax::parse_math(source.trim());
    if let Some(error) = root.errors_and_warnings().0.into_iter().next() {
        return Err(Error::new(error.message.to_string()));
    }
    let math = root
        .cast::<ast::Math>()
        .ok_or_else(|| Error::new("the source is not an equation"))?;

    let content = eval::eval_math(math)?;
    let item = resolve::resolve_equation(&content, ir::Style::new(block))?;
    Ok(mathml::write_equation(&item, block))
}
