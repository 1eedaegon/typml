//! Colors, kept as 8-bit RGBA, for the extensions to write as CSS. Typst
//! writes no color into its MathML.

use crate::value::{Args, Value};

/// Red, green, blue and alpha.
pub type Rgba = [u8; 4];

/// The named colors, with the values of Typst 0.15.1.
const NAMED: &[(&str, Rgba)] = &[
    ("black", [0x00, 0x00, 0x00, 0xff]),
    ("gray", [0xaa, 0xaa, 0xaa, 0xff]),
    ("silver", [0xdd, 0xdd, 0xdd, 0xff]),
    ("white", [0xff, 0xff, 0xff, 0xff]),
    ("navy", [0x00, 0x1f, 0x3f, 0xff]),
    ("blue", [0x00, 0x74, 0xd9, 0xff]),
    ("aqua", [0x7f, 0xdb, 0xff, 0xff]),
    ("teal", [0x39, 0xcc, 0xcc, 0xff]),
    ("eastern", [0x23, 0x9d, 0xad, 0xff]),
    ("purple", [0xb1, 0x0d, 0xc9, 0xff]),
    ("fuchsia", [0xf0, 0x12, 0xbe, 0xff]),
    ("maroon", [0x85, 0x14, 0x4b, 0xff]),
    ("red", [0xff, 0x41, 0x36, 0xff]),
    ("orange", [0xff, 0x85, 0x1b, 0xff]),
    ("yellow", [0xff, 0xdc, 0x00, 0xff]),
    ("olive", [0x3d, 0x99, 0x70, 0xff]),
    ("green", [0x2e, 0xcc, 0x40, 0xff]),
    ("lime", [0x01, 0xff, 0x70, 0xff]),
];

pub fn named(name: &str) -> Option<Rgba> {
    NAMED
        .iter()
        .find(|(named, _)| *named == name)
        .map(|&(_, rgba)| rgba)
}

/// `rgb(..)` or `luma(..)`, if the arguments are ones understood here. The
/// arguments are consumed either way.
pub fn construct(name: &str, args: &mut Args) -> Option<Rgba> {
    let values: Vec<Value> = args.positional.drain(..).collect();
    args.named.clear();
    match (name, values.as_slice()) {
        ("rgb", [Value::Str(hex)]) => hex_color(hex),
        ("rgb", [r, g, b]) => Some([channel(r)?, channel(g)?, channel(b)?, 0xff]),
        ("rgb", [r, g, b, a]) => Some([channel(r)?, channel(g)?, channel(b)?, channel(a)?]),
        ("luma", [l]) => {
            let l = channel(l)?;
            Some([l, l, l, 0xff])
        }
        ("luma", [l, a]) => {
            let l = channel(l)?;
            Some([l, l, l, channel(a)?])
        }
        _ => None,
    }
}

/// An integer from 0 to 255 or a ratio.
fn channel(value: &Value) -> Option<u8> {
    match value {
        Value::Int(n) => u8::try_from(*n).ok(),
        Value::Rel(size) if size.em == 0.0 && size.pt == 0.0 => (0.0..=1.0)
            .contains(&size.ratio)
            .then(|| (size.ratio * 255.0).round() as u8),
        _ => None,
    }
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, the `#` being optional.
fn hex_color(hex: &str) -> Option<Rgba> {
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let nibble = |i: usize| u8::from_str_radix(&digits[i..=i], 16).ok().map(|n| n * 17);
    let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    match digits.len() {
        3 => Some([nibble(0)?, nibble(1)?, nibble(2)?, 0xff]),
        4 => Some([nibble(0)?, nibble(1)?, nibble(2)?, nibble(3)?]),
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 0xff]),
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        _ => None,
    }
}

/// The color as CSS writes it: `#rrggbb`, with the alpha when it is not
/// opaque.
pub fn css([r, g, b, a]: Rgba) -> String {
    if a == 0xff {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}
