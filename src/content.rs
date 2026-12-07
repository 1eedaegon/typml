//! The tree an equation evaluates to, before spacing and sizes are known.
//!
//! This stands in for Typst's `Content` and covers only the elements that
//! can occur inside an equation.

use codex::styling::MathVariant;
use unicode_math_class::MathClass;

use crate::Error;
use crate::ir::{Align, MathSize, Rel};

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Seq(Vec<Content>),
    /// Symbols: every grapheme cluster becomes one glyph.
    Symbol(String),
    /// Upright text or a number.
    Text(String),
    Space,
    Linebreak,
    Align,
    /// An element that leaves nothing in MathML, such as `rect`. Whether a
    /// space next to it stays is part of how Typst treats each of them.
    Absent {
        name: &'static str,
        spaced: bool,
        /// What `hide` hides. Typst leaves it out, and so does everything
        /// here but the extensions, which draw it as an `mphantom`: it is
        /// not a child, so rules and introspection do not reach it.
        hidden: Option<Box<Content>>,
    },
    /// Horizontal spacing.
    H {
        amount: Rel,
        weak: bool,
    },
    Attach(Box<Attach>),
    Primes(usize),
    Frac {
        num: Box<Content>,
        denom: Box<Content>,
        /// `None` where the style is the one that is set.
        style: Option<FracStyle>,
        /// Whether the parts lost their parentheses to the slash.
        num_deparen: bool,
        denom_deparen: bool,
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
        size: Option<Rel>,
    },
    Mid(Box<Content>),
    Accent {
        base: Box<Content>,
        accent: char,
        dotless: Option<bool>,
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
    Cancel {
        body: Box<Content>,
        inverted: bool,
        cross: bool,
    },
    /// A quote from markup, double or single. Which typographic quote it
    /// becomes depends on what is before it. Typst writes it as text
    /// outside any element.
    Quote(bool),
    /// An HTML element around content, such as `<strong>`. Typst writes it
    /// into the equation as it is, which ends the `math` element in a
    /// browser.
    Html {
        open: String,
        close: &'static str,
        body: Box<Content>,
    },
    /// `box`, `pad` or `move`. Only the extensions write it, as an
    /// `mpadded`: Typst leaves out a `pad` and a `move`, and writes a `box`
    /// as HTML.
    Padded(Box<crate::padded::Padded>),
    /// A MathML element from `html.elem`, such as `mphantom`. Typst writes
    /// it with its attributes around its body, which is math.
    Mathml(Box<Mathml>),
    Vector {
        children: Vec<Content>,
        delim: Option<Delimiters>,
        align: Option<Align>,
        extras: TableExtras,
    },
    Matrix {
        rows: Vec<Vec<Content>>,
        delim: Option<Delimiters>,
        align: Option<Align>,
        extras: TableExtras,
    },
    Cases {
        children: Vec<Content>,
        delim: Option<Delimiters>,
        reverse: Option<bool>,
        extras: TableExtras,
    },
    Op {
        text: Box<Content>,
        limits: Option<bool>,
    },
    Class(MathClass, Box<Content>),
    /// Forces attachments to be scripts.
    Scripts(Box<Content>),
    /// Forces attachments to be limits, in display style or always.
    Limits {
        body: Box<Content>,
        inline: Option<bool>,
    },
    Stretch {
        body: Box<Content>,
        size: Option<Rel>,
    },
    Styled(StyleChange, Box<Content>),
    /// `context ..`, by its index among the contexts of the evaluation. It
    /// is evaluated where it is in the equation, after the updates before it.
    Context(usize),
    /// `state(..).update(..)`, by its index among the updates.
    StateUpdate {
        key: String,
        id: usize,
    },
    /// Where an element that can be looked up starts or ends: nothing is
    /// drawn, but like Typst's tags it is an item of its group.
    Tag,
    /// An equation written in code, `$x$`. In math it is its body.
    Equation {
        block: bool,
        body: Box<Content>,
    },
    /// Content that a show rule applies to, by the index of the rule. The
    /// rule is applied when the equation is complete.
    Shown(usize, Box<Content>),
    /// Content that the show rule with this index was already applied to.
    Guarded(usize, Box<Content>),
    /// Content in a `text` with a `fill`. Typst writes no color, so it is
    /// its body everywhere but in the extensions.
    Fill(crate::color::Rgba, Box<Content>),
}

