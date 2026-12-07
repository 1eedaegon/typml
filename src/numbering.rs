//! `numbering` with a pattern, ported from `typst-library/src/model/numbering.rs`.

use std::fmt::Write;

use codex::numeral_systems::{NamedNumeralSystem, RepresentationError};

use crate::Error;
use crate::value::Result;

/// A pattern such as `"1.a)"`: the numeral systems, each with the text
/// before it, and the text after the last.
struct Pattern {
    pieces: Vec<(String, NamedNumeralSystem)>,
    suffix: String,
}

fn parse(pattern: &str) -> Result<Pattern> {
    let mut pieces = Vec::new();
    let mut handled = 0;
    for (i, c) in pattern.char_indices() {
        let Some(system) = NamedNumeralSystem::from_shorthand(c.encode_utf8(&mut [0; 4])) else {
            continue;
        };
        pieces.push((pattern[handled..i].to_string(), system));
        handled = i + c.len_utf8();
    }
    if pieces.is_empty() {
        return Err(Error::new("invalid numbering pattern"));
    }
    Ok(Pattern {
        pieces,
        suffix: pattern[handled..].to_string(),
    })
}

/// A number in a numeral system. One that the system cannot represent is
/// written in arabic numerals, with a warning, as Typst does for now.
fn represent(system: NamedNumeralSystem, number: u64, warnings: &mut Vec<String>) -> String {
    match system.system().represent(number) {
        Ok(represented) => represented.to_string(),
        Err(error) => {
            warnings.push(match error {
                RepresentationError::Zero => {
                    format!("the numeral system `{}` cannot represent zero", system.name())
                }
                RepresentationError::TooLarge => format!(
                    "the number {number} is too large to be represented with the `{}` numeral system",
                    system.name()
                ),
            });
            number.to_string()
        }
    }
}

/// Applies a pattern to numbers. Numbers beyond the pattern's systems take
/// the last one, with its prefix or with the suffix as a separator.
pub fn apply(pattern: &str, numbers: &[u64], warnings: &mut Vec<String>) -> Result<String> {
    let pattern = parse(pattern)?;
    let mut out = String::new();
    let mut numbers = numbers.iter();
    for ((prefix, system), &number) in pattern.pieces.iter().zip(&mut numbers) {
        out.push_str(prefix);
        out.push_str(&represent(*system, number, warnings));
    }
    let last = pattern.pieces.last().expect("a pattern has a system");
    for &number in numbers {
        if last.0.is_empty() {
            out.push_str(&pattern.suffix);
        } else {
            out.push_str(&last.0);
        }
        write!(out, "{}", represent(last.1, number, warnings)).expect("writing to a string");
    }
    out.push_str(&pattern.suffix);
    Ok(out)
}
