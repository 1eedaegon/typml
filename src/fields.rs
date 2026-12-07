//! What code sees of content: the element that made it and its fields, as
//! Typst shows them to `func()`, `fields()`, `has()`, field access and
//! `repr`.

use unicode_math_class::MathClass;

use crate::content::{Content, Delimiters, FracStyle};
use crate::ir::Rel;
use crate::library::{Native, pretty_array_like, repr};
use crate::value::{Func, Result, Value};

/// The name of a spreader element, from its glyph.
fn spreader(c: char) -> &'static str {
    match c {
        '⏟' => "underbrace",
        '⏞' => "overbrace",
        '⎵' => "underbracket",
        '⎴' => "overbracket",
        '⏝' => "underparen",
        '⏜' => "overparen",
        '⏡' => "undershell",
        _ => "overshell",
    }
}

/// The element of an HTML element that typml writes, from its opening tag.
fn html_element(open: &str) -> &'static str {
    match open {
        "<strong>" => "strong",
        "<em>" => "emph",
        "<code>" => "raw",
        "<sub>" => "sub",
        "<sup>" => "super",
        "<s>" => "strike",
        "<mark>" => "highlight",
        _ => "link",
    }
}

/// How Typst names a math class.
pub fn class_name(class: MathClass) -> &'static str {
    match class {
        MathClass::Normal => "normal",
        MathClass::Punctuation => "punctuation",
        MathClass::Opening => "opening",
        MathClass::Closing => "closing",
        MathClass::Fence => "fence",
        MathClass::Large => "large",
        MathClass::Relation => "relation",
        MathClass::Unary => "unary",
        MathClass::Binary => "binary",
        _ => "vary",
    }
}

fn content(content: &Content) -> Value {
    Value::Content(content.clone())
}

fn delimiters((open, close): Delimiters) -> Value {
    let one = |c: Option<char>| c.map_or(Value::None, |c| Value::Str(c.to_string()));
    Value::Array(vec![one(open), one(close)])
}

fn size(size: Rel) -> Value {
    Value::Relative(size)
}

