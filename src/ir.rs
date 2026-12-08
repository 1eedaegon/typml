//! The math intermediate representation: items with a class, a size and the
//! spacing around them.
//!
//! Ported from `typst-library/src/math/ir/item.rs` (Typst 0.15.1, Apache-2.0)
//! without the parts only the paged layout needs.

use codex::styling::MathVariant;
use unicode_math_class::MathClass;

use crate::content::{Delimiters, FracStyle, StyleChange, TableExtras};

pub const THIN: f64 = 1.0 / 6.0;
pub const MEDIUM: f64 = 2.0 / 9.0;
pub const THICK: f64 = 5.0 / 18.0;

/// The size of an item, ordered from smallest to largest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MathSize {
    ScriptScript,
    Script,
    Text,
    Display,
}

/// The styles an item is resolved with.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub size: MathSize,
    pub cramped: bool,
    pub variant: Option<MathVariant>,
    pub bold: bool,
    pub italic: Option<bool>,
    pub defaults: Defaults,
}

/// What elements use for fields that were not given. Set rules change it.
#[derive(Debug, Clone, Copy)]
pub struct Defaults {
    pub mat_delim: Delimiters,
    pub mat_align: Align,
    pub vec_delim: Delimiters,
    pub vec_align: Align,
    pub cases_delim: Delimiters,
    pub cases_reverse: bool,
    pub frac_style: FracStyle,
    pub lr_size: Rel,
    pub accent_dotless: bool,
    pub limits_inline: bool,
    pub op_limits: bool,
    pub stretch_size: Rel,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            mat_delim: (Some('('), Some(')')),
            mat_align: Align::Center,
            vec_delim: (Some('('), Some(')')),
            vec_align: Align::Center,
            cases_delim: (Some('{'), Some('}')),
            cases_reverse: false,
            frac_style: FracStyle::Vertical,
            lr_size: Rel::ONE,
            accent_dotless: true,
            limits_inline: true,
            op_limits: false,
            stretch_size: Rel::ONE,
        }
    }
}

impl Style {
    pub fn new(block: bool) -> Self {
        Self {
            size: if block {
                MathSize::Display
            } else {
                MathSize::Text
            },
            cramped: false,
            variant: None,
            bold: false,
            italic: None,
            defaults: Defaults::default(),
        }
    }

    pub fn with(mut self, change: StyleChange) -> Self {
        match change {
            StyleChange::Italic(v) => self.italic = Some(v),
            StyleChange::Bold(v) => self.bold = v,
            StyleChange::Variant(v) => self.variant = Some(v),
            StyleChange::SizeCramped(size, cramped) => {
                self.size = size;
                self.cramped = cramped;
            }
            StyleChange::MatDelim(v) => self.defaults.mat_delim = v,
            StyleChange::MatAlign(v) => self.defaults.mat_align = v,
            StyleChange::VecDelim(v) => self.defaults.vec_delim = v,
            StyleChange::VecAlign(v) => self.defaults.vec_align = v,
            StyleChange::CasesDelim(v) => self.defaults.cases_delim = v,
            StyleChange::CasesReverse(v) => self.defaults.cases_reverse = v,
            StyleChange::FracStyle(v) => self.defaults.frac_style = v,
            StyleChange::LrSize(v) => self.defaults.lr_size = v,
            StyleChange::AccentDotless(v) => self.defaults.accent_dotless = v,
            StyleChange::LimitsInline(v) => self.defaults.limits_inline = v,
            StyleChange::OpLimits(v) => self.defaults.op_limits = v,
            StyleChange::StretchSize(v) => self.defaults.stretch_size = v,
        }
        self
    }

    pub fn cramped(self) -> Self {
        Self {
            cramped: true,
            ..self
        }
    }

    pub fn for_superscript(self) -> Self {
        let size = match self.size {
            MathSize::Display | MathSize::Text => MathSize::Script,
            MathSize::Script | MathSize::ScriptScript => MathSize::ScriptScript,
        };
        Self { size, ..self }
    }

