//! Writes the math IR as MathML Core.
//!
//! Ported from `typst-html/src/mathml.rs` (Typst 0.15.1, Apache-2.0).

use std::borrow::Cow;
use typst_assets::mathml::{
    Form, OperatorInfo, Properties, is_fence, is_separator, is_stretch_axis_inline,
    will_auto_transform,
};
use unicode_math_class::MathClass;

use crate::content::TableExtras;
use crate::ir::{
    Accent, Align, Component, Glyph, Item, Kind, MathSize, Props, Rel, Scripts, Stretch,
};

const SPACE_WIDTH: f64 = 4.0 / 18.0;
const PRIME_CHAR: char = '′';

/// Writes the `<math>` element for a resolved equation, with its number at
/// the end of the line when it has one.
pub fn write_equation(item: &Item, block: bool, number: Option<&str>) -> (String, Vec<String>) {
    let mut ctx = Context {
        nodes: Vec::new(),
        embellishment: None,
        css: CssContext::new(block),
        warnings: Vec::new(),
    };
    let mut math = Element::new("math");
    if block {
        math.attr("display", "block");
    }
    math.children = ctx.handle_into_nodes(item);
    if let Some(number) = number {
        math.children = vec![numbered(std::mem::take(&mut math.children), number)];
    }

    let math = math.pack();
    let mut flow = TextFlow {
        before: false,
        after: math.count_text(),
    };
    let mut out = String::new();
    math.write(&mut flow, &mut out);
    (out, ctx.warnings)
}

/// Where the writer is in the text of the equation.
struct TextFlow {
    /// Whether text was written before.
    before: bool,
    /// How many pieces of text are still to come.
    after: usize,
}

/// Writes text. Whitespace that HTML would collapse goes into a span that
/// keeps it, as in Typst's output: tabs, several spaces in a row, and a
/// single space that has no text on one side of it.
fn write_text(text: &str, flow: &mut TextFlow, out: &mut String) {
    if text.is_empty() {
        return;
    }
    flow.after -= 1;

    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !matches!(chars[i], ' ' | '\t') {
            let mut buffer = [0; 4];
            escape(chars[i].encode_utf8(&mut buffer), false, out);
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && matches!(chars[i], ' ' | '\t') {
            i += 1;
        }
        let run = &chars[start..i];
        let exposed = (start == 0 && !flow.before) || (i == chars.len() && flow.after == 0);
        if run.len() == 1 && run[0] == ' ' && !exposed {
            out.push(' ');
            continue;
        }
        out.push_str("<span style=\"white-space: pre-wrap\">");
        for c in run {
            out.push_str(if *c == ' ' { "&#x20;" } else { "&#x9;" });
        }
        out.push_str("</span>");
    }
    flow.before = true;
}

/// A MathML element or a run of text.
enum Node {
    Element(Element),
    Text(String),
    /// HTML that is already written, for the inside of an `mtext`.
    Raw(String),
    /// A tag: nothing is written, but it is a node of its group.
    Tag,
}

struct Element {
    tag: &'static str,
    attrs: Vec<(Cow<'static, str>, String)>,
    /// The `style` attribute, which is replaced as a whole.
    style: Option<String>,
    /// A CSS declaration of the element's own, which stays when the style
    /// is replaced.
    decoration: Option<String>,
    children: Vec<Node>,
}

impl Node {
    fn write(&self, flow: &mut TextFlow, out: &mut String) {
        match self {
            Self::Text(text) => write_text(text, flow, out),
            Self::Raw(html) => {
                flow.after -= 1;
                flow.before = true;
                out.push_str(html);
            }
            Self::Element(element) => element.write(flow, out),
            Self::Tag => {}
        }
    }

    /// The number of pieces of text that are not empty.
    fn count_text(&self) -> usize {
        match self {
            Self::Text(text) => usize::from(!text.is_empty()),
            Self::Raw(_) => 1,
            Self::Element(element) => element.children.iter().map(Node::count_text).sum(),
            Self::Tag => 0,
        }
    }
}

impl Element {
    fn new(tag: &'static str) -> Self {
        Self {
            tag,
            attrs: Vec::new(),
            style: None,
            decoration: None,
            children: Vec::new(),
        }
    }

    fn attr(&mut self, name: &'static str, value: impl Into<String>) {
        self.attrs.push((Cow::Borrowed(name), value.into()));
    }

    fn with_attr(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.attr(name, value);
        self
    }

    fn with_optional_attr(mut self, name: &'static str, value: Option<String>) -> Self {
        if let Some(value) = value {
            self.attr(name, value);
        }
        self
    }

    fn with_children(mut self, children: Vec<Node>) -> Self {
        self.children = children;
        self
    }

    fn with_text(mut self, text: &str) -> Self {
        self.children = vec![Node::Text(text.into())];
        self
    }

    fn pack(self) -> Node {
        Node::Element(self)
    }

