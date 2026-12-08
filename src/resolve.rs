//! Turns content into the math IR.
//!
//! Ported from `typst-library/src/math/ir/resolve.rs` (Typst 0.15.1,
//! Apache-2.0).

use std::cell::Cell;

use codex::styling::{MathStyle, to_style};
use unicode_math_class::MathClass;
use unicode_normalization::char::canonical_combining_class;
use unicode_segmentation::UnicodeSegmentation;

use crate::content::{Attach, Content, Delimiters, FracStyle, TableExtras};
use crate::ir::{
    Accent, Align, Component, Item, Kind, Limits, MathSize, Props, Raw, Rel, Scripts, Stretch,
    Style,
};
use crate::process::{GroupResult, pad_to, process_group, process_table_cell};
use crate::quotes::Quotes;

/// The elements Typst drops from MathML that are `Locatable` or `Tagged`, and
/// so stand between start and end tags (`typst-library`, `#[elem(..)]`).
const TAGGED_ABSENT: &[&str] = &["hide", "place", "grid"];

/// Resolves the body of an equation.
pub fn resolve_equation(body: &Content, style: Style, extensions: bool) -> (Item, Vec<String>) {
    let mut resolver = Resolver {
        items: Vec::new(),
        warnings: Vec::new(),
        extensions,
    };
    let item = resolver.resolve_into_item(body, style);
    (item, resolver.warnings)
}

struct Resolver {
    /// The working buffer of resolved items.
    items: Vec<Raw>,
    warnings: Vec<String>,
    /// Whether to write what Typst's MathML leaves out.
    extensions: bool,
}

impl Resolver {
    fn push(&mut self, item: impl Into<Raw>) {
        self.items.push(item.into());
    }

    /// Resolves content and returns where its items start in the buffer.
    fn resolve_into_items(&mut self, content: &Content, style: Style) -> usize {
        let start = self.items.len();
        self.resolve_into_self(content, style);
        start
    }

    /// Resolves content into a single item.
    fn resolve_into_item(&mut self, content: &Content, style: Style) -> Item {
        let start = self.resolve_into_items(content, style);
        let len = self.items.len() - start;

        // A lone line break or alignment point is not an item.
        if len == 1 && matches!(self.items.last(), Some(Raw::Item(_))) {
            return self.items.pop().and_then(Raw::into_item).unwrap();
        }

        match process_group(self.items.drain(start..), style, false, true, false) {
            GroupResult::Multiline(rows) => Item::multiline(rows, style),
            GroupResult::Flat(items) => Item::wrap(items, style),
        }
    }

    fn resolve_symbol_into_item(&mut self, c: char, style: Style) -> Item {
        self.resolve_into_item(&Content::symbol(c), style)
    }

    /// Flattens sequences and styles, collapses spaces, then resolves the
    /// leaves.
    fn resolve_into_self(&mut self, content: &Content, style: Style) {
        let mut leaves = Vec::new();
        flatten(content, style, self.extensions, &mut leaves);
        let mut quotes = Quotes::default();
        for (leaf, style) in collapse_spaces(leaves) {
            match leaf {
                Content::Quote(double) => self.resolve_text(quotes.quote(*double), style),
                Content::Html { .. } => {
                    let mut html = String::new();
                    self.write_phrasing(leaf, &mut quotes, &mut html);
                    let mut props = Props::new(style, None);
                    props.spaced = true;
                    self.push(Item::component(Kind::Raw(html), props));
                }
                Content::Text(text) => {
                    quotes.text(text);
                    self.resolve_text(text, style);
                }
                Content::Space => {
                    quotes.space();
                    self.push(Item::Space);
                }
                _ => {
                    quotes.object();
                    self.resolve_leaf(leaf, style);
                }
            }
        }
    }

