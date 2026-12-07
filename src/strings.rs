//! Methods on strings, following `typst-library/src/foundations/str.rs`.

use unicode_segmentation::UnicodeSegmentation;

use crate::Error;
use crate::eval::Vm;
use crate::ir::Align;
use crate::pattern::{Match, Pattern};
use crate::value::{Args, Func, Result, Value};

fn pattern(value: Value) -> Result<Pattern> {
    match value {
        Value::Str(text) => Ok(Pattern::Str(text)),
        Value::Regex(regex) => Ok(Pattern::Regex(regex)),
        other => Err(Error::new(format!(
            "expected string or regex, found {}",
            other.kind()
        ))),
    }
}

fn count(value: Value) -> Result<usize> {
    usize::try_from(value.int()?).map_err(|_| Error::new("number must be at least zero"))
}

/// A match as Typst gives it: `start`, `end`, `text` and `captures`.
fn match_dict(text: &str, found: &Match) -> Value {
    Value::Dict(vec![
        ("start".into(), Value::Int(found.start as i64)),
        ("end".into(), Value::Int(found.end as i64)),
        (
            "text".into(),
            Value::Str(text[found.start..found.end].to_string()),
        ),
        (
            "captures".into(),
            Value::Array(
                found
                    .captures
                    .iter()
                    .map(|capture| capture.clone().map_or(Value::None, Value::Str))
                    .collect(),
            ),
        ),
    ])
}

/// Whether a match of the pattern ends at the end of the text. A regular
/// expression can match there although its leftmost match does not.
fn ends_with(text: &str, pattern: &Pattern) -> bool {
    if let Pattern::Str(suffix) = pattern {
        return text.ends_with(suffix.as_str());
    }
    let mut start = 0;
    while let Some((at, end)) = pattern.find_at(text, start) {
        if end == text.len() {
            return true;
        }
        let Some(c) = text[at..].chars().next() else {
            break;
        };
        start = at + c.len_utf8();
    }
    false
}

/// Trims matches of a pattern at the start, the end or both, once or as
/// often as they follow each other.
fn trim<'a>(text: &'a str, pattern: &Pattern, at: Option<Align>, repeat: bool) -> &'a str {
    let mut start = !matches!(at, Some(Align::End));
    let end = !matches!(at, Some(Align::Start));
    if let Pattern::Str(needle) = pattern {
        let mut s = text;
        if repeat {
            if start {
                s = s.trim_start_matches(needle.as_str());
            }
            if end {
                s = s.trim_end_matches(needle.as_str());
            }
        } else {
            if start {
                s = s.strip_prefix(needle.as_str()).unwrap_or(s);
            }
            if end {
                s = s.strip_suffix(needle.as_str()).unwrap_or(s);
            }
        }
        return s;
    }
    let mut last = None;
    let mut range = 0..text.len();
    for found in pattern.matches(text) {
        let consecutive = last == Some(found.start);
        start &= found.start == 0 || consecutive;
        if start {
            range.start = found.end;
            start &= repeat;
        }
        if end && (!consecutive || !repeat) {
            range.end = found.start;
        }
        last = Some(found.end);
    }
    if last.is_some_and(|last| last < text.len()) {
        range.end = text.len();
    }
    &text[range.start..range.start.max(range.end)]
}

