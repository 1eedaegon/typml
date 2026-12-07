//! The `calc` module: functions on numbers.
//!
//! Typst computes these with the `libm` crate, whose results can differ from
//! the standard library in the last digit, so this does the same.

use crate::Error;
use crate::ir::Rel;
use crate::library::Native;
use crate::ops;
use crate::value::{Args, Func, Result, Value};

fn native(function: Calc) -> Value {
    Value::Func(Func::Native(Native::Calc(function)))
}

#[derive(Clone, Copy)]
pub enum Calc {
    Abs,
    Pow,
    Sqrt,
    Floor,
    Ceil,
    Round,
    Trunc,
    Min,
    Max,
    Rem,
    Quo,
    Even,
    Odd,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Exp,
    Ln,
    Log,
    Fact,
    Binom,
    Gcd,
    Lcm,
    Clamp,
    Norm,
    Sinh,
    Cosh,
    Tanh,
}

/// A member of the `calc` module.
impl Calc {
    /// The name of the function in `calc`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Abs => "abs",
            Self::Pow => "pow",
            Self::Sqrt => "sqrt",
            Self::Floor => "floor",
            Self::Ceil => "ceil",
            Self::Round => "round",
            Self::Trunc => "trunc",
            Self::Min => "min",
            Self::Max => "max",
            Self::Rem => "rem",
            Self::Quo => "quo",
            Self::Even => "even",
            Self::Odd => "odd",
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tan => "tan",
            Self::Asin => "asin",
            Self::Acos => "acos",
            Self::Atan => "atan",
            Self::Exp => "exp",
            Self::Ln => "ln",
            Self::Log => "log",
            Self::Fact => "fact",
            Self::Binom => "binom",
            Self::Gcd => "gcd",
            Self::Lcm => "lcm",
            Self::Clamp => "clamp",
            Self::Norm => "norm",
            Self::Sinh => "sinh",
            Self::Cosh => "cosh",
            Self::Tanh => "tanh",
        }
    }
}

pub fn member(name: &str) -> Option<Value> {
    Some(match name {
        "pi" => Value::Float(std::f64::consts::PI),
        "tau" => Value::Float(std::f64::consts::TAU),
        "e" => Value::Float(std::f64::consts::E),
        "inf" => Value::Float(f64::INFINITY),
        "abs" => native(Calc::Abs),
        "pow" => native(Calc::Pow),
        "sqrt" => native(Calc::Sqrt),
        "floor" => native(Calc::Floor),
        "ceil" => native(Calc::Ceil),
        "round" => native(Calc::Round),
        "trunc" => native(Calc::Trunc),
        "min" => native(Calc::Min),
        "max" => native(Calc::Max),
        "rem" => native(Calc::Rem),
        "quo" => native(Calc::Quo),
        "even" => native(Calc::Even),
        "odd" => native(Calc::Odd),
        "sin" => native(Calc::Sin),
        "cos" => native(Calc::Cos),
        "tan" => native(Calc::Tan),
        "asin" => native(Calc::Asin),
        "acos" => native(Calc::Acos),
        "atan" => native(Calc::Atan),
        "exp" => native(Calc::Exp),
        "ln" => native(Calc::Ln),
        "log" => native(Calc::Log),
        "fact" => native(Calc::Fact),
        "binom" => native(Calc::Binom),
        "gcd" => native(Calc::Gcd),
        "lcm" => native(Calc::Lcm),
        "clamp" => native(Calc::Clamp),
        "norm" => native(Calc::Norm),
        "sinh" => native(Calc::Sinh),
        "cosh" => native(Calc::Cosh),
        "tanh" => native(Calc::Tanh),
        _ => return None,
    })
}

