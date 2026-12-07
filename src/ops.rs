//! Operators on values, following `typst-eval/src/ops.rs`.

use std::cmp::Ordering;

use crate::Error;
use crate::content::Content;
use crate::value::{Func, Result, Value};

/// The most elements a repetition may produce.
const MAX_REPEAT: usize = 100_000;

fn mismatch(verb: &str, a: &Value, joiner: &str, b: &Value) -> Error {
    Error::new(format!("cannot {verb} {} {joiner} {}", a.kind(), b.kind()))
}

fn too_large() -> Error {
    Error::new("value is too large")
}

/// Joins the values of consecutive statements in a block or a loop.
pub fn join(a: Value, b: Value) -> Result<Value> {
    use Value::*;
    Ok(match (a, b) {
        (a, None) => a,
        (None, b) => b,
        (Symbol(a), Symbol(b)) => Str(format!("{}{}", a.get(), b.get())),
        (Str(a), Str(b)) => Str(a + &b),
        (Str(a), Symbol(b)) => Str(a + b.get()),
        (Symbol(a), Str(b)) => Str(a.get().to_string() + &b),
        (Content(a), Content(b)) => Content(a.join(b)),
        (Content(a), Symbol(b)) => Content(a.join(self::Content::Symbol(b.get().into()))),
        (Content(a), Str(b)) => Content(a.join(self::Content::Text(b))),
        (Str(a), Content(b)) => Content(self::Content::Text(a).join(b)),
        (Symbol(a), Content(b)) => Content(self::Content::Symbol(a.get().into()).join(b)),
        (Array(mut a), Array(b)) => {
            a.extend(b);
            Array(a)
        }
        (Dict(a), Dict(b)) => Dict(merge(a, b)),
        (a, b) => return Err(mismatch("join", &a, "with", &b)),
    })
}

fn merge(mut a: Vec<(String, Value)>, b: Vec<(String, Value)>) -> Vec<(String, Value)> {
    for (key, value) in b {
        match a.iter_mut().find(|(existing, _)| *existing == key) {
            Some(pair) => pair.1 = value,
            None => a.push((key, value)),
        }
    }
    a
}

/// A relative length from a field computes like any other.
fn plain(value: Value) -> Value {
    match value {
        Value::Relative(size) => Value::Rel(size),
        other => other,
    }
}

pub fn add(a: Value, b: Value) -> Result<Value> {
    let (a, b) = (plain(a), plain(b));
    use Value::*;
    Ok(match (a, b) {
        (a, None) => a,
        (None, b) => b,
        (Angle(a), Angle(b)) => Angle(a + b),
        (Int(a), Int(b)) => Int(a.checked_add(b).ok_or_else(too_large)?),
        (Int(a), Float(b)) => Float(a as f64 + b),
        (Float(a), Int(b)) => Float(a + b as f64),
        (Float(a), Float(b)) => Float(a + b),
        (Rel(a), Rel(b)) => Rel(a.zip(b, |a, b| a + b)),
        (Fraction(a), Fraction(b)) => Fraction(a + b),
        // A thickness and a paint make a stroke, and an alignment along
        // each axis makes one for both.
        (Rel(_), Opaque("color") | Color(_)) | (Opaque("color") | Color(_), Rel(_)) => {
            Opaque("stroke")
        }
        (Align(_), Opaque("alignment")) | (Opaque("alignment"), Align(_)) => Opaque("alignment"),
        (a @ (Int(_) | Float(_) | Rel(_) | Fraction(_) | Bool(_)), b) => {
            return Err(mismatch("add", &a, "and", &b));
        }
        // Everything else adds the way it joins.
        (a, b) => {
            let (left, right) = (a.kind(), b.kind());
            return join(a, b).map_err(|_| Error::new(format!("cannot add {left} and {right}")));
        }
    })
}

pub fn sub(a: Value, b: Value) -> Result<Value> {
    let (a, b) = (plain(a), plain(b));
    use Value::*;
    Ok(match (a, b) {
        (Int(a), Int(b)) => Int(a.checked_sub(b).ok_or_else(too_large)?),
        (Int(a), Float(b)) => Float(a as f64 - b),
        (Float(a), Int(b)) => Float(a - b as f64),
        (Float(a), Float(b)) => Float(a - b),
        (Rel(a), Rel(b)) => Rel(a.zip(b, |a, b| a - b)),
        (Fraction(a), Fraction(b)) => Fraction(a - b),
        (Angle(a), Angle(b)) => Angle(a - b),
        (a, b) => return Err(mismatch("subtract", &b, "from", &a)),
    })
}

