//! Turns content into the math IR.
//!
//! Ported from `typst-library/src/math/ir/resolve.rs` (Typst 0.15.1,
//! Apache-2.0).

use std::cell::Cell;

use codex::styling::{MathStyle, to_style};
use unicode_math_class::MathClass;
use unicode_segmentation::UnicodeSegmentation;

use crate::Error;
use crate::content::{Attach, Content};
use crate::ir::{Item, Kind, Limits, MathSize, Props, Raw, Scripts, Stretch, Style};
use crate::process::process_group;

type Result<T> = std::result::Result<T, Error>;

/// Resolves the body of an equation.
pub fn resolve_equation(body: &Content, style: Style) -> Result<Item> {
    Resolver { items: Vec::new() }.resolve_into_item(body, style)
}

struct Resolver {
    /// The working buffer of resolved items.
    items: Vec<Raw>,
}

impl Resolver {
    fn push(&mut self, item: impl Into<Raw>) {
        self.items.push(item.into());
    }

    /// Resolves content and returns where its items start in the buffer.
    fn resolve_into_items(&mut self, content: &Content, style: Style) -> Result<usize> {
        let start = self.items.len();
        self.resolve_into_self(content, style)?;
        Ok(start)
    }

    /// Resolves content into a single item.
    fn resolve_into_item(&mut self, content: &Content, style: Style) -> Result<Item> {
        let start = self.resolve_into_items(content, style)?;
        let len = self.items.len() - start;

        if len == 1 && matches!(self.items.last(), Some(Raw::Item(_))) {
            return Ok(self.items.pop().and_then(Raw::into_item).unwrap());
        }

        let items = process_group(self.items.drain(start..), false, false)?;
        Ok(Item::wrap(items, style))
    }

    /// Flattens sequences and styles, then resolves the leaves.
    fn resolve_into_self(&mut self, content: &Content, style: Style) -> Result<()> {
        match content {
            Content::Seq(children) => {
                for child in children {
                    self.resolve_into_self(child, style)?;
                }
                Ok(())
            }
            Content::Styled(change, body) => {
                self.resolve_into_self(body, style.with(*change))
            }
            leaf => self.resolve_leaf(leaf, style),
        }
    }

    fn resolve_leaf(&mut self, content: &Content, style: Style) -> Result<()> {
        match content {
            Content::Seq(_) | Content::Styled(..) => unreachable!(),
            Content::Symbol(text) => self.resolve_symbol(text, style),
            Content::Text(text) => self.resolve_text(text, style)?,
            Content::Space => self.push(Item::Space),
            Content::Linebreak => self.push(Raw::Linebreak),
            Content::Align => self.push(Raw::Align),
            Content::H { em, weak } => self.push(Item::Spacing(*em, *weak)),
            Content::Attach(attach) => {
                let outer = [const { AttachmentList::End }; 6];
                let item = self.resolve_inner_attach(attach, &outer, false, style)?;
                self.push(item);
            }
            Content::Primes(count) => self.resolve_primes(*count, style)?,
            Content::Frac { num, denom } => self.resolve_frac(num, denom, style)?,
            Content::Root { index, radicand } => {
                self.resolve_root(index.as_deref(), radicand, style)?
            }
            Content::Lr(body) => self.resolve_lr(body, style)?,
            Content::Accent { base, accent, dotless } => {
                self.resolve_accent(base, *accent, *dotless, style)?
            }
            Content::Op { text, limits } => {
                let mut item = self.resolve_into_item(text, style)?;
                item.set_class(MathClass::Large);
                item.set_limits(if *limits { Limits::Display } else { Limits::Never });
                self.push(item);
            }
            Content::Class(class, body) => {
                let mut item = self.resolve_into_item(body, style)?;
                item.set_explicit_class(*class);
                item.set_limits(Limits::for_class(*class));
                self.push(item);
            }
        }
        Ok(())
    }