    fn resolve_leaf(&mut self, content: &Content, style: Style) {
        match content {
            // Sequences were flattened, and text is resolved with the quotes.
            Content::Seq(_)
            | Content::Styled(..)
            | Content::Shown(..)
            | Content::Guarded(..)
            | Content::Equation { .. }
            | Content::Text(_)
            | Content::Space
            | Content::Quote(_)
            | Content::Html { .. } => unreachable!(),
            Content::Symbol(text) => self.resolve_symbol(text, style),
            Content::Fill(rgba, body) => {
                let base = self.resolve_into_item(body, style);
                let props = Props::new(style, base.raw_class());
                let color = crate::color::css(*rgba);
                self.push(Item::component(Kind::Colored(color, Box::new(base)), props));
            }
            // Contexts and updates were replaced by tags when shown.
            Content::Tag | Content::Context(_) | Content::StateUpdate { .. } => {
                self.push(Item::Tag)
            }
            Content::Absent {
                name,
                spaced,
                hidden,
            } => {
                let mut props = Props::new(style, None);
                props.spaced = *spaced;
                // The extensions keep the room of what is hidden.
                if self.extensions
                    && let Some(hidden) = hidden
                {
                    let body = Some(Box::new(self.resolve_into_item(hidden, style)));
                    let kind = Kind::Mathml {
                        tag: "mphantom",
                        attrs: Vec::new(),
                        body,
                        css: None,
                    };
                    self.push(Item::Tag);
                    self.push(Item::component(kind, props));
                    self.push(Item::Tag);
                    return;
                }
                // Spacing looks past a placed element, as in Typst.
                props.ignorant = *name == "place";
                // Typst tags the elements that are locatable or tagged.
                let tagged = TAGGED_ABSENT.contains(name);
                if tagged {
                    self.push(Item::Tag);
                }
                self.push(Item::component(Kind::Absent(name), props));
                if tagged {
                    self.push(Item::Tag);
                }
            }
            Content::Mathml(element) => {
                let body = element
                    .body
                    .as_ref()
                    .map(|body| Box::new(self.resolve_into_item(body, style)));
                let kind = Kind::Mathml {
                    tag: element.tag,
                    attrs: element.attrs.clone(),
                    body,
                    css: None,
                };
                let mut props = Props::new(style, None);
                // `none` comes from outside math, like a box.
                props.spaced = element.tag == "none";
                self.push(Item::component(kind, props));
            }
            Content::Padded(padded) => self.resolve_padded(padded, style),
            Content::Linebreak => self.push(Raw::Linebreak),
            Content::Align => self.push(Raw::Align),
            Content::H { amount, weak } => self.push(Item::Spacing(*amount, *weak)),
            Content::Attach(attach) => {
                let outer = [const { AttachmentList::End }; 6];
                let item = self.resolve_inner_attach(attach, &outer, false, style);
                self.push(item);
            }
            Content::Primes(count) => self.resolve_primes(*count, style),
            Content::Frac {
                num,
                denom,
                style: frac,
                num_deparen,
                denom_deparen,
            } => match frac.unwrap_or(style.defaults.frac_style) {
                FracStyle::Vertical => {
                    let denom = std::slice::from_ref(denom.as_ref());
                    self.resolve_vertical_frac(num, denom, false, style)
                }
                FracStyle::Horizontal => {
                    // On one line, the parentheses the slash took are needed.
                    let parenthesized = |part: &Content, lost: bool| {
                        if lost {
                            Content::delimited(part.clone(), '(', ')', None)
                        } else {
                            part.clone()
                        }
                    };
                    let num = parenthesized(num, *num_deparen);
                    let denom = parenthesized(denom, *denom_deparen);
                    self.resolve_horizontal_frac(&num, &denom, style)
                }
                FracStyle::Skewed => {
                    let numerator = self.resolve_into_item(num, style.for_numerator());
                    let kind = if self.extensions {
                        let denominator = self.resolve_into_item(denom, style.for_denominator());
                        Kind::Skewed {
                            numerator: Box::new(numerator),
                            denominator: Box::new(denominator),
                        }
                    } else {
                        // MathML Core has no skewed fraction: Typst writes
                        // the numerator alone.
                        Kind::Ignored(Box::new(numerator), "skewed fraction")
                    };
                    self.push(Item::component(kind, Props::new(style, None)));
                }
            },
            Content::Binom { upper, lower } => {
                self.resolve_vertical_frac(upper, lower, true, style)
            }
            Content::Root { index, radicand } => {
                self.resolve_root(index.as_deref(), radicand, style)
            }
            Content::Lr { body, size } => {
                self.resolve_lr(body, size.unwrap_or(style.defaults.lr_size), style)
            }
            Content::Mid(body) => {
                let start = self.resolve_into_items(body, style);
                for raw in &mut self.items[start..] {
                    if let Raw::Item(item) = raw {
                        item.set_mid_stretched(Some(false));
                        item.set_class(MathClass::Relation);
                    }
                }
            }
            Content::Accent {
                base,
                accent,
                dotless,
            } => {
                let dotless = dotless.unwrap_or(style.defaults.accent_dotless);
                self.resolve_accent(base, *accent, dotless, style)
            }
            Content::Spreader {
                body,
                annotation,
                c,
                below,
            } => self.resolve_spreader(body, annotation.as_deref(), *c, *below, style),
            Content::Line { body, below } => {
                // A line over the body cramps it.
                let body_style = if *below { style } else { style.cramped() };
                let base = self.resolve_into_item(body, body_style);
                if self.extensions {
                    let css = if *below { UNDERLINE_CSS } else { OVERLINE_CSS };
                    self.push_decorated(css.into(), base, body_style);
                } else {
                    let name = if *below { "underline" } else { "overline" };
                    self.push_ignored(base, name, style);
                }
            }
            Content::Cancel {
                body,
                inverted,
                cross,
            } => {
                let base = self.resolve_into_item(body, style);
                if self.extensions {
                    self.push_decorated(cancel_css(*inverted, *cross), base, style);
                } else {
                    self.push_ignored(base, "cancel", style);
                }
            }

            Content::Vector {
                children,
                delim,
                align,
                extras,
            } => {
                let rows = children.iter().map(std::slice::from_ref);
                let align = align.unwrap_or(style.defaults.vec_align);
                let cells = self.resolve_cells(rows, align, true, "elements", extras, style);
                self.resolve_delimiters(cells, delim.unwrap_or(style.defaults.vec_delim), style);
            }
            Content::Matrix {
                rows,
                delim,
                align,
                extras,
            } => {
                let rows = rows.iter().map(Vec::as_slice);
                let align = align.unwrap_or(style.defaults.mat_align);
                let cells = self.resolve_cells(rows, align, true, "cells", extras, style);
                self.resolve_delimiters(cells, delim.unwrap_or(style.defaults.mat_delim), style);
            }
            Content::Cases {
                children,
                delim,
                reverse,
                extras,
            } => {
                let rows = children.iter().map(std::slice::from_ref);
                let cells =
                    self.resolve_cells(rows, Align::Start, false, "branches", extras, style);
                let delim = delim.unwrap_or(style.defaults.cases_delim);
                let delim = if reverse.unwrap_or(style.defaults.cases_reverse) {
                    (None, delim.1)
                } else {
                    (delim.0, None)
                };
                self.resolve_delimiters(cells, delim, style);
            }
            Content::Op { text, limits } => {
                let mut item = self.resolve_into_item(text, style);
                item.set_class(MathClass::Large);
                item.set_limits(if limits.unwrap_or(style.defaults.op_limits) {
                    Limits::Display
                } else {
                    Limits::Never
                });
                self.push(item);
            }
            Content::Class(class, body) => {
                let mut item = self.resolve_into_item(body, style);
                item.set_explicit_class(*class);
                item.set_limits(Limits::for_class(*class));
                self.push(item);
            }
            Content::Scripts(body) => {
                let mut item = self.resolve_into_item(body, style);
                item.set_limits(Limits::Never);
                self.push(item);
            }
            Content::Limits { body, inline } => {
                let mut item = self.resolve_into_item(body, style);
                item.set_limits(if inline.unwrap_or(style.defaults.limits_inline) {
                    Limits::Always
                } else {
                    Limits::Display
                });
                self.push(item);
            }
            Content::Stretch { body, size } => {
                let mut item = self.resolve_into_item(body, style);
                item.update_stretch(size.unwrap_or(style.defaults.stretch_size));
                self.push(item);
            }
        }
    }

