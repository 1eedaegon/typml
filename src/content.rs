//! The tree an equation evaluates to, before spacing and sizes are known.
//!
//! This stands in for Typst's `Content` and covers only the elements that
//! can occur inside an equation.

use codex::styling::MathVariant;
use unicode_math_class::MathClass;

use crate::ir::{Align, MathSize, Rel};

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
    H {
        em: f64,
        weak: bool,
    },
    Attach(Box<Attach>),
    Primes(usize),
    Frac {
        num: Box<Content>,
        denom: Box<Content>,
        style: FracStyle,
    },
    Binom {
        upper: Box<Content>,
        lower: Vec<Content>,
    },
    Root {
        index: Option<Box<Content>>,
        radicand: Box<Content>,
    },
    Lr {
        body: Box<Content>,
        size: Rel,
    },
    Mid(Box<Content>),
    Accent {
        base: Box<Content>,
        accent: char,
        dotless: bool,
    },
    /// A brace, bracket, parenthesis or shell that spans the body.
    Spreader {
        body: Box<Content>,
        annotation: Option<Box<Content>>,
        c: char,
        below: bool,
    },
    /// A line under or over the body.
    Line {
        body: Box<Content>,
        below: bool,
    },
    Cancel(Box<Content>),
    Vector {
        children: Vec<Content>,
        delim: Delimiters,
        align: Align,
    },
    Matrix {
        rows: Vec<Vec<Content>>,
        delim: Delimiters,
        align: Align,
    },
    Cases {
        children: Vec<Content>,
        delim: Delimiters,
        reverse: bool,
    },
    Op {
        text: Box<Content>,
        limits: bool,
    },
    Class(MathClass, Box<Content>),
    /// Forces attachments to be scripts.
    Scripts(Box<Content>),
    /// Forces attachments to be limits, in display style or always.
    Limits {
        body: Box<Content>,
        inline: bool,
    },
    Stretch {
        body: Box<Content>,
        size: Rel,
    },
    Styled(StyleChange, Box<Content>),
}

/// The opening and closing delimiter of a matrix, vector or cases.
pub type Delimiters = (Option<char>, Option<char>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FracStyle {
    Vertical,
    Skewed,
    Horizontal,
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
        Self {
            base,
            t: None,
            b: None,
            tl: None,
            bl: None,
            tr: None,
            br: None,
        }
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
    pub fn empty() -> Self {
        Self::Seq(Vec::new())
    }

    pub fn symbol(c: char) -> Self {
        Self::Symbol(c.to_string())
    }

    /// Builds a sequence. A sequence of one element is that element.
    pub fn sequence(mut parts: Vec<Content>) -> Self {
        if parts.len() == 1 {
            parts.pop().unwrap()
        } else {
            Self::Seq(parts)
        }
    }

    /// Wraps the body in delimiters that stretch with it.
    pub fn delimited(body: Content, left: char, right: char, size: Rel) -> Self {
        let body = Self::Seq(vec![Self::symbol(left), body, Self::symbol(right)]);
        Self::Lr {
            body: Box::new(body),
            size,
        }
    }

    pub fn styled(self, change: StyleChange) -> Self {
        Self::Styled(change, Box::new(self))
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
            (a, Self::Seq(mut b)) => {
                b.insert(0, a);
                Self::Seq(b)
            }
            (a, b) => Self::Seq(vec![a, b]),
        }
    }
}
