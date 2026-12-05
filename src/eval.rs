//! Evaluates the syntax tree of an equation into content.
//!
//! This replaces Typst's evaluator for the part of the language that occurs
//! in math: symbols, attachments, fractions, roots, delimiters and calls to
//! the functions of the `math` module. Of code mode, only literals after a
//! hash are understood, which is what arguments such as `delim: #none` need.

use std::collections::VecDeque;

use codex::ModifierSet;
use codex::styling::MathVariant;
use typst_syntax::ast::{self, AstNode};
use typst_utils::default_math_class;
use unicode_math_class::MathClass;

use crate::Error;
use crate::content::{Attach, Content, Delimiters, FracStyle, StyleChange};
use crate::ir::{Align, MathSize, Rel, THIN};

type Result<T> = std::result::Result<T, Error>;

/// What an expression in math evaluates to.
enum Value {
    Content(Content),
    Symbol(Symbol),
    Func(Func),
    Module(codex::Module),
    Str(String),
    None,
    Auto,
    Bool(bool),
    Int(i64),
    Float(f64),
    Rel(Rel),
    Align(Align),
    Array(Vec<Value>),
    /// A dictionary, which only arguments without effect on MathML take.
    Dict,
}

impl Value {
    fn kind(&self) -> &'static str {
        match self {
            Self::Content(_) => "content",
            Self::Symbol(_) => "symbol",
            Self::Func(_) => "function",
            Self::Module(_) => "module",
            Self::Str(_) => "string",
            Self::None => "none",
            Self::Auto => "auto",
            Self::Bool(_) => "boolean",
            Self::Int(_) => "integer",
            Self::Float(_) => "float",
            Self::Rel(_) => "length",
            Self::Align(_) => "alignment",
            Self::Array(_) => "array",
            Self::Dict => "dictionary",
        }
    }

    /// Converts a value into content, like `Value::display` in Typst.
    fn display(self) -> Result<Content> {
        Ok(match self {
            Self::Content(content) => content,
            Self::Symbol(symbol) => Content::Symbol(symbol.get().into()),
            Self::Str(text) => Content::Text(text),
            Self::None => Content::empty(),
            Self::Int(value) => Content::Text(value.to_string().replace('-', "−")),
            Self::Float(value) => Content::Text(value.to_string().replace('-', "−")),
            other => {
                return Err(Error::unsupported(format!(
                    "{} used as content",
                    other.kind()
                )));
            }
        })
    }

    /// Casts an argument to content, which is stricter than displaying it.
    fn content(self) -> Result<Content> {
        match self {
            Self::Content(_) | Self::Symbol(_) | Self::Str(_) | Self::None => self.display(),
            other => Err(Error::new(format!(
                "expected content, found {}",
                other.kind()
            ))),
        }
    }

    fn bool(self) -> Result<bool> {
        match self {
            Self::Bool(value) => Ok(value),
            other => Err(Error::new(format!(
                "expected boolean, found {}",
                other.kind()
            ))),
        }
    }

    fn rel(self) -> Result<Rel> {
        match self {
            Self::Rel(value) => Ok(value),
            other => Err(Error::new(format!(
                "expected relative length, found {}",
                other.kind()
            ))),
        }
    }

    /// The text of a string, a symbol or content that is a lone symbol.
    fn text(self) -> Result<String> {
        match self {
            Self::Str(text) | Self::Content(Content::Symbol(text)) => Ok(text),
            Self::Symbol(symbol) => Ok(symbol.get().into()),
            other => Err(Error::new(format!(
                "expected string, found {}",
                other.kind()
            ))),
        }
    }
}

/// A symbol and the modifiers applied to it so far.
struct Symbol {
    symbol: codex::Symbol,
    modifiers: String,
}