    /// Writes content as HTML for the inside of an `mtext`: text as text,
    /// elements as their tags and math as a `math` element of its own.
    fn write_phrasing(&mut self, content: &Content, quotes: &mut Quotes, out: &mut String) {
        match content {
            Content::Seq(children) => {
                for child in children {
                    self.write_phrasing(child, quotes, out);
                }
            }
            Content::Styled(_, body)
            | Content::Shown(_, body)
            | Content::Guarded(_, body)
            | Content::Fill(_, body) => self.write_phrasing(body, quotes, out),
            Content::Text(text) | Content::Symbol(text) => {
                quotes.text(text);
                out.push_str(&text.replace('&', "&amp;").replace('<', "&lt;"));
            }
            Content::Quote(double) => out.push_str(quotes.quote(*double)),
            Content::Space => {
                quotes.space();
                out.push(' ');
            }
            Content::Linebreak => out.push_str("<br>"),
            Content::Align | Content::H { .. } | Content::Absent { .. } => {}
            Content::Html { open, close, body } => {
                out.push_str(open);
                self.write_phrasing(body, quotes, out);
                out.push_str(close);
            }
            math => {
                quotes.object();
                let (item, warnings) = resolve_equation(math, Style::new(false), true);
                self.warnings.extend(warnings);
                let (mathml, warnings) = crate::mathml::write_equation(&item, false, None);
                self.warnings.extend(warnings);
                out.push_str(&mathml);
            }
        }
    }

