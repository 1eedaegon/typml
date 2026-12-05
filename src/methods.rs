//! Methods on arrays, strings and dictionaries.

use crate::Error;
use crate::eval::Vm;
use crate::ops;
use crate::value::{Args, Func, Result, Value};

/// Resolves an index that may count from the end.
fn locate(index: i64, len: usize) -> Option<usize> {
    let resolved = if index >= 0 {
        index
    } else {
        len as i64 + index
    };
    usize::try_from(resolved).ok().filter(|&i| i <= len)
}

fn out_of_bounds(what: &str, index: i64, len: usize) -> Error {
    Error::new(format!(
        "{what} index out of bounds (index: {index}, len: {len})"
    ))
}

fn function(value: Value) -> Result<Func> {
    match value {
        Value::Func(function) => Ok(function),
        other => Err(Error::new(format!(
            "expected function, found {}",
            other.kind()
        ))),
    }
}

impl Vm {
    pub(crate) fn call_method(
        &mut self,
        target: Value,
        name: &str,
        mut args: Args,
    ) -> Result<Value> {
        let kind = target.kind();
        let value = match target {
            Value::Array(values) => self.array_method(values, name, &mut args)?,
            Value::Str(text) => string_method(&text, name, &mut args)?,
            Value::Dict(pairs) => dict_method(pairs, name, &mut args)?,
            Value::Args(positional, named) => match name {
                "pos" => Some(Value::Array(positional)),
                "named" => Some(Value::Dict(named)),
                "at" => match args.expect_value("key")? {
                    Value::Str(key) => Some(
                        named
                            .into_iter()
                            .find(|(existing, _)| *existing == key)
                            .map(|(_, value)| value)
                            .ok_or_else(|| Error::new(format!("missing argument: {key}")))?,
                    ),
                    index => {
                        let index = index.int()?;
                        Some(
                            usize::try_from(index)
                                .ok()
                                .and_then(|at| positional.into_iter().nth(at))
                                .ok_or_else(|| Error::new("arguments index out of bounds"))?,
                        )
                    }
                },
                _ => None,
            },
            _ => None,
        };
        let value =
            value.ok_or_else(|| Error::new(format!("type {kind} has no method `{name}`")))?;
        args.finish()?;
        Ok(value)
    }

    fn apply(&mut self, function: &Func, values: Vec<Value>) -> Result<Value> {
        let args = Args {
            callee: "function".into(),
            positional: values.into(),
            named: Vec::new(),
        };
        self.call(function.clone(), args)
    }

    fn array_method(
        &mut self,
        mut values: Vec<Value>,
        name: &str,
        args: &mut Args,
    ) -> Result<Option<Value>> {
        let len = values.len();
        Ok(Some(match name {
            "len" => Value::Int(len as i64),
            "first" => values
                .into_iter()
                .next()
                .ok_or_else(|| Error::new("array is empty"))?,
            "last" => values.pop().ok_or_else(|| Error::new("array is empty"))?,
            "at" => {
                let index = args.expect_value("index")?.int()?;
                let default = args.named("default");
                match locate(index, len).filter(|&i| i < len) {
                    Some(i) => values.swap_remove(i),
                    None => default.ok_or_else(|| out_of_bounds("array", index, len))?,
                }
            }
            "slice" => {
                let start = args.expect_value("start")?.int()?;
                let end = args.next().map(Value::int).transpose()?;
                let from = locate(start, len).ok_or_else(|| out_of_bounds("array", start, len))?;
                let to = match end {
                    Some(end) => {
                        locate(end, len).ok_or_else(|| out_of_bounds("array", end, len))?
                    }
                    None => len,
                };
                Value::Array(values.drain(from..to.max(from)).collect())
            }
            "contains" => {
                let needle = args.expect_value("value")?;
                Value::Bool(values.iter().any(|value| ops::equal(value, &needle)))
            }
            "rev" => {
                values.reverse();
                Value::Array(values)
            }
            "join" => {
                let separator = args.next();
                let last = args.named("last");
                let mut output = Value::None;
                for (i, value) in values.into_iter().enumerate() {
                    if i > 0 {
                        let between = match (&last, i + 1 == len) {
                            (Some(last), true) => Some(last.clone()),
                            _ => separator.clone(),
                        };
                        if let Some(between) = between {
                            output = ops::join(output, between)?;
                        }
                    }
                    output = ops::join(output, value)?;
                }
                output
            }
            "sum" | "product" => {
                let default = args.named("default");
                let mut values = values.into_iter();
                let mut total = match (values.next(), default) {
                    (Some(first), _) => first,
                    (None, Some(default)) => default,
                    (None, None) => {
                        return Err(Error::new(format!(
                            "cannot calculate {name} of empty array with no default"
                        )));
                    }
                };
                for value in values {
                    total = if name == "sum" {
                        ops::add(total, value)?
                    } else {
                        ops::mul(total, value)?
                    };
                }
                total
            }
            "map" => {
                let mapper = function(args.expect_value("mapper")?)?;
                let mut mapped = Vec::with_capacity(len);
                for value in values {
                    mapped.push(self.apply(&mapper, vec![value])?);
                }
                Value::Array(mapped)
            }
            "filter" => {
                let test = function(args.expect_value("test")?)?;
                let mut kept = Vec::new();
                for value in values {
                    if self.apply(&test, vec![value.clone()])?.bool()? {
                        kept.push(value);
                    }
                }
                Value::Array(kept)
            }
            "any" | "all" => {
                let test = function(args.expect_value("test")?)?;
                let mut result = name == "all";
                for value in values {
                    let passed = self.apply(&test, vec![value])?.bool()?;
                    if passed != (name == "all") {
                        result = passed;
                        break;
                    }
                }
                Value::Bool(result)
            }
            "fold" => {
                let mut accumulator = args.expect_value("init")?;
                let folder = function(args.expect_value("folder")?)?;
                for value in values {
                    accumulator = self.apply(&folder, vec![accumulator, value])?;
                }
                accumulator
            }
            "enumerate" => {
                let start = args.named("start").map_or(Ok(0), Value::int)?;
                Value::Array(
                    values
                        .into_iter()
                        .enumerate()
                        .map(|(i, value)| Value::Array(vec![Value::Int(start + i as i64), value]))
                        .collect(),
                )
            }
            "zip" => {
                let other = args.expect_value("other")?.array()?;
                Value::Array(
                    values
                        .into_iter()
                        .zip(other)
                        .map(|(a, b)| Value::Array(vec![a, b]))
                        .collect(),
                )
            }
            "flatten" => {
                fn flatten(values: Vec<Value>, out: &mut Vec<Value>) {
                    for value in values {
                        match value {
                            Value::Array(inner) => flatten(inner, out),
                            other => out.push(other),
                        }
                    }
                }
                let mut flat = Vec::new();
                flatten(values, &mut flat);
                Value::Array(flat)
            }
            _ => return Ok(None),
        }))
    }
}

