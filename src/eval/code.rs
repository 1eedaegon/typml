//! Code inside an equation: expressions, bindings, control flow and calls.

use std::rc::Rc;

use typst_syntax::ast::{self, AstNode};

use super::place::is_mutating;
use super::{Flow, Vm};
use crate::Error;
use crate::content::{Content, StyleChange};
use crate::ir::Rel;
use crate::library::Native;
use crate::ops;
use crate::value::{Args, Closure, Func, Result, Value};

impl Vm {
    pub(super) fn eval_code(&mut self, expr: ast::Expr) -> Result<Value> {
        Ok(match expr {
            ast::Expr::Str(text) => Value::Str(text.get().to_string()),
            ast::Expr::None(_) => Value::None,
            ast::Expr::Auto(_) => Value::Auto,
            ast::Expr::Bool(value) => Value::Bool(value.get()),
            ast::Expr::Int(value) => Value::Int(value.get()),
            ast::Expr::Float(value) => Value::Float(value.get()),
            ast::Expr::Numeric(value) => numeric(value.get()),
            ast::Expr::Ident(ident) => self.code_variable(ident.as_str())?,
            ast::Expr::Parenthesized(inner) => self.eval(inner.expr())?,
            ast::Expr::Array(array) => {
                let mut values = Vec::new();
                for item in array.items() {
                    match item {
                        ast::ArrayItem::Pos(expr) => values.push(self.eval(expr)?),
                        ast::ArrayItem::Spread(spread) => match self.eval(spread.expr())? {
                            Value::None => {}
                            Value::Array(more) => values.extend(more),
                            other => {
                                return Err(Error::new(format!(
                                    "cannot spread {} into array",
                                    other.kind()
                                )));
                            }
                        },
                    }
                }
                Value::Array(values)
            }
            ast::Expr::Dict(dict) => {
                let mut pairs: Vec<(String, Value)> = Vec::new();
                for item in dict.items() {
                    let (key, value) = match item {
                        ast::DictItem::Named(named) => {
                            (named.name().as_str().to_string(), self.eval(named.expr())?)
                        }
                        ast::DictItem::Keyed(keyed) => {
                            (self.eval(keyed.key())?.text()?, self.eval(keyed.expr())?)
                        }
                        ast::DictItem::Spread(spread) => {
                            match self.eval(spread.expr())? {
                                Value::None => {}
                                Value::Dict(more) => {
                                    for (key, value) in more {
                                        pairs.retain(|(existing, _)| *existing != key);
                                        pairs.push((key, value));
                                    }
                                }
                                other => {
                                    return Err(Error::new(format!(
                                        "cannot spread {} into dictionary",
                                        other.kind()
                                    )));
                                }
                            }
                            continue;
                        }
                    };
                    pairs.retain(|(existing, _)| *existing != key);
                    pairs.push((key, value));
                }
                Value::Dict(pairs)
            }
            ast::Expr::FieldAccess(access) => {
                let target = self.eval(access.target())?;
                self.field(target, access.field().as_str())?
            }
            ast::Expr::FuncCall(call) => self.eval_call(call)?,
            ast::Expr::Unary(unary) => {
                let value = self.eval(unary.expr())?;
                match unary.op() {
                    ast::UnOp::Pos => ops::pos(value)?,
                    ast::UnOp::Neg => ops::neg(value)?,
                    ast::UnOp::Not => ops::not(value)?,
                }
            }
            ast::Expr::Binary(binary) => self.eval_binary(binary)?,
            ast::Expr::CodeBlock(block) => self.scoped(|vm| vm.eval_block(block.body().exprs()))?,
            ast::Expr::ContentBlock(block) => self
                .scoped(|vm| vm.eval_markup(block.body()))
                .map(Value::Content)?,
            ast::Expr::Closure(closure) => self.closure(closure)?,
            ast::Expr::LetBinding(binding) => {
                let value = match binding.init() {
                    Some(init) => self.eval(init)?,
                    None => Value::None,
                };
                match binding.kind() {
                    ast::LetBindingKind::Normal(pattern) => self.bind(pattern, value)?,
                    ast::LetBindingKind::Closure(name) => self.define(name.as_str(), value),
                }
                Value::None
            }
            ast::Expr::Conditional(conditional) => {
                if self.eval(conditional.condition())?.bool()? {
                    self.eval(conditional.if_body())?
                } else if let Some(body) = conditional.else_body() {
                    self.eval(body)?
                } else {
                    Value::None
                }
            }
            ast::Expr::WhileLoop(while_loop) => {
                let mut output = Value::None;
                while self.eval(while_loop.condition())?.bool()? {
                    let value = self.eval(while_loop.body())?;
                    output = ops::join(output, value)?;
                    if self.leave_loop() {
                        break;
                    }
                }
                output
            }
            ast::Expr::ForLoop(for_loop) => self.eval_for(for_loop)?,
            // Nothing here depends on where in the document the equation is.
            ast::Expr::Contextual(contextual) => self.eval_contextual(contextual)?,
            ast::Expr::LoopBreak(_) => {
                self.flow = Some(Flow::Break);
                Value::None
            }
            ast::Expr::LoopContinue(_) => {
                self.flow = Some(Flow::Continue);
                Value::None
            }
            ast::Expr::FuncReturn(func_return) => {
                let value = match func_return.body() {
                    Some(body) => Some(self.eval(body)?),
                    None => None,
                };
                self.flow = Some(Flow::Return(value));
                Value::None
            }
            ast::Expr::ModuleImport(import) => {
                self.eval_import(import)?;
                Value::None
            }
            ast::Expr::ModuleInclude(include) => Value::Content(self.eval_include(include)?),
            other => {
                let source = other.to_untyped().full_text();
                return Err(Error::unsupported(format!("`{source}`")));
            }
        })
    }

