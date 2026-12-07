//! `html.elem` with a MathML Core element, which Typst writes into the
//! equation with its body as math.
//!
//! The checks follow `HtmlTag::intern` and `HtmlAttr::intern` of
//! `typst-html/src/dom.rs` (Typst 0.15.1, Apache-2.0).

use crate::Error;
use crate::content::{Content, Mathml};
use crate::value::{Args, Value};

type Result<T> = std::result::Result<T, Error>;

/// The MathML Core elements, which Typst lays out as math
/// (`typst-html/src/tag.rs`, `mathml::is_mathml`).
const MATHML: &[&str] = &[
    "annotation",
    "annotation-xml",
    "maction",
    "math",
    "merror",
    "mfrac",
    "mi",
    "mmultiscripts",
    "mn",
    "mo",
    "mover",
    "mpadded",
    "mphantom",
    "mprescripts",
    "mroot",
    "mrow",
    "ms",
    "mspace",
    "msqrt",
    "mstyle",
    "msub",
    "msubsup",
    "msup",
    "mtable",
    "mtd",
    "mtext",
    "mtr",
    "munder",
    "munderover",
    "semantics",
];

/// The names a custom element may not have, among them MathML's
/// `annotation-xml`.
const RESERVED: &[&str] = &[
    "annotation-xml",
    "color-profile",
    "font-face",
    "font-face-src",
    "font-face-uri",
    "font-face-format",
    "font-face-name",
    "missing-glyph",
];

/// The schemes an `href` may have. Anything else could run a script.
const LINK_SCHEMES: &[&str] = &["http://", "https://", "mailto:", "tel:"];

/// Calls `html.elem`.
pub fn elem(args: &mut Args) -> Result<Content> {
    let tag = match args.expect_value("tag")? {
        Value::Str(tag) => tag,
        other => {
            return Err(Error::new(format!(
                "expected string, found {}",
                other.kind()
            )));
        }
    };
    check_tag(&tag)?;
    let attrs = match args.named("attrs") {
        None => Vec::new(),
        Some(Value::Dict(pairs)) => pairs
            .into_iter()
            .map(|(name, value)| attribute(name, value))
            .collect::<Result<_>>()?,
        Some(other) => {
            return Err(Error::new(format!(
                "expected dictionary, found {}",
                other.kind()
            )));
        }
    };
    let body = args.eat()?;
    // Typst writes `none`, the empty place of `mmultiscripts`, as HTML that
    // is the MathML element. It is spaced like other content from outside.
    if tag == "none" && body.is_none() {
        return Ok(Content::Mathml(Box::new(Mathml {
            tag: "none",
            attrs,
            body,
        })));
    }
    let Some(&tag) = MATHML.iter().find(|name| **name == tag) else {
        return Err(Error::unsupported(format!(
            "`<{tag}>`, which Typst writes as HTML"
        )));
    };
    Ok(Content::Mathml(Box::new(Mathml { tag, attrs, body })))
}

fn check_tag(tag: &str) -> Result<()> {
    if tag.is_empty() {
        return Err(Error::new("tag name must not be empty"));
    }
    if let Some(c) = tag
        .chars()
        .find(|c| !c.is_ascii_alphanumeric() && *c != '-')
    {
        return Err(Error::new(format!(
            "the character {c:?} is not valid in a tag name"
        )));
    }
    if tag.contains('-') {
        if !tag.starts_with(|c: char| c.is_ascii_lowercase()) {
            return Err(Error::new(
                "custom element name must start with a lowercase letter",
            ));
        }
        if tag.chars().any(|c| c.is_ascii_uppercase()) {
            return Err(Error::new(
                "custom element name must not contain uppercase letters",
            ));
        }
        if RESERVED.contains(&tag) {
            return Err(Error::new(
                "name is reserved and not valid for a custom element",
            ));
        }
    }
    Ok(())
}

fn attribute(name: String, value: Value) -> Result<(String, String)> {
    if name.is_empty() {
        return Err(Error::new("attribute name must not be empty"));
    }
    if let Some(c) = name.chars().find(|&c| !valid_in_attribute_name(c)) {
        return Err(Error::new(format!(
            "the character {c:?} is not valid in an attribute name"
        )));
    }
    let Value::Str(value) = value else {
        return Err(Error::new(format!(
            "expected string, found {}",
            value.kind()
        )));
    };
    if let Some(c) = value
        .chars()
        .find(|&c| (c.is_control() && !c.is_ascii_whitespace()) || is_non_char(c))
    {
        return Err(Error::new(format!(
            "the character `{c:?}` cannot be encoded in HTML"
        )));
    }
    // An event handler runs a script, and so can a link.
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("on") {
        return Err(Error::unsupported(format!("the attribute `{name}`")));
    }
    if lower.ends_with("href") && !LINK_SCHEMES.iter().any(|scheme| value.starts_with(scheme)) {
        return Err(Error::unsupported(format!("a link to `{value}`")));
    }
    Ok((name, value))
}

/// `charsets::is_valid_in_attribute_name` of Typst.
fn valid_in_attribute_name(c: char) -> bool {
    !matches!(c, '\0' | ' ' | '"' | '\'' | '>' | '/' | '=') && !c.is_control() && !is_non_char(c)
}

/// A noncharacter of Unicode, which is never text.
fn is_non_char(c: char) -> bool {
    matches!(c, '\u{FDD0}'..='\u{FDEF}') || (u32::from(c) & 0xFFFE) == 0xFFFE
}
