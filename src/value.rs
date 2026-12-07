//! The values expressions evaluate to, and the arguments of a call.

use std::collections::VecDeque;
use std::rc::Rc;

use codex::ModifierSet;
use typst_syntax::SyntaxNode;

use crate::Error;
use crate::content::Content;
use crate::ir::{Align, Rel};
use crate::library::Native;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone)]
pub enum Value {
    None,
    Auto,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    /// A length, a ratio or a sum of both.
    Rel(Rel),
    /// A fraction of the remaining space, such as `1fr`.
    Fraction(f64),
    /// An angle in radians.
    Angle(f64),
    Align(Align),
    Array(Vec<Value>),
    Dict(Vec<(String, Value)>),
    Content(Content),
    Symbol(Symbol),
    Func(Func),
    Module(Module),
    /// The arguments a function collected with `..name`.
    Args(Vec<Value>, Vec<(String, Value)>),
    /// A relative length from a field whose type is relative, such as the
    /// `size` of `lr`. Typst writes it with both parts: `150% + 0pt`.
    Relative(Rel),
    /// `state(key, init)`.
    State(Box<(String, Value)>),
    /// A regular expression, with the `regex` feature.
    Regex(crate::pattern::Regex),
    /// A value that cannot change the MathML, such as a stroke. Only its
    /// kind is kept.
    Opaque(&'static str),
    /// A color, which only the extensions write.
    Color(crate::color::Rgba),
}

impl Value {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Auto => "auto",
            Self::Bool(_) => "boolean",
            Self::Int(_) => "integer",
            Self::Float(_) => "float",
            Self::Str(_) => "string",
            Self::Rel(size) if size.ratio == 0.0 => "length",
            Self::Rel(size) if size.em == 0.0 && size.pt == 0.0 => "ratio",
            Self::Rel(_) => "relative length",
            Self::Fraction(_) => "fraction",
            Self::Angle(_) => "angle",
            Self::Align(_) => "alignment",
            Self::Array(_) => "array",
            Self::Dict(_) => "dictionary",
            Self::Content(_) => "content",
            Self::Symbol(_) => "symbol",
            Self::Func(_) => "function",
            Self::Module(_) => "module",
            Self::Args(..) => "arguments",
            Self::Regex(_) => "regex",
            Self::State(_) => "state",
            Self::Relative(_) => "relative length",
            Self::Opaque(kind) => kind,
            Self::Color(_) => "color",
        }
    }

    /// Converts a value into content, like `Value::display` in Typst.
    ///
    /// Typst shows the remaining kinds as highlighted code, which is HTML
    /// and not MathML.
    pub fn display(self) -> Result<Content> {
        Ok(match self {
            Self::Content(content) => content,
            Self::Symbol(symbol) => Content::Symbol(symbol.get().into()),
            Self::Str(text) => Content::Text(text),
            Self::None => Content::empty(),
            Self::Int(value) => Content::Text(format_int(value)),
            Self::Float(value) => Content::Text(format_float(value)),
            Self::Module(Module::File(file)) => file.content.clone(),
            Self::Module(_) => Content::empty(),
            // Typst shows any other value as code.
            other => {
                crate::library::inline_html("raw", Content::Text(crate::library::repr(&other)?))?
            }
        })
    }

    /// Casts an argument to content, which is stricter than displaying it.
    pub fn content(self) -> Result<Content> {
        match self {
            Self::Content(_) | Self::Symbol(_) | Self::Str(_) | Self::None => self.display(),
            other => Err(Error::new(format!(
                "expected content, found {}",
                other.kind()
            ))),
        }
    }

    pub fn bool(self) -> Result<bool> {
        match self {
            Self::Bool(value) => Ok(value),
            other => Err(Error::new(format!(
                "expected boolean, found {}",
                other.kind()
            ))),
        }
    }

    pub fn int(self) -> Result<i64> {
        match self {
            Self::Int(value) => Ok(value),
            other => Err(Error::new(format!(
                "expected integer, found {}",
                other.kind()
            ))),
        }
    }

    pub fn rel(self) -> Result<Rel> {
        match self {
            Self::Rel(value) | Self::Relative(value) => Ok(value),
            other => Err(Error::new(format!(
                "expected relative length, found {}",
                other.kind()
            ))),
        }
    }

    pub fn array(self) -> Result<Vec<Value>> {
        match self {
            Self::Array(values) => Ok(values),
            other => Err(Error::new(format!(
                "expected array, found {}",
                other.kind()
            ))),
        }
    }

    /// The text of a string, a symbol or content that is a lone symbol.
    pub fn text(self) -> Result<String> {
        match self {
            Self::Str(text) | Self::Content(Content::Symbol(text)) => Ok(text),
            Self::Symbol(symbol) => Ok(symbol.get().into()),
            other => Err(Error::new(format!(
                "expected string, found {}",
                other.kind()
            ))),
        }
    }

    /// How much there is to copy when the value is cloned, and how deeply
    /// it is nested. Computed without recursion.
    pub fn measure(&self) -> (usize, usize) {
        let (mut weight, mut deepest) = (0, 0);
        let mut pending = vec![(self, 1)];
        while let Some((value, level)) = pending.pop() {
            weight += 1;
            deepest = deepest.max(level);
            match value {
                Self::Str(text) => weight += text.len() / 16,
                Self::Array(values) => {
                    pending.extend(values.iter().map(|value| (value, level + 1)));
                }
                Self::Args(positional, named) => {
                    pending.extend(positional.iter().map(|value| (value, level + 1)));
                    pending.extend(named.iter().map(|(_, value)| (value, level + 1)));
                }
                Self::Dict(pairs) => {
                    pending.extend(pairs.iter().map(|(_, value)| (value, level + 1)));
                }
                Self::Content(content) => {
                    let (nodes, depth) = content.measure();
                    weight += nodes;
                    deepest = deepest.max(level + depth);
                }
                _ => {}
            }
        }
        (weight, deepest)
    }
}