impl Calc {
    pub fn call(self, args: &mut Args) -> Result<Value> {
        fn number(value: &Value) -> Result<f64> {
            match value {
                Value::Int(value) => Ok(*value as f64),
                Value::Float(value) => Ok(*value),
                other => Err(Error::new(format!(
                    "expected integer or float, found {}",
                    other.kind()
                ))),
            }
        }
        let rounded = |value: Value, round: fn(f64) -> f64| match value {
            Value::Int(value) => Ok(Value::Int(value)),
            other => number(&other).map(|value| Value::Int(round(value) as i64)),
        };

        match self {
            Self::Abs => match args.expect_value("value")? {
                Value::Int(value) => Ok(Value::Int(value.abs())),
                Value::Float(value) => Ok(Value::Float(value.abs())),
                Value::Rel(size) => Ok(Value::Rel(Rel {
                    ratio: size.ratio.abs(),
                    em: size.em.abs(),
                    pt: size.pt.abs(),
                })),
                other => Err(Error::new(format!(
                    "expected integer, float, length or ratio, found {}",
                    other.kind()
                ))),
            },
            Self::Pow => {
                let base = args.expect_value("base")?;
                let exponent = args.expect_value("exponent")?;
                match (&base, &exponent) {
                    (Value::Int(base), Value::Int(exponent)) if *exponent >= 0 => {
                        let exponent = u32::try_from(*exponent)
                            .map_err(|_| Error::new("exponent is too large"))?;
                        base.checked_pow(exponent)
                            .map(Value::Int)
                            .ok_or_else(|| Error::new("the result is too large"))
                    }
                    _ => {
                        let (a, b) = (number(&base)?, number(&exponent)?);
                        let result = if a == std::f64::consts::E {
                            libm::exp(b)
                        } else if a == 2.0 {
                            libm::exp2(b)
                        } else if let Value::Int(exponent) = exponent {
                            a.powi(exponent as i32)
                        } else {
                            libm::pow(a, b)
                        };
                        if result.is_nan() {
                            return Err(Error::new("the result is not a real number"));
                        }
                        Ok(Value::Float(result))
                    }
                }
            }
            Self::Sqrt => {
                let value = number(&args.expect_value("value")?)?;
                if value < 0.0 {
                    return Err(Error::new("cannot take square root of negative number"));
                }
                Ok(Value::Float(value.sqrt()))
            }
            Self::Floor => rounded(args.expect_value("value")?, f64::floor),
            Self::Ceil => rounded(args.expect_value("value")?, f64::ceil),
            Self::Trunc => rounded(args.expect_value("value")?, f64::trunc),
            Self::Round => {
                let digits = args.named("digits").map_or(Ok(0), Value::int)?;
                let digits = i16::try_from(digits)
                    .map_err(|_| Error::new("the number of digits is out of range"))?;
                match args.expect_value("value")? {
                    Value::Int(value) if digits >= 0 => Ok(Value::Int(value)),
                    Value::Int(value) => typst_utils::round_int_with_precision(value, digits)
                        .map(Value::Int)
                        .ok_or_else(|| Error::new("the result is too large")),
                    other => Ok(Value::Float(typst_utils::round_with_precision(
                        number(&other)?,
                        digits,
                    ))),
                }
            }
            Self::Sinh => Ok(Value::Float(libm::sinh(number(
                &args.expect_value("value")?,
            )?))),
            Self::Cosh => Ok(Value::Float(libm::cosh(number(
                &args.expect_value("value")?,
            )?))),
            Self::Tanh => Ok(Value::Float(libm::tanh(number(
                &args.expect_value("value")?,
            )?))),
            Self::Min | Self::Max => {
                let mut best = args.expect_value("value")?;
                while let Some(value) = args.next() {
                    let ordering = ops::compare(&value, &best)?;
                    let better = if matches!(self, Self::Min) {
                        ordering.is_lt()
                    } else {
                        ordering.is_gt()
                    };
                    if better {
                        best = value;
                    }
                }
                Ok(best)
            }
            Self::Rem | Self::Quo => {
                let dividend = args.expect_value("dividend")?;
                let divisor = args.expect_value("divisor")?;
                if number(&divisor)? == 0.0 {
                    return Err(Error::new("divisor must not be zero"));
                }
                match (self, &dividend, &divisor) {
                    (Self::Rem, Value::Int(a), Value::Int(b)) => Ok(Value::Int(a % b)),
                    (Self::Rem, a, b) => Ok(Value::Float(number(a)? % number(b)?)),
                    (_, Value::Int(a), Value::Int(b)) => {
                        // The quotient is rounded down, not towards zero.
                        let rounds_up = a % b != 0 && (*a < 0) != (*b < 0);
                        Ok(Value::Int(a / b - i64::from(rounds_up)))
                    }
                    (_, a, b) => Ok(Value::Int((number(a)? / number(b)?).floor() as i64)),
                }
            }
            Self::Sin | Self::Cos | Self::Tan => {
                // Typst uses `libm`, whose results can differ from the standard
                // library in the last digit.
                let angle = match args.expect_value("angle")? {
                    Value::Angle(radians) => radians,
                    other => number(&other)?,
                };
                Ok(Value::Float(match self {
                    Self::Sin => libm::sin(angle),
                    Self::Cos => libm::cos(angle),
                    _ => libm::tan(angle),
                }))
            }
            Self::Asin | Self::Acos | Self::Atan => {
                let value = number(&args.expect_value("value")?)?;
                if !matches!(self, Self::Atan) && !(-1.0..=1.0).contains(&value) {
                    return Err(Error::new("value must be between -1 and 1"));
                }
                Ok(Value::Angle(match self {
                    Self::Asin => libm::asin(value),
                    Self::Acos => libm::acos(value),
                    _ => libm::atan(value),
                }))
            }
            Self::Exp => {
                let result = libm::exp(number(&args.expect_value("exponent")?)?);
                if result.is_nan() {
                    return Err(Error::new("the result is not a real number"));
                }
                Ok(Value::Float(result))
            }
            Self::Ln | Self::Log => {
                let base = match args.named("base") {
                    Some(base) => number(&base)?,
                    None => 10.0,
                };
                let value = number(&args.expect_value("value")?)?;
                if value <= 0.0 {
                    return Err(Error::new("value must be strictly positive"));
                }
                Ok(Value::Float(match self {
                    Self::Ln => libm::log(value),
                    _ if base == std::f64::consts::E => libm::log(value),
                    _ if base == 2.0 => libm::log2(value),
                    _ if base == 10.0 => libm::log10(value),
                    _ => libm::log(value) / libm::log(base),
                }))
            }
            Self::Fact => {
                let n = args.expect_value("number")?.int()?;
                if n < 0 {
                    return Err(Error::new("number must be at least zero"));
                }
                (1..=n)
                    .try_fold(1i64, |product, factor| product.checked_mul(factor))
                    .map(Value::Int)
                    .ok_or_else(|| Error::new("the result is too large"))
            }
            Self::Binom => {
                let n = args.expect_value("n")?.int()?;
                let k = args.expect_value("k")?.int()?;
                if n < 0 || k < 0 {
                    return Err(Error::new("number must be at least zero"));
                }
                if k > n {
                    return Ok(Value::Int(0));
                }
                let k = k.min(n - k);
                (0..k)
                    .try_fold(1i64, |result, i| {
                        result.checked_mul(n - i).map(|product| product / (i + 1))
                    })
                    .map(Value::Int)
                    .ok_or_else(|| Error::new("the result is too large"))
            }
            Self::Gcd | Self::Lcm => {
                let a = args.expect_value("a")?.int()?;
                let b = args.expect_value("b")?.int()?;
                let gcd = |mut a: i64, mut b: i64| {
                    while b != 0 {
                        (a, b) = (b, a % b);
                    }
                    a.abs()
                };
                if matches!(self, Self::Gcd) {
                    return Ok(Value::Int(gcd(a, b)));
                }
                if a == 0 || b == 0 {
                    return Ok(Value::Int(0));
                }
                (a / gcd(a, b))
                    .checked_mul(b)
                    .map(|product| Value::Int(product.abs()))
                    .ok_or_else(|| Error::new("the result is too large"))
            }
            Self::Clamp => {
                let value = args.expect_value("value")?;
                let min = args.expect_value("min")?;
                let max = args.expect_value("max")?;
                if ops::compare(&max, &min)?.is_lt() {
                    return Err(Error::new("max must be greater than or equal to min"));
                }
                Ok(if ops::compare(&value, &min)?.is_lt() {
                    min
                } else if ops::compare(&value, &max)?.is_gt() {
                    max
                } else {
                    value
                })
            }
            Self::Norm => {
                let p = match args.named("p") {
                    Some(p) => number(&p)?,
                    None => 2.0,
                };
                if p <= 0.0 {
                    return Err(Error::new("p must be greater than zero"));
                }
                let mut values = Vec::new();
                while let Some(value) = args.next() {
                    values.push(number(&value)?.abs());
                }
                let max = values.iter().copied().fold(0.0, f64::max);
                // Dividing by the largest value first keeps the powers from
                // overflowing.
                Ok(Value::Float(if p.is_infinite() || max == 0.0 {
                    max
                } else {
                    let sum: f64 = values.iter().map(|v| libm::pow(v / max, p)).sum();
                    max * libm::pow(sum, 1.0 / p)
                }))
            }
            Self::Even => Ok(Value::Bool(args.expect_value("value")?.int()? % 2 == 0)),
            Self::Odd => Ok(Value::Bool(args.expect_value("value")?.int()? % 2 != 0)),
        }
    }
}