    /// Each grapheme cluster of a symbol becomes one glyph.
    fn resolve_symbol(&mut self, text: &str, style: Style) {
        for cluster in text.graphemes(true) {
            let styled: String = cluster
                .chars()
                .flat_map(|c| {
                    let select =
                        MathStyle::select(c, style.variant, style.bold, style.italic);
                    to_style(c, select)
                })
                .collect();

            let mut item = Item::glyph(styled, style);
            if item.class() == MathClass::Large && style.size == MathSize::Display {
                item.replace_stretch(Stretch::vertical());
            }
            self.push(item);
        }
    }

    fn resolve_text(&mut self, text: &str, style: Style) -> Result<()> {
        if text.contains('\n') {
            return Err(Error::unsupported("text with line breaks"));
        }

        // Text is upright unless it was explicitly made italic.
        let italic = style.italic.or(Some(false));
        let dots = text.chars().filter(|&c| c == '.').count();
        let number = text.chars().all(|c| c.is_ascii_digit() || c == '.')
            && dots != text.len()
            && dots <= 1;
        let styled: String = text
            .chars()
            .flat_map(|c| {
                to_style(c, MathStyle::select(c, style.variant, style.bold, italic))
            })
            .collect();

        self.push(if number {
            Item::number(styled, style)
        } else {
            Item::text(styled, style)
        });
        Ok(())
    }

    fn resolve_primes(&mut self, count: usize, style: Style) -> Result<()> {
        let c = match count {
            1 => '′',
            2 => '″',
            3 => '‴',
            4 => '⁗',
            _ => {
                self.push(Item::component(Kind::Primes(count), Props::new(style, None)));
                return Ok(());
            }
        };
        let item = self.resolve_into_item(&Content::symbol(c), style)?;
        self.push(item);
        Ok(())
    }

    fn resolve_frac(&mut self, num: &Content, denom: &Content, style: Style) -> Result<()> {
        let numerator = self.resolve_into_item(num, style.for_numerator())?;
        let denominator = self.resolve_into_item(denom, style.for_denominator())?;
        self.push(Item::component(
            Kind::Fraction {
                numerator: Box::new(numerator),
                denominator: Box::new(denominator),
                line: true,
            },
            Props::new(style, None),
        ));
        Ok(())
    }

    /// The radicand is cramped, the index is cramped and in script-script
    /// size.
    fn resolve_root(
        &mut self,
        index: Option<&Content>,
        radicand: &Content,
        style: Style,
    ) -> Result<()> {
        let cramped = style.cramped();
        let radicand = self.resolve_into_item(radicand, cramped)?;
        let index = index
            .map(|index| {
                let style = Style { size: MathSize::ScriptScript, ..cramped };
                self.resolve_into_item(index, style)
            })
            .transpose()?;
        self.push(Item::component(
            Kind::Radical { radicand: Box::new(radicand), index: index.map(Box::new) },
            Props::new(style, None),
        ));
        Ok(())
    }

    /// The base of an accent above is cramped.
    fn resolve_accent(
        &mut self,
        base: &Content,
        accent: char,
        dotless: bool,
        style: Style,
    ) -> Result<()> {
        // Typst also consults the canonical combining class, which only
        // matters for accents that are not in its table of callable symbols.
        let below = matches!(accent, '⏟' | '⎵' | '⏝' | '⏡');
        let base_style = if below { style } else { style.cramped() };
        let base = self.resolve_into_item(base, base_style)?;

        let mut accent = self.resolve_into_item(&Content::symbol(accent), style)?;
        accent.set_class(MathClass::Diacritic);
        accent.set_stretch(Stretch::horizontal());

        let props = Props::new(style, base.raw_class());
        self.push(Item::component(
            Kind::Accent { base: Box::new(base), accent: Box::new(accent), below, dotless },
            props,
        ));
        Ok(())
    }