    fn write(&self, flow: &mut TextFlow, out: &mut String) {
        out.push('<');
        out.push_str(self.tag);
        for (name, value) in &self.attrs {
            out.push(' ');
            out.push_str(name);
            // An empty value is written as the name alone, as Typst does.
            if !value.is_empty() {
                out.push_str("=\"");
                escape(value, true, out);
                out.push('"');
            }
        }
        let declarations: Vec<&str> = [&self.decoration, &self.style]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        if !declarations.is_empty() {
            out.push_str(" style=\"");
            escape(&declarations.join("; "), true, out);
            out.push('"');
        }
        // Only the elements that never have content are self-closing.
        if matches!(self.tag, "mspace" | "mprescripts") {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for child in &self.children {
            child.write(flow, out);
        }
        out.push_str("</");
        out.push_str(self.tag);
        out.push('>');
    }
}

/// Escapes text, and quotes as well inside an attribute value.
fn escape(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' if !attribute => out.push_str("&lt;"),
            '"' if attribute => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

/// Collapses nodes into one, wrapping several in an `mrow`.
fn into_node(mut nodes: Vec<Node>) -> Node {
    if nodes.len() == 1 {
        nodes.pop().unwrap()
    } else {
        Element::new("mrow").with_children(nodes).pack()
    }
}

/// Formats a number with at most `precision` decimals.
fn css_number(value: f64, precision: i32) -> String {
    let factor = 10f64.powi(precision);
    let rounded = (value * factor).round() / factor;
    format!("{rounded}")
}

/// Formats a length in em the way Typst writes CSS lengths.
fn css_em(value: f64) -> String {
    format!("{}em", css_number(value, 4))
}

/// Formats a relative size as a CSS length, a percentage or a sum of both.
pub(crate) fn css_rel(size: Rel) -> String {
    let parts = [
        (size.ratio * 100.0, 2, "%"),
        (size.em, 4, "em"),
        (size.pt, 4, "pt"),
    ];
    let mut out = String::new();
    let mut count = 0;
    for (value, precision, unit) in parts {
        if value == 0.0 {
            continue;
        }
        if count == 0 {
            out.push_str(&css_number(value, precision));
        } else if value < 0.0 {
            out.push_str(" - ");
            out.push_str(&css_number(-value, precision));
        } else {
            out.push_str(" + ");
            out.push_str(&css_number(value, precision));
        }
        out.push_str(unit);
        count += 1;
    }
    match count {
        0 => "0".into(),
        1 => out,
        _ => format!("calc({out})"),
    }
}

/// Where an item sits among its siblings, which decides the default form of
/// an operator.
#[derive(Copy, Clone)]
enum NodePosition {
    Start,
    Middle,
    End,
    /// A lone item, with an optional explicit form.
    Only(Option<Form>),
}

impl NodePosition {
    fn form(self) -> Form {
        match self {
            Self::Start => Form::Prefix,
            Self::Middle => Form::Infix,
            Self::End => Form::Postfix,
            Self::Only(form) => form.unwrap_or(Form::Infix),
        }
    }
}

/// Spacing and position of an embellished operator, handed down to its core
/// `mo`.
struct Embellishment {
    lspace: Option<f64>,
    rspace: Option<f64>,
    position: NodePosition,
    limits: bool,
}

#[derive(Copy, Clone, PartialEq)]
enum MathShift {
    Normal,
    Compact,
}

#[derive(Copy, Clone, PartialEq)]
enum MathStyle {
    Normal,
    Compact,
}

/// The MathML Core CSS properties in effect, so that children only write the
/// attributes that differ from what the browser applies on its own.
#[derive(Copy, Clone, PartialEq)]
struct CssContext {
    math_style: MathStyle,
    math_shift: MathShift,
    math_depth: u32,
}

impl CssContext {
    fn new(block: bool) -> Self {
        Self {
            math_style: if block {
                MathStyle::Normal
            } else {
                MathStyle::Compact
            },
            math_shift: MathShift::Normal,
            math_depth: 0,
        }
    }

    fn depth_auto_add(self) -> Self {
        let add = u32::from(self.math_style == MathStyle::Compact);
        Self {
            math_depth: self.math_depth + add,
            ..self
        }
    }

    fn depth_add(self, n: u32) -> Self {
        Self {
            math_depth: self.math_depth + n,
            ..self
        }
    }

    fn style_compact(self) -> Self {
        Self {
            math_style: MathStyle::Compact,
            ..self
        }
    }

    fn shift_compact(self) -> Self {
        Self {
            math_shift: MathShift::Compact,
            ..self
        }
    }

    fn from(size: MathSize, cramped: bool) -> Self {
        let math_shift = if cramped {
            MathShift::Compact
        } else {
            MathShift::Normal
        };
        let (math_style, math_depth) = match size {
            MathSize::Display => (MathStyle::Normal, 0),
            MathSize::Text => (MathStyle::Compact, 0),
            MathSize::Script => (MathStyle::Compact, 1),
            MathSize::ScriptScript => (MathStyle::Compact, 2),
        };
        Self {
            math_style,
            math_shift,
            math_depth,
        }
    }
}

struct Context {
    nodes: Vec<Node>,
    embellishment: Option<Embellishment>,
    css: CssContext,
    warnings: Vec<String>,
}

impl Context {
    fn push(&mut self, node: Node) {
        self.nodes.push(node);
    }

    fn with_css<T>(&mut self, css: CssContext, f: impl FnOnce(&mut Self) -> T) -> T {
        let previous = std::mem::replace(&mut self.css, css);
        let result = f(self);
        self.css = previous;
        result
    }

    /// Handles an item and returns its nodes. `only` is the operator form to
    /// prefer if the item turns out to be alone.
    fn handle_into_nodes_with_only_form(&mut self, item: &Item, only: Option<Form>) -> Vec<Node> {
        let previous = std::mem::take(&mut self.nodes);
        self.handle_into_self(item, only);
        std::mem::replace(&mut self.nodes, previous)
    }

    fn handle_into_nodes(&mut self, item: &Item) -> Vec<Node> {
        self.handle_into_nodes_with_only_form(item, None)
    }

    fn handle_into_node(&mut self, item: &Item) -> Node {
        into_node(self.handle_into_nodes(item))
    }

    fn handle_into_node_with_only_form(&mut self, item: &Item, only: Form) -> Node {
        into_node(self.handle_into_nodes_with_only_form(item, Some(only)))
    }

    /// Handles an item as a lone child and removes the form and spacing from
    /// a bare `mo`, which would be ignored there anyway.
    fn handle_into_node_lone(&mut self, item: &Item) -> Node {
        strip_inert_mo_attrs(self.handle_into_node_with_only_form(item, Form::Postfix))
    }

    fn handle_into_self(&mut self, item: &Item, only: Option<Form>) {
        let items = item.as_slice();
        let len = items.len();
        for (i, item) in items.iter().enumerate() {
            let position = if len == 1 {
                NodePosition::Only(only)
            } else if i == 0 {
                NodePosition::Start
            } else if i == len - 1 {
                NodePosition::End
            } else {
                NodePosition::Middle
            };
            handle_item(item, self, position);
        }
    }
}

fn mspace(width: String) -> Element {
    Element::new("mspace").with_attr("width", width)
}

fn handle_item(item: &Item, ctx: &mut Context, position: NodePosition) {
    let comp = match item {
        Item::Component(comp) => comp,
        Item::Spacing(amount, _) => {
            ctx.push(mspace(css_rel(*amount)).pack());
            return;
        }
        Item::Space => {
            ctx.push(mspace(css_em(SPACE_WIDTH)).pack());
            return;
        }
        Item::Tag => {
            ctx.push(Node::Tag);
            return;
        }
    };

    if let Kind::Absent(name) = comp.kind {
        ctx.warnings
            .push(format!("{name} was ignored during HTML export"));
        // Typst keeps the element as a node, which counts when nodes are
        // grouped, and writes nothing for it.
        ctx.push(Node::Tag);
        return;
    }

    let props = &comp.props;
    let embellished = is_embellished_operator(item);

    let target = CssContext::from(props.size, props.cramped);
    // The tracked depth is clamped at 2, the deepest level that exists.
    let scriptlevel =
        (target.math_depth != ctx.css.math_depth.min(2)).then(|| target.math_depth.to_string());
    let displaystyle = (target.math_style != ctx.css.math_style)
        .then(|| (target.math_style == MathStyle::Normal).to_string());
    let math_shift = (target.math_shift != ctx.css.math_shift).then(|| {
        match target.math_shift {
            MathShift::Normal => "math-shift: normal",
            MathShift::Compact => "math-shift: compact",
        }
        .to_string()
    });

    // Explicit left spacing, unless it becomes an attribute of an `mo`.
    if !embellished
        && let Some(lspace) = props.lspace
        && !props.align_form_infix
        && lspace != 0.0
    {
        ctx.push(
            mspace(format!("{lspace}em"))
                .with_optional_attr("scriptlevel", scriptlevel.clone())
                .pack(),
        );
    }

    // An embellished operator that is not itself an `mo` hands its spacing
    // and position to its core operator.
    if embellished
        && !matches!(comp.kind, Kind::Glyph(_) | Kind::Text(_))
        && ctx.embellishment.is_none()
        && !props.align_form_infix
    {
        ctx.embellishment = Some(Embellishment {
            lspace: props.lspace,
            rspace: props.rspace,
            position,
            limits: has_limits(item),
        });
    }

    let css = if target != ctx.css { target } else { ctx.css };
    let node = ctx.with_css(css, |ctx| match &comp.kind {
        Kind::Glyph(glyph) => handle_glyph(glyph, ctx, props, position),
        Kind::Radical { radicand, index } => handle_radical(radicand, index.as_deref(), ctx),
        Kind::Scripts(scripts) => handle_scripts(scripts, ctx),
        Kind::Accent(accent) => handle_accent(accent, ctx),
        Kind::Multiline(rows) => handle_multiline(rows, ctx),
        Kind::Table {
            cells,
            align,
            alternating,
            extras,
        } => handle_table(cells, *align, *alternating, extras, ctx),
        Kind::Raw(html) => Element::new("mtext")
            .with_children(vec![Node::Raw(html.clone())])
            .pack(),
        Kind::Colored(color, body) => Element::new("mrow")
            .with_children(ctx.handle_into_nodes(body))
            .with_attr("mathcolor", color.clone())
            .pack(),
        Kind::Decorated(css, body) => {
            let mut row = Element::new("mrow").with_children(ctx.handle_into_nodes(body));
            row.decoration = Some(css.clone());
            row.pack()
        }
        Kind::Skewed {
            numerator,
            denominator,
        } => handle_skewed(numerator, denominator, ctx),
        Kind::Ignored(base, name) => {
            ctx.warnings
                .push(format!("{name} was ignored during MathML export"));
            ctx.handle_into_node(base)
        }
        Kind::Primes(count) => {
            let text: String = std::iter::repeat_n(PRIME_CHAR, *count).collect();
            make_mo(
                &text,
                ctx,
                props,
                position,
                Some(Form::Postfix),
                Flags::NONE,
                None,
            )
        }
        Kind::Fraction {
            numerator,
            denominator,
            line,
        } => handle_fraction(numerator, denominator, *line, ctx),
        Kind::Text(text) if props.class() == MathClass::Large => make_mo(
            text,
            ctx,
            props,
            position,
            Some(Form::Prefix),
            Flags::NONE,
            None,
        ),
        Kind::Text(text) => Element::new("mtext").with_text(text).pack(),
        Kind::Number(text) => Element::new("mn").with_text(text).pack(),
        Kind::Fenced { open, close, body } => {
            handle_fenced(open.as_deref(), close.as_deref(), body, ctx)
        }
        Kind::Group(_) => ctx.handle_into_node(item),
        Kind::Mathml {
            tag,
            attrs,
            body,
            css,
        } => {
            let children = body
                .as_deref()
                .map(|body| ctx.handle_into_nodes(body))
                .unwrap_or_default();
            let mut element = Element::new(tag).with_children(children);
            element.attrs = attrs
                .iter()
                .map(|(name, value)| (Cow::Owned(name.clone()), value.clone()))
                .collect();
            element.decoration = css.clone();
            element.pack()
        }
        Kind::Absent(_) => unreachable!("returned above"),
    });

    // The node can be the element of an inner item, when this item has no
    // element of its own. Its style is replaced then, like Typst does.
    let node = match node {
        Node::Element(element) => {
            let mut element = element
                .with_optional_attr("scriptlevel", scriptlevel.clone())
                .with_optional_attr("displaystyle", displaystyle);
            element.style = math_shift;
            element.pack()
        }
        text => text,
    };
    ctx.push(node);

    // Explicit right spacing, unless it becomes an attribute of an `mo`.
    if !embellished
        && let Some(rspace) = props.rspace
        && rspace != 0.0
    {
        ctx.push(
            mspace(format!("{rspace}em"))
                .with_optional_attr("scriptlevel", scriptlevel)
                .pack(),
        );
    }
}

fn handle_fraction(numerator: &Item, denominator: &Item, line: bool, ctx: &mut Context) -> Node {
    let num = ctx.with_css(ctx.css.depth_auto_add().style_compact(), |ctx| {
        ctx.handle_into_node(numerator)
    });
    let denom = ctx.with_css(
        ctx.css.depth_auto_add().style_compact().shift_compact(),
        |ctx| ctx.handle_into_node(denominator),
    );
    Element::new("mfrac")
        .with_children(vec![num, denom])
        .with_optional_attr("linethickness", (!line).then(|| "0".into()))
        .pack()
}

fn handle_radical(radicand: &Item, index: Option<&Item>, ctx: &mut Context) -> Node {
    let radicand = ctx.with_css(ctx.css.shift_compact(), |ctx| {
        ctx.handle_into_nodes(radicand)
    });
    let index = index.map(|index| {
        ctx.with_css(
            ctx.css.depth_add(2).style_compact().shift_compact(),
            |ctx| ctx.handle_into_node(index),
        )
    });
    match index {
        Some(index) => Element::new("mroot")
            .with_children(vec![into_node(radicand), index])
            .pack(),
        None => Element::new("msqrt").with_children(radicand).pack(),
    }
}

/// The flags of an `mo` as the IR sees them.
#[derive(Copy, Clone)]
struct Flags {
    fence: bool,
    separator: bool,
    largeop: bool,
}

impl Flags {
    const NONE: Self = Self {
        fence: false,
        separator: false,
        largeop: false,
    };
}

fn handle_glyph(glyph: &Glyph, ctx: &mut Context, props: &Props, position: NodePosition) -> Node {
    let text = &glyph.text;

    // Primes and the factorial sign have class Normal but are postfix
    // operators, unless the class was set to something else.
    if props.class() == MathClass::Normal && (is_prime(text) || text == "!") {
        return make_mo(
            text,
            ctx,
            props,
            position,
            Some(Form::Postfix),
            Flags::NONE,
            None,
        );
    }

    let mut form = None;
    let mut flags = Flags::NONE;
    match props.class() {
        MathClass::Normal
        | MathClass::Alphabetic
        | MathClass::Special
        | MathClass::GlyphPart
        | MathClass::Space => {
            let mathvariant = will_auto_transform(text).then(|| "normal".to_string());
            return Element::new("mi")
                .with_text(text)
                .with_optional_attr("mathvariant", mathvariant)
                .pack();
        }
        MathClass::Diacritic => form = Some(Form::Postfix),
        MathClass::Binary | MathClass::Relation => form = Some(Form::Infix),
        MathClass::Vary | MathClass::Unary => form = Some(Form::Prefix),
        MathClass::Punctuation => flags.separator = true,
        MathClass::Fence => flags.fence = true,
        MathClass::Large => {
            flags.largeop = glyph.class == MathClass::Large;
            form = Some(Form::Prefix);
        }
        MathClass::Opening => {
            flags.fence = true;
            form = Some(Form::Prefix);
        }
        MathClass::Closing => {
            flags.fence = true;
            form = Some(Form::Postfix);
        }
    }

    make_mo(text, ctx, props, position, form, flags, Some(glyph.stretch))
}

/// An equation in the middle cell of a row as wide as the line, with its
/// number in the last cell and the same number, invisible, in the first, so
/// that the equation stays in the middle. The middle cell takes the style of
/// the equation back from Typst's stylesheet, which makes cells compact.
fn numbered(mut equation: Vec<Node>, number: &str) -> Node {
    // The space between the rows of a multi-line equation comes from a rule
    // for a table right in the `math` element. This one is one level deeper.
    if let [Node::Element(table)] = equation.as_mut_slice()
        && table.tag == "mtable"
        && table
            .attrs
            .iter()
            .any(|(name, value)| *name == "class" && value.starts_with("multiline-equation"))
    {
        let rows = table.children.len();
        for row in table.children.iter_mut().take(rows.saturating_sub(1)) {
            if let Node::Element(row) = row {
                for cell in &mut row.children {
                    if let Node::Element(cell) = cell {
                        cell.decoration = Some("padding-bottom: 0.5em".into());
                    }
                }
            }
        }
    }
    let text = || Element::new("mtext").with_text(number).pack();
    let cell = |css: &str, children: Vec<Node>| {
        let mut cell = Element::new("mtd").with_children(children);
        cell.decoration = Some(css.into());
        cell.pack()
    };
    let row = Element::new("mtr").with_children(vec![
        cell(
            "padding: 0; text-align: left; justify-items: start",
            vec![Element::new("mphantom").with_children(vec![text()]).pack()],
        ),
        cell(
            "padding: 0; width: 100%; math-depth: inherit; math-style: inherit; math-shift: inherit",
            equation,
        ),
        cell("padding: 0; text-align: right; justify-items: end", vec![text()]),
    ]);
    let mut table = Element::new("mtable").with_children(vec![row.pack()]);
    table.decoration = Some("width: 100%".into());
    table.pack()
}

fn handle_multiline(rows: &[Vec<Item>], ctx: &mut Context) -> Node {
    let mut row_nodes = Vec::with_capacity(rows.len());
    for row in rows {
        let mut cells = Vec::with_capacity(row.len());
        for cell in row {
            cells.push(
                Element::new("mtd")
                    .with_children(ctx.handle_into_nodes(cell))
                    .pack(),
            );
        }
        row_nodes.push(Element::new("mtr").with_children(cells).pack());
    }

    let mut class = String::from("multiline-equation");
    if rows.first().is_some_and(|row| row.len() > 1) {
        class.push_str(" aligned");
    }
    Element::new("mtable")
        .with_attr("class", class)
        .with_children(row_nodes)
        .pack()
}

/// A fraction on one line: the numerator raised before a fraction slash
/// and the denominator lowered after it.
fn handle_skewed(numerator: &Item, denominator: &Item, ctx: &mut Context) -> Node {
    let sup_css = ctx.css.depth_add(1).style_compact();
    let sub_css = sup_css.shift_compact();
    let numerator = ctx.with_css(sup_css, |ctx| ctx.handle_into_node_lone(numerator));
    let denominator = ctx.with_css(sub_css, |ctx| ctx.handle_into_node_lone(denominator));
    let script = |tag, script| {
        Element::new(tag)
            .with_children(vec![Element::new("mrow").pack(), script])
            .pack()
    };
    let slash = Element::new("mo")
        .with_text("\u{2044}")
        .with_attr("lspace", "0")
        .with_attr("rspace", "0")
        .pack();
    Element::new("mrow")
        .with_children(vec![
            script("msup", numerator),
            slash,
            script("msub", denominator),
        ])
        .pack()
}

/// The thickness and kind of the lines of an `augment`.
const TABLE_LINE: &str = "0.05em solid";

/// The CSS of a cell for the lines and gaps of its table. `first` and
/// `last` say whether the cell is at the start and the end of its column,
/// which several cells share when the column has alignment points.
fn table_cell_css(
    extras: &TableExtras,
    (row, rows): (usize, usize),
    (column, columns): (usize, usize),
    (first, last): (bool, bool),
) -> Option<String> {
    // A line at offset `n` comes after the first `n` rows or columns, and
    // a negative offset counts from the end.
    let at = |lines: &[i64], offset: usize, count: usize| {
        lines.iter().any(|&line| {
            let line = if line < 0 { count as i64 + line } else { line };
            line == offset as i64
        })
    };
    let mut css = Vec::new();
    if row == 0 && at(&extras.hlines, 0, rows) {
        css.push(format!("border-top: {TABLE_LINE}"));
    }
    if at(&extras.hlines, row + 1, rows) {
        css.push(format!("border-bottom: {TABLE_LINE}"));
    }
    if column == 0 && first && at(&extras.vlines, 0, columns) {
        css.push(format!("border-left: {TABLE_LINE}"));
    }
    if last && at(&extras.vlines, column + 1, columns) {
        css.push(format!("border-right: {TABLE_LINE}"));
    }
    // Half of a gap on each side that faces another cell.
    if let Some(gap) = extras.row_gap {
        let half = css_rel(gap.map(|part| part / 2.0));
        if row > 0 {
            css.push(format!("padding-top: {half}"));
        }
        if row + 1 < rows {
            css.push(format!("padding-bottom: {half}"));
        }
    }
    if let Some(gap) = extras.column_gap {
        let half = css_rel(gap.map(|part| part / 2.0));
        if column > 0 && first {
            css.push(format!("padding-left: {half}"));
        }
        if column + 1 < columns && last {
            css.push(format!("padding-right: {half}"));
        }
    }
    (!css.is_empty()).then(|| css.join("; "))
}

fn handle_table(
    cells: &[Vec<Vec<Item>>],
    align: Align,
    alternating: bool,
    extras: &TableExtras,
    ctx: &mut Context,
) -> Node {
    let (columns, has_sub_columns) = cells.first().map_or((0, false), |row| {
        (row.len(), row.iter().any(|cell| cell.len() > 1))
    });

    let css = ctx.css.depth_auto_add().style_compact().shift_compact();
    let mut row_nodes = Vec::with_capacity(cells.len());
    for (r, row) in cells.iter().enumerate() {
        let mut nodes = Vec::new();
        for (c, cell) in row.iter().enumerate() {
            for (i, sub_column) in cell.iter().enumerate() {
                let body = ctx.with_css(css, |ctx| ctx.handle_into_nodes(sub_column));
                let class = table_cell_class(i, cell.len(), columns, alternating);
                let mut cell_element = Element::new("mtd")
                    .with_children(body)
                    .with_optional_attr("class", class);
                cell_element.style = table_cell_css(
                    extras,
                    (r, cells.len()),
                    (c, columns),
                    (i == 0, i + 1 == cell.len()),
                );
                nodes.push(cell_element.pack());
            }
        }
        row_nodes.push(Element::new("mtr").with_children(nodes).pack());
    }

    let class = match (alternating, align) {
        (false, _) if columns == 1 => Some("cases"),
        (true, _) if columns == 1 && has_sub_columns => Some("aligned"),
        (_, Align::Start) => Some("left-align"),
        (_, Align::End) => Some("right-align"),
        (_, Align::Center) => None,
    };
    Element::new("mtable")
        .with_children(row_nodes)
        .with_optional_attr("class", class.map(String::from))
        .pack()
}

/// The class of a cell that is one of several sub-columns.
fn table_cell_class(
    index: usize,
    count: usize,
    columns: usize,
    alternating: bool,
) -> Option<String> {
    if count <= 1 || columns <= 1 || !alternating {
        return None;
    }
    let align = if index.is_multiple_of(2) {
        "right-align"
    } else {
        "left-align"
    };
    let flush = if index == 0 {
        "right-flush"
    } else if index + 1 == count {
        "left-flush"
    } else {
        "flushed"
    };
    Some(format!("{align} {flush}"))
}

fn handle_accent(accent: &Accent, ctx: &mut Context) -> Node {
    let below = accent.below;
    let (tag, attr, css) = if below {
        ("munder", "accentunder", ctx.css)
    } else {
        ("mover", "accent", ctx.css.shift_compact())
    };
    let base = ctx.with_css(css, |ctx| ctx.handle_into_node(&accent.base));

    // The stylesheet removes the dot of i and j under an accent; this class
    // turns that off.
    let dotted = (!accent.spreads && !below && !accent.dotless).then(|| "dotted".to_string());
    let accent = ctx.handle_into_node_lone(&accent.accent);

    Element::new(tag)
        .with_children(vec![base, accent])
        .with_attr(attr, "true")
        .with_optional_attr("class", dotted)
        .pack()
}

fn handle_scripts(scripts: &Scripts, ctx: &mut Context) -> Node {
    let mut base = ctx.handle_into_node(&scripts.base);

    let sup_css = ctx.css.depth_add(1).style_compact();
    let sub_css = sup_css.shift_compact();

    let mut handle = |item: &Option<Item>, css: CssContext| {
        item.as_ref()
            .map(|item| ctx.with_css(css, |ctx| ctx.handle_into_node_lone(item)))
    };

    let t = handle(&scripts.top, sup_css);
    let tr = handle(&scripts.top_right, sup_css);
    let tl = handle(&scripts.top_left, sup_css);
    let b = handle(&scripts.bottom, sub_css);
    let br = handle(&scripts.bottom_right, sub_css);
    let bl = handle(&scripts.bottom_left, sub_css);

    let corners = match (tl, tr, bl, br) {
        (None, None, None, None) => None,
        (None, None, None, Some(br)) => Some(("msub", vec![br])),
        (None, Some(tr), None, None) => Some(("msup", vec![tr])),
        (None, Some(tr), None, Some(br)) => Some(("msubsup", vec![br, tr])),
        (tl, tr, bl, br) => {
            let unwrap = |node: Option<Node>| node.unwrap_or(Element::new("mrow").pack());
            Some((
                "mmultiscripts",
                vec![
                    unwrap(br),
                    unwrap(tr),
                    Element::new("mprescripts").pack(),
                    unwrap(bl),
                    unwrap(tl),
                ],
            ))
        }
    };
    if let Some((tag, others)) = corners {
        let mut children = vec![base];
        children.extend(others);
        base = Element::new(tag).with_children(children).pack();
    }

    let limits = match (t, b) {
        (None, None) => None,
        (Some(t), None) => Some(("mover", vec![t])),
        (None, Some(b)) => Some(("munder", vec![b])),
        (Some(t), Some(b)) => Some(("munderover", vec![b, t])),
    };
    if let Some((tag, others)) = limits {
        let mut children = vec![base];
        children.extend(others);
        base = Element::new(tag).with_children(children).pack();
    }

    base
}

fn handle_fenced(
    open: Option<&Item>,
    close: Option<&Item>,
    body: &Item,
    ctx: &mut Context,
) -> Node {
    let mut children = Vec::new();
    if let Some(open) = open {
        children.push(ctx.handle_into_node_with_only_form(open, Form::Prefix));
    }
    children.push(ctx.handle_into_node(body));
    if let Some(close) = close {
        children.push(ctx.handle_into_node_with_only_form(close, Form::Postfix));
    }

    // Always an `mrow`: browsers do not insert the inferred one everywhere
    // the specification says they should.
    Element::new("mrow").with_children(children).pack()
}

fn make_mo(
    text: &str,
    ctx: &mut Context,
    props: &Props,
    position: NodePosition,
    mut form: Option<Form>,
    flags: Flags,
    stretch: Option<Stretch>,
) -> Node {
    // The core of an embellished operator takes the spacing and position
    // stored in the context.
    let (mut lspace, rspace, position, limits) = ctx
        .embellishment
        .take()
        .map(|e| (e.lspace, e.rspace, e.position, e.limits))
        .unwrap_or((props.lspace, props.rspace, position, false));

    if props.align_form_infix {
        form = Some(Form::Infix);
        lspace = rspace;
    }

    let initial_form = position.form();
    let info = operator_info(
        text,
        form.unwrap_or(initial_form),
        form.filter(|f| *f != initial_form).is_some(),
    );

    // Browsers put spacing around a fraction slash, so it is always written.
    let force_space = text == "/" && form.unwrap_or(initial_form) == Form::Infix;

    let form = form.filter(|f| *f != initial_form).map(|f| {
        match f {
            Form::Prefix => "prefix",
            Form::Infix => "infix",
            Form::Postfix => "postfix",
        }
        .to_string()
    });

    let lspace = lspace.unwrap_or(0.0);
    let lspace = (force_space || lspace != info.lspace).then(|| format!("{lspace}em"));
    let rspace = rspace.unwrap_or(0.0);
    let rspace = (force_space || rspace != info.rspace).then(|| format!("{rspace}em"));

    let fence = (flags.fence != is_fence(text)).then(|| flags.fence.to_string());
    let separator = (flags.separator != is_separator(text)).then(|| flags.separator.to_string());
    let largeop = (flags.largeop != info.properties.contains(Properties::LARGEOP))
        .then(|| flags.largeop.to_string());

    // In compact style the browser moves limits to the corners, which has to
    // be turned off when they are limits on purpose.
    let movablelimits = (limits
        && ctx.css.math_style == MathStyle::Compact
        && info.properties.contains(Properties::MOVABLELIMITS))
    .then(|| "false".to_string());

    let mut chars = text.chars();
    let inline_axis = matches!(
        (chars.next(), chars.next()),
        (Some(c), None) if is_stretch_axis_inline(c)
    );
    let explicit = stretch.is_some_and(|stretch| {
        if inline_axis {
            stretch.is_explicit_x()
        } else {
            stretch.is_explicit_y()
        }
    });
    let stretchy =
        (explicit != info.properties.contains(Properties::STRETCHY)).then(|| explicit.to_string());
    let symmetric = (explicit && !inline_axis && !info.properties.contains(Properties::SYMMETRIC))
        .then(|| "true".to_string());
    let minsize = stretch
        .filter(|_| explicit)
        .and_then(|stretch| stretch.requested(inline_axis))
        .map(css_rel);

    Element::new("mo")
        .with_text(text)
        .with_optional_attr("form", form)
        .with_optional_attr("fence", fence)
        .with_optional_attr("separator", separator)
        .with_optional_attr("lspace", lspace)
        .with_optional_attr("rspace", rspace)
        .with_optional_attr("stretchy", stretchy)
        .with_optional_attr("symmetric", symmetric)
        .with_optional_attr("minsize", minsize)
        .with_optional_attr("largeop", largeop)
        .with_optional_attr("movablelimits", movablelimits)
        .pack()
}

/// Looks an operator up in the dictionary of MathML Core.
///
/// The dictionary has no entry above the surrogates, and the lookup asserts
/// in debug builds that it is not asked for one. Such an operator gets the
/// default entry, which is also what the lookup returns in release builds.
fn operator_info(text: &str, form: Form, explicit_form: bool) -> &'static OperatorInfo {
    let above_surrogates = text.chars().any(|c| ('\u{e000}'..='\u{ffff}').contains(&c));
    OperatorInfo::of(
        if above_surrogates { "" } else { text },
        form,
        explicit_form,
    )
}

/// Removes `form`, `lspace` and `rspace` from a lone `mo`.
fn strip_inert_mo_attrs(mut node: Node) -> Node {
    if let Node::Element(element) = &mut node
        && element.tag == "mo"
    {
        element
            .attrs
            .retain(|(name, _)| !matches!(name.as_ref(), "form" | "lspace" | "rspace"));
    }
    node
}

fn is_prime(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some('′' | '″' | '‴' | '⁗'), None)
    )
}