    fn eval_for(&mut self, for_loop: ast::ForLoop) -> Result<Value> {
        let items: Vec<Value> = match self.eval(for_loop.iterable())? {
            Value::Array(values) => values,
            Value::Str(text) => text.chars().map(|c| Value::Str(c.to_string())).collect(),
            Value::Dict(pairs) => pairs
                .into_iter()
                .map(|(key, value)| Value::Array(vec![Value::Str(key), value]))
                .collect(),
            other => return Err(Error::new(format!("cannot loop over {}", other.kind()))),
        };
        let mut output = Value::None;
        for item in items {
            let value = self.scoped(|vm| {
                vm.bind(for_loop.pattern(), item)?;
                vm.eval(for_loop.body())
            })?;
            output = ops::join(output, value)?;
            if self.leave_loop() {
                break;
            }
        }
        Ok(output)
    }

    /// Clears `break` and `continue` at the end of an iteration. Returns
    /// whether the loop ends here.
    fn leave_loop(&mut self) -> bool {
        match self.flow {
            Some(Flow::Break) => {
                self.flow = None;
                true
            }
            Some(Flow::Continue) => {
                self.flow = None;
                false
            }
            Some(Flow::Return(_)) => true,
            None => false,
        }
    }

    /// Evaluates statements and joins their values.
    pub(super) fn eval_block<'a>(
        &mut self,
        mut exprs: impl Iterator<Item = ast::Expr<'a>>,
    ) -> Result<Value> {
        let mut output = Value::None;
        while let Some(expr) = exprs.next() {
            // A set or show rule applies to what follows it in the block.
            if let Some(rule) = self.eval_rule(expr)? {
                let rest = self.deeper(|vm| vm.eval_block(exprs))?.display()?;
                return ops::join(output, Value::Content(self.apply_rule(rule, rest)?));
            }
            let value = self.eval(expr)?;
            output = ops::join(output, value)?;
            if self.flow.is_some() {
                break;
            }
        }
        Ok(output)
    }

    pub(super) fn eval_markup(&mut self, markup: ast::Markup) -> Result<Content> {
        self.eval_markup_exprs(markup.exprs())
    }

    fn eval_markup_exprs<'a>(
        &mut self,
        mut exprs: impl Iterator<Item = ast::Expr<'a>>,
    ) -> Result<Content> {
        // As in Typst, markup of one element is that element, not a
        // sequence of one.
        let mut parts = Vec::new();
        while let Some(expr) = exprs.next() {
            if let Some(rule) = self.eval_rule(expr)? {
                let rest = self.deeper(|vm| vm.eval_markup_exprs(exprs))?;
                parts.push(self.apply_rule(rule, rest)?);
                break;
            }
            match self.eval_display(expr)? {
                Content::Seq(children) => parts.extend(children),
                part => parts.push(part),
            }
            if self.flow.is_some() {
                break;
            }
        }
        Ok(Content::sequence(parts))
    }

    /// Evaluates a set rule into the changes it makes.
    pub(super) fn eval_set(&mut self, set: ast::SetRule) -> Result<Vec<StyleChange>> {
        if let Some(condition) = set.condition()
            && !self.eval(condition)?.bool()?
        {
            return Ok(Vec::new());
        }
        let target = set.target();
        let name = target.to_untyped().full_text().to_string();
        let mut args = self.eval_args(set.args(), name)?;
        match self.eval(target)? {
            Value::Func(Func::Native(native)) => {
                if matches!(native, Native::Equation)
                    && let Some(numbering) = args.named("numbering")
                {
                    self.equation_numbering = numbering;
                }
                native.set_rule(args)
            }
            other => Err(Error::new(format!(
                "expected function, found {}",
                other.kind()
            ))),
        }
    }

    fn closure(&mut self, closure: ast::Closure) -> Result<Value> {
        let captured: Vec<(String, Value)> = self.scopes.iter().flatten().cloned().collect();
        for (_, value) in &captured {
            self.account(value)?;
        }
        Ok(Value::Func(Func::Closure(Rc::new(Closure {
            node: closure.to_untyped().clone(),
            captured,
        }))))
    }

    fn eval_binary(&mut self, binary: ast::Binary) -> Result<Value> {
        use ast::BinOp::*;
        let op = binary.op();

        // The logical operators only evaluate the right side when needed.
        if let And | Or = op {
            let left = self.eval(binary.lhs())?.bool()?;
            return Ok(Value::Bool(match (op, left) {
                (And, false) => false,
                (Or, true) => true,
                _ => self.eval(binary.rhs())?.bool()?,
            }));
        }

        if let Assign | AddAssign | SubAssign | MulAssign | DivAssign = op {
            self.assign(binary)?;
            return Ok(Value::None);
        }

        let left = self.eval(binary.lhs())?;
        let right = self.eval(binary.rhs())?;
        Ok(match op {
            Add => ops::add(left, right)?,
            Sub => ops::sub(left, right)?,
            Mul => ops::mul(left, right)?,
            Div => ops::div(left, right)?,
            Eq => Value::Bool(ops::equal(&left, &right)),
            Neq => Value::Bool(!ops::equal(&left, &right)),
            Lt => Value::Bool(ops::compare(&left, &right)?.is_lt()),
            Leq => Value::Bool(ops::compare(&left, &right)?.is_le()),
            Gt => Value::Bool(ops::compare(&left, &right)?.is_gt()),
            Geq => Value::Bool(ops::compare(&left, &right)?.is_ge()),
            In => Value::Bool(ops::contains(&left, &right)?),
            NotIn => Value::Bool(!ops::contains(&left, &right)?),
            And | Or | Assign | AddAssign | SubAssign | MulAssign | DivAssign => {
                unreachable!("handled above")
            }
        })
    }

    fn eval_call(&mut self, call: ast::FuncCall) -> Result<Value> {
        let callee = call.callee();
        let name = callee.to_untyped().full_text().to_string();

        // `value.name(..)` is a method call unless `value` has such a field.
        if let ast::Expr::FieldAccess(access) = callee {
            // A method that changes its target needs the place, not a copy.
            if is_mutating(access.field().as_str()) {
                let args = self.eval_args(call.args(), name)?;
                return self.mutate(access.target(), access.field().as_str(), args);
            }
            let target = self.eval(access.target())?;
            let field = access.field();
            let has_field = match &target {
                Value::Module(_) | Value::Symbol(_) => true,
                Value::Dict(pairs) => pairs.iter().any(|(key, _)| key == field.as_str()),
                _ => false,
            };
            let mut args = self.eval_args(call.args(), name)?;

            // `str.len("abc")` calls the method on its first argument.
            if let Value::Func(Func::Native(native)) = &target
                && let Some(kind) = native.type_name()
            {
                if (kind, field.as_str()) == ("array", "range") {
                    return Native::Range.call(args);
                }
                let receiver = args
                    .next()
                    .ok_or_else(|| Error::new("missing argument: self"))?;
                if receiver.kind() != kind {
                    return Err(Error::new(format!(
                        "expected {kind}, found {}",
                        receiver.kind()
                    )));
                }
                return self.call_method(receiver, field.as_str(), args);
            }

            return if has_field {
                let function = self.field(target, field.as_str())?;
                self.call_value(function, args)
            } else {
                self.call_method(target, field.as_str(), args)
            };
        }

        let function = self.eval(callee)?;
        let args = self.eval_args(call.args(), name)?;
        self.call_value(function, args)
    }

    pub(super) fn eval_args(&mut self, args: ast::Args, callee: String) -> Result<Args> {
        let mut positional = Vec::new();
        let mut named = Vec::new();
        for arg in args.items() {
            self.eval_arg(arg, &mut positional, &mut named)?;
        }
        Ok(Args {
            callee,
            positional: positional.into(),
            named,
        })
    }
}

/// A number with a unit.
fn numeric((number, unit): (f64, ast::Unit)) -> Value {
    let zero = Rel {
        ratio: 0.0,
        em: 0.0,
        pt: 0.0,
    };
    Value::Rel(match unit {
        ast::Unit::Percent => Rel {
            ratio: number / 100.0,
            ..zero
        },
        ast::Unit::Em => Rel { em: number, ..zero },
        ast::Unit::Pt => Rel { pt: number, ..zero },
        ast::Unit::Mm => Rel {
            pt: number * 72.0 / 25.4,
            ..zero
        },
        ast::Unit::Cm => Rel {
            pt: number * 72.0 / 2.54,
            ..zero
        },
        ast::Unit::In => Rel {
            pt: number * 72.0,
            ..zero
        },
        ast::Unit::Fr => return Value::Fraction(number),
        ast::Unit::Rad => return Value::Angle(number),
        ast::Unit::Deg => return Value::Angle(number * (std::f64::consts::PI / 180.0)),
    })
}