impl Vm {
    pub(crate) fn string_method(
        &mut self,
        text: &str,
        name: &str,
        args: &mut Args,
    ) -> Result<Option<Value>> {
        Ok(Some(match name {
            "len" => Value::Int(text.len() as i64),
            "first" | "last" => {
                let c = if name == "first" {
                    text.chars().next()
                } else {
                    text.chars().next_back()
                };
                Value::Str(c.ok_or_else(|| Error::new("string is empty"))?.to_string())
            }
            "rev" => Value::Str(text.chars().rev().collect()),
            "at" | "slice" => {
                let len = text.len() as i64;
                let locate = |index: i64| -> Result<usize> {
                    let resolved = if index < 0 { len + index } else { index };
                    if !(0..=len).contains(&resolved) {
                        return Err(Error::new(format!(
                            "string index out of bounds (index: {index}, len: {len})"
                        )));
                    }
                    let at = resolved as usize;
                    if !text.is_char_boundary(at) {
                        return Err(Error::new(format!(
                            "string index {index} is not a character boundary"
                        )));
                    }
                    Ok(at)
                };
                let start = locate(args.expect_value("start")?.int()?)?;
                if name == "at" {
                    let default = args.named("default");
                    match text[start..].graphemes(true).next() {
                        Some(cluster) => Value::Str(cluster.to_string()),
                        None => default.ok_or_else(|| {
                            Error::new(format!(
                                "string index out of bounds (index: {start}, len: {len})"
                            ))
                        })?,
                    }
                } else {
                    let end = match (args.next(), args.named("count")) {
                        (Some(Value::None) | None, None) => text.len(),
                        (Some(end), None) => locate(end.int()?)?,
                        (None, Some(count)) => locate(start as i64 + count.int()?)?,
                        (Some(_), Some(_)) => {
                            return Err(Error::new("`end` and `count` are mutually exclusive"));
                        }
                    };
                    Value::Str(text[start..end.max(start)].to_string())
                }
            }
            "clusters" | "codepoints" => {
                Value::Array(text.chars().map(|c| Value::Str(c.to_string())).collect())
            }
            "contains" => Value::Bool(pattern(args.expect_value("pattern")?)?.find(text).is_some()),
            "starts-with" => {
                let found = pattern(args.expect_value("pattern")?)?.find(text);
                Value::Bool(found.is_some_and(|(start, _)| start == 0))
            }
            "ends-with" => Value::Bool(ends_with(text, &pattern(args.expect_value("pattern")?)?)),
            "find" => match pattern(args.expect_value("pattern")?)?.find(text) {
                Some((start, end)) => Value::Str(text[start..end].to_string()),
                None => Value::None,
            },
            "position" => match pattern(args.expect_value("pattern")?)?.find(text) {
                Some((start, _)) => Value::Int(start as i64),
                None => Value::None,
            },
            "match" => {
                let pattern = pattern(args.expect_value("pattern")?)?;
                match pattern.matches(text).first() {
                    Some(found) => match_dict(text, found),
                    None => Value::None,
                }
            }
            "matches" => {
                let pattern = pattern(args.expect_value("pattern")?)?;
                Value::Array(
                    pattern
                        .matches(text)
                        .iter()
                        .map(|found| match_dict(text, found))
                        .collect(),
                )
            }
            "split" => match args.next() {
                None | Some(Value::None) => Value::Array(
                    text.split_whitespace()
                        .map(|part| Value::Str(part.to_string()))
                        .collect(),
                ),
                Some(separator) => Value::Array(
                    pattern(separator)?
                        .split(text)
                        .into_iter()
                        .map(|part| Value::Str(part.to_string()))
                        .collect(),
                ),
            },
            "trim" => {
                let at = match args.named("at") {
                    None => None,
                    Some(Value::Align(align @ (Align::Start | Align::End))) => Some(align),
                    Some(_) => return Err(Error::new("expected either `start` or `end`")),
                };
                let repeat = args.named_flag("repeat")?.unwrap_or(true);
                Value::Str(match args.next() {
                    None | Some(Value::None) => match at {
                        None => text.trim(),
                        Some(Align::Start) => text.trim_start(),
                        _ => text.trim_end(),
                    }
                    .to_string(),
                    Some(value) => trim(text, &pattern(value)?, at, repeat).to_string(),
                })
            }
            "replace" => {
                let pattern = pattern(args.expect_value("pattern")?)?;
                let replacement = args.expect_value("replacement")?;
                let limit = args.named("count").map(count).transpose()?;
                Value::Str(self.replace(text, &pattern, replacement, limit)?)
            }
            _ => return Ok(None),
        }))
    }

    /// Replaces matches with a string, or with what a function returns for
    /// each match.
    fn replace(
        &mut self,
        text: &str,
        pattern: &Pattern,
        replacement: Value,
        limit: Option<usize>,
    ) -> Result<String> {
        let function = match replacement {
            Value::Str(_) | Value::Func(_) => replacement,
            other => {
                return Err(Error::new(format!(
                    "expected string or function, found {}",
                    other.kind()
                )));
            }
        };
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for found in pattern
            .matches(text)
            .iter()
            .take(limit.unwrap_or(usize::MAX))
        {
            out.push_str(&text[last..found.start]);
            last = found.end;
            match &function {
                Value::Str(with) => out.push_str(with),
                Value::Func(function) => {
                    let args = Args {
                        callee: "replacement".into(),
                        positional: vec![match_dict(text, found)].into(),
                        named: Vec::new(),
                    };
                    match self.call(Func::clone(function), args)? {
                        Value::Str(piece) => out.push_str(&piece),
                        other => {
                            return Err(Error::new(format!(
                                "expected string, found {}",
                                other.kind()
                            )));
                        }
                    }
                }
                _ => unreachable!("checked above"),
            }
        }
        out.push_str(&text[last..]);
        Ok(out)
    }
}