impl Symbol {
    fn get(&self) -> &'static str {
        self.symbol
            .get(ModifierSet::from_raw_dotted(self.modifiers.as_str()))
            .map_or("", |(value, _)| value)
    }

    fn modified(self, modifier: &str) -> Result<Self> {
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

/// The arguments of a call.
struct Args {
    callee: String,
    positional: VecDeque<Value>,
    named: Vec<(String, Value)>,
}

impl Args {
    fn eat(&mut self) -> Result<Option<Content>> {
        self.positional.pop_front().map(Value::content).transpose()
    }

    fn expect(&mut self, what: &str) -> Result<Content> {
        self.eat()?.ok_or_else(|| self.missing(what))
    }

    fn all(&mut self) -> Result<Vec<Content>> {
        self.positional.drain(..).map(Value::content).collect()
    }

    /// Takes a named argument. The last one of the same name counts.
    fn named(&mut self, name: &str) -> Option<Value> {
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

    fn named_bool(&mut self, name: &str, default: bool) -> Result<bool> {
        self.named(name).map_or(Ok(default), Value::bool)
    }

    fn named_size(&mut self) -> Result<Rel> {
        self.named("size").map_or(Ok(Rel::ONE), Value::rel)
    }

    fn named_content(&mut self, name: &str) -> Result<Option<Content>> {
        match self.named(name) {
            None | Some(Value::None) => Ok(None),
            Some(value) => value.content().map(Some),
        }
    }

    /// Drops named arguments that have no effect on MathML.
    fn ignore(&mut self, names: &[&str]) {
        self.named
            .retain(|(name, _)| !names.contains(&name.as_str()));
    }

    fn missing(&self, what: &str) -> Error {
        Error::new(format!("`{}` is missing its argument: {what}", self.callee))
    }

    fn finish(self) -> Result<()> {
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

/// The functions of the `math` module, and what symbols become when called.
#[derive(Clone, Copy)]
enum Func {
    Sqrt,
    Root,
    Frac,
    Binom,
    Vector,
    Matrix,
    Cases,
    Style(StyleChange),
    /// A size and whether it is cramped by default.
    Size(MathSize, bool),
    Lr,
    Mid,
    Attach,
    Scripts,
    Limits,
    Op,
    Class,
    Stretch,
    Cancel,
    Line {
        below: bool,
    },
    Spreader(char, bool),
    /// `accent(base, accent)`.
    AnyAccent,
    /// A symbol called as an accent: `hat(x)`.
    Accent(char),
    /// A function or symbol that wraps its argument in delimiters: `abs(x)`.
    Delimited(char, char),
}

/// Accents and the symbols that stand for them when called.
const ACCENTS: &[(char, &[&str])] = &[
    ('\u{0300}', &["`"]),
    ('\u{0301}', &["´"]),
    ('\u{0302}', &["^", "ˆ"]),
    ('\u{0303}', &["~", "∼", "˜"]),
    ('\u{0304}', &["¯"]),
    ('\u{0305}', &["-", "–", "‾", "−"]),
    ('\u{0306}', &["˘"]),
    ('\u{0307}', &[".", "˙", "⋅"]),
    ('\u{0308}', &["¨"]),
    ('\u{20db}', &[]),
    ('\u{20dc}', &[]),
    ('\u{030a}', &["∘", "○"]),
    ('\u{030b}', &["˝"]),
    ('\u{030c}', &["ˇ"]),
    ('\u{20d6}', &["←"]),
    ('\u{20d7}', &["→", "⟶"]),
    ('\u{20e1}', &["↔", "↔\u{fe0e}", "⟷"]),
    ('\u{20d0}', &["↼"]),
    ('\u{20d1}', &["⇀"]),
];

/// Delimiters that wrap their argument when called.
const DELIMITERS: &[(char, char)] = &[
    ('⌈', '⌉'),
    ('⌊', '⌋'),
    ('(', ')'),
    ('⟮', '⟯'),
    ('⦇', '⦈'),
    ('⦅', '⦆'),
    ('⦓', '⦔'),
    ('⦕', '⦖'),
    ('{', '}'),
    ('⦃', '⦄'),
    ('[', ']'),
    ('⦍', '⦐'),
    ('⦏', '⦎'),
    ('⟦', '⟧'),
    ('⦋', '⦌'),
    ('❲', '❳'),
    ('⟬', '⟭'),
    ('⦗', '⦘'),
    ('⟅', '⟆'),
    ('⎰', '⎱'),
    ('⎱', '⎰'),
    ('⧘', '⧙'),
    ('⧚', '⧛'),
    ('⟨', '⟩'),
    ('⧼', '⧽'),
    ('⦑', '⦒'),
    ('⦉', '⦊'),
    ('⟪', '⟫'),
    ('⌜', '⌝'),
    ('⌞', '⌟'),
    ('|', '|'),
    ('‖', '‖'),
    ('⦀', '⦀'),
    ('⦙', '⦙'),
    ('⦚', '⦚'),
];

/// The combining accent for a string, or its only character.
fn normalize_accent(text: &str) -> Option<char> {
    let c = text.parse::<char>().ok();
    ACCENTS
        .iter()
        .find(|&&(accent, names)| Some(accent) == c || names.contains(&text))
        .map(|&(accent, _)| accent)
        .or(c)
}

impl Func {
    fn named(name: &str) -> Option<Self> {
        use MathVariant::*;
        let variant = |variant| Self::Style(StyleChange::Variant(variant));
        Some(match name {
            "sqrt" => Self::Sqrt,
            "root" => Self::Root,
            "frac" => Self::Frac,
            "binom" => Self::Binom,
            "vec" => Self::Vector,
            "mat" => Self::Matrix,
            "cases" => Self::Cases,
            "upright" => Self::Style(StyleChange::Italic(false)),
            "italic" => Self::Style(StyleChange::Italic(true)),
            "bold" => Self::Style(StyleChange::Bold(true)),
            "serif" => variant(Plain),
            "sans" => variant(SansSerif),
            "cal" => variant(Chancery),
            "scr" => variant(Roundhand),
            "frak" => variant(Fraktur),
            "mono" => variant(Monospace),
            "bb" => variant(DoubleStruck),
            "display" => Self::Size(MathSize::Display, false),
            "inline" => Self::Size(MathSize::Text, false),
            "script" => Self::Size(MathSize::Script, true),
            "sscript" => Self::Size(MathSize::ScriptScript, true),
            "lr" => Self::Lr,
            "mid" => Self::Mid,
            "attach" => Self::Attach,
            "scripts" => Self::Scripts,
            "limits" => Self::Limits,
            "op" => Self::Op,
            "class" => Self::Class,
            "stretch" => Self::Stretch,
            "cancel" => Self::Cancel,
            "underline" => Self::Line { below: true },
            "overline" => Self::Line { below: false },
            "underbrace" => Self::Spreader('⏟', true),
            "overbrace" => Self::Spreader('⏞', false),
            "underbracket" => Self::Spreader('⎵', true),
            "overbracket" => Self::Spreader('⎴', false),
            "underparen" => Self::Spreader('⏝', true),
            "overparen" => Self::Spreader('⏜', false),
            "undershell" => Self::Spreader('⏡', true),
            "overshell" => Self::Spreader('⏠', false),
            "accent" => Self::AnyAccent,
            "abs" => Self::Delimited('|', '|'),
            "norm" => Self::Delimited('‖', '‖'),
            "round" => Self::Delimited('⌊', '⌉'),
            _ => return None,
        })
    }

    /// The function a symbol turns into when it is called, if any.
    fn of_symbol(value: &str) -> Option<Self> {
        let c = value.parse::<char>().ok();
        ACCENTS
            .iter()
            .find(|&&(accent, names)| Some(accent) == c || names.contains(&value))
            .map(|&(accent, _)| Self::Accent(accent))
            .or_else(|| {
                DELIMITERS
                    .iter()
                    .find(|&&(left, _)| Some(left) == c)
                    .map(|&(left, right)| Self::Delimited(left, right))
            })
    }

    fn call(self, mut args: Args) -> Result<Content> {
        let boxed = |content: Content| Box::new(content);
        let content = match self {
            Self::Sqrt => Content::Root {
                index: None,
                radicand: boxed(args.expect("radicand")?),
            },
            Self::Root => {
                let index = args.expect("index")?;
                Content::Root {
                    index: Some(boxed(index)),
                    radicand: boxed(args.expect("radicand")?),
                }
            }
            Self::Frac => {
                let style = match args.named("style").map(Value::text).transpose()? {
                    None => FracStyle::Vertical,
                    Some(style) => match style.as_str() {
                        "vertical" => FracStyle::Vertical,
                        "skewed" => FracStyle::Skewed,
                        "horizontal" => FracStyle::Horizontal,
                        other => {
                            return Err(Error::new(format!("unknown fraction style: {other}")));
                        }
                    },
                };
                Content::Frac {
                    num: boxed(args.expect("num")?),
                    denom: boxed(args.expect("denom")?),
                    style,
                }
            }
            Self::Binom => {
                let upper = boxed(args.expect("upper")?);
                let lower = args.all()?;
                if lower.is_empty() {
                    return Err(args.missing("lower"));
                }
                Content::Binom { upper, lower }
            }
            Self::Vector => {
                args.ignore(&["gap"]);
                Content::Vector {
                    delim: delimiters(args.named("delim"), ('(', ')'))?,
                    align: alignment(args.named("align"))?,
                    children: args.all()?,
                }
            }
            Self::Matrix => {
                args.ignore(&["gap", "row-gap", "column-gap", "augment"]);
                Content::Matrix {
                    delim: delimiters(args.named("delim"), ('(', ')'))?,
                    align: alignment(args.named("align"))?,
                    rows: matrix_rows(args.positional.drain(..).collect())?,
                }
            }
            Self::Cases => {
                args.ignore(&["gap"]);
                Content::Cases {
                    delim: delimiters(args.named("delim"), ('{', '}'))?,
                    reverse: args.named_bool("reverse", false)?,
                    children: args.all()?,
                }
            }
            Self::Style(change) => args.expect("body")?.styled(change),
            Self::Size(size, cramped) => {
                let cramped = args.named_bool("cramped", cramped)?;
                args.expect("body")?
                    .styled(StyleChange::Size(size))
                    .styled(StyleChange::Cramped(cramped))
            }
            Self::Lr => {
                let size = args.named_size()?;
                // Several arguments are the body with its commas.
                let mut parts = args.all()?.into_iter();
                let mut body = parts.next().unwrap_or_else(Content::empty);
                for part in parts {
                    body = body.join(Content::symbol(',')).join(part);
                }
                Content::Lr {
                    body: boxed(body),
                    size,
                }
            }
            Self::Mid => Content::Mid(boxed(args.expect("body")?)),
            Self::Attach => {
                let mut attach = Attach::new(args.expect("base")?);
                attach.t = args.named_content("t")?;
                attach.b = args.named_content("b")?;
                attach.tl = args.named_content("tl")?;
                attach.bl = args.named_content("bl")?;
                attach.tr = args.named_content("tr")?;
                attach.br = args.named_content("br")?;
                Content::Attach(Box::new(attach))
            }
            Self::Scripts => Content::Scripts(boxed(args.expect("body")?)),
            Self::Limits => Content::Limits {
                inline: args.named_bool("inline", true)?,
                body: boxed(args.expect("body")?),
            },
            Self::Op => Content::Op {
                limits: args.named_bool("limits", false)?,
                text: boxed(args.expect("text")?),
            },
            Self::Class => {
                let class = match args.positional.pop_front() {
                    Some(value) => math_class(&value.text()?)?,
                    None => return Err(args.missing("class")),
                };
                Content::Class(class, boxed(args.expect("body")?))
            }
            Self::Stretch => Content::Stretch {
                size: args.named_size()?,
                body: boxed(args.expect("body")?),
            },
            Self::Cancel => {
                args.ignore(&["length", "inverted", "cross", "angle", "stroke"]);
                Content::Cancel(boxed(args.expect("body")?))
            }
            Self::Line { below } => Content::Line {
                body: boxed(args.expect("body")?),
                below,
            },
            Self::Spreader(c, below) => Content::Spreader {
                body: boxed(args.expect("body")?),
                annotation: args.eat()?.map(boxed),
                c,
                below,
            },
            Self::AnyAccent => {
                args.ignore(&["size"]);
                let base = boxed(args.expect("base")?);
                let accent = match args.positional.pop_front() {
                    Some(value) => normalize_accent(&value.text()?)
                        .ok_or_else(|| Error::new("expected exactly one character"))?,
                    None => return Err(args.missing("accent")),
                };
                Content::Accent {
                    base,
                    accent,
                    dotless: args.named_bool("dotless", true)?,
                }
            }
            Self::Accent(accent) => {
                args.ignore(&["size"]);
                Content::Accent {
                    base: boxed(args.expect("base")?),
                    accent,
                    dotless: args.named_bool("dotless", true)?,
                }
            }
            Self::Delimited(left, right) => {
                let size = args.named_size()?;
                Content::delimited(args.expect("body")?, left, right, size)
            }
        };
        args.finish()?;
        Ok(content)
    }
}

fn math_class(name: &str) -> Result<MathClass> {
    Ok(match name {
        "normal" => MathClass::Normal,
        "punctuation" => MathClass::Punctuation,
        "opening" => MathClass::Opening,
        "closing" => MathClass::Closing,
        "fence" => MathClass::Fence,
        "large" => MathClass::Large,
        "relation" => MathClass::Relation,
        "unary" => MathClass::Unary,
        "binary" => MathClass::Binary,
        "vary" => MathClass::Vary,
        other => return Err(Error::new(format!("unknown math class: {other}"))),
    })
}

fn alignment(value: Option<Value>) -> Result<Align> {
    match value {
        None => Ok(Align::Center),
        Some(Value::Align(align)) => Ok(align),
        Some(other) => Err(Error::new(format!(
            "expected alignment, found {}",
            other.kind()
        ))),
    }
}

/// A single delimiter: `none` or a character that opens, closes or fences.
fn delimiter(value: Value) -> Result<Option<char>> {
    if let Value::None = value {
        return Ok(None);
    }
    let text = value.text()?;
    let c = text
        .parse::<char>()
        .map_err(|_| Error::new("expected a single-codepoint delimiter"))?;
    let class = default_math_class(c);
    if !matches!(
        class,
        Some(MathClass::Opening | MathClass::Closing | MathClass::Fence)
    ) {
        return Err(Error::new(format!("invalid delimiter: \"{c}\"")));
    }
    Ok(Some(c))
}

/// The counterpart of a delimiter: the next or previous code point for most
/// opening and closing characters.
fn matching_delimiter(delim: Option<char>) -> Option<char> {
    let c = delim?;
    match c {
        '[' => Some(']'),
        ']' => Some('['),
        '{' => Some('}'),
        '}' => Some('{'),
        c => match default_math_class(c) {
            Some(MathClass::Opening) => char::from_u32(c as u32 + 1),
            Some(MathClass::Closing) => char::from_u32(c as u32 - 1),
            _ => Some(c),
        },
    }
}

fn delimiters(value: Option<Value>, default: (char, char)) -> Result<Delimiters> {
    match value {
        None => Ok((Some(default.0), Some(default.1))),
        Some(Value::Array(pair)) => {
            let mut pair = pair.into_iter();
            match (pair.next(), pair.next(), pair.next()) {
                (Some(open), Some(close), None) => Ok((delimiter(open)?, delimiter(close)?)),
                _ => Err(Error::new("expected 2 delimiters")),
            }
        }
        Some(value) => {
            let open = delimiter(value)?;
            Ok((open, matching_delimiter(open)))
        }
    }
}

/// The rows of a matrix: arrays made by semicolons, or one row of all
/// arguments. Short rows are filled with empty cells.
fn matrix_rows(values: Vec<Value>) -> Result<Vec<Vec<Content>>> {
    if !values.iter().any(|value| matches!(value, Value::Array(_))) {
        return Ok(vec![
            values
                .into_iter()
                .map(Value::display)
                .collect::<Result<_>>()?,
        ]);
    }

    let mut rows = Vec::new();
    for value in values {
        let Value::Array(cells) = value else {
            return Err(Error::new(format!(
                "expected array, found {}",
                value.kind()
            )));
        };
        rows.push(
            cells
                .into_iter()
                .map(Value::display)
                .collect::<Result<Vec<_>>>()?,
        );
    }
    let width = rows.iter().map(Vec::len).max().unwrap_or_default();
    for row in &mut rows {
        row.resize_with(width, Content::empty);
    }
    Ok(rows)
}

/// Text operators: name, text and whether attachments become limits in
/// display style.
const OPERATORS: &[(&str, &str, bool)] = &[
    ("arccos", "arccos", false),
    ("arcsin", "arcsin", false),
    ("arctan", "arctan", false),
    ("arg", "arg", false),
    ("cos", "cos", false),
    ("cosh", "cosh", false),
    ("cot", "cot", false),
    ("coth", "coth", false),
    ("csc", "csc", false),
    ("csch", "csch", false),
    ("ctg", "ctg", false),
    ("deg", "deg", false),
    ("det", "det", true),
    ("dim", "dim", false),
    ("exp", "exp", false),
    ("gcd", "gcd", true),
    ("lcm", "lcm", true),
    ("hom", "hom", false),
    ("id", "id", false),
    ("im", "im", false),
    ("inf", "inf", true),
    ("ker", "ker", false),
    ("lg", "lg", false),
    ("lim", "lim", true),
    ("liminf", "lim\u{2009}inf", true),
    ("limsup", "lim\u{2009}sup", true),
    ("ln", "ln", false),
    ("log", "log", false),
    ("max", "max", true),
    ("min", "min", true),
    ("mod", "mod", false),
    ("Pr", "Pr", true),
    ("sec", "sec", false),
    ("sech", "sech", false),
    ("sin", "sin", false),
    ("sinc", "sinc", false),
    ("sinh", "sinh", false),
    ("sup", "sup", true),
    ("tan", "tan", false),
    ("tanh", "tanh", false),
    ("tg", "tg", false),
    ("tr", "tr", false),
];

/// Named spacings in em.
const SPACINGS: &[(&str, f64)] = &[
    ("thin", 1.0 / 6.0),
    ("med", 2.0 / 9.0),
    ("thick", 5.0 / 18.0),
    ("quad", 1.0),
    ("wide", 2.0),
];

fn from_def(def: codex::Def) -> Value {
    match def {
        codex::Def::Symbol(symbol) => Value::Symbol(Symbol {
            symbol,
            modifiers: String::new(),
        }),
        codex::Def::Module(module) => Value::Module(module),
    }
}

/// Looks a name up in the scope of the `math` module.
fn lookup(name: &str) -> Result<Value> {
    if let Some(func) = Func::named(name) {
        return Ok(Value::Func(func));
    }
    if let Some(&(_, text, limits)) = OPERATORS.iter().find(|(n, ..)| *n == name) {
        let text = Box::new(Content::Text(text.into()));
        return Ok(Value::Content(Content::Op { text, limits }));
    }
    if let Some(&(_, em)) = SPACINGS.iter().find(|(n, _)| *n == name) {
        return Ok(Value::Content(Content::H { em, weak: false }));
    }
    if let "dif" | "Dif" = name {
        let d = if name == "dif" { 'd' } else { 'D' };
        let upright = Content::symbol(d).styled(StyleChange::Italic(false));
        let differential = Content::Class(MathClass::Unary, Box::new(upright));
        let space = Content::H {
            em: THIN,
            weak: true,
        };
        return Ok(Value::Content(space.join(differential)));
    }
    if let Some(binding) = codex::SYM.get(name) {
        return Ok(from_def(binding.def));
    }
    Err(Error::new(format!("unknown variable: {name}")))
}

fn field(value: Value, name: &str) -> Result<Value> {
    match value {
        Value::Symbol(symbol) => Ok(Value::Symbol(symbol.modified(name)?)),
        Value::Module(module) => module
            .get(name)
            .map(|binding| from_def(binding.def))
            .ok_or_else(|| Error::new(format!("module does not contain `{name}`"))),
        other => Err(Error::new(format!(
            "cannot access `{name}` on {}",
            other.kind()
        ))),
    }
}

pub fn eval_math(math: ast::Math) -> Result<Content> {
    Ok(Content::sequence(
        math.exprs().map(eval_display).collect::<Result<_>>()?,
    ))
}

fn eval_display(expr: ast::Expr) -> Result<Content> {
    eval(expr)?.display()
}

fn eval(expr: ast::Expr) -> Result<Value> {
    Ok(Value::Content(match expr {
        ast::Expr::Math(math) => eval_math(math)?,
        ast::Expr::MathText(text) => match text.get() {
            ast::MathTextKind::Grapheme(text) => Content::Symbol(text.to_string()),
            ast::MathTextKind::Number(text) => Content::Text(text.to_string()),
        },
        ast::Expr::MathIdent(ident) => return lookup(ident.as_str()),
        ast::Expr::MathFieldAccess(access) => return eval_field_access(access),
        ast::Expr::MathShorthand(shorthand) => Content::symbol(shorthand.get()),
        ast::Expr::MathAlignPoint(_) => Content::Align,
        ast::Expr::MathCall(call) => return eval_call(call),
        ast::Expr::MathDelimited(delimited) => {
            let open = eval_display(delimited.open())?;
            let body = eval_math(delimited.body())?;
            let close = eval_display(delimited.close())?;
            Content::Lr {
                body: Box::new(open.join(body).join(close)),
                size: Rel::ONE,
            }
        }
        ast::Expr::MathAttach(attach) => eval_attach(attach)?,
        ast::Expr::MathPrimes(primes) => Content::Primes(primes.count()),
        ast::Expr::MathFrac(frac) => Content::Frac {
            num: Box::new(eval_display(frac.num())?),
            denom: Box::new(eval_display(frac.denom())?),
            style: FracStyle::Vertical,
        },
        ast::Expr::MathRoot(root) => Content::Root {
            index: root.index().map(|i| Box::new(Content::Text(i.to_string()))),
            radicand: Box::new(eval_display(root.radicand())?),
        },
        ast::Expr::Space(_) => Content::Space,
        ast::Expr::Linebreak(_) => Content::Linebreak,
        ast::Expr::Escape(escape) => Content::symbol(escape.get()),
        other => return eval_code(other),
    }))
}

/// Evaluates the literals of code mode.
fn eval_code(expr: ast::Expr) -> Result<Value> {
    Ok(match expr {
        ast::Expr::Str(text) => Value::Str(text.get().to_string()),
        ast::Expr::None(_) => Value::None,
        ast::Expr::Auto(_) => Value::Auto,
        ast::Expr::Bool(value) => Value::Bool(value.get()),
        ast::Expr::Int(value) => Value::Int(value.get()),
        ast::Expr::Float(value) => Value::Float(value.get()),
        ast::Expr::Numeric(value) => {
            let (number, unit) = value.get();
            let zero = Rel {
                ratio: 0.0,
                em: 0.0,
                pt: 0.0,
            };
            Value::Rel(match unit {
                ast::Unit::Percent => Rel {
                    ratio: number / 100.0,
                    ..zero
                },
                ast::Unit::Em => Rel { em: number, ..zero },
                ast::Unit::Pt => Rel { pt: number, ..zero },
                ast::Unit::Mm => Rel {
                    pt: number * 72.0 / 25.4,
                    ..zero
                },
                ast::Unit::Cm => Rel {
                    pt: number * 72.0 / 2.54,
                    ..zero
                },
                ast::Unit::In => Rel {
                    pt: number * 72.0,
                    ..zero
                },
                _ => return Err(Error::unsupported("angles and fractions")),
            })
        }
        ast::Expr::Ident(ident) => match ident.as_str() {
            "left" | "start" => Value::Align(Align::Start),
            "center" => Value::Align(Align::Center),
            "right" | "end" => Value::Align(Align::End),
            name => return Err(Error::unsupported(format!("the variable `{name}` in code"))),
        },
        ast::Expr::Parenthesized(inner) => eval_code(inner.expr())?,
        ast::Expr::Dict(_) => Value::Dict,
        ast::Expr::Unary(unary) => {
            let sign = match unary.op() {
                ast::UnOp::Pos => 1.0,
                ast::UnOp::Neg => -1.0,
                ast::UnOp::Not => return Err(Error::unsupported("`not` in code")),
            };
            match eval_code(unary.expr())? {
                Value::Int(value) => Value::Int(sign as i64 * value),
                Value::Float(value) => Value::Float(sign * value),
                Value::Rel(size) => Value::Rel(Rel {
                    ratio: sign * size.ratio,
                    em: sign * size.em,
                    pt: sign * size.pt,
                }),
                other => {
                    return Err(Error::new(format!("cannot negate {}", other.kind())));
                }
            }
        }
        ast::Expr::Binary(binary) => {
            let sign = match binary.op() {
                ast::BinOp::Add => 1.0,
                ast::BinOp::Sub => -1.0,
                _ => return Err(Error::unsupported("operators in code other than + and -")),
            };
            match (eval_code(binary.lhs())?, eval_code(binary.rhs())?) {
                (Value::Rel(a), Value::Rel(b)) => Value::Rel(Rel {
                    ratio: a.ratio + sign * b.ratio,
                    em: a.em + sign * b.em,
                    pt: a.pt + sign * b.pt,
                }),
                (a, b) => {
                    return Err(Error::unsupported(format!(
                        "adding {} and {} in code",
                        a.kind(),
                        b.kind()
                    )));
                }
            }
        }
        ast::Expr::Array(array) => Value::Array(
            array
                .items()
                .map(|item| match item {
                    ast::ArrayItem::Pos(expr) => eval_code(expr),
                    ast::ArrayItem::Spread(_) => Err(Error::unsupported("spreading")),
                })
                .collect::<Result<_>>()?,
        ),
        other => {
            let source = other.to_untyped().full_text();
            return Err(Error::unsupported(format!("`{source}`")));
        }
    })
}

fn eval_access(access: ast::MathAccess) -> Result<Value> {
    match access {
        ast::MathAccess::MathIdent(ident) => lookup(ident.as_str()),
        ast::MathAccess::MathFieldAccess(access) => eval_field_access(access),
    }
}

fn eval_field_access(access: ast::MathFieldAccess) -> Result<Value> {
    field(eval_access(access.target())?, access.field().as_str())
}

fn eval_attach(attach: ast::MathAttach) -> Result<Content> {
    let mut elem = Attach::new(eval_display(attach.base())?);
    if let Some(expr) = attach.top() {
        elem.t = Some(eval_display(expr)?);
    }
    // Primes always go to the top right, never above.
    if let Some(primes) = attach.primes() {
        elem.tr = Some(Content::Primes(primes.count()));
    }
    if let Some(expr) = attach.bottom() {
        elem.b = Some(eval_display(expr)?);
    }
    Ok(Content::Attach(Box::new(elem)))
}

fn eval_call(call: ast::MathCall) -> Result<Value> {
    let callee = call.callee();
    let value = match eval_access(callee)? {
        Value::Symbol(symbol) => match Func::of_symbol(symbol.get()) {
            Some(func) => Value::Func(func),
            None => Value::Symbol(symbol),
        },
        value => value,
    };
    match value {
        Value::Func(func) => {
            let name = callee.to_untyped().full_text().to_string();
            Ok(Value::Content(func.call(eval_args(call.args(), name)?)?))
        }
        // Anything else is written next to its arguments.
        value => Ok(Value::Content(
            value.display()?.join(unparse_args(call.args())?),
        )),
    }
}

/// Evaluates the arguments of a function. A semicolon turns the arguments
/// since the previous one into an array, which is how matrices get rows.
fn eval_args(args: ast::MathArgs, callee: String) -> Result<Args> {
    fn drain_into_array(positional: &mut Vec<Value>, start: usize) {
        let array = positional.drain(start..).collect();
        positional.push(Value::Array(array));
    }

    let mut named = Vec::new();
    let mut positional = Vec::new();
    let mut two_dim_start: Option<usize> = None;

    for ast::MathArg {
        arg,
        ends_in_semicolon,
    } in args.arg_items()
    {
        match arg {
            ast::Arg::Pos(expr) => positional.push(eval(expr)?),
            ast::Arg::Named(arg) => {
                named.push((arg.name().as_str().to_string(), eval(arg.expr())?));
            }
            ast::Arg::Spread(_) => return Err(Error::unsupported("spread arguments")),
        }
        if ends_in_semicolon {
            drain_into_array(&mut positional, two_dim_start.unwrap_or(0));
            two_dim_start = Some(positional.len());
        }
    }

    if let Some(start) = two_dim_start
        && start != positional.len()
    {
        drain_into_array(&mut positional, start);
    }

    Ok(Args {
        callee,
        positional: positional.into(),
        named,
    })
}

/// Turns the arguments of a call to something that is not a function back
/// into content between parentheses.
fn unparse_args(args: ast::MathArgs) -> Result<Content> {
    let mut body = Vec::new();
    for item in args.content_items() {
        body.push(match item {
            ast::MathArgItem::Space(_) => Content::Space,
            ast::MathArgItem::Comma(c, _)
            | ast::MathArgItem::Semicolon(c, _)
            | ast::MathArgItem::LeftParen(c, _)
            | ast::MathArgItem::RightParen(c, _) => Content::symbol(c),
            ast::MathArgItem::Arg(ast::Arg::Pos(expr)) => eval_display(expr)?,
            ast::MathArgItem::Arg(_) => {
                return Err(Error::new(
                    "named and spread arguments can only be used with functions",
                ));
            }
        });
    }
    Ok(Content::Lr {
        body: Box::new(Content::Seq(body)),
        size: Rel::ONE,
    })
}