    pub fn for_subscript(self) -> Self {
        self.for_superscript().cramped()
    }

    pub fn for_numerator(self) -> Self {
        let size = match self.size {
            MathSize::Display => MathSize::Text,
            MathSize::Text => MathSize::Script,
            MathSize::Script | MathSize::ScriptScript => MathSize::ScriptScript,
        };
        Self { size, ..self }
    }

    pub fn for_denominator(self) -> Self {
        self.for_numerator().cramped()
    }
}

/// Where top and bottom attachments go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limits {
    Never,
    Display,
    Always,
}

impl Limits {
    pub fn for_char_with_class(c: char, class: Option<MathClass>) -> Self {
        match class {
            Some(MathClass::Large) if is_integral_char(c) => Self::Never,
            Some(MathClass::Large) => Self::Display,
            Some(MathClass::Relation) => Self::Always,
            _ => Self::Never,
        }
    }

    pub fn for_class(class: MathClass) -> Self {
        match class {
            MathClass::Large => Self::Display,
            MathClass::Relation => Self::Always,
            _ => Self::Never,
        }
    }

    pub fn active(self, style: Style) -> bool {
        match self {
            Self::Always => true,
            Self::Display => style.size == MathSize::Display,
            Self::Never => false,
        }
    }
}

fn is_integral_char(c: char) -> bool {
    ('∫'..='∳').contains(&c) || ('⨋'..='⨜').contains(&c)
}

/// A size relative to a base: a ratio of it plus absolute parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rel {
    pub ratio: f64,
    pub em: f64,
    pub pt: f64,
}

impl Rel {
    pub const ONE: Self = Self {
        ratio: 1.0,
        em: 0.0,
        pt: 0.0,
    };

    /// Applies `f` to the ratio and to both lengths.
    pub fn map(self, f: impl Fn(f64) -> f64) -> Self {
        Self {
            ratio: f(self.ratio),
            em: f(self.em),
            pt: f(self.pt),
        }
    }

    /// Combines the parts of two sizes with `f`.
    pub fn zip(self, other: Self, f: impl Fn(f64, f64) -> f64) -> Self {
        Self {
            ratio: f(self.ratio, other.ratio),
            em: f(self.em, other.em),
            pt: f(self.pt, other.pt),
        }
    }

    pub fn em(em: f64) -> Self {
        Self {
            ratio: 0.0,
            em,
            pt: 0.0,
        }
    }

    /// The length in points at the default font size, for comparisons.
    pub fn absolute(self) -> f64 {
        const FONT_SIZE: f64 = 11.0;
        self.em * FONT_SIZE + self.pt
    }

    pub fn is_one(self) -> bool {
        self == Self::ONE
    }

    /// This size taken relative to `base`.
    fn of(self, base: Self) -> Self {
        Self {
            ratio: base.ratio * self.ratio,
            em: self.ratio * base.em + self.em,
            pt: self.ratio * base.pt + self.pt,
        }
    }
}

/// How cells of a table are aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

/// How a glyph stretches along one axis.
#[derive(Debug, Clone, Copy, Default)]
pub struct StretchInfo {
    pub explicit: bool,
    /// The size that was asked for, if it is not 100%.
    pub requested: Option<Rel>,
}

impl StretchInfo {
    pub fn from_size(size: Rel) -> Self {
        Self {
            explicit: false,
            requested: (!size.is_one()).then_some(size),
        }
    }