    /// Stretches the delimiters at both ends and wraps the rest between them.
    fn resolve_lr(&mut self, body: &Content, style: Style) -> Result<()> {
        // An `lr` directly inside another one is implicit.
        let body = match body {
            Content::Lr(inner) => inner,
            other => other,
        };

        let start = self.resolve_into_items(body, style)?;

        // Leading and trailing ignorant items stay outside.
        let resolved = &self.items[start..];
        let start_idx =
            resolved.iter().position(|raw| !raw.is_ignorant()).unwrap_or(resolved.len());
        let end_idx =
            resolved.iter().rposition(|raw| !raw.is_ignorant()).map_or(start_idx, |i| i + 1);
        let inner_range = (start + start_idx)..(start + end_idx);
        let inner_items = &mut self.items[inner_range.clone()];

        let stretch = Stretch::vertical();
        let scale_if_delimiter = |item: &mut Item, apply: MathClass| {
            if matches!(
                item.class(),
                MathClass::Opening | MathClass::Closing | MathClass::Fence
            ) {
                item.set_stretch(stretch);
                item.set_class(apply);
            }
        };

        match inner_items {
            [one] => {
                if let Raw::Item(one) = one {
                    if let Item::Component(crate::ir::Component {
                        kind: Kind::Fenced { open, close, body },
                        ..
                    }) = one
                    {
                        if let Some(open) = open {
                            open.set_stretch(stretch);
                        }
                        if let Some(close) = close {
                            close.set_stretch(stretch);
                        }
                        if let Item::Component(crate::ir::Component {
                            kind: Kind::Group(items),
                            ..
                        }) = body.as_mut()
                        {
                            for item in items {
                                if item.mid_stretched() == Some(true) {
                                    item.set_stretch(stretch);
                                }
                            }
                        }
                    } else {
                        one.set_y_stretch();
                    }
                }
                return Ok(());
            }
            [first, .., last] => {
                if let Raw::Item(first) = first {
                    scale_if_delimiter(first, MathClass::Opening);
                }
                if let Raw::Item(last) = last {
                    scale_if_delimiter(last, MathClass::Closing);
                }
            }
            [] => {}
        }

        for raw in inner_items.iter_mut() {
            if let Raw::Item(item) = raw
                && item.mid_stretched() == Some(false)
            {
                item.set_mid_stretched(Some(true));
                item.set_stretch(stretch);
            }
        }

        let mut inner: Vec<Raw> = self.items.drain(inner_range).collect();

        // Weak spacing next to a delimiter disappears.
        let len = inner.len();
        let is_class = |raw: Option<&Raw>, class: MathClass| {
            matches!(raw, Some(Raw::Item(item)) if item.class() == class)
        };
        let opening_exists = is_class(inner.first(), MathClass::Opening);
        let closing_exists = is_class(inner.last(), MathClass::Closing);
        let mut index = 0;
        inner.retain(|raw| {
            let discard = (index == 1 && opening_exists
                || index + 2 == len && closing_exists)
                && matches!(raw, Raw::Item(Item::Spacing(_, true)));
            index += 1;
            !discard
        });

        let open = opening_exists.then(|| inner.remove(0).into_item().unwrap());
        let close = closing_exists.then(|| inner.pop().and_then(Raw::into_item).unwrap());

        let items = process_group(inner, close.is_some(), true)?;
        let fenced = Item::component(
            Kind::Fenced {
                open: open.map(Box::new),
                close: close.map(Box::new),
                body: Box::new(Item::group(items, style)),
            },
            Props::new(style, None),
        );
        self.items.insert(start + start_idx, fenced.into());
        Ok(())
    }

