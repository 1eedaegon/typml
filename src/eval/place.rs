//! Writing to variables and into the arrays and dictionaries they hold.

use typst_syntax::ast::{self, AstNode};

use super::Vm;
use crate::Error;
use crate::ops;
use crate::value::{Args, Result, Value};

/// Whether a method changes the array or dictionary it is called on.
pub(super) fn is_mutating(method: &str) -> bool {
    matches!(method, "push" | "pop" | "insert" | "remove")
}

/// Resolves an index that may count from the end.
fn locate(index: i64, len: usize) -> Result<usize> {
    let resolved = if index >= 0 {
        index
    } else {
        len as i64 + index
    };
    usize::try_from(resolved)
        .ok()
        .filter(|&i| i < len)
        .ok_or_else(|| out_of_bounds(index, len))
}

fn out_of_bounds(index: i64, len: usize) -> Error {
    Error::new(format!(
        "array index out of bounds (index: {index}, len: {len})"
    ))
}

fn missing_key(key: &str) -> Error {
    Error::new(format!("dictionary does not contain key \"{key}\""))
}

impl Vm {
    /// The variable with this name, for writing.
    fn slot(&mut self, name: &str) -> Result<&mut Value> {
        let captured = self.captured;
        let (index, slot) = self
            .scopes
            .iter_mut()
            .enumerate()
            .rev()
            .find_map(|(index, scope)| {
                let slot = scope
                    .iter_mut()
                    .rev()
                    .find(|(existing, _)| existing == name)?;
                Some((index, slot))
            })
            .ok_or_else(|| Error::new(format!("unknown variable: {name}")))?;
        if index < captured {
            return Err(Error::new(
                "variables from outside the function are read-only and cannot be modified",
            ));
        }
        Ok(&mut slot.1)
    }

    /// The place an expression names: a variable, a field of a dictionary,
    /// or an element reached with `at`, `first` or `last`.
    fn place(&mut self, expr: ast::Expr) -> Result<&mut Value> {
        match expr {
            ast::Expr::Ident(ident) => self.slot(ident.as_str()),
            ast::Expr::Parenthesized(inner) => self.place(inner.expr()),
            ast::Expr::FieldAccess(access) => {
                let key = access.field().as_str().to_string();
                match self.place(access.target())? {
                    Value::Dict(pairs) => pairs
                        .iter_mut()
                        .find(|(existing, _)| *existing == key)
                        .map(|(_, value)| value)
                        .ok_or_else(|| missing_key(&key)),
                    other => Err(Error::new(format!(
                        "cannot access `{key}` on {}",
                        other.kind()
                    ))),
                }
            }
            ast::Expr::FuncCall(call) => {
                let ast::Expr::FieldAccess(access) = call.callee() else {
                    return Err(Error::new("cannot mutate a temporary value"));
                };
                let method = access.field().as_str().to_string();
                let mut args = self.eval_args(call.args(), method.clone())?;
                let target = self.place(access.target())?;
                match (target, method.as_str()) {
                    (Value::Array(values), "at") => {
                        let index = args.expect_value("index")?.int()?;
                        let at = locate(index, values.len())?;
                        Ok(&mut values[at])
                    }
                    (Value::Array(values), "first") => values
                        .first_mut()
                        .ok_or_else(|| Error::new("array is empty")),
                    (Value::Array(values), "last") => values
                        .last_mut()
                        .ok_or_else(|| Error::new("array is empty")),
                    (Value::Dict(pairs), "at") => {
                        let key = args.expect_value("key")?.text()?;
                        pairs
                            .iter_mut()
                            .find(|(existing, _)| *existing == key)
                            .map(|(_, value)| value)
                            .ok_or_else(|| missing_key(&key))
                    }
                    _ => Err(Error::new("cannot mutate a temporary value")),
                }
            }
            _ => Err(Error::new("cannot mutate a temporary value")),
        }
    }

    /// Evaluates `=`, `+=`, `-=`, `*=` and `/=`.
    pub(super) fn assign(&mut self, binary: ast::Binary) -> Result<()> {
        let right = self.eval(binary.rhs())?;
        let op = binary.op();

        if let ast::BinOp::Assign = op {
            // Assigning to a field that does not exist yet adds it.
            if let ast::Expr::FieldAccess(access) = binary.lhs() {
                let key = access.field().as_str().to_string();
                return match self.place(access.target())? {
                    Value::Dict(pairs) => {
                        match pairs.iter_mut().find(|(existing, _)| *existing == key) {
                            Some(pair) => pair.1 = right,
                            None => pairs.push((key, right)),
                        }
                        Ok(())
                    }
                    other => Err(Error::new(format!(
                        "cannot access `{key}` on {}",
                        other.kind()
                    ))),
                };
            }
            *self.place(binary.lhs())? = right;
            return Ok(());
        }

        let slot = self.place(binary.lhs())?;
        let current = std::mem::replace(slot, Value::None);
        *slot = match op {
            ast::BinOp::AddAssign => ops::add(current, right)?,
            ast::BinOp::SubAssign => ops::sub(current, right)?,
            ast::BinOp::MulAssign => ops::mul(current, right)?,
            _ => ops::div(current, right)?,
        };
        Ok(())
    }

    /// Calls a method that changes the array or dictionary in a place.
    pub(super) fn mutate(
        &mut self,
        target: ast::Expr,
        method: &str,
        mut args: Args,
    ) -> Result<Value> {
        let source = target.to_untyped().full_text().to_string();
        let value = match (self.place(target)?, method) {
            (Value::Array(values), "push") => {
                values.push(args.expect_value("value")?);
                Value::None
            }
            (Value::Array(values), "pop") => {
                values.pop().ok_or_else(|| Error::new("array is empty"))?
            }
            (Value::Array(values), "insert") => {
                let index = args.expect_value("index")?.int()?;
                let value = args.expect_value("value")?;
                let len = values.len();
                let resolved = if index >= 0 {
                    index
                } else {
                    len as i64 + index
                };
                let at = usize::try_from(resolved)
                    .ok()
                    .filter(|&i| i <= len)
                    .ok_or_else(|| out_of_bounds(index, len))?;
                values.insert(at, value);
                Value::None
            }
            (Value::Array(values), "remove") => {
                let index = args.expect_value("index")?.int()?;
                let default = args.named("default");
                match (locate(index, values.len()), default) {
                    (Ok(at), _) => values.remove(at),
                    (Err(_), Some(default)) => default,
                    (Err(error), None) => return Err(error),
                }
            }
            (Value::Dict(pairs), "insert") => {
                let key = args.expect_value("key")?.text()?;
                let value = args.expect_value("value")?;
                match pairs.iter_mut().find(|(existing, _)| *existing == key) {
                    Some(pair) => pair.1 = value,
                    None => pairs.push((key, value)),
                }
                Value::None
            }
            (Value::Dict(pairs), "remove") => {
                let key = args.expect_value("key")?.text()?;
                let default = args.named("default");
                match pairs.iter().position(|(existing, _)| *existing == key) {
                    Some(at) => pairs.remove(at).1,
                    None => default.ok_or_else(|| missing_key(&key))?,
                }
            }
            (other, _) => {
                return Err(Error::new(format!(
                    "type {} has no method `{method}` (in `{source}`)",
                    other.kind()
                )));
            }
        };
        args.finish()?;
        Ok(value)
    }
}