    fn merge(&mut self, other: Self) {
        if let Some(requested) = other.requested {
            self.requested = Some(
                self.requested
                    .map_or(requested, |target| requested.of(target)),
            );
        }
        self.explicit = self.explicit || other.explicit;
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Stretch {
    pub x: Option<StretchInfo>,
    pub y: Option<StretchInfo>,
}

impl Stretch {
    pub fn vertical() -> Self {
        Self::vertical_to(Rel::ONE)
    }

    pub fn vertical_to(size: Rel) -> Self {
        Self {
            x: None,
            y: Some(StretchInfo::from_size(size)),
        }
    }

    /// Stretches along both axes, on top of what is already there.
    pub fn update(mut self, size: Rel) -> Self {
        let info = StretchInfo {
            explicit: true,
            ..StretchInfo::from_size(size)
        };
        for axis in [&mut self.x, &mut self.y] {
            match axis {
                Some(existing) => existing.merge(info),
                None => *axis = Some(info),
            }
        }
        self
    }

    pub fn horizontal() -> Self {
        Self {
            x: Some(StretchInfo::default()),
            y: None,
        }
    }

    pub fn explicit(self) -> Self {
        let mark = |info: StretchInfo| StretchInfo {
            explicit: true,
            ..info
        };
        Self {
            x: self.x.map(mark),
            y: self.y.map(mark),
        }
    }

    /// The size asked for along the given axis, unless it is 100%.
    pub fn requested(self, inline_axis: bool) -> Option<Rel> {
        let info = if inline_axis { self.x } else { self.y };
        info.and_then(|info| info.requested)
            .filter(|size| !size.is_one())
    }

    pub fn is_explicit_y(self) -> bool {
        self.y.is_some_and(|info| info.explicit)
    }

    pub fn is_explicit_x(self) -> bool {
        self.x.is_some_and(|info| info.explicit)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Props {
    pub limits: Limits,
    pub class: Option<MathClass>,
    pub size: MathSize,
    pub cramped: bool,
    pub ignorant: bool,
    pub spaced: bool,
    pub lspace: Option<f64>,
    pub rspace: Option<f64>,
    pub align_form_infix: bool,
}

impl Props {
    pub fn new(style: Style, class: Option<MathClass>) -> Self {
        Self {
            limits: Limits::Never,
            class,
            size: style.size,
            cramped: style.cramped,
            ignorant: false,
            spaced: false,
            lspace: None,
            rspace: None,
            align_form_infix: false,
        }
    }

    pub fn class(&self) -> MathClass {
        self.class.unwrap_or(MathClass::Normal)
    }
}

#[derive(Debug)]
pub struct Glyph {
    pub text: String,
    /// The class used for layout, which can differ from the spacing class.
    pub class: MathClass,
    pub stretch: Stretch,
    pub mid_stretched: Option<bool>,
}

#[derive(Debug)]
pub struct Scripts {
    pub base: Item,
    pub top: Option<Item>,
    pub bottom: Option<Item>,
    pub top_left: Option<Item>,
    pub bottom_left: Option<Item>,
    pub top_right: Option<Item>,
    pub bottom_right: Option<Item>,
}

#[derive(Debug)]
pub struct Accent {
    pub base: Item,
    pub accent: Item,
    pub below: bool,
    pub dotless: bool,
    /// Whether the accent spans the base, like a brace does.
    pub spreads: bool,
}

#[derive(Debug)]
pub enum Kind {
    Group(Vec<Item>),
    Radical {
        radicand: Box<Item>,
        index: Option<Box<Item>>,
    },
    Fenced {
        open: Option<Box<Item>>,
        close: Option<Box<Item>>,
        body: Box<Item>,
    },
    Fraction {
        numerator: Box<Item>,
        denominator: Box<Item>,
        line: bool,
    },
    Scripts(Box<Scripts>),
    Accent(Box<Accent>),
    /// Rows of columns that are aligned with each other.
    Multiline(Vec<Vec<Item>>),
    /// Rows of cells, each split into sub-columns at alignment points.
    Table {
        cells: Vec<Vec<Vec<Item>>>,
        align: Align,
        alternating: bool,
        extras: TableExtras,
    },
    /// HTML for the inside of an `mtext`, already written.
    Raw(String),
    /// An item in an `mrow` with a CSS declaration, such as the line of a
    /// cancel.
    Decorated(String, Box<Item>),
    /// A row in a color, by MathML's `mathcolor`.
    Colored(String, Box<Item>),
    /// A fraction on one line with a raised numerator and a lowered
    /// denominator.
    Skewed {
        numerator: Box<Item>,
        denominator: Box<Item>,
    },
    /// A MathML element from `html.elem`, around its body.
    Mathml {
        tag: &'static str,
        attrs: Vec<(String, String)>,
        body: Option<Box<Item>>,
        /// CSS declarations of the element's own.
        css: Option<String>,
    },
    /// An element that is not written at all.
    Absent(&'static str),
    /// A decoration MathML Core cannot express, written as its base alone.
    Ignored(Box<Item>, &'static str),
    Primes(usize),
    Text(String),
    Number(String),
    Glyph(Glyph),
}

#[derive(Debug)]
pub struct Component {
    pub kind: Kind,
    pub props: Props,
}

#[derive(Debug)]
pub enum Item {
    Component(Component),
    /// Explicit spacing in em and whether it is weak.
    Spacing(Rel, bool),
    Space,
    /// Where an element that can be looked up starts or ends. It draws
    /// nothing, is ignored for spacing, and counts as an item of its group.
    Tag,
}

/// An item or a marker that is resolved when its group is processed.
#[derive(Debug)]
pub enum Raw {
    Item(Item),
    Linebreak,
    Align,
}

impl Raw {
    pub fn is_ignorant(&self) -> bool {
        matches!(self, Self::Item(item) if item.is_ignorant())
    }

    pub fn into_item(self) -> Option<Item> {
        match self {
            Self::Item(item) => Some(item),
            _ => None,
        }
    }
}

impl From<Item> for Raw {
    fn from(item: Item) -> Self {
        Self::Item(item)
    }
}

impl Item {
    pub fn component(kind: Kind, props: Props) -> Self {
        Self::Component(Component { kind, props })
    }

    pub fn group(items: Vec<Item>, style: Style) -> Self {
        Self::component(Kind::Group(items), Props::new(style, None))
    }

    /// Wraps items in a group unless there is exactly one.
    pub fn wrap(mut items: Vec<Item>, style: Style) -> Self {
        if items.len() == 1 {
            items.pop().unwrap()
        } else {
            Self::group(items, style)
        }
    }

    pub fn glyph(text: String, style: Style) -> Self {
        let c = text.chars().next().unwrap_or_default();
        let class = typst_utils::default_math_class(c);
        let mut props = Props::new(style, class);
        props.limits = Limits::for_char_with_class(c, class);
        let glyph = Glyph {
            text,
            class: class.unwrap_or(MathClass::Normal),
            stretch: Stretch::default(),
            mid_stretched: None,
        };
        Self::component(Kind::Glyph(glyph), props)
    }

    pub fn text(text: String, style: Style) -> Self {
        let mut props = Props::new(style, Some(MathClass::Alphabetic));
        props.spaced = true;
        Self::component(Kind::Text(text), props)
    }

    pub fn number(text: String, style: Style) -> Self {
        Self::component(Kind::Number(text), Props::new(style, None))
    }

    pub fn props(&self) -> Option<&Props> {
        match self {
            Self::Component(comp) => Some(&comp.props),
            _ => None,
        }
    }

    fn props_mut(&mut self) -> Option<&mut Props> {
        match self {
            Self::Component(comp) => Some(&mut comp.props),
            _ => None,
        }
    }

    fn glyph_mut(&mut self) -> Option<&mut Glyph> {
        match self {
            Self::Component(Component {
                kind: Kind::Glyph(glyph),
                ..
            }) => Some(glyph),
            _ => None,
        }
    }

    pub fn limits(&self) -> Limits {
        self.props().map_or(Limits::Never, |props| props.limits)
    }

    pub fn raw_class(&self) -> Option<MathClass> {
        match self {
            Self::Component(comp) => comp.props.class,
            Self::Spacing(..) | Self::Space => Some(MathClass::Space),
            Self::Tag => Some(MathClass::Special),
        }
    }

    pub fn class(&self) -> MathClass {
        self.raw_class().unwrap_or(MathClass::Normal)
    }

    /// The class on the right side: a fenced item ends with its delimiter.
    pub fn rclass(&self) -> MathClass {
        match self {
            Self::Component(Component {
                kind: Kind::Fenced { close: Some(_), .. },
                props: Props { class: None, .. },
            }) => MathClass::Closing,
            _ => self.class(),
        }
    }

    /// The class on the left side: a fenced item starts with its delimiter.
    pub fn lclass(&self) -> MathClass {
        match self {
            Self::Component(Component {
                kind: Kind::Fenced { open: Some(_), .. },
                props: Props { class: None, .. },
            }) => MathClass::Opening,
            _ => self.class(),
        }
    }

    pub fn size(&self) -> Option<MathSize> {
        self.props().map(|props| props.size)
    }

    pub fn is_spaced(&self) -> bool {
        if self.class() == MathClass::Fence {
            return true;
        }
        self.props().is_some_and(|props| {
            props.spaced && matches!(props.class(), MathClass::Normal | MathClass::Alphabetic)
        })
    }

    pub fn is_ignorant(&self) -> bool {
        matches!(self, Self::Tag) || self.props().is_some_and(|props| props.ignorant)
    }

    pub fn mid_stretched(&self) -> Option<bool> {
        match self {
            Self::Component(Component {
                kind: Kind::Glyph(glyph),
                ..
            }) => glyph.mid_stretched,
            _ => None,
        }
    }

    pub fn as_slice(&self) -> &[Item] {
        match self {
            Self::Component(Component {
                kind: Kind::Group(items),
                ..
            }) => items,
            _ => std::slice::from_ref(self),
        }
    }

    pub fn set_limits(&mut self, limits: Limits) {
        if let Some(props) = self.props_mut() {
            props.limits = limits;
        }
    }

    pub fn set_class(&mut self, class: MathClass) {
        if let Some(props) = self.props_mut() {
            props.class = Some(class);
        }
    }

    /// Sets the class and applies it to the glyph's layout as well.
    pub fn set_explicit_class(&mut self, class: MathClass) {
        self.set_class(class);
        let display = self.size() == Some(MathSize::Display);
        if let Some(glyph) = self.glyph_mut() {
            glyph.class = class;
            if class == MathClass::Large && display && !glyph.stretch.is_explicit_y() {
                glyph.stretch.y = Some(StretchInfo::default());
            }
        }
    }

    pub fn set_lspace(&mut self, lspace: Option<f64>) {
        if let Some(props) = self.props_mut()
            && props.lspace.is_none()
        {
            props.lspace = lspace;
        }
    }

    pub fn set_rspace(&mut self, rspace: Option<f64>) {
        if let Some(props) = self.props_mut()
            && props.rspace.is_none()
        {
            props.rspace = rspace;
        }
    }

    /// Marks an operator that starts a left-aligned column as infix.
    pub fn set_align_form_infix(&mut self) {
        if let Some(props) = self.props_mut() {
            props.align_form_infix = true;
        }
    }

    pub fn set_mid_stretched(&mut self, value: Option<bool>) {
        if let Some(glyph) = self.glyph_mut() {
            glyph.mid_stretched = value;
        }
    }

    /// Replaces the stretch of a glyph and marks it as explicit.
    pub fn set_stretch(&mut self, stretch: Stretch) {
        self.replace_stretch(stretch.explicit());
    }

    pub fn replace_stretch(&mut self, stretch: Stretch) {
        if let Some(glyph) = self.glyph_mut() {
            glyph.stretch = stretch;
        }
    }

    pub fn set_y_stretch(&mut self, size: Rel) {
        if let Some(glyph) = self.glyph_mut() {
            glyph.stretch.y = Some(StretchInfo {
                explicit: true,
                ..StretchInfo::from_size(size)
            });
        }
    }

    pub fn update_stretch(&mut self, size: Rel) {
        if let Some(glyph) = self.glyph_mut() {
            glyph.stretch = glyph.stretch.update(size);
        }
    }

    pub fn multiline(rows: Vec<Vec<Item>>, style: Style) -> Self {
        Self::component(Kind::Multiline(rows), Props::new(style, None))
    }
}