/// Formats an integer with a minus sign instead of a hyphen.
pub fn format_int(value: i64) -> String {
    value.to_string().replace('-', "−")
}

/// Formats a float the way Typst displays it.
pub fn format_float(value: f64) -> String {
    if value.is_nan() {
        "NaN".into()
    } else if value.is_infinite() {
        if value < 0.0 {
            "−∞".into()
        } else {
            "∞".into()
        }
    } else {
        value.to_string().replace('-', "−")
    }
}

/// A symbol and the modifiers applied to it so far.
#[derive(Clone)]
pub struct Symbol {
    symbol: codex::Symbol,
    modifiers: String,
}

impl Symbol {
    pub fn new(symbol: codex::Symbol) -> Self {
        Self {
            symbol,
            modifiers: String::new(),
        }
    }

    pub fn get(&self) -> &'static str {
        self.symbol
            .get(ModifierSet::from_raw_dotted(self.modifiers.as_str()))
            .map_or("", |(value, _)| value)
    }

    /// The deprecation message of the selected variant, if it has one.
    pub fn deprecation(&self) -> Option<&str> {
        self.symbol
            .get(ModifierSet::from_raw_dotted(self.modifiers.as_str()))
            .and_then(|(_, deprecation)| deprecation)
    }

    pub fn modified(self, modifier: &str) -> Result<Self> {
        let modifiers = if self.modifiers.is_empty() {
            modifier.to_string()
        } else {
            format!("{}.{modifier}", self.modifiers)
        };
        if self
            .symbol
            .get(ModifierSet::from_raw_dotted(modifiers.as_str()))
            .is_none()
        {
            return Err(Error::new(format!("unknown symbol modifier `{modifier}`")));
        }
        Ok(Self {
            symbol: self.symbol,
            modifiers,
        })
    }
}

#[derive(Clone)]
pub enum Func {
    Native(Native),
    Closure(Rc<Closure>),
    /// A function with arguments given ahead of the call, from `.with()`.
    With(Rc<(Func, Args)>),
}

/// A function defined in the equation.
pub struct Closure {
    /// The closure expression.
    pub node: SyntaxNode,
    /// The variables that were visible where it was defined.
    pub captured: Vec<(String, Value)>,
}

#[derive(Clone)]
pub enum Module {
    /// Everything that is in scope in math.
    Math,
    /// Named symbols.
    Sym(codex::Module),
    /// Functions on numbers.
    Calc,
    /// Everything that is in scope in code.
    Std,
    /// HTML elements, of which `elem` makes the MathML ones.
    Html,
    /// A file that was imported.
    File(Rc<FileModule>),
}

pub struct FileModule {
    pub definitions: Vec<(String, Value)>,
    /// What the file shows, which is what the module shows.
    pub content: Content,
}

/// The arguments of a call.
#[derive(Clone)]
pub struct Args {
    pub callee: String,
    pub positional: VecDeque<Value>,
    pub named: Vec<(String, Value)>,
}

impl Args {
    pub fn next(&mut self) -> Option<Value> {
        self.positional.pop_front()
    }

    pub fn expect_value(&mut self, what: &str) -> Result<Value> {
        self.next().ok_or_else(|| self.missing(what))
    }

    pub fn eat(&mut self) -> Result<Option<Content>> {
        self.next().map(Value::content).transpose()
    }

    pub fn expect(&mut self, what: &str) -> Result<Content> {
        self.eat()?.ok_or_else(|| self.missing(what))
    }

    pub fn all(&mut self) -> Result<Vec<Content>> {
        self.positional.drain(..).map(Value::content).collect()
    }

    /// Takes a named argument. The last one of the same name counts.
    pub fn named(&mut self, name: &str) -> Option<Value> {
        let mut found = None;
        let mut index = 0;
        while index < self.named.len() {
            if self.named[index].0 == name {
                found = Some(self.named.remove(index).1);
            } else {
                index += 1;
            }
        }
        found
    }

    pub fn named_bool(&mut self, name: &str, default: bool) -> Result<bool> {
        self.named(name).map_or(Ok(default), Value::bool)
    }

    pub fn named_size(&mut self) -> Result<Option<Rel>> {
        self.named("size").map(Value::rel).transpose()
    }

    /// A named boolean, or `None` if it was not given.
    pub fn named_flag(&mut self, name: &str) -> Result<Option<bool>> {
        self.named(name).map(Value::bool).transpose()
    }

    pub fn named_content(&mut self, name: &str) -> Result<Option<Content>> {
        match self.named(name) {
            None | Some(Value::None) => Ok(None),
            Some(value) => value.content().map(Some),
        }
    }

    /// Drops named arguments that have no effect on MathML.
    pub fn ignore(&mut self, names: &[&str]) {
        self.named
            .retain(|(name, _)| !names.contains(&name.as_str()));
    }

    pub fn missing(&self, what: &str) -> Error {
        Error::new(format!("`{}` is missing its argument: {what}", self.callee))
    }

    pub fn finish(self) -> Result<()> {
        if let Some((name, _)) = self.named.first() {
            return Err(Error::new(format!(
                "`{}` got an unexpected argument: {name}",
                self.callee
            )));
        }
        if !self.positional.is_empty() {
            return Err(Error::new(format!(
                "`{}` got too many arguments",
                self.callee
            )));
        }
        Ok(())
    }
}
