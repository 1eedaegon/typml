//! Evaluates the syntax tree of an equation into content.
//!
//! This replaces Typst's evaluator for the part of the language that occurs
//! in math: symbols, attachments, fractions, roots, delimiters and calls to
//! the functions of the `math` module. There is no code mode.

use codex::ModifierSet;
use typst_syntax::ast::{self, AstNode};
use unicode_math_class::MathClass;

use crate::Error;
use crate::content::{Attach, Content, StyleChange};
use crate::ir::THIN;

type Result<T> = std::result::Result<T, Error>;

/// What an expression in math evaluates to.
enum Value {
    Content(Content),
    Symbol(Symbol),
    Func(Func),
    Module(codex::Module),
    Str(String),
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
        if self.symbol.get(ModifierSet::from_raw_dotted(modifiers.as_str())).is_none() {
            return Err(Error::new(format!("unknown symbol modifier `{modifier}`")));
        }
        Ok(Self { symbol: self.symbol, modifiers })
    }
}

/// The functions of the `math` module that are implemented.
#[derive(Clone, Copy)]
enum Func {
    Sqrt,
    Root,
    Frac,
    Upright,
    Italic,
    Bold,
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

impl Func {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "sqrt" => Self::Sqrt,
            "root" => Self::Root,
            "frac" => Self::Frac,
            "upright" => Self::Upright,
            "italic" => Self::Italic,
            "bold" => Self::Bold,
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

    fn call(self, name: &str, mut args: Vec<Content>) -> Result<Content> {
        let mut take = |what: &str| {
            if args.is_empty() {
                Err(Error::new(format!("`{name}` is missing its {what}")))
            } else {
                Ok(args.remove(0))
            }
        };
        let content = match self {
            Self::Sqrt => {
                Content::Root { index: None, radicand: Box::new(take("radicand")?) }
            }
            Self::Root => {
                let first = take("radicand")?;
                match take("radicand") {
                    Ok(radicand) => Content::Root {
                        index: Some(Box::new(first)),
                        radicand: Box::new(radicand),
                    },
                    Err(_) => Content::Root { index: None, radicand: Box::new(first) },
                }
            }
            Self::Frac => Content::Frac {
                num: Box::new(take("numerator")?),
                denom: Box::new(take("denominator")?),
            },
            Self::Upright => styled(StyleChange::Italic(false), take("body")?),
            Self::Italic => styled(StyleChange::Italic(true), take("body")?),
            Self::Bold => styled(StyleChange::Bold(true), take("body")?),
            Self::Accent(accent) => {
                Content::Accent { base: Box::new(take("base")?), accent, dotless: true }
            }
            Self::Delimited(left, right) => Content::Lr(Box::new(Content::Seq(vec![
                Content::symbol(left),
                take("body")?,
                Content::symbol(right),
            ]))),
        };
        if !args.is_empty() {
            return Err(Error::new(format!("`{name}` got too many arguments")));
        }
        Ok(content)
    }
}

fn styled(change: StyleChange, body: Content) -> Content {
    Content::Styled(change, Box::new(body))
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
    ("liminf", "lim inf", true),
    ("limsup", "lim sup", true),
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
        codex::Def::Symbol(symbol) => {
            Value::Symbol(Symbol { symbol, modifiers: String::new() })
        }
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
        let upright = styled(StyleChange::Italic(false), Content::symbol(d));
        let differential = Content::Class(MathClass::Unary, Box::new(upright));
        let space = Content::H { em: THIN, weak: true };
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
        _ => Err(Error::new(format!("cannot access field `{name}`"))),
    }
}

/// Converts a value into content, like `Value::display` in Typst.
fn display(value: Value) -> Result<Content> {
    match value {
        Value::Content(content) => Ok(content),
        Value::Symbol(symbol) => Ok(Content::Symbol(symbol.get().into())),
        Value::Str(text) => Ok(Content::Text(text)),
        Value::Func(_) => Err(Error::unsupported("a function used as content")),
        Value::Module(_) => Err(Error::unsupported("a module used as content")),
    }
}

/// Builds a sequence. A sequence of one element is that element.
fn sequence(mut parts: Vec<Content>) -> Content {
    if parts.len() == 1 { parts.pop().unwrap() } else { Content::Seq(parts) }
}

pub fn eval_math(math: ast::Math) -> Result<Content> {
    Ok(sequence(math.exprs().map(eval_display).collect::<Result<_>>()?))
}

fn eval_display(expr: ast::Expr) -> Result<Content> {
    display(eval(expr)?)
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
            Content::Lr(Box::new(open.join(body).join(close)))
        }
        ast::Expr::MathAttach(attach) => eval_attach(attach)?,
        ast::Expr::MathPrimes(primes) => Content::Primes(primes.count()),
        ast::Expr::MathFrac(frac) => Content::Frac {
            num: Box::new(eval_display(frac.num())?),
            denom: Box::new(eval_display(frac.denom())?),
        },
        ast::Expr::MathRoot(root) => Content::Root {
            index: root.index().map(|i| Box::new(Content::Text(i.to_string()))),
            radicand: Box::new(eval_display(root.radicand())?),
        },
        ast::Expr::Space(_) => Content::Space,
        ast::Expr::Linebreak(_) => Content::Linebreak,
        ast::Expr::Escape(escape) => Content::symbol(escape.get()),
        ast::Expr::Str(text) => return Ok(Value::Str(text.get().to_string())),
        other => {
            let source = other.to_untyped().full_text();
            return Err(Error::unsupported(format!("`{source}`")));
        }
    }))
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
    let args = call.args();
    let value = match eval_access(callee)? {
        Value::Symbol(symbol) => match Func::of_symbol(symbol.get()) {
            Some(func) => Value::Func(func),
            None => Value::Symbol(symbol),
        },
        value => value,
    };
    match value {
        Value::Func(func) => {
            let name = callee.to_untyped().full_text();
            let args = eval_args(args, &name)?;
            Ok(Value::Content(func.call(&name, args)?))
        }
        // Anything else is written next to its arguments.
        value => Ok(Value::Content(display(value)?.join(unparse_args(args)?))),
    }
}

fn eval_args(args: ast::MathArgs, name: &str) -> Result<Vec<Content>> {
    args.arg_items()
        .map(|item| match item.arg {
            _ if item.ends_in_semicolon => {
                Err(Error::unsupported("two-dimensional arguments"))
            }
            ast::Arg::Pos(expr) => eval_display(expr),
            ast::Arg::Named(_) => {
                Err(Error::unsupported(format!("named arguments of `{name}`")))
            }
            ast::Arg::Spread(_) => Err(Error::unsupported("spread arguments")),
        })
        .collect()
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
    Ok(Content::Lr(Box::new(Content::Seq(body))))
}