pub fn mul(a: Value, b: Value) -> Result<Value> {
    let (a, b) = (plain(a), plain(b));
    use Value::*;
    Ok(match (a, b) {
        (Int(a), Int(b)) => Int(a.checked_mul(b).ok_or_else(too_large)?),
        (Int(a), Float(b)) => Float(a as f64 * b),
        (Float(a), Int(b)) => Float(a * b as f64),
        (Float(a), Float(b)) => Float(a * b),
        (Rel(size), Int(by)) | (Int(by), Rel(size)) => Rel(size.map(|part| part * by as f64)),
        (Rel(size), Float(by)) | (Float(by), Rel(size)) => Rel(size.map(|part| part * by)),
        (Fraction(a), Int(b)) | (Int(b), Fraction(a)) => Fraction(a * b as f64),
        (Fraction(a), Float(b)) | (Float(b), Fraction(a)) => Fraction(a * b),
        (Angle(a), Int(b)) | (Int(b), Angle(a)) => Angle(a * b as f64),
        (Angle(a), Float(b)) | (Float(b), Angle(a)) => Angle(a * b),
        (Str(text), Int(times)) | (Int(times), Str(text)) => {
            Str(text.repeat(repetitions(times, text.len())?))
        }
        (Array(values), Int(times)) | (Int(times), Array(values)) => {
            let times = repetitions(times, values.len())?;
            Array(std::iter::repeat_n(values, times).flatten().collect())
        }
        (Content(content), Int(times)) | (Int(times), Content(content)) => {
            let times = repetitions(times, 1)?;
            Content(self::Content::Seq(vec![content; times]))
        }
        (a, b) => return Err(mismatch("multiply", &a, "with", &b)),
    })
}

fn repetitions(times: i64, len: usize) -> Result<usize> {
    let times = usize::try_from(times).map_err(|_| Error::new("number must be at least zero"))?;
    if times.saturating_mul(len.max(1)) > MAX_REPEAT {
        return Err(too_large());
    }
    Ok(times)
}

pub fn div(a: Value, b: Value) -> Result<Value> {
    let (a, b) = (plain(a), plain(b));
    use Value::*;
    let zero = matches!(b, Int(0)) || matches!(b, Float(by) if by == 0.0);
    if zero {
        return Err(Error::new("cannot divide by zero"));
    }
    Ok(match (a, b) {
        (Int(a), Int(b)) => Float(a as f64 / b as f64),
        (Int(a), Float(b)) => Float(a as f64 / b),
        (Float(a), Int(b)) => Float(a / b as f64),
        (Float(a), Float(b)) => Float(a / b),
        (Rel(size), Int(by)) => Rel(size.map(|part| part / by as f64)),
        (Rel(size), Float(by)) => Rel(size.map(|part| part / by)),
        (Fraction(a), Int(b)) => Fraction(a / b as f64),
        (Fraction(a), Float(b)) => Fraction(a / b),
        (Angle(a), Int(b)) => Angle(a / b as f64),
        (Angle(a), Float(b)) => Angle(a / b),
        (Angle(a), Angle(b)) => Float(a / b),
        (a, b) => return Err(mismatch("divide", &a, "by", &b)),
    })
}

pub fn neg(value: Value) -> Result<Value> {
    let value = plain(value);
    use Value::*;
    Ok(match value {
        Int(value) => Int(value.checked_neg().ok_or_else(too_large)?),
        Float(value) => Float(-value),
        Rel(size) => Rel(size.map(|part| -part)),
        Fraction(value) => Fraction(-value),
        Angle(value) => Angle(-value),
        other => {
            return Err(Error::new(format!(
                "cannot apply unary '-' to {}",
                other.kind()
            )));
        }
    })
}

pub fn pos(value: Value) -> Result<Value> {
    match value {
        Value::Int(_) | Value::Float(_) | Value::Rel(_) | Value::Fraction(_) | Value::Angle(_) => {
            Ok(value)
        }
        other => Err(Error::new(format!(
            "cannot apply unary '+' to {}",
            other.kind()
        ))),
    }
}