    /// A `box`, `pad` or `move`: an `mpadded` with the extensions, and
    /// left out like Typst does without them.
    fn resolve_padded(&mut self, padded: &crate::padded::Padded, style: Style) {
        if !self.extensions {
            let absent = Content::Absent {
                name: padded.name,
                spaced: true,
                hidden: None,
            };
            self.resolve_leaf(&absent, style);
            return;
        }
        let body = Some(Box::new(self.resolve_into_item(&padded.body, style)));
        let attrs = padded
            .attrs
            .iter()
            .map(|(name, size)| (name.to_string(), crate::mathml::css_rel(*size)))
            .collect();
        let mut css = Vec::new();
        if padded.padding.iter().any(|side| *side != Rel::em(0.0)) {
            let sides: Vec<String> = padded
                .padding
                .iter()
                .map(|side| crate::mathml::css_rel(*side))
                .collect();
            css.push(format!("padding: {}", sides.join(" ")));
        }
        if let Some(left) = padded.left {
            css.push(format!(
                "position: relative; left: {}",
                crate::mathml::css_rel(left)
            ));
        }
        if let Some(fill) = padded.fill {
            css.push(format!("background-color: {}", crate::color::css(fill)));
        }
        let kind = Kind::Mathml {
            tag: "mpadded",
            attrs,
            body,
            css: (!css.is_empty()).then(|| css.join("; ")),
        };
        // Content from outside math is spaced, as a box is in Typst.
        let mut props = Props::new(style, None);
        props.spaced = true;
        self.push(Item::component(kind, props));
    }

    /// Pushes an item in a row of its own with a CSS declaration, with the
    /// item's class.
    fn push_decorated(&mut self, css: String, base: Item, style: Style) {
        let props = Props::new(style, base.raw_class());
        self.push(Item::component(Kind::Decorated(css, Box::new(base)), props));
    }

    /// Pushes an item that is written as its base, with the base's class.
    fn push_ignored(&mut self, base: Item, name: &'static str, style: Style) {
        let props = Props::new(style, base.raw_class());
        self.push(Item::component(Kind::Ignored(Box::new(base), name), props));
    }

