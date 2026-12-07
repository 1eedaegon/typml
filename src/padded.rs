//! `box`, `pad` and `move`, which the extensions write as an `mpadded`.
//! Typst leaves `pad` and `move` out of its MathML with what they hold, and
//! writes a `box` as an HTML `span` that ends the `math` element.

use crate::Error;
use crate::color::Rgba;
use crate::content::Content;
use crate::ir::Rel;
use crate::value::{Args, Value};

type Result<T> = std::result::Result<T, Error>;

/// Content with room around it or moved, by the attributes of an `mpadded`
/// and a CSS padding and background.
#[derive(Debug, Clone, PartialEq)]
pub struct Padded {
    /// `box`, `pad` or `move`.
    pub name: &'static str,
    pub body: Content,
    /// `lspace`, `voffset`, `width` and `height`, those that were given.
    pub attrs: Vec<(&'static str, Rel)>,
    /// Top, right, bottom and left.
    pub padding: [Rel; 4],
    pub fill: Option<Rgba>,
    /// A move to the left, which `lspace` cannot make: browsers ignore a
    /// negative one.
    pub left: Option<Rel>,
}

impl Padded {
    fn new(name: &'static str, body: Content) -> Self {
        Self {
            name,
            body,
            attrs: Vec::new(),
            padding: [Rel::em(0.0); 4],
            fill: None,
            left: None,
        }
    }
}

/// `pad(..)`.
pub fn pad(args: &mut Args) -> Result<Content> {
    let padding = sides(args)?;
    let body = args.expect("body")?;
    args.named.clear();
    let mut padded = Padded::new("pad", body);
    padded.padding = padding;
    Ok(Content::Padded(Box::new(padded)))
}

/// `move(..)`: `dx` moves to the right and `dy` down, without changing the
/// room the body takes.
pub fn moved(args: &mut Args) -> Result<Content> {
    let dx = length(args, "dx")?;
    let dy = length(args, "dy")?;
    let body = args.expect("body")?;
    args.named.clear();
    let mut padded = Padded::new("move", body);
    match dx {
        Some(dx) if dx.em < 0.0 || dx.pt < 0.0 => padded.left = Some(dx),
        Some(dx) => padded.attrs.push(("lspace", dx)),
        None => {}
    }
    if let Some(dy) = dy {
        padded.attrs.push(("voffset", dy.map(|part| -part)));
    }
    Ok(Content::Padded(Box::new(padded)))
}

/// `box(..)`: its width and height, a baseline shifted down, an inset and a
/// fill.
pub fn boxed(args: &mut Args) -> Result<Content> {
    let width = length(args, "width")?;
    let height = length(args, "height")?;
    let baseline = length(args, "baseline")?;
    let padding = match args.named("inset") {
        None => [Rel::em(0.0); 4],
        Some(Value::Dict(pairs)) => {
            let mut inner = Args {
                callee: args.callee.clone(),
                positional: Default::default(),
                named: pairs,
            };
            sides(&mut inner)?
        }
        Some(value) => [value.rel()?; 4],
    };
    let fill = match args.named("fill") {
        Some(Value::Color(rgba)) => Some(rgba),
        _ => None,
    };
    let body = args.eat()?.unwrap_or_else(Content::empty);
    args.named.clear();
    let mut padded = Padded::new("box", body);
    padded.attrs.extend(width.map(|width| ("width", width)));
    padded.attrs.extend(height.map(|height| ("height", height)));
    padded
        .attrs
        .extend(baseline.map(|baseline| ("voffset", baseline.map(|part| -part))));
    padded.padding = padding;
    padded.fill = fill;
    Ok(Content::Padded(Box::new(padded)))
}

/// `left`, `top`, `right` and `bottom`, which `x`, `y` and `rest` give
/// when they are not given themselves.
fn sides(args: &mut Args) -> Result<[Rel; 4]> {
    let rest = length(args, "rest")?;
    let x = length(args, "x")?.or(rest);
    let y = length(args, "y")?.or(rest);
    let side = |args: &mut Args, name, fallback: Option<Rel>| {
        Ok::<_, Error>(length(args, name)?.or(fallback).unwrap_or(Rel::em(0.0)))
    };
    let left = side(args, "left", x)?;
    let top = side(args, "top", y)?;
    let right = side(args, "right", x)?;
    let bottom = side(args, "bottom", y)?;
    Ok([top, right, bottom, left])
}

/// A length, or nothing for `auto` and for a size relative to the
/// container, which an `mpadded` does not have.
fn length(args: &mut Args, name: &str) -> Result<Option<Rel>> {
    match args.named(name) {
        None | Some(Value::Auto | Value::None | Value::Fraction(_)) => Ok(None),
        Some(value) => {
            let rel = value.rel()?;
            Ok((rel.ratio == 0.0).then_some(rel))
        }
    }
}