/// Whether the item is an embellished operator in the sense of MathML Core
/// § 3.2.4.1.
fn is_embellished_operator(item: &Item) -> bool {
    let Item::Component(Component { kind, props }) = item else {
        return false;
    };
    match kind {
        Kind::Glyph(_) => !matches!(
            props.class(),
            MathClass::Normal
                | MathClass::Alphabetic
                | MathClass::Special
                | MathClass::GlyphPart
                | MathClass::Space
        ),
        Kind::Text(_) => props.class() == MathClass::Large,
        Kind::Scripts(scripts) => is_embellished_operator(&scripts.base),
        Kind::Accent(accent) => is_embellished_operator(&accent.base),
        Kind::Fraction { numerator, .. } => is_embellished_operator(numerator),
        Kind::Group(items) => {
            let mut items = items
                .iter()
                .filter(|item| !item.is_ignorant() && !is_space_like(item));
            items.next().is_some_and(is_embellished_operator) && items.next().is_none()
        }
        _ => false,
    }
}

/// Whether the item is space-like in the sense of MathML Core § 3.2.5.1.
fn is_space_like(item: &Item) -> bool {
    match item {
        Item::Spacing(..) | Item::Space => true,
        Item::Component(Component { kind, props }) => match kind {
            Kind::Text(_) => props.class() != MathClass::Large,
            Kind::Group(items) => items
                .iter()
                .filter(|item| !item.is_ignorant())
                .all(is_space_like),
            _ => false,
        },
        Item::Tag => false,
    }
}

/// Whether an embellished operator has top or bottom attachments somewhere.
fn has_limits(item: &Item) -> bool {
    let Item::Component(Component { kind, .. }) = item else {
        return false;
    };
    match kind {
        Kind::Scripts(scripts) => {
            scripts.top.is_some() || scripts.bottom.is_some() || has_limits(&scripts.base)
        }
        Kind::Accent(accent) => has_limits(&accent.base),
        Kind::Fraction { numerator, .. } => has_limits(numerator),
        Kind::Group(items) => items.iter().any(has_limits),
        _ => false,
    }
}