pub fn not(value: Value) -> Result<Value> {
    match value {
        Value::Bool(value) => Ok(Value::Bool(!value)),
        other => Err(Error::new(format!(
            "cannot apply 'not' to {}",
            other.kind()
        ))),
    }
}

pub fn equal(a: &Value, b: &Value) -> bool {
    if let (Value::Relative(a) | Value::Rel(a), Value::Relative(b) | Value::Rel(b)) = (a, b) {
        return a == b;
    }
    use Value::*;
    match (a, b) {
        (None, None) | (Auto, Auto) => true,
        (Bool(a), Bool(b)) => a == b,
        (Int(a), Int(b)) => a == b,
        (Float(a), Float(b)) => a == b,
        (Int(a), Float(b)) | (Float(b), Int(a)) => *a as f64 == *b,
        (Str(a), Str(b)) => a == b,
        (Rel(a), Rel(b)) => a == b,
        (Fraction(a), Fraction(b)) => a == b,
        (Angle(a), Angle(b)) => a == b,
        (Align(a), Align(b)) => a == b,
        (Symbol(a), Symbol(b)) => a.get() == b.get(),
        (Content(a), Content(b)) => a == b,
        (Array(a), Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b)),
        (Dict(a), Dict(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, value)| {
                    b.iter()
                        .any(|(other, found)| key == other && equal(value, found))
                })
        }
        (Func(self::Func::Closure(a)), Func(self::Func::Closure(b))) => std::rc::Rc::ptr_eq(a, b),
        (Func(self::Func::With(a)), Func(self::Func::With(b))) => std::rc::Rc::ptr_eq(a, b),
        // Types compare as types, so that `type(x) == int` holds.
        (Func(self::Func::Native(a)), Func(self::Func::Native(b))) => {
            (a.type_name().is_some() && a.type_name() == b.type_name())
                || (a.element().is_some() && a.element() == b.element())
        }
        (Opaque(a), Opaque(b)) => a == b,
        (Color(a), Color(b)) => a == b,
        (Regex(a), Regex(b)) => a == b,
        _ => false,
    }
}

pub fn compare(a: &Value, b: &Value) -> Result<Ordering> {
    use Value::*;
    let ordering = match (a, b) {
        (Bool(a), Bool(b)) => a.partial_cmp(b),
        (Int(a), Int(b)) => a.partial_cmp(b),
        (Float(a), Float(b)) => a.partial_cmp(b),
        (Int(a), Float(b)) => (*a as f64).partial_cmp(b),
        (Float(a), Int(b)) => a.partial_cmp(&(*b as f64)),
        (Str(a), Str(b)) => a.partial_cmp(b),
        (Fraction(a), Fraction(b)) => a.partial_cmp(b),
        (Angle(a), Angle(b)) => a.partial_cmp(b),
        (Rel(a), Rel(b)) if a.em == 0.0 && b.em == 0.0 && a.pt == 0.0 && b.pt == 0.0 => {
            a.ratio.partial_cmp(&b.ratio)
        }
        (Rel(a), Rel(b)) if a.ratio == 0.0 && b.ratio == 0.0 && a.em == 0.0 && b.em == 0.0 => {
            a.pt.partial_cmp(&b.pt)
        }
        (Rel(a), Rel(b)) if a.ratio == 0.0 && b.ratio == 0.0 && a.pt == 0.0 && b.pt == 0.0 => {
            a.em.partial_cmp(&b.em)
        }
        _ => Option::None,
    };
    ordering.ok_or_else(|| mismatch("compare", a, "and", b))
}

/// Whether `a` is in `b`. `None` if the two cannot be tested.
pub fn contains(a: &Value, b: &Value) -> Result<bool> {
    use Value::*;
    Ok(match (a, b) {
        (Str(a), Str(b)) => b.contains(a.as_str()),
        #[allow(unreachable_code, unused_variables)]
        (Regex(a), Str(b)) => crate::pattern::Pattern::Regex(a.clone()).find(b).is_some(),
        (Str(a), Dict(b)) => b.iter().any(|(key, _)| key == a),
        (a, Array(b)) => b.iter().any(|value| equal(a, value)),
        (a, b) => {
            return Err(Error::new(format!(
                "cannot apply 'in' to {} and {}",
                a.kind(),
                b.kind()
            )));
        }
    })
}
