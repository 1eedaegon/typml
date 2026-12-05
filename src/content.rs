//! The tree an equation evaluates to, before spacing and sizes are known.
//!
//! This stands in for Typst's `Content` and covers only the elements that
//! can occur inside an equation.

use codex::styling::MathVariant;
use unicode_math_class::MathClass;

use crate::ir::MathSize;

#[derive(Debug, Clone)]
pub enum Content {
    Seq(Vec<Content>),
    /// Symbols: every grapheme cluster becomes one glyph.
    Symbol(String),
    /// Upright text or a number.
    Text(String),
    Space,
    Linebreak,
    Align,
    /// Horizontal spacing in em.
    H { em: f64, weak: bool },
    Attach(Box<Attach>),
    Primes(usize),
    Frac { num: Box<Content>, denom: Box<Content> },
    Root { index: Option<Box<Content>>, radicand: Box<Content> },
    Lr(Box<Content>),
    Accent { base: Box<Content>, accent: char, dotless: bool },
    Op { text: Box<Content>, limits: bool },
    Class(MathClass, Box<Content>),
    Styled(StyleChange, Box<Content>),
}

#[derive(Debug, Clone)]
pub struct Attach {
    pub base: Content,
    pub t: Option<Content>,
    pub b: Option<Content>,
    pub tl: Option<Content>,
    pub bl: Option<Content>,
    pub tr: Option<Content>,
    pub br: Option<Content>,
}

impl Attach {
    pub fn new(base: Content) -> Self {
        Self { base, t: None, b: None, tl: None, bl: None, tr: None, br: None }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum StyleChange {
    Italic(bool),
    Bold(bool),
    Variant(MathVariant),
    Size(MathSize),
    Cramped(bool),
}

impl Content {
    pub fn symbol(c: char) -> Self {
        Self::Symbol(c.to_string())
    }

    /// Joins two pieces of content the way `+` does in Typst.
    pub fn join(self, other: Content) -> Self {
        match (self, other) {
            (Self::Seq(mut a), Self::Seq(b)) => {
                a.extend(b);
                Self::Seq(a)
            }
            (Self::Seq(mut a), b) => {
                a.push(b);
                Self::Seq(a)
            }
            (a, b) => Self::Seq(vec![a, b]),
        }
    }
}
