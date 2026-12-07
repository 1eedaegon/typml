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
            Value::State(state) => {
                let (key, init) = *state;
                self.state_method(key, init, name, &mut args)?
            }
            Value::Str(text) => self.string_method(&text, name, &mut args)?,
            Value::Dict(pairs) => dict_method(pairs, name, &mut args)?,
            Value::Content(content) => match name {
                "func" => Some(content.element_func()),
                "fields" => Some(Value::Dict(
                    content
                        .fields()
                        .into_iter()
                        .map(|(name, value)| (name.to_string(), value))
                        .collect(),
                )),
                "has" => {
                    let field = args.expect_value("field")?.text()?;
                    Some(Value::Bool(content.field(&field).is_some()))
                }
                "at" => {
                    let field = args.expect_value("field")?.text()?;
                    let default = args.named("default");
                    Some(match (content.field(&field), default) {
                        (Some(value), _) => value,
                        (None, Some(default)) => default,
                        (None, None) => {
                            return Err(Error::new(format!(
                                "content does not contain field \"{field}\" and no default value was specified"
                            )));
                        }
                    })
                }
                _ => None,
            },
            Value::Func(function) if name == "with" => {
                let ahead = std::mem::replace(
                    &mut args,
                    Args {
                        callee: String::new(),
                        positional: Default::default(),
                        named: Vec::new(),
                    },
                );
                Some(Value::Func(Func::With(std::rc::Rc::new((function, ahead)))))
            }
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

    pub(crate) fn apply(&mut self, function: &Func, values: Vec<Value>) -> Result<Value> {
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
            "find" | "position" => {
                let test = function(args.expect_value("searcher")?)?;
                let mut found = Value::None;
                for (i, value) in values.into_iter().enumerate() {
                    if self.apply(&test, vec![value.clone()])?.bool()? {
                        found = if name == "find" {
                            value
                        } else {
                            Value::Int(i as i64)
                        };
                        break;
                    }
                }
                found
            }
            "sorted" => {
                let key = args.named("key").map(function).transpose()?;
                let by = args.named("by").map(function).transpose()?;
                let keyed = match &key {
                    Some(key) => values
                        .into_iter()
                        .map(|value| Ok((self.apply(key, vec![value.clone()])?, value)))
                        .collect::<Result<Vec<_>>>()?,
                    None => values
                        .into_iter()
                        .map(|value| (value.clone(), value))
                        .collect(),
                };
                let sorted = match by {
                    Some(by) => merge_sort(keyed, &mut |a, b| {
                        self.apply(&by, vec![a.0.clone(), b.0.clone()])?.bool()
                    })?,
                    None => merge_sort(keyed, &mut |a, b| {
                        Ok(ops::compare(&a.0, &b.0)? != std::cmp::Ordering::Greater)
                    })?,
                };
                Value::Array(sorted.into_iter().map(|(_, value)| value).collect())
            }
            "dedup" => {
                let key = args.named("key").map(function).transpose()?;
                let mut kept: Vec<(Value, Value)> = Vec::new();
                for value in values {
                    let id = match &key {
                        Some(key) => self.apply(key, vec![value.clone()])?,
                        None => value.clone(),
                    };
                    if !kept.iter().any(|(seen, _)| ops::equal(seen, &id)) {
                        kept.push((id, value));
                    }
                }
                Value::Array(kept.into_iter().map(|(_, value)| value).collect())
            }
            "reduce" => {
                let reducer = function(args.expect_value("reducer")?)?;
                let mut values = values.into_iter();
                let mut accumulator = values.next().unwrap_or(Value::None);
                for value in values {
                    accumulator = self.apply(&reducer, vec![accumulator, value])?;
                }
                accumulator
            }
            "intersperse" => {
                let separator = args.expect_value("separator")?;
                let mut out = Vec::with_capacity(values.len() * 2);
                for (i, value) in values.into_iter().enumerate() {
                    if i > 0 {
                        out.push(separator.clone());
                    }
                    out.push(value);
                }
                Value::Array(out)
            }
            "chunks" | "windows" => {
                let size = usize::try_from(args.expect_value("size")?.int()?)
                    .ok()
                    .filter(|&size| size > 0)
                    .ok_or_else(|| Error::new("number must be positive"))?;
                let exact = name == "chunks" && args.named_flag("exact")?.unwrap_or(false);
                let pieces: Vec<Value> = match (name, exact) {
                    ("windows", _) => values
                        .windows(size)
                        .map(|w| Value::Array(w.to_vec()))
                        .collect(),
                    (_, true) => values
                        .chunks_exact(size)
                        .map(|c| Value::Array(c.to_vec()))
                        .collect(),
                    _ => values
                        .chunks(size)
                        .map(|c| Value::Array(c.to_vec()))
                        .collect(),
                };
                Value::Array(pieces)
            }
            "to-dict" => {
                let mut pairs: Vec<(String, Value)> = Vec::new();
                for value in values {
                    let pair = value
                        .array()
                        .map_err(|_| Error::new("expected (str, any) pairs"))?;
                    let [key, value]: [Value; 2] = pair
                        .try_into()
                        .map_err(|_| Error::new("expected pairs of length 2"))?;
                    let key = key.text()?;
                    match pairs.iter_mut().find(|(existing, _)| *existing == key) {
                        Some(pair) => pair.1 = value,
                        None => pairs.push((key, value)),
                    }
                }
                Value::Dict(pairs)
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

/// A stable merge sort whose comparison can fail, and which never panics on
/// an order that is not total. `in_order(a, b)` says whether `a` may stay
/// before `b`.
fn merge_sort<T>(
    items: Vec<T>,
    in_order: &mut dyn FnMut(&T, &T) -> Result<bool>,
) -> Result<Vec<T>> {
    if items.len() <= 1 {
        return Ok(items);
    }
    let mut items = items;
    let right = items.split_off(items.len() / 2);
    let left = merge_sort(items, in_order)?;
    let right = merge_sort(right, in_order)?;
    let mut out = Vec::with_capacity(left.len() + right.len());
    let (mut left, mut right) = (left.into_iter().peekable(), right.into_iter().peekable());
    while let (Some(a), Some(b)) = (left.peek(), right.peek()) {
        if in_order(a, b)? {
            out.push(left.next().expect("peeked"));
        } else {
            out.push(right.next().expect("peeked"));
        }
    }
    out.extend(left);
    out.extend(right);
    Ok(out)
}