fn string_method(text: &str, name: &str, args: &mut Args) -> Result<Option<Value>> {
    let pattern = |args: &mut Args| match args.expect_value("pattern")? {
        Value::Str(pattern) => Ok(pattern),
        other => Err(Error::unsupported(format!(
            "a pattern of type {}",
            other.kind()
        ))),
    };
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
        "contains" => Value::Bool(text.contains(pattern(args)?.as_str())),
        "starts-with" => Value::Bool(text.starts_with(pattern(args)?.as_str())),
        "ends-with" => Value::Bool(text.ends_with(pattern(args)?.as_str())),
        "rev" => Value::Str(text.chars().rev().collect()),
        "trim" => Value::Str(text.trim().to_string()),
        "clusters" | "codepoints" => {
            Value::Array(text.chars().map(|c| Value::Str(c.to_string())).collect())
        }
        "split" => {
            let parts: Vec<&str> = match args.next() {
                None | Some(Value::None) => text.split_whitespace().collect(),
                Some(Value::Str(separator)) => {
                    return Ok(Some(Value::Array(
                        text.split(separator.as_str())
                            .map(|part| Value::Str(part.to_string()))
                            .collect(),
                    )));
                }
                Some(other) => {
                    return Err(Error::unsupported(format!(
                        "a pattern of type {}",
                        other.kind()
                    )));
                }
            };
            Value::Array(
                parts
                    .into_iter()
                    .map(|part| Value::Str(part.to_string()))
                    .collect(),
            )
        }
        "replace" => {
            let from = pattern(args)?;
            let to = match args.expect_value("replacement")? {
                Value::Str(to) => to,
                other => {
                    return Err(Error::unsupported(format!(
                        "a replacement of type {}",
                        other.kind()
                    )));
                }
            };
            match args.named("count") {
                Some(count) => {
                    let count = usize::try_from(count.int()?)
                        .map_err(|_| Error::new("number must be at least zero"))?;
                    Value::Str(text.replacen(from.as_str(), &to, count))
                }
                None => Value::Str(text.replace(from.as_str(), &to)),
            }
        }
        _ => return Ok(None),
    }))
}

fn dict_method(
    mut pairs: Vec<(String, Value)>,
    name: &str,
    args: &mut Args,
) -> Result<Option<Value>> {
    Ok(Some(match name {
        "len" => Value::Int(pairs.len() as i64),
        "at" => {
            let key = args.expect_value("key")?.text()?;
            let default = args.named("default");
            match pairs.iter().position(|(existing, _)| *existing == key) {
                Some(i) => pairs.swap_remove(i).1,
                None => default.ok_or_else(|| {
                    Error::new(format!("dictionary does not contain key \"{key}\""))
                })?,
            }
        }
        "keys" => Value::Array(pairs.into_iter().map(|(key, _)| Value::Str(key)).collect()),
        "values" => Value::Array(pairs.into_iter().map(|(_, value)| value).collect()),
        "pairs" => Value::Array(
            pairs
                .into_iter()
                .map(|(key, value)| Value::Array(vec![Value::Str(key), value]))
                .collect(),
        ),
        _ => return Ok(None),
    }))
}