/// What Typst's MathML leaves out of a table: the lines of an `augment`
/// and the gaps between cells. Written only when extensions are on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableExtras {
    /// Offsets of horizontal and vertical lines, counted from the end when
    /// negative.
    pub hlines: Vec<i64>,
    pub vlines: Vec<i64>,
    pub row_gap: Option<Rel>,
    pub column_gap: Option<Rel>,
}

/// The opening and closing delimiter of a matrix, vector or cases.
pub type Delimiters = (Option<char>, Option<char>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FracStyle {
    Vertical,
    Skewed,
    Horizontal,
}

/// A MathML element written with `html.elem`.
#[derive(Debug, Clone, PartialEq)]
pub struct Mathml {
    /// One of the MathML Core elements.
    pub tag: &'static str,
    /// The attributes in the order they were given.
    pub attrs: Vec<(String, String)>,
    pub body: Option<Content>,
}

#[derive(Debug, Clone, PartialEq)]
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StyleChange {
    Italic(bool),
    Bold(bool),
    Variant(MathVariant),
    /// A size and whether it is cramped, set by one call such as `display`.
    SizeCramped(MathSize, bool),
    // What a set rule changes: the value an element uses for a field that
    // was not given.
    MatDelim(Delimiters),
    MatAlign(Align),
    VecDelim(Delimiters),
    VecAlign(Align),
    CasesDelim(Delimiters),
    CasesReverse(bool),
    FracStyle(FracStyle),
    LrSize(Rel),
    AccentDotless(bool),
    LimitsInline(bool),
    OpLimits(bool),
    StretchSize(Rel),
}

impl Content {
    /// Appends the direct children to `out`.
    fn push_children<'a>(&'a self, out: &mut Vec<&'a Content>) {
        match self {
            Self::Context(_) | Self::StateUpdate { .. } | Self::Tag => {}
            Self::Symbol(_)
            | Self::Text(_)
            | Self::Space
            | Self::Linebreak
            | Self::Align
            | Self::H { .. }
            | Self::Absent { .. }
            | Self::Quote(_)
            | Self::Primes(_) => {}
            Self::Seq(children) | Self::Vector { children, .. } | Self::Cases { children, .. } => {
                out.extend(children)
            }
            Self::Matrix { rows, .. } => out.extend(rows.iter().flatten()),
            Self::Mathml(element) => out.extend(element.body.as_ref()),
            // What a `pad` or a `move` holds is not part of the equation.
            Self::Padded(padded) if padded.name == "box" => out.push(&padded.body),
            Self::Padded(_) => {}
            Self::Attach(attach) => {
                out.push(&attach.base);
                let scripts = [
                    &attach.t, &attach.b, &attach.tl, &attach.bl, &attach.tr, &attach.br,
                ];
                out.extend(scripts.into_iter().flatten());
            }
            Self::Frac { num, denom, .. } => out.extend([num.as_ref(), denom.as_ref()]),
            Self::Binom { upper, lower } => {
                out.push(upper);
                out.extend(lower);
            }
            Self::Root { index, radicand } => {
                out.extend(index.as_deref());
                out.push(radicand);
            }
            Self::Spreader {
                body, annotation, ..
            } => {
                out.push(body);
                out.extend(annotation.as_deref());
            }
            Self::Lr { body, .. }
            | Self::Mid(body)
            | Self::Accent { base: body, .. }
            | Self::Line { body, .. }
            | Self::Cancel { body, .. }
            | Self::Html { body, .. }
            | Self::Op { text: body, .. }
            | Self::Class(_, body)
            | Self::Scripts(body)
            | Self::Limits { body, .. }
            | Self::Stretch { body, .. }
            | Self::Styled(_, body)
            | Self::Equation { body, .. }
            | Self::Shown(_, body)
            | Self::Guarded(_, body)
            | Self::Fill(_, body) => out.push(body),
        }
    }

    /// Calls `f` on every direct child.
    pub fn for_each_child_mut(&mut self, f: &mut dyn FnMut(&mut Content)) {
        match self {
            Self::Context(_) | Self::StateUpdate { .. } | Self::Tag => {}
            Self::Symbol(_)
            | Self::Text(_)
            | Self::Space
            | Self::Linebreak
            | Self::Align
            | Self::H { .. }
            | Self::Absent { .. }
            | Self::Quote(_)
            | Self::Primes(_) => {}
            Self::Seq(children) | Self::Vector { children, .. } | Self::Cases { children, .. } => {
                children.iter_mut().for_each(f)
            }
            Self::Matrix { rows, .. } => rows.iter_mut().flatten().for_each(f),
            Self::Mathml(element) => element.body.iter_mut().for_each(f),
            Self::Padded(padded) if padded.name == "box" => f(&mut padded.body),
            Self::Padded(_) => {}
            Self::Attach(attach) => {
                f(&mut attach.base);
                let Attach {
                    t,
                    b,
                    tl,
                    bl,
                    tr,
                    br,
                    ..
                } = attach.as_mut();
                [t, b, tl, bl, tr, br].into_iter().flatten().for_each(f);
            }
            Self::Frac { num, denom, .. } => {
                f(num);
                f(denom);
            }
            Self::Binom { upper, lower } => {
                f(upper);
                lower.iter_mut().for_each(f);
            }
            Self::Root { index, radicand } => {
                index.iter_mut().for_each(|index| f(index));
                f(radicand);
            }
            Self::Spreader {
                body, annotation, ..
            } => {
                f(body);
                annotation.iter_mut().for_each(|annotation| f(annotation));
            }
            Self::Lr { body, .. }
            | Self::Mid(body)
            | Self::Accent { base: body, .. }
            | Self::Line { body, .. }
            | Self::Cancel { body, .. }
            | Self::Html { body, .. }
            | Self::Op { text: body, .. }
            | Self::Class(_, body)
            | Self::Scripts(body)
            | Self::Limits { body, .. }
            | Self::Stretch { body, .. }
            | Self::Styled(_, body)
            | Self::Equation { body, .. }
            | Self::Shown(_, body)
            | Self::Guarded(_, body)
            | Self::Fill(_, body) => f(body),
        }
    }

    /// Replaces every node for which `f` returns content. What a node is
    /// replaced with is not visited again.
    pub fn rewrite(
        &mut self,
        f: &mut dyn FnMut(&Content) -> Result<Option<Content>, Error>,
    ) -> Result<(), Error> {
        if let Some(replacement) = f(self)? {
            *self = replacement;
            return Ok(());
        }
        let mut result = Ok(());
        self.for_each_child_mut(&mut |child| {
            if result.is_ok() {
                result = child.rewrite(f);
            }
        });
        result
    }

    /// Visits every node without recursion and returns the number of nodes
    /// and the depth of the tree.
    pub fn measure(&self) -> (usize, usize) {
        let (mut count, mut deepest) = (0, 0);
        let mut pending = vec![(self, 1)];
        let mut children = Vec::new();
        while let Some((node, level)) = pending.pop() {
            count += 1;
            deepest = deepest.max(level);
            node.push_children(&mut children);
            pending.extend(children.drain(..).map(|child| (child, level + 1)));
        }
        (count, deepest)
    }

    /// The text of content that is only text, symbols and spaces.
    pub fn plain_text(&self) -> Option<String> {
        let mut out = String::new();
        let mut pending = vec![self];
        while let Some(node) = pending.pop() {
            match node {
                Self::Text(text) | Self::Symbol(text) => out.push_str(text),
                Self::Space => out.push(' '),
                Self::StateUpdate { .. } | Self::Tag => {}
                Self::Seq(children) => pending.extend(children.iter().rev()),
                Self::Styled(_, body)
                | Self::Equation { body, .. }
                | Self::Shown(_, body)
                | Self::Guarded(_, body)
                | Self::Fill(_, body) => pending.push(body),
                _ => return None,
            }
        }
        Some(out)
    }

    /// What in this content Typst does not write as MathML, if anything.
    pub fn foreign(&self) -> Option<String> {
        let mut pending = vec![self];
        while let Some(node) = pending.pop() {
            match node {
                Self::Quote(_) => {
                    return Some("a smart quote, which Typst writes outside any element".into());
                }
                Self::Html { open, .. } => {
                    return Some(format!("`{open}`, which Typst writes as HTML"));
                }
                Self::Padded(padded) if padded.name == "box" => {
                    return Some("`box`, which Typst writes as HTML".into());
                }
                _ => node.push_children(&mut pending),
            }
        }
        None
    }

    pub fn depth(&self) -> usize {
        self.measure().1
    }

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
    pub fn delimited(body: Content, left: char, right: char, size: Option<Rel>) -> Self {
        let body = Self::Seq(vec![Self::symbol(left), body, Self::symbol(right)]);
        Self::Lr {
            body: Box::new(body),
            size,
        }
    }

    pub fn styled(self, change: StyleChange) -> Self {
        Self::Styled(change, Box::new(self))
    }

    /// Applies several changes. A later one overrides an earlier one.
    pub fn styled_with(self, changes: &[StyleChange]) -> Self {
        changes
            .iter()
            .rev()
            .fold(self, |content, change| content.styled(*change))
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