    /// Resolves the base of an attachment, merging outer attachments inwards.
    fn resolve_inner_attach(
        &mut self,
        elem: &Attach,
        outer_attachments: &[AttachmentList; 6],
        outer_t_inside_tr: bool,
        style: Style,
    ) -> Result<Item> {
        let sup_style = style.for_superscript();
        let sub_style = style.for_subscript();

        let (no_inner_tr, t_inside_tr);
        let attachments = {
            let [o_t, o_b, o_tl, o_tr, o_bl, o_br] = outer_attachments;

            let tl = AttachmentList::inner(elem.tl.clone(), o_tl);
            // The state of t and tr decides how primes are handled below.
            let elem_t = elem.t.clone();
            let elem_tr = elem.tr.clone();
            no_inner_tr = elem_tr.is_none();
            t_inside_tr = no_inner_tr && (elem_t.is_some() || outer_t_inside_tr);
            let t = AttachmentList::inner(elem_t, o_t);
            let tr = AttachmentList::inner(elem_tr, o_tr);

            let b = AttachmentList::inner(elem.b.clone(), o_b);
            let bl = AttachmentList::inner(elem.bl.clone(), o_bl);
            let br = AttachmentList::inner(elem.br.clone(), o_br);

            [t, b, tl, tr, bl, br]
        };

        let base = if let Content::Attach(base) = &elem.base {
            self.resolve_inner_attach(base, &attachments, t_inside_tr, style)?
        } else {
            self.resolve_into_item(&elem.base, style)?
        };

        let [t, b, tl, tr, bl, br] = attachments.map(|list| match list {
            AttachmentList::Node { data, outer: _ } => data.into_inner(),
            AttachmentList::End => None,
        });

        if [&t, &b, &tl, &tr, &bl, &br].iter().all(|a| a.is_none()) {
            return Ok(base);
        }

        // Without limits, a top attachment moves to the top right and primes
        // join it.
        let limits = base.limits().active(style);
        let (t, tr) = match (t, tr) {
            (Some(t), Some(tr)) if !limits => {
                let primed = matches!(tr, Content::Primes(_));
                if primed && no_inner_tr && t_inside_tr {
                    // A primed tr that was merged inwards goes back out, so
                    // that the order is not inverted.
                    outer_attachments[3].unmerge(tr);
                    (None, Some(t))
                } else if primed {
                    (None, Some(tr.join(t)))
                } else {
                    (Some(t), Some(tr))
                }
            }
            (Some(t), None) if !limits => (None, Some(t)),
            (t, tr) => (t, tr),
        };
        let (b, br) = if limits || br.is_some() { (b, br) } else { (None, b) };

        let mut layout = |content: Option<Content>, style: Style| {
            content.map(|content| self.resolve_into_item(&content, style)).transpose()
        };

        let scripts = Scripts {
            top: layout(t, sup_style)?,
            bottom: layout(b, sub_style)?,
            top_left: layout(tl, sup_style)?,
            bottom_left: layout(bl, sub_style)?,
            top_right: layout(tr, sup_style)?,
            bottom_right: layout(br, sub_style)?,
            base,
        };
        let props = Props::new(style, scripts.base.raw_class());
        Ok(Item::component(Kind::Scripts(Box::new(scripts)), props))
    }
}

/// A stack-allocated linked list used to merge nested attachments.
///
/// `attach(attach(attach(a, t: 1), b: 2), t: 3, b: 4)` has to become
/// `attach(attach(a, t: 1, b: 2), t: 3, b: 4)`. Looking only at adjacent
/// levels would separate `t: 3` from `b: 4`, so every level needs the whole
/// list of outer attachments.
enum AttachmentList<'a> {
    Node { data: Cell<Option<Content>>, outer: &'a AttachmentList<'a> },
    End,
}

impl<'a> AttachmentList<'a> {
    fn inner(content: Option<Content>, outer: &'a Self) -> Self {
        fn merge_inward(list: &AttachmentList) -> Option<Content> {
            match list {
                AttachmentList::Node { data, outer } => data.replace(merge_inward(outer)),
                AttachmentList::End => None,
            }
        }
        let data = content.or_else(|| merge_inward(outer));
        AttachmentList::Node { data: Cell::new(data), outer }
    }

    fn unmerge(mut self: &Self, content: Content) {
        let mut data = Some(content);
        while data.is_some()
            && let AttachmentList::Node { data: outer_data, outer } = self
        {
            data = outer_data.replace(data);
            self = outer;
        }
        assert!(data.is_none(), "only called if we previously merged inward");
    }
}