impl Content {
    /// The element this content is, by the name of its function.
    pub fn element(&self) -> &'static str {
        match self {
            Self::Seq(_) => "sequence",
            Self::Context(_) => "context",
            Self::StateUpdate { .. } => "state-update",
            Self::Tag => "tag",
            Self::Symbol(_) => "symbol",
            Self::Text(_) => "text",
            Self::Space => "space",
            Self::Linebreak => "linebreak",
            Self::Align => "align-point",
            Self::Absent { name, .. } => name,
            Self::H { .. } => "h",
            Self::Attach(_) => "attach",
            Self::Primes(_) => "primes",
            Self::Frac { .. } => "frac",
            Self::Binom { .. } => "binom",
            Self::Root { .. } => "root",
            Self::Lr { .. } => "lr",
            Self::Mid(_) => "mid",
            Self::Accent { .. } => "accent",
            Self::Spreader { c, .. } => spreader(*c),
            Self::Line { below: true, .. } => "underline",
            Self::Line { .. } => "overline",
            Self::Cancel { .. } => "cancel",
            Self::Quote(_) => "smartquote",
            Self::Html { open, .. } => html_element(open),
            Self::Mathml(_) => "elem",
            Self::Padded(padded) => padded.name,
            Self::Vector { .. } => "vec",
            Self::Matrix { .. } => "mat",
            Self::Cases { .. } => "cases",
            Self::Op { .. } => "op",
            Self::Class(..) => "class",
            Self::Scripts(_) => "scripts",
            Self::Limits { .. } => "limits",
            Self::Stretch { .. } => "stretch",
            Self::Equation { .. } => "equation",
            Self::Styled(..) | Self::Shown(..) | Self::Fill(..) => "styled",
            Self::Guarded(_, body) => body.element(),
        }
    }

    /// The function that makes this element, as `func()` returns it.
    pub fn element_func(&self) -> Value {
        let native = match self {
            Self::Absent { name, spaced, .. } => Native::Absent(name, *spaced),
            Self::Spreader { c, below, .. } => Native::Spreader(*c, *below),
            Self::Line { below, .. } => Native::Line { below: *below },
            Self::Html { open, .. } => Native::Html(html_element(open)),
            Self::Mathml(_) => Native::HtmlElem,
            Self::Padded(padded) if padded.name == "box" => Native::Html("box"),
            Self::Padded(padded) => Native::Absent(padded.name, true),
            Self::Guarded(_, body) => return body.element_func(),
            other => match other.element() {
                "attach" => Native::Attach,
                "primes" => Native::Primes,
                "frac" => Native::Frac,
                "binom" => Native::Binom,
                "root" => Native::Root,
                "lr" => Native::Lr,
                "mid" => Native::Mid,
                "accent" => Native::AnyAccent,
                "cancel" => Native::Cancel,
                "vec" => Native::Vector,
                "mat" => Native::Matrix,
                "cases" => Native::Cases,
                "op" => Native::Op,
                "class" => Native::Class,
                "scripts" => Native::Scripts,
                "limits" => Native::Limits,
                "stretch" => Native::Stretch,
                "equation" => Native::Equation,
                "text" => Native::Text,
                "h" => Native::H,
                "linebreak" => Native::Linebreak,
                name => Native::Element(name),
            },
        };
        Value::Func(Func::Native(native))
    }

    /// The fields that are set, in the order Typst lists them.
    pub fn fields(&self) -> Vec<(&'static str, Value)> {
        let mut fields: Vec<(&'static str, Value)> = Vec::new();
        let mut set = |name: &'static str, value: Option<Value>| {
            if let Some(value) = value {
                fields.push((name, value));
            }
        };
        if let Self::StateUpdate { key, .. } = self {
            set("key", Some(Value::Str(key.clone())));
        }
        match self {
            Self::Seq(children) => set(
                "children",
                Some(Value::Array(children.iter().map(content).collect())),
            ),
            Self::Symbol(text) | Self::Text(text) => set("text", Some(Value::Str(text.clone()))),
            Self::Absent {
                hidden: Some(body), ..
            } => set("body", Some(content(body))),
            Self::Space
            | Self::Linebreak
            | Self::Align
            | Self::Absent { .. }
            | Self::Context(_)
            | Self::StateUpdate { .. }
            | Self::Tag => {}
            Self::H { amount, weak } => {
                set("amount", Some(Value::Rel(*amount)));
                set("weak", weak.then_some(Value::Bool(true)));
            }
            Self::Attach(attach) => {
                set("base", Some(content(&attach.base)));
                for (name, part) in [
                    ("t", &attach.t),
                    ("b", &attach.b),
                    ("tl", &attach.tl),
                    ("bl", &attach.bl),
                    ("tr", &attach.tr),
                    ("br", &attach.br),
                ] {
                    set(name, part.as_ref().map(content));
                }
            }
            Self::Primes(count) => set("count", Some(Value::Int(*count as i64))),
            Self::Frac {
                num, denom, style, ..
            } => {
                set("num", Some(content(num)));
                set("denom", Some(content(denom)));
                set(
                    "style",
                    style.map(|style| {
                        Value::Str(
                            match style {
                                FracStyle::Vertical => "vertical",
                                FracStyle::Skewed => "skewed",
                                FracStyle::Horizontal => "horizontal",
                            }
                            .into(),
                        )
                    }),
                );
            }
            Self::Binom { upper, lower } => {
                set("upper", Some(content(upper)));
                set(
                    "lower",
                    Some(Value::Array(lower.iter().map(content).collect())),
                );
            }
            Self::Root { index, radicand } => {
                set("index", index.as_deref().map(content));
                set("radicand", Some(content(radicand)));
            }
            Self::Lr { body, size: amount } => {
                set("size", amount.map(size));
                set("body", Some(content(body)));
            }
            Self::Mid(body) | Self::Scripts(body) => set("body", Some(content(body))),
            Self::Accent {
                base,
                accent,
                dotless,
            } => {
                set("base", Some(content(base)));
                set("accent", Some(Value::Str(accent.to_string())));
                set("dotless", dotless.map(Value::Bool));
            }
            Self::Spreader {
                body, annotation, ..
            } => {
                set("body", Some(content(body)));
                set("annotation", annotation.as_deref().map(content));
            }
            Self::Line { body, .. } => set("body", Some(content(body))),
            Self::Cancel {
                body,
                inverted,
                cross,
            } => {
                set("body", Some(content(body)));
                set("inverted", inverted.then_some(Value::Bool(true)));
                set("cross", cross.then_some(Value::Bool(true)));
            }
            Self::Quote(double) => set("double", Some(Value::Bool(*double))),
            Self::Html { body, .. } => set("body", Some(content(body))),
            Self::Padded(padded) if padded.name == "box" => {
                set("body", Some(content(&padded.body)));
            }
            Self::Padded(_) => {}
            Self::Mathml(element) => {
                set("tag", Some(Value::Str(element.tag.into())));
                let attrs = element
                    .attrs
                    .iter()
                    .map(|(name, value)| (name.clone(), Value::Str(value.clone())))
                    .collect();
                set(
                    "attrs",
                    (!element.attrs.is_empty()).then_some(Value::Dict(attrs)),
                );
                set("body", element.body.as_ref().map(content));
            }
            Self::Vector {
                children,
                delim,
                align,
                ..
            } => {
                set("delim", delim.map(delimiters));
                set("align", align.map(Value::Align));
                set(
                    "children",
                    Some(Value::Array(children.iter().map(content).collect())),
                );
            }
            Self::Matrix {
                rows, delim, align, ..
            } => {
                set("delim", delim.map(delimiters));
                set("align", align.map(Value::Align));
                set(
                    "rows",
                    Some(Value::Array(
                        rows.iter()
                            .map(|row| Value::Array(row.iter().map(content).collect()))
                            .collect(),
                    )),
                );
            }
            Self::Cases {
                children,
                delim,
                reverse,
                ..
            } => {
                set("delim", delim.map(delimiters));
                set("reverse", reverse.map(Value::Bool));
                set(
                    "children",
                    Some(Value::Array(children.iter().map(content).collect())),
                );
            }
            Self::Op { text, limits } => {
                set("text", Some(content(text)));
                set("limits", limits.map(Value::Bool));
            }
            Self::Class(class, body) => {
                set("class", Some(Value::Str(class_name(*class).into())));
                set("body", Some(content(body)));
            }
            Self::Limits { body, inline } => {
                set("body", Some(content(body)));
                set("inline", inline.map(Value::Bool));
            }
            Self::Stretch { body, size: amount } => {
                set("body", Some(content(body)));
                set("size", amount.map(size));
            }
            Self::Equation { block, body } => {
                set("block", Some(Value::Bool(*block)));
                set("body", Some(content(body)));
            }
            Self::Styled(_, body) | Self::Shown(_, body) | Self::Fill(_, body) => {
                set("child", Some(content(body)));
                set("styles", Some(Value::Opaque("styles")));
            }
            Self::Guarded(_, body) => return body.fields(),
        }
        fields
    }

    /// A field by its name, if it is set.
    pub fn field(&self, name: &str) -> Option<Value> {
        self.fields()
            .into_iter()
            .find(|(field, _)| *field == name)
            .map(|(_, value)| value)
    }

    /// The representation of content as code, as Typst writes it.
    pub fn repr(&self) -> Result<String> {
        Ok(match self {
            Self::Symbol(text) | Self::Text(text) => format!("[{text}]"),
            Self::Space => "[ ]".into(),
            Self::Seq(children) => {
                let parts = children
                    .iter()
                    .map(Content::repr)
                    .collect::<Result<Vec<_>>>()?;
                format!("sequence{}", pretty_array_like(&parts, false))
            }
            Self::Guarded(_, body) => body.repr()?,
            _ => {
                let parts = self
                    .fields()
                    .iter()
                    // Typst writes the styles of `styled` as `..` alone.
                    .map(|(name, value)| match value {
                        Value::Opaque("styles") => Ok("..".to_string()),
                        value => repr(value).map(|value| format!("{name}: {value}")),
                    })
                    .collect::<Result<Vec<_>>>()?;
                format!("{}{}", self.element(), pretty_array_like(&parts, false))
            }
        })
    }
}
