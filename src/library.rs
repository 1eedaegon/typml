//! The names that are in scope in math and in code, and the functions
//! behind them.

use codex::styling::MathVariant;
use typst_utils::default_math_class;
use unicode_math_class::MathClass;

use crate::Error;
use crate::calc::{self, Calc};
use crate::content::{Attach, Content, Delimiters, FracStyle, StyleChange, TableExtras};
use crate::ir::{Align, MathSize, Rel, THIN};
use crate::tables::{ABSENT, ACCENTS, DELIMITERS, HTML, OPERATORS, SPACINGS};
use crate::value::{Args, Func, Module, Result, Symbol, Value, format_float, format_int};

/// The longest array `range` may produce.
const MAX_RANGE: i64 = 100_000;

/// A function that is built in.
#[derive(Clone, Copy)]
pub enum Native {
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
    Primes,
    Text,
    /// `accent(base, accent)`.
    AnyAccent,
    /// A symbol called as an accent: `hat(x)`.
    Accent(char),
    /// A function or symbol that wraps its argument in delimiters: `abs(x)`.
    Delimited(char, char),
    H,
    Str,
    Int,
    Float,
    Range,
    Linebreak,
    Upper,
    Regex,
    Lorem,
    Numbering,
    Json,
    Csv,
    Read,
    Eval,
    State,
    Lower,
    Assert,
    Repr,
    /// `math.equation`, which is its body when it is inside an equation.
    Equation,
    /// An element that leaves nothing in MathML, and whether spaces next to
    /// it stay.
    Absent(&'static str, bool),
    Metadata,
    /// `html.elem`, for the MathML Core elements.
    HtmlElem,
    /// An element Typst writes as HTML. It cannot be used, but a set rule
    /// for it is harmless.
    Html(&'static str),
    /// A type whose methods can be called as `array.len(value)`.
    Type(&'static str),
    /// A constructor of a value without effect on MathML.
    Opaque(&'static str),
    /// `rgb` or `luma`, which make a color the extensions can write.
    Color(&'static str),
    Calc(Calc),
    /// The function of an element that typml has no other function for,
    /// such as `sequence`, as `func()` returns it.
    Element(&'static str),
}

fn native(native: Native) -> Value {
    Value::Func(Func::Native(native))
}

fn from_def(def: codex::Def) -> Value {
    match def {
        codex::Def::Symbol(symbol) => Value::Symbol(Symbol::new(symbol)),
        codex::Def::Module(module) => Value::Module(Module::Sym(module)),
    }
}

/// Looks a name up in the scope of the `math` module.
pub fn math(name: &str) -> Option<Value> {
    use MathVariant::*;
    let variant = |variant| Native::Style(StyleChange::Variant(variant));
    let function = match name {
        "sqrt" => Native::Sqrt,
        "root" => Native::Root,
        "frac" => Native::Frac,
        "binom" => Native::Binom,
        "vec" => Native::Vector,
        "mat" => Native::Matrix,
        "cases" => Native::Cases,
        "upright" => Native::Style(StyleChange::Italic(false)),
        "italic" => Native::Style(StyleChange::Italic(true)),
        "bold" => Native::Style(StyleChange::Bold(true)),
        "serif" => variant(Plain),
        "sans" => variant(SansSerif),
        "cal" => variant(Chancery),
        "scr" => variant(Roundhand),
        "frak" => variant(Fraktur),
        "mono" => variant(Monospace),
        "bb" => variant(DoubleStruck),
        "display" => Native::Size(MathSize::Display, false),
        "inline" => Native::Size(MathSize::Text, false),
        "script" => Native::Size(MathSize::Script, true),
        "sscript" => Native::Size(MathSize::ScriptScript, true),
        "lr" => Native::Lr,
        "mid" => Native::Mid,
        "attach" => Native::Attach,
        "scripts" => Native::Scripts,
        "limits" => Native::Limits,
        "op" => Native::Op,
        "class" => Native::Class,
        "stretch" => Native::Stretch,
        "cancel" => Native::Cancel,
        "underline" => Native::Line { below: true },
        "overline" => Native::Line { below: false },
        "underbrace" => Native::Spreader('⏟', true),
        "overbrace" => Native::Spreader('⏞', false),
        "underbracket" => Native::Spreader('⎵', true),
        "overbracket" => Native::Spreader('⎴', false),
        "underparen" => Native::Spreader('⏝', true),
        "overparen" => Native::Spreader('⏜', false),
        "undershell" => Native::Spreader('⏡', true),
        "overshell" => Native::Spreader('⏠', false),
        "primes" => Native::Primes,
        "text" => Native::Text,
        "equation" => Native::Equation,
        "accent" => Native::AnyAccent,
        "abs" => Native::Delimited('|', '|'),
        "norm" => Native::Delimited('‖', '‖'),
        "round" => Native::Delimited('⌊', '⌉'),
        _ => return math_content(name),
    };
    Some(native(function))
}

/// The names in math that are content or symbols rather than functions.
fn math_content(name: &str) -> Option<Value> {
    if let Some(&(_, text, limits)) = OPERATORS.iter().find(|(n, ..)| *n == name) {
        let text = Box::new(Content::Text(text.into()));
        return Some(Value::Content(Content::Op {
            text,
            limits: Some(limits),
        }));
    }
    if let Some(&(_, width)) = SPACINGS.iter().find(|(n, _)| *n == name) {
        return Some(Value::Content(Content::H {
            amount: Rel::em(width),
            weak: false,
        }));
    }
    if let "dif" | "Dif" = name {
        let d = if name == "dif" { 'd' } else { 'D' };
        let upright = Content::symbol(d).styled(StyleChange::Italic(false));
        let differential = Content::Class(MathClass::Unary, Box::new(upright));
        let space = Content::H {
            amount: Rel::em(THIN),
            weak: true,
        };
        return Some(Value::Content(space.join(differential)));
    }
    if name == "std" {
        return Some(Value::Module(Module::Std));
    }
    codex::SYM.get(name).map(|binding| from_def(binding.def))
}

/// Looks a name up in the scope code starts with.
pub fn std(name: &str) -> Option<Value> {
    Some(match name {
        "math" => Value::Module(Module::Math),
        "sym" => Value::Module(Module::Sym(codex::SYM)),
        "calc" => Value::Module(Module::Calc),
        "html" => Value::Module(Module::Html),
        "std" => Value::Module(Module::Std),
        "h" => native(Native::H),
        "text" => native(Native::Text),
        "str" => native(Native::Str),
        "int" => native(Native::Int),
        "float" => native(Native::Float),
        "range" => native(Native::Range),
        "array" => native(Native::Type("array")),
        "dictionary" => native(Native::Type("dictionary")),
        // Types whose values cannot be made by calling them here.
        "type" => native(Native::Type("type")),
        "bool" => native(Native::Type("boolean")),
        "content" => native(Native::Type("content")),
        "function" => native(Native::Type("function")),
        "length" => native(Native::Type("length")),
        "ratio" => native(Native::Type("ratio")),
        "relative" => native(Native::Type("relative length")),
        "fraction" => native(Native::Type("fraction")),
        "angle" => native(Native::Type("angle")),
        "alignment" => native(Native::Type("alignment")),
        "symbol" => native(Native::Type("symbol")),
        "module" => native(Native::Type("module")),
        "arguments" => native(Native::Type("arguments")),
        "linebreak" => native(Native::Linebreak),
        "upper" => native(Native::Upper),
        "regex" => native(Native::Regex),
        "lorem" => native(Native::Lorem),
        "numbering" => native(Native::Numbering),
        "json" => native(Native::Json),
        "csv" => native(Native::Csv),
        "read" => native(Native::Read),
        "eval" => native(Native::Eval),
        "state" => native(Native::State),
        "lower" => native(Native::Lower),
        "assert" => native(Native::Assert),
        "repr" => native(Native::Repr),
        "place" => native(Native::Absent("place", false)),
        "metadata" => native(Native::Metadata),
        "left" | "start" => Value::Align(Align::Start),
        "center" => Value::Align(Align::Center),
        "right" | "end" => Value::Align(Align::End),
        "top" | "horizon" | "bottom" => Value::Opaque("alignment"),
        "rgb" => native(Native::Color("rgb")),
        "luma" => native(Native::Color("luma")),
        "cmyk" | "oklab" | "oklch" | "color" => native(Native::Opaque("color")),
        "stroke" => native(Native::Opaque("stroke")),
        name => {
            if let Some(rgba) = crate::color::named(name) {
                return Some(Value::Color(rgba));
            }
            if let Some(html) = HTML.iter().find(|html| **html == name) {
                return Some(native(Native::Html(html)));
            }
            let absent = ABSENT.iter().find(|absent| **absent == name)?;
            native(Native::Absent(absent, true))
        }
    })
}

/// A member of a module.
pub fn member(module: Module, name: &str) -> Result<Value> {
    let found = match module {
        Module::Math => math(name),
        Module::Sym(symbols) => symbols.get(name).map(|binding| from_def(binding.def)),
        Module::Calc => calc::member(name),
        Module::Std => std(name),
        Module::Html => (name == "elem").then(|| native(Native::HtmlElem)),
        // A later definition of a name replaces an earlier one.
        Module::File(file) => file
            .definitions
            .iter()
            .rev()
            .find(|(defined, _)| defined == name)
            .map(|(_, value)| value.clone()),
    };
    found.ok_or_else(|| Error::new(format!("module does not contain `{name}`")))
}

/// The combining accent for a string, or its only character.
fn normalize_accent(text: &str) -> Option<char> {
    let c = text.parse::<char>().ok();
    ACCENTS
        .iter()
        .find(|&&(accent, names)| Some(accent) == c || names.contains(&text))
        .map(|&(accent, _)| accent)
        .or(c)
}

impl Native {
    /// A constant in the scope of a type, such as `float.inf`.
    pub fn constant(self, name: &str) -> Option<Value> {
        Some(match (self, name) {
            (Self::Int, "max") => Value::Int(i64::MAX),
            (Self::Int, "min") => Value::Int(i64::MIN),
            (Self::Float, "inf") => Value::Float(f64::INFINITY),
            (Self::Float, "nan") => Value::Float(f64::NAN),
            _ => return None,
        })
    }

    /// The name the function has in Typst, as `repr` writes it.
    pub fn name(self) -> Option<&'static str> {
        if let Some(element) = self.element() {
            return Some(element);
        }
        if let Some(kind) = self.type_name() {
            return Some(type_repr(kind));
        }
        Some(match self {
            Self::Sqrt => "sqrt",
            Self::Style(StyleChange::Italic(false)) => "upright",
            Self::Style(StyleChange::Italic(true)) => "italic",
            Self::Style(StyleChange::Bold(_)) => "bold",
            Self::Style(StyleChange::Variant(variant)) => match variant {
                MathVariant::Plain => "serif",
                MathVariant::SansSerif => "sans",
                MathVariant::Chancery => "cal",
                MathVariant::Roundhand => "scr",
                MathVariant::Fraktur => "frak",
                MathVariant::Monospace => "mono",
                MathVariant::DoubleStruck => "bb",
                _ => return None,
            },
            Self::Size(MathSize::Display, _) => "display",
            Self::Size(MathSize::Text, _) => "inline",
            Self::Size(MathSize::Script, _) => "script",
            Self::Size(MathSize::ScriptScript, _) => "sscript",
            Self::Delimited('|', _) => "abs",
            Self::Delimited('‖', _) => "norm",
            Self::Delimited('⌊', '⌋') => "floor",
            Self::Delimited('⌈', _) => "ceil",
            Self::Delimited('⌊', _) => "round",
            Self::Range => "range",
            Self::Upper => "upper",
            Self::Lower => "lower",
            Self::Lorem => "lorem",
            Self::Numbering => "numbering",
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Read => "read",
            Self::Eval => "eval",
            Self::Assert => "assert",
            Self::Repr => "repr",
            Self::Metadata => "metadata",
            Self::HtmlElem => "elem",
            Self::Opaque(name) => name,
            Self::Color(_) => "color",
            Self::Calc(function) => function.name(),
            _ => return None,
        })
    }

    /// The element this function makes, if it makes one: `frac` for
    /// `math.frac`, but none for `math.sqrt`, which makes a `root`.
    pub fn element(self) -> Option<&'static str> {
        Some(match self {
            Self::Frac => "frac",
            Self::Binom => "binom",
            Self::Root => "root",
            Self::Vector => "vec",
            Self::Matrix => "mat",
            Self::Cases => "cases",
            Self::Lr => "lr",
            Self::Mid => "mid",
            Self::Attach => "attach",
            Self::Scripts => "scripts",
            Self::Limits => "limits",
            Self::Op => "op",
            Self::Class => "class",
            Self::Stretch => "stretch",
            Self::Cancel => "cancel",
            Self::Line { below: true } => "underline",
            Self::Line { below: false } => "overline",
            Self::Spreader(c, below) => {
                return Content::Spreader {
                    body: Box::new(Content::empty()),
                    annotation: None,
                    c,
                    below,
                }
                .element()
                .into();
            }
            Self::Primes => "primes",
            Self::Text => "text",
            Self::AnyAccent => "accent",
            Self::H => "h",
            Self::Linebreak => "linebreak",
            Self::Equation => "equation",
            Self::Html(name) | Self::Absent(name, _) | Self::Element(name) => name,
            _ => return None,
        })
    }

    /// The type whose methods this constructor gives access to.
    pub fn type_name(self) -> Option<&'static str> {
        match self {
            Self::Str => Some("string"),
            Self::Int => Some("integer"),
            Self::Float => Some("float"),
            Self::Regex => Some("regex"),
            Self::State => Some("state"),
            Self::Type(kind) => Some(kind),
            _ => None,
        }
    }

    /// The function a symbol turns into when it is called, if any.
    pub fn of_symbol(value: &str) -> Option<Self> {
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

    /// What `set` with this element as its target changes. Fields without
    /// effect on MathML are accepted and dropped.
    pub fn set_rule(self, mut args: Args) -> Result<Vec<StyleChange>> {
        let mut changes = Vec::new();
        let delim = args.named("delim").map(delimiters).transpose()?;
        match self {
            Self::Matrix => {
                args.ignore(&["gap", "row-gap", "column-gap", "augment"]);
                changes.extend(delim.map(StyleChange::MatDelim));
                let align = args.named("align").map(alignment).transpose()?;
                changes.extend(align.map(StyleChange::MatAlign));
            }
            Self::Vector => {
                args.ignore(&["gap"]);
                changes.extend(delim.map(StyleChange::VecDelim));
                let align = args.named("align").map(alignment).transpose()?;
                changes.extend(align.map(StyleChange::VecAlign));
            }
            Self::Cases => {
                args.ignore(&["gap"]);
                changes.extend(delim.map(StyleChange::CasesDelim));
                changes.extend(args.named_flag("reverse")?.map(StyleChange::CasesReverse));
            }
            Self::Frac => {
                let style = args.named("style").map(frac_style).transpose()?;
                changes.extend(style.map(StyleChange::FracStyle));
            }
            Self::Lr => changes.extend(args.named_size()?.map(StyleChange::LrSize)),
            Self::Stretch => changes.extend(args.named_size()?.map(StyleChange::StretchSize)),
            Self::AnyAccent => {
                args.ignore(&["size"]);
                changes.extend(args.named_flag("dotless")?.map(StyleChange::AccentDotless));
            }
            Self::Limits => {
                changes.extend(args.named_flag("inline")?.map(StyleChange::LimitsInline));
            }
            Self::Op => changes.extend(args.named_flag("limits")?.map(StyleChange::OpLimits)),
            // Nothing that can be set on these reaches MathML.
            Self::Text | Self::Cancel | Self::Equation | Self::Absent(..) | Self::Html(_) => {
                args.positional.clear();
                args.named.clear();
            }
            _ => {
                return Err(Error::unsupported(format!(
                    "a set rule for `{}`",
                    args.callee
                )));
            }
        }
        if delim.is_some() && !matches!(self, Self::Matrix | Self::Vector | Self::Cases) {
            return Err(Error::new("unexpected argument: delim"));
        }
        args.finish()?;
        Ok(changes)
    }

    pub fn call(self, mut args: Args) -> Result<Value> {
        let value = match self {
            Self::H => {
                let weak = args.named_bool("weak", false)?;
                Value::Content(match args.expect_value("amount")? {
                    // Only a length makes a space in math.
                    Value::Rel(amount) if amount.ratio == 0.0 => Content::H { amount, weak },
                    Value::Rel(_) | Value::Fraction(_) => Content::empty(),
                    other => {
                        return Err(Error::new(format!(
                            "expected relative length or fraction, found {}",
                            other.kind()
                        )));
                    }
                })
            }
            Self::Str => Value::Str(match args.expect_value("value")? {
                Value::Int(value) => format_int(value),
                Value::Float(value) => format_float(value),
                Value::Str(text) => text,
                Value::Symbol(symbol) => symbol.get().into(),
                other => {
                    return Err(Error::new(format!(
                        "expected integer, float, string or symbol, found {}",
                        other.kind()
                    )));
                }
            }),
            Self::Int => Value::Int(match args.expect_value("value")? {
                Value::Int(value) => value,
                Value::Bool(value) => i64::from(value),
                Value::Float(value) => value as i64,
                Value::Str(text) => text
                    .replace('−', "-")
                    .parse()
                    .map_err(|_| Error::new("invalid integer"))?,
                other => {
                    return Err(Error::new(format!(
                        "expected integer, boolean, float or string, found {}",
                        other.kind()
                    )));
                }
            }),
            Self::Float => Value::Float(match args.expect_value("value")? {
                Value::Int(value) => value as f64,
                Value::Bool(value) => f64::from(u8::from(value)),
                Value::Float(value) => value,
                Value::Rel(size) if size.em == 0.0 && size.pt == 0.0 => size.ratio,
                Value::Str(text) => text
                    .replace('−', "-")
                    .parse()
                    .map_err(|_| Error::new("invalid float"))?,
                other => {
                    return Err(Error::new(format!(
                        "expected float, boolean, integer, ratio or string, found {}",
                        other.kind()
                    )));
                }
            }),
            Self::Range => range(&mut args)?,
            Self::Type("type") => type_of(&args.expect_value("value")?),
            Self::Type(kind) => {
                return Err(Error::unsupported(format!("converting a value to {kind}")));
            }
            Self::Html(name) => Value::Content(html_element(name, &mut args)?),
            Self::Element(name) => {
                return Err(Error::unsupported(format!("calling the `{name}` element")));
            }
            Self::Linebreak => {
                args.ignore(&["justify"]);
                Value::Content(Content::Linebreak)
            }
            Self::Upper | Self::Lower => match args.expect_value("text")? {
                Value::Str(text) if matches!(self, Self::Upper) => Value::Str(text.to_uppercase()),
                Value::Str(text) => Value::Str(text.to_lowercase()),
                // In content, the case of text changes and symbols stay.
                Value::Content(mut content) => {
                    let upper = matches!(self, Self::Upper);
                    content.rewrite(&mut |node| {
                        Ok(match node {
                            Content::Text(text) if upper => {
                                Some(Content::Text(text.to_uppercase()))
                            }
                            Content::Text(text) => Some(Content::Text(text.to_lowercase())),
                            _ => None,
                        })
                    })?;
                    Value::Content(content)
                }
                other => {
                    return Err(Error::new(format!(
                        "expected string or content, found {}",
                        other.kind()
                    )));
                }
            },
            Self::Assert => {
                let message = args.named("message");
                if !args.expect_value("condition")?.bool()? {
                    return Err(Error::new(match message {
                        Some(Value::Str(message)) => format!("assertion failed: {message}"),
                        _ => "assertion failed".into(),
                    }));
                }
                Value::None
            }
            Self::Repr => Value::Str(repr(&args.expect_value("value")?)?),
            Self::State => {
                let key = match args.expect_value("key")? {
                    Value::Str(key) => key,
                    other => {
                        return Err(Error::new(format!(
                            "expected string, found {}",
                            other.kind()
                        )));
                    }
                };
                Value::State(Box::new((key, args.next().unwrap_or(Value::None))))
            }
            Self::Regex => match args.expect_value("regex")? {
                Value::Str(pattern) => Value::Regex(crate::pattern::Regex::new(&pattern)?),
                other => {
                    return Err(Error::new(format!(
                        "expected string, found {}",
                        other.kind()
                    )));
                }
            },
            Self::Lorem => {
                let words = usize::try_from(args.expect_value("words")?.int()?)
                    .map_err(|_| Error::new("number must be at least zero"))?;
                Value::Str(crate::lorem::lorem(words)?)
            }
            // The evaluator calls these: a pattern can be a function, and
            // a data file is found from the file that is being evaluated.
            Self::Numbering | Self::Json | Self::Csv | Self::Read | Self::Eval => {
                unreachable!("handled by the evaluator")
            }
            Self::Absent("pad", _) => Value::Content(crate::padded::pad(&mut args)?),
            Self::Absent("move", _) => Value::Content(crate::padded::moved(&mut args)?),
            Self::Absent(name, spaced) => {
                let hidden = if name == "hide" {
                    args.eat()?.map(Box::new)
                } else {
                    None
                };
                args.positional.clear();
                args.named.clear();
                Value::Content(Content::Absent {
                    name,
                    spaced,
                    hidden,
                })
            }
            Self::Metadata => {
                args.positional.clear();
                Value::Content(Content::empty())
            }
            Self::HtmlElem => Value::Content(crate::elem::elem(&mut args)?),
            // A color the extensions do not understand cannot be written,
            // but it is a color all the same.
            Self::Color(constructor) => match crate::color::construct(constructor, &mut args) {
                Some(rgba) => Value::Color(rgba),
                None => Value::Opaque("color"),
            },
            Self::Opaque(kind) => {
                args.positional.clear();
                args.named.clear();
                Value::Opaque(kind)
            }
            Self::Calc(function) => function.call(&mut args)?,
            math => Value::Content(math.call_math(&mut args)?),
        };
        args.finish()?;
        Ok(value)
    }

    fn call_math(self, args: &mut Args) -> Result<Content> {
        let boxed = |content: Content| Box::new(content);
        Ok(match self {
            Self::Sqrt => Content::Root {
                index: None,
                radicand: boxed(args.expect("radicand")?),
            },
            Self::Root => {
                // Without an index it is a square root.
                let index = match args.expect_value("index")? {
                    Value::None => None,
                    index => Some(boxed(index.content()?)),
                };
                Content::Root {
                    index,
                    radicand: boxed(args.expect("radicand")?),
                }
            }
            Self::Frac => {
                let style = args.named("style").map(frac_style).transpose()?;
                Content::Frac {
                    num: boxed(args.expect("num")?),
                    denom: boxed(args.expect("denom")?),
                    style,
                    num_deparen: false,
                    denom_deparen: false,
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
                let extras = TableExtras {
                    row_gap: gap(args, "gap")?,
                    ..Default::default()
                };
                Content::Vector {
                    delim: args.named("delim").map(delimiters).transpose()?,
                    align: args.named("align").map(alignment).transpose()?,
                    children: args.all()?,
                    extras,
                }
            }
            Self::Matrix => {
                let both = gap(args, "gap")?;
                let mut extras = TableExtras {
                    row_gap: gap(args, "row-gap")?.or(both),
                    column_gap: gap(args, "column-gap")?.or(both),
                    ..Default::default()
                };
                let augment = args.named("augment");
                let delim = args.named("delim").map(delimiters).transpose()?;
                let align = args.named("align").map(alignment).transpose()?;
                let rows = matrix_rows(args.positional.drain(..).collect())?;
                if let Some(augment) = augment {
                    (extras.hlines, extras.vlines) = check_augment(augment, &rows)?;
                }
                Content::Matrix {
                    rows,
                    delim,
                    align,
                    extras,
                }
            }
            Self::Cases => {
                let extras = TableExtras {
                    row_gap: gap(args, "gap")?,
                    ..Default::default()
                };
                Content::Cases {
                    delim: args.named("delim").map(delimiters).transpose()?,
                    reverse: args.named_flag("reverse")?,
                    children: args.all()?,
                    extras,
                }
            }
            Self::Style(change) => args.expect("body")?.styled(change),
            Self::Size(size, cramped) => {
                let cramped = args.named_bool("cramped", cramped)?;
                args.expect("body")?
                    .styled(StyleChange::SizeCramped(size, cramped))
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
                inline: args.named_flag("inline")?,
                body: boxed(args.expect("body")?),
            },
            Self::Op => Content::Op {
                limits: args.named_flag("limits")?,
                text: boxed(args.expect("text")?),
            },
            Self::Class => {
                let class = math_class(&args.expect_value("class")?.text()?)?;
                Content::Class(class, boxed(args.expect("body")?))
            }
            Self::Stretch => Content::Stretch {
                size: args.named_size()?,
                body: boxed(args.expect("body")?),
            },
            Self::Cancel => {
                args.ignore(&["length", "angle", "stroke"]);
                Content::Cancel {
                    inverted: args.named_flag("inverted")?.unwrap_or(false),
                    cross: args.named_flag("cross")?.unwrap_or(false),
                    body: boxed(args.expect("body")?),
                }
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
            Self::Primes => {
                let count = args.expect_value("count")?.int()?;
                let count = usize::try_from(count)
                    .map_err(|_| Error::new("number must be at least zero"))?;
                Content::Primes(count)
            }
            Self::Equation => {
                args.named.clear();
                args.expect("body")?
            }
            // The styles of text, such as its color, do not reach MathML.
            Self::Text => {
                let fill = args.named("fill");
                args.named.clear();
                let body = args.expect("body")?;
                match fill {
                    Some(Value::Color(rgba)) => Content::Fill(rgba, Box::new(body)),
                    _ => body,
                }
            }
            Self::AnyAccent => {
                args.ignore(&["size"]);
                let base = boxed(args.expect("base")?);
                let accent = normalize_accent(&args.expect_value("accent")?.text()?)
                    .ok_or_else(|| Error::new("expected exactly one character"))?;
                Content::Accent {
                    base,
                    accent,
                    dotless: args.named_flag("dotless")?,
                }
            }
            Self::Accent(accent) => {
                args.ignore(&["size"]);
                Content::Accent {
                    base: boxed(args.expect("base")?),
                    accent,
                    dotless: args.named_flag("dotless")?,
                }
            }
            Self::Delimited(left, right) => {
                let size = args.named_size()?;
                Content::delimited(args.expect("body")?, left, right, size)
            }
            Self::H
            | Self::Str
            | Self::Int
            | Self::Float
            | Self::Range
            | Self::Type(_)
            | Self::Html(_)
            | Self::Linebreak
            | Self::Upper
            | Self::Lower
            | Self::Regex
            | Self::Lorem
            | Self::Numbering
            | Self::Json
            | Self::Csv
            | Self::Read
            | Self::Eval
            | Self::State
            | Self::Assert
            | Self::Repr
            | Self::Absent(..)
            | Self::Metadata
            | Self::HtmlElem
            | Self::Opaque(_)
            | Self::Color(_)
            | Self::Calc(_)
            | Self::Element(_) => unreachable!("handled by `call`"),
        })
    }
}

/// The type of a value, as the value that names it: `int` for an integer.
fn type_of(value: &Value) -> Value {
    if let Value::Func(Func::Native(native)) = value
        && native.type_name().is_some()
    {
        return self::native(Native::Type("type"));
    }
    self::native(match value.kind() {
        "integer" => Native::Int,
        "float" => Native::Float,
        "string" => Native::Str,
        "regex" => Native::Regex,
        "state" => Native::State,
        kind => Native::Type(kind),
    })
}

/// How Typst writes a type in code: `int` for integers.
pub fn type_repr(kind: &'static str) -> &'static str {
    match kind {
        "integer" => "int",
        "string" => "str",
        "boolean" => "bool",
        "relative length" => "relative",
        "none" => "type(none)",
        "auto" => "type(auto)",
        kind => kind,
    }
}

/// How many items of an array or a dictionary a representation shows.
const REPR_MAX_ITEMS: usize = 40;

/// The longest representation of a list that stays on one line.
const REPR_MAX_WIDTH: usize = 50;

/// A string as Typst writes it in code.
pub fn repr_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\0' => out.push_str("\\u{0}"),
            '\'' => out.push('\''),
            '"' => out.push_str("\\\""),
            c => out.extend(c.escape_debug()),
        }
    }
    out.push('"');
    out
}

/// Items separated by commas, on one line if they fit and one per line if
/// not. Ported from `pretty_comma_list` in
/// `typst-library/src/foundations/repr.rs`.
fn pretty_comma_list(parts: &[String], trailing_comma: bool) -> String {
    let width = parts.iter().map(String::len).sum::<usize>() + 2 * parts.len().saturating_sub(1);
    let mut out = String::new();
    if width <= REPR_MAX_WIDTH {
        out.push_str(&parts.join(", "));
        if trailing_comma {
            out.push(',');
        }
    } else {
        for part in parts {
            out.push_str(part.trim());
            out.push_str(",\n");
        }
    }
    out
}

/// A list in parentheses, indented when it takes several lines. Ported from
/// `pretty_array_like` in the same file.
pub fn pretty_array_like(parts: &[String], trailing_comma: bool) -> String {
    let list = pretty_comma_list(parts, trailing_comma);
    let mut out = String::from("(");
    if list.contains('\n') {
        out.push('\n');
        for (i, line) in list.lines().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str("  ");
            out.push_str(line);
        }
        out.push('\n');
    } else {
        out.push_str(&list);
    }
    out.push(')');
    out
}

/// The representation of a value as code.
pub fn repr(value: &Value) -> Result<String> {
    Ok(match value {
        Value::None => "none".into(),
        Value::Auto => "auto".into(),
        Value::Bool(value) => value.to_string(),
        Value::Int(value) => value.to_string(),
        Value::Float(value) if value.is_nan() => "float.nan".into(),
        Value::Float(value) if value.is_infinite() => if *value < 0.0 {
            "-float.inf"
        } else {
            "float.inf"
        }
        .into(),
        Value::Float(value) => format!("{value:?}"),
        Value::Str(text) => repr_str(text),
        Value::Regex(regex) => format!("regex({})", repr_str(regex.as_str())),
        Value::State(state) => format!("state({}, {})", repr_str(&state.0), repr(&state.1)?),
        Value::Func(Func::Native(native)) if native.type_name().is_some() => {
            type_repr(native.type_name().expect("checked above")).into()
        }
        Value::Func(Func::Native(native)) if native.name().is_some() => {
            native.name().expect("checked above").into()
        }
        Value::Content(content) => content.repr()?,
        Value::Rel(size) => {
            let mut parts = Vec::new();
            let rounded = |value: f64| typst_utils::round_with_precision(value, 2);
            if size.ratio != 0.0 {
                parts.push(format!("{}%", rounded(size.ratio * 100.0)));
            }
            if size.pt != 0.0 || (size.ratio == 0.0 && size.em == 0.0) {
                parts.push(format!("{}pt", rounded(size.pt)));
            }
            if size.em != 0.0 {
                parts.push(format!("{}em", rounded(size.em)));
            }
            parts.join(" + ")
        }
        Value::Relative(size) => {
            let rounded = |value: f64| typst_utils::round_with_precision(value, 2);
            let mut absolute = Vec::new();
            if size.pt != 0.0 || size.em == 0.0 {
                absolute.push(format!("{}pt", rounded(size.pt)));
            }
            if size.em != 0.0 {
                absolute.push(format!("{}em", rounded(size.em)));
            }
            format!(
                "{}% + {}",
                rounded(size.ratio * 100.0),
                absolute.join(" + ")
            )
        }
        Value::Opaque("styles") => "styles(..)".into(),
        Value::Angle(radians) => {
            let degrees = radians / (std::f64::consts::PI / 180.0);
            format!("{}deg", typst_utils::round_with_precision(degrees, 2))
        }
        Value::Array(values) => {
            let mut parts = values
                .iter()
                .take(REPR_MAX_ITEMS)
                .map(repr)
                .collect::<Result<Vec<_>>>()?;
            if values.len() > REPR_MAX_ITEMS {
                parts.push(format!(
                    ".. ({} items omitted)",
                    values.len() - REPR_MAX_ITEMS
                ));
            }
            pretty_array_like(&parts, values.len() == 1)
        }
        Value::Dict(pairs) if pairs.is_empty() => "(:)".into(),
        Value::Dict(pairs) => {
            let mut parts = pairs
                .iter()
                .take(REPR_MAX_ITEMS)
                .map(|(key, value)| {
                    let key = if typst_syntax::is_ident(key) {
                        key.clone()
                    } else {
                        repr_str(key)
                    };
                    repr(value).map(|value| format!("{key}: {value}"))
                })
                .collect::<Result<Vec<_>>>()?;
            if pairs.len() > REPR_MAX_ITEMS {
                parts.push(format!(
                    ".. ({} pairs omitted)",
                    pairs.len() - REPR_MAX_ITEMS
                ));
            }
            pretty_array_like(&parts, false)
        }
        other => {
            return Err(Error::unsupported(format!(
                "the representation of {}",
                other.kind()
            )));
        }
    })
}

/// `range(end)` or `range(start, end, step: 1)`.
fn range(args: &mut Args) -> Result<Value> {
    let step = args.named("step").map_or(Ok(1), Value::int)?;
    if step == 0 {
        return Err(Error::new("step must not be zero"));
    }
    let first = args.expect_value("end")?.int()?;
    let (start, end) = match args.next() {
        Some(end) => (first, end.int()?),
        None => (0, first),
    };

    let mut values = Vec::new();
    let mut current = start;
    while (step > 0 && current < end) || (step < 0 && current > end) {
        if values.len() as i64 >= MAX_RANGE {
            return Err(Error::new("value is too large"));
        }
        values.push(Value::Int(current));
        current += step;
    }
    Ok(Value::Array(values))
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

fn alignment(value: Value) -> Result<Align> {
    match value {
        Value::Align(align) => Ok(align),
        other => Err(Error::new(format!(
            "expected alignment, found {}",
            other.kind()
        ))),
    }
}

fn frac_style(value: Value) -> Result<FracStyle> {
    match value.text()?.as_str() {
        "vertical" => Ok(FracStyle::Vertical),
        "skewed" => Ok(FracStyle::Skewed),
        "horizontal" => Ok(FracStyle::Horizontal),
        other => Err(Error::new(format!("unknown fraction style: {other}"))),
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

/// One delimiter and its counterpart, or an array of two.
fn delimiters(value: Value) -> Result<Delimiters> {
    match value {
        Value::Array(pair) => {
            let mut pair = pair.into_iter();
            match (pair.next(), pair.next(), pair.next()) {
                (Some(open), Some(close), None) => Ok((delimiter(open)?, delimiter(close)?)),
                _ => Err(Error::new("expected 2 delimiters")),
            }
        }
        value => {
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
        let cells = value.array()?;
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

/// Reads the lines an `augment` asks for and checks that they are inside
/// the matrix. Typst's MathML does not draw them.
fn check_augment(augment: Value, rows: &[Vec<Content>]) -> Result<(Vec<i64>, Vec<i64>)> {
    fn offsets(value: Value) -> Result<Vec<i64>> {
        match value {
            Value::Int(offset) => Ok(vec![offset]),
            Value::Array(values) => values.into_iter().map(Value::int).collect(),
            other => Err(Error::new(format!(
                "expected integer or array, found {}",
                other.kind()
            ))),
        }
    }

    let (mut hline, mut vline) = (Vec::new(), Vec::new());
    match augment {
        Value::None => {}
        Value::Int(offset) => vline.push(offset),
        Value::Dict(pairs) => {
            for (key, value) in pairs {
                match key.as_str() {
                    "hline" => hline = offsets(value)?,
                    "vline" => vline = offsets(value)?,
                    // Typst ignores the stroke here and any other key.
                    _ => {}
                }
            }
        }
        other => {
            return Err(Error::new(format!(
                "expected integer, dictionary or none, found {}",
                other.kind()
            )));
        }
    }

    let row_count = rows.len() as i64;
    let column_count = rows.first().map_or(0, Vec::len) as i64;
    let outside = |offset: i64, count: i64| offset > count || offset.abs() > count;
    if let Some(offset) = hline
        .iter()
        .copied()
        .find(|&offset| outside(offset, row_count))
    {
        return Err(Error::new(format!(
            "cannot draw a horizontal line at offset {offset} in a matrix with {row_count} rows"
        )));
    }
    if let Some(offset) = vline
        .iter()
        .copied()
        .find(|&offset| outside(offset, column_count))
    {
        return Err(Error::new(format!(
            "cannot draw a vertical line at offset {offset} in a matrix with {column_count} columns"
        )));
    }
    Ok((hline, vline))
}

/// The elements of text that can be written inside an `mtext`, with the
/// tags Typst writes for them.
const INLINE_HTML: &[(&str, &str, &str)] = &[
    ("strong", "<strong>", "</strong>"),
    ("emph", "<em>", "</em>"),
    ("raw", "<code>", "</code>"),
    ("sub", "<sub>", "</sub>"),
    ("super", "<sup>", "</sup>"),
    ("strike", "<s>", "</s>"),
    ("highlight", "<mark>", "</mark>"),
];

/// The schemes a link may have. Anything else could run a script.
const LINK_SCHEMES: &[&str] = &["http://", "https://", "mailto:", "tel:"];

/// Wraps content in the HTML element Typst writes for an element of text.
pub fn inline_html(name: &str, body: Content) -> Result<Content> {
    let Some(&(_, open, close)) = INLINE_HTML.iter().find(|(element, ..)| *element == name) else {
        return Err(Error::unsupported(format!(
            "`{name}`, which Typst writes as HTML"
        )));
    };
    Ok(Content::Html {
        open: open.into(),
        close,
        body: Box::new(body),
    })
}

/// A link around its body, or around its address without one.
pub fn link(destination: &str, body: Option<Content>) -> Result<Content> {
    if !LINK_SCHEMES
        .iter()
        .any(|scheme| destination.starts_with(scheme))
    {
        return Err(Error::unsupported(format!("a link to `{destination}`")));
    }
    let escaped = destination
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    Ok(Content::Html {
        open: format!("<a href=\"{escaped}\">"),
        close: "</a>",
        body: Box::new(body.unwrap_or_else(|| Content::Text(destination.into()))),
    })
}

/// Calls an element that Typst writes as HTML.
fn html_element(name: &'static str, args: &mut Args) -> Result<Content> {
    let text = |value: Value| match value {
        Value::Str(text) => Ok(Content::Text(text)),
        other => other.content(),
    };
    if name == "link" {
        let destination = match args.expect_value("dest")? {
            Value::Str(url) => url,
            other => return Err(Error::unsupported(format!("a link to {}", other.kind()))),
        };
        let body = args.next().map(text).transpose()?;
        return link(&destination, body);
    }
    if name == "box" {
        return crate::padded::boxed(args);
    }
    if !INLINE_HTML.iter().any(|(element, ..)| *element == name) {
        return Err(Error::unsupported(format!(
            "`{name}`, which Typst writes as HTML"
        )));
    }
    // What can be set on these does not reach an equation.
    args.named.clear();
    inline_html(name, text(args.expect_value("body")?)?)
}

/// A named gap between cells, if it was given.
fn gap(args: &mut Args, name: &str) -> Result<Option<Rel>> {
    args.named(name).map(Value::rel).transpose()
}