    /// Each grapheme cluster of a symbol becomes one glyph.
    fn resolve_symbol(&mut self, text: &str, style: Style) {
        for cluster in text.graphemes(true) {
            if cluster.chars().all(is_default_ignorable) {
                continue;
            }

            let styled: String = cluster
                .chars()
                .flat_map(|c| {
                    let select = MathStyle::select(c, style.variant, style.bold, style.italic);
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

    fn resolve_text(&mut self, text: &str, style: Style) {
        // Text is upright unless it was explicitly made italic.
        let italic = style.italic.or(Some(false));
        let create = |line: &str| {
            let dots = line.chars().filter(|&c| c == '.').count();
            let number = line.chars().all(|c| c.is_ascii_digit() || c == '.')
                && dots != line.len()
                && dots <= 1;
            let styled: String = line
                .chars()
                .flat_map(|c| to_style(c, MathStyle::select(c, style.variant, style.bold, italic)))
                .collect();
            if number {
                Item::number(styled, style)
            } else {
                Item::text(styled, style)
            }
        };

        // A single trailing line break is dropped.
        let mut lines: Vec<&str> = text.split('\n').collect();
        if lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }

        let item = match lines.as_slice() {
            [line] => create(line),
            lines => {
                let rows = lines.iter().map(|line| vec![create(line)]).collect();
                Item::multiline(rows, style)
            }
        };
        self.push(item);
    }

    fn resolve_primes(&mut self, count: usize, style: Style) {
        let c = match count {
            1 => '′',
            2 => '″',
            3 => '‴',
            4 => '⁗',
            _ => {
                self.push(Item::component(
                    Kind::Primes(count),
                    Props::new(style, None),
                ));
                return;
            }
        };
        let item = self.resolve_symbol_into_item(c, style);
        self.push(item);
    }

    /// A fraction, or a binomial when `binom` is set. Several lower parts
    /// are separated by commas.
    fn resolve_vertical_frac(
        &mut self,
        num: &Content,
        denom: &[Content],
        binom: bool,
        style: Style,
    ) {
        let numerator = self.resolve_into_item(num, style.for_numerator());

        let mut parts = Vec::new();
        for (i, part) in denom.iter().enumerate() {
            if i > 0 {
                parts.push(Content::symbol(','));
            }
            parts.push(part.clone());
        }
        let denominator =
            self.resolve_into_item(&Content::sequence(parts), style.for_denominator());

        let frac = Item::component(
            Kind::Fraction {
                numerator: Box::new(numerator),
                denominator: Box::new(denominator),
                line: !binom,
            },
            Props::new(style, None),
        );

        if binom {
            let mut open = self.resolve_symbol_into_item('(', style);
            open.set_stretch(Stretch::vertical());
            let mut close = self.resolve_symbol_into_item(')', style);
            close.set_stretch(Stretch::vertical());
            self.push(fenced(Some(open), Some(close), frac, style));
        } else {
            self.push(frac);
        }
    }

    /// A fraction written on one line with a slash.
    fn resolve_horizontal_frac(&mut self, num: &Content, denom: &Content, style: Style) {
        let num = self.resolve_into_item(num, style);
        self.push(num);

        let mut slash = self.resolve_symbol_into_item('/', style);
        slash.set_class(MathClass::Binary);
        slash.set_lspace(Some(0.0));
        slash.set_rspace(Some(0.0));
        self.push(slash);

        let denom = self.resolve_into_item(denom, style);
        self.push(denom);
    }

    /// The radicand is cramped, the index is cramped and in script-script
    /// size.
    fn resolve_root(&mut self, index: Option<&Content>, radicand: &Content, style: Style) {
        let cramped = style.cramped();
        let radicand = self.resolve_into_item(radicand, cramped);
        let index = index.map(|index| {
            let style = Style {
                size: MathSize::ScriptScript,
                ..cramped
            };
            self.resolve_into_item(index, style)
        });
        self.push(Item::component(
            Kind::Radical {
                radicand: Box::new(radicand),
                index: index.map(Box::new),
            },
            Props::new(style, None),
        ));
    }

    /// The base of an accent above is cramped.
    fn resolve_accent(&mut self, base: &Content, accent: char, dotless: bool, style: Style) {
        let below = is_bottom_accent(accent);
        let base_style = if below { style } else { style.cramped() };
        let base = self.resolve_into_item(base, base_style);

        let mut accent = self.resolve_symbol_into_item(accent, style);
        accent.set_class(MathClass::Diacritic);
        accent.set_stretch(Stretch::horizontal());

        self.push(accent_item(base, accent, below, dotless, false, style));
    }

    /// A brace or similar under or over the body, with an optional
    /// annotation beyond it.
    fn resolve_spreader(
        &mut self,
        body: &Content,
        annotation: Option<&Content>,
        c: char,
        below: bool,
        style: Style,
    ) {
        let base = self.resolve_into_item(body, style);

        let mut accent = self.resolve_symbol_into_item(c, style);
        accent.set_class(MathClass::Diacritic);
        accent.set_stretch(Stretch::horizontal());

        let base = accent_item(base, accent, below, false, true, style);
        let Some(annotation) = annotation else {
            self.push(base);
            return;
        };

        let annotation_style = if below {
            style.for_subscript()
        } else {
            style.for_superscript()
        };
        let annotation = self.resolve_into_item(annotation, annotation_style);
        let (top, bottom) = if below {
            (None, Some(annotation))
        } else {
            (Some(annotation), None)
        };
        let props = Props::new(style, base.raw_class());
        let scripts = Scripts {
            base,
            top,
            bottom,
            top_left: None,
            bottom_left: None,
            top_right: None,
            bottom_right: None,
        };
        self.push(Item::component(Kind::Scripts(Box::new(scripts)), props));
    }

    /// Resolves the cells of a matrix, vector or cases into a table.
    fn resolve_cells<'c>(
        &mut self,
        rows: impl Iterator<Item = &'c [Content]>,
        align: Align,
        alternating: bool,
        children: &str,
        extras: &TableExtras,
        style: Style,
    ) -> Item {
        let cell_style = style.for_denominator();

        let mut cells: Vec<Vec<Vec<Item>>> = Vec::new();
        for row in rows {
            let mut resolved_row = Vec::with_capacity(row.len());
            for cell in row {
                let start = self.resolve_into_items(cell, cell_style);
                // A cell cannot have lines of its own.
                if self.items[start..]
                    .iter()
                    .any(|raw| matches!(raw, Raw::Linebreak))
                {
                    self.warnings
                        .push(format!("linebreaks are ignored in {children}"));
                }
                resolved_row.push(process_table_cell(self.items.drain(start..), cell_style));
            }
            cells.push(resolved_row);
        }

        // Every row gets the same number of sub-columns in each column.
        let columns = cells.first().map_or(0, Vec::len);
        for c in 0..columns {
            let max = cells
                .iter()
                .map(|row| row[c].len())
                .max()
                .unwrap_or_default();
            for row in &mut cells {
                pad_to(&mut row[c], max, cell_style);
            }
        }

        Item::component(
            Kind::Table {
                cells,
                align,
                alternating,
                // Typst's MathML has no lines and no gaps.
                extras: if self.extensions {
                    extras.clone()
                } else {
                    TableExtras::default()
                },
            },
            Props::new(style, None),
        )
    }

    fn resolve_delimiters(&mut self, cells: Item, delim: Delimiters, style: Style) {
        let mut resolve = |c: Option<char>| {
            c.map(|c| {
                let mut item = self.resolve_symbol_into_item(c, style);
                item.set_stretch(Stretch::vertical());
                item
            })
        };
        let open = resolve(delim.0);
        let close = resolve(delim.1);
        self.push(fenced(open, close, cells, style));
    }

    /// Stretches the delimiters at both ends and wraps the rest between them.
    fn resolve_lr(&mut self, body: &Content, size: Rel, style: Style) {
        // An `lr` directly inside another one is implicit.
        let body = match body {
            Content::Lr { body: inner, size }
                if size.unwrap_or(style.defaults.lr_size).is_one() =>
            {
                inner
            }
            other => other,
        };

        let start = self.resolve_into_items(body, style);

        // Leading and trailing ignorant items stay outside.
        let resolved = &self.items[start..];
        let start_idx = resolved
            .iter()
            .position(|raw| !raw.is_ignorant())
            .unwrap_or(resolved.len());
        let end_idx = resolved
            .iter()
            .rposition(|raw| !raw.is_ignorant())
            .map_or(start_idx, |i| i + 1);
        let inner_range = (start + start_idx)..(start + end_idx);
        let inner_items = &mut self.items[inner_range.clone()];

        let stretch = Stretch::vertical_to(size);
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
                    if let Item::Component(Component {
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
                        if let Item::Component(Component {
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
                        one.set_y_stretch(size);
                    }
                }
                return;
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
        let is_class = |raw: Option<&Raw>, class: MathClass| matches!(raw, Some(Raw::Item(item)) if item.class() == class);
        let opening_exists = is_class(inner.first(), MathClass::Opening);
        let closing_exists = is_class(inner.last(), MathClass::Closing);
        let mut index = 0;
        inner.retain(|raw| {
            let discard = (index == 1 && opening_exists || index + 2 == len && closing_exists)
                && matches!(raw, Raw::Item(Item::Spacing(_, true)));
            index += 1;
            !discard
        });

        let mut open = opening_exists.then(|| inner.remove(0).into_item().unwrap());
        let mut close = closing_exists.then(|| inner.pop().and_then(Raw::into_item).unwrap());

        let insert_pos = start + start_idx;
        match process_group(inner, style, close.is_some(), false, true) {
            GroupResult::Flat(items) => {
                let body = Item::group(items, style);
                self.items
                    .insert(insert_pos, fenced(open, close, body, style).into());
            }
            // Every cell is fenced on its own. The first one gets the
            // opening delimiter and the last one the closing delimiter.
            GroupResult::Multiline(rows) => {
                let row_count = rows.len();
                let mut expanded = Vec::new();
                for (r, row) in rows.into_iter().enumerate() {
                    if r > 0 {
                        expanded.push(Raw::Linebreak);
                    }
                    let column_count = row.len();
                    for (c, cell) in row.into_iter().enumerate() {
                        if c > 0 {
                            expanded.push(Raw::Align);
                        }
                        let is_first = r == 0 && c == 0;
                        let is_last = r + 1 == row_count && c + 1 == column_count;
                        let open = open.take_if(|_| is_first);
                        let close = close.take_if(|_| is_last);
                        expanded.push(fenced(open, close, cell, style).into());
                    }
                }
                self.items.splice(insert_pos..insert_pos, expanded);
            }
        }
    }

    /// Resolves the base of an attachment, merging outer attachments inwards.
    fn resolve_inner_attach(
        &mut self,
        elem: &Attach,
        outer_attachments: &[AttachmentList; 6],
        outer_t_inside_tr: bool,
        style: Style,
    ) -> Item {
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
            self.resolve_inner_attach(base, &attachments, t_inside_tr, style)
        } else {
            self.resolve_into_item(&elem.base, style)
        };

        let [t, b, tl, tr, bl, br] = attachments.map(|list| match list {
            AttachmentList::Node { data, outer: _ } => data.into_inner(),
            AttachmentList::End => None,
        });

        if [&t, &b, &tl, &tr, &bl, &br].iter().all(|a| a.is_none()) {
            return base;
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
        let (b, br) = if limits || br.is_some() {
            (b, br)
        } else {
            (None, b)
        };

        let mut layout = |content: Option<Content>, style: Style| {
            content.map(|content| self.resolve_into_item(&content, style))
        };

        let scripts = Scripts {
            top: layout(t, sup_style),
            bottom: layout(b, sub_style),
            top_left: layout(tl, sup_style),
            bottom_left: layout(bl, sub_style),
            top_right: layout(tr, sup_style),
            bottom_right: layout(br, sub_style),
            base,
        };
        let props = Props::new(style, scripts.base.raw_class());
        Item::component(Kind::Scripts(Box::new(scripts)), props)
    }
}

/// Collects the leaves of content with the styles that apply to them.
fn flatten<'a>(
    content: &'a Content,
    style: Style,
    extensions: bool,
    leaves: &mut Vec<(&'a Content, Style)>,
) {
    match content {
        Content::Seq(children) => {
            for child in children {
                flatten(child, style, extensions, leaves);
            }
        }
        Content::Styled(change, body) => flatten(body, style.with(*change), extensions, leaves),
        // Only the extensions write the color, around the body as a whole.
        Content::Fill(_, body) if !extensions => flatten(body, style, extensions, leaves),
        // Show rules were applied before the content got here.
        // An equation in math is its body, as in Typst.
        Content::Shown(_, body) | Content::Guarded(_, body) | Content::Equation { body, .. } => {
            flatten(body, style, extensions, leaves)
        }
        leaf => leaves.push((leaf, style)),
    }
}

/// Removes spaces at the start and at the end, next to a line break or weak
/// spacing, and after another space.
///
/// Ported from `typst-realize/src/spaces.rs`.
fn collapse_spaces(leaves: Vec<(&Content, Style)>) -> Vec<(&Content, Style)> {
    #[derive(PartialEq)]
    enum State {
        /// Removes a space on either side.
        Destructive,
        /// Lets a space after it stay.
        Supportive,
        Space,
    }

    let mut kept = Vec::with_capacity(leaves.len());
    let mut state = State::Destructive;
    let mut previous_space = 0;
    for (leaf, style) in leaves {
        match leaf {
            // Spacing that is not weak and tags are invisible to spaces.
            Content::H { weak: false, .. } | Content::Tag => {}
            Content::H { weak: true, .. } | Content::Linebreak => {
                if state == State::Space {
                    kept.remove(previous_space);
                }
                state = State::Destructive;
            }
            Content::Space => {
                if state != State::Supportive {
                    continue;
                }
                previous_space = kept.len();
                state = State::Space;
            }
            _ => state = State::Supportive,
        }
        kept.push((leaf, style));
    }
    if state == State::Space {
        kept.remove(previous_space);
    }
    kept
}

/// The line of an `overline` and of an `underline`, as a border. An accent
/// that stretches is placed too high by WebKit.
const OVERLINE_CSS: &str = "border-top: 0.05em solid; padding-top: 0.1em";
const UNDERLINE_CSS: &str = "border-bottom: 0.05em solid; padding-bottom: 0.1em";

/// A line from corner to corner as a CSS background: rising to the right,
/// falling when inverted, both for a cross. The padding lets the line go
/// past the body, and the margin takes the room back.
fn cancel_css(inverted: bool, cross: bool) -> String {
    let line = |direction: &str| {
        format!(
            "linear-gradient(to {direction}, transparent calc(50% - 0.03em), \
             currentColor calc(50% - 0.03em), currentColor calc(50% + 0.03em), \
             transparent calc(50% + 0.03em))"
        )
    };
    let (rising, falling) = (line("bottom right"), line("top right"));
    format!(
        "padding: 0.15em 0.1em; margin: -0.15em -0.1em; background: {}",
        match (cross, inverted) {
            (true, _) => format!("{rising}, {falling}"),
            (false, true) => falling,
            (false, false) => rising,
        }
    )
}

fn fenced(open: Option<Item>, close: Option<Item>, body: Item, style: Style) -> Item {
    Item::component(
        Kind::Fenced {
            open: open.map(Box::new),
            close: close.map(Box::new),
            body: Box::new(body),
        },
        Props::new(style, None),
    )
}

fn accent_item(
    base: Item,
    accent: Item,
    below: bool,
    dotless: bool,
    spreads: bool,
    style: Style,
) -> Item {
    let props = Props::new(style, base.raw_class());
    let accent = Accent {
        base,
        accent,
        below,
        dotless,
        spreads,
    };
    Item::component(Kind::Accent(Box::new(accent)), props)
}

/// Whether a character has the Unicode property Default_Ignorable_Code_Point,
/// like a zero-width space or a variation selector. Such characters are
/// never shown on their own.
fn is_default_ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fff8}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

/// Whether an accent goes below its base: the spreading ones that do, and
/// combining marks whose canonical combining class is "below".
fn is_bottom_accent(c: char) -> bool {
    const BELOW: u8 = 220;
    matches!(c, '⏟' | '⎵' | '⏝' | '⏡') || canonical_combining_class(c) == BELOW
}

/// A stack-allocated linked list used to merge nested attachments.
///
/// `attach(attach(attach(a, t: 1), b: 2), t: 3, b: 4)` has to become
/// `attach(attach(a, t: 1, b: 2), t: 3, b: 4)`. Looking only at adjacent
/// levels would separate `t: 3` from `b: 4`, so every level needs the whole
/// list of outer attachments.
enum AttachmentList<'a> {
    Node {
        data: Cell<Option<Content>>,
        outer: &'a AttachmentList<'a>,
    },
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
        AttachmentList::Node {
            data: Cell::new(data),
            outer,
        }
    }

    fn unmerge(mut self: &Self, content: Content) {
        let mut data = Some(content);
        while data.is_some()
            && let AttachmentList::Node {
                data: outer_data,
                outer,
            } = self
        {
            data = outer_data.replace(data);
            self = outer;
        }
        assert!(data.is_none(), "only called after merging inward");
    }
}
