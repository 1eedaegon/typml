//! Evaluates the syntax tree of an equation into content.
//!
//! This replaces Typst's evaluator for what an equation can contain on its
//! own: math, and code that needs nothing from the document around it.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use typst_syntax::ast::{self, AstNode};

use crate::content::{Attach, Content};
use crate::library::{self, Native};
use crate::value::{Args, Closure, Func, Result, Value};
use crate::{Error, MAX_DEPTH};

/// The most expressions one equation may evaluate.
const MAX_STEPS: usize = 100_000;
/// The most that may be copied out of variables, in units of `Value::weight`.
const MAX_WORK: usize = 2_000_000;
/// The deepest that function calls may nest.
const MAX_CALLS: usize = 64;

mod code;
mod import;
mod place;
mod show;
mod state;

pub(crate) use state::{KeyState, Track};

pub use show::Rule;

/// What interrupts the evaluation of a block.
enum Flow {
    Break,
    Continue,
    Return(Option<Value>),
}

/// The state of an evaluation.
pub struct Vm {
    /// The variables defined in the equation, innermost scope last.
    scopes: Vec<Vec<(String, Value)>>,
    /// How many of the outermost scopes were captured by the function that
    /// is running. Those cannot be assigned to.
    captured: usize,
    flow: Option<Flow>,
    depth: usize,
    steps: usize,
    work: usize,
    calls: usize,
    /// The show rules with a selector, in the order they were declared.
    shows: Vec<show::ShowRule>,
    /// The directory that `import` and `include` read from.
    root: Option<PathBuf>,
    /// The directories that `import "@namespace/name:version"` reads from.
    packages: Vec<PathBuf>,
    /// The files being evaluated, innermost last.
    files: Vec<import::SourceFile>,
    pub warnings: Vec<String>,
    /// How `set math.equation(numbering: ..)` asked to number block
    /// equations: a pattern, a function or none.
    pub equation_numbering: Value,
    /// How many more bytes `eval` may parse, which the stack was sized for.
    eval_left: usize,
    /// The `context` expressions, which content names by index.
    contexts: Vec<Rc<Closure>>,
    /// The state updates, which content names by index.
    updates: Vec<state::Update>,
    /// What is known of each state that was updated, by key.
    pub states: Vec<(String, state::KeyState)>,
    /// How many contexts are open: `get` needs one.
    in_context: usize,
}

impl Vm {
    pub fn new(root: Option<&Path>, packages: &[PathBuf]) -> Self {
        Self {
            root: root.map(Path::to_path_buf),
            packages: packages.to_vec(),
            files: Vec::new(),
            equation_numbering: Value::None,
            eval_left: crate::EVAL_LEN,
            contexts: Vec::new(),
            updates: Vec::new(),
            states: Vec::new(),
            in_context: 0,
            scopes: vec![Vec::new()],
            captured: 0,
            flow: None,
            depth: 0,
            steps: 0,
            work: 0,
            calls: 0,
            shows: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Evaluates the body of the equation.
    pub fn eval_equation(&mut self, math: ast::Math) -> Result<Content> {
        let content = self.eval_math(math)?;
        match self.flow.take() {
            None => Ok(content),
            Some(Flow::Break) => Err(Error::new("cannot break outside of loop")),
            Some(Flow::Continue) => Err(Error::new("cannot continue outside of loop")),
            Some(Flow::Return(_)) => Err(Error::new("cannot return outside of function")),
        }
    }

    fn eval_math(&mut self, math: ast::Math) -> Result<Content> {
        let mut parts = Vec::new();
        for expr in math.exprs() {
            parts.push(self.eval_display(expr)?);
        }
        Ok(Content::sequence(parts))
    }

    fn eval_display(&mut self, expr: ast::Expr) -> Result<Content> {
        self.eval(expr)?.display()
    }

    /// Evaluates one expression, within the limits on depth and time.
    pub(crate) fn eval(&mut self, expr: ast::Expr) -> Result<Value> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return Err(Error::new("the equation takes too long to evaluate"));
        }
        if self.depth >= MAX_DEPTH {
            return Err(Error::new(format!(
                "the equation is nested more than {MAX_DEPTH} levels deep"
            )));
        }
        self.depth += 1;
        let result = self.eval_inner(expr);
        self.depth -= 1;
        result
    }

    fn eval_inner(&mut self, expr: ast::Expr) -> Result<Value> {
        Ok(Value::Content(match expr {
            // Math.
            ast::Expr::Math(math) => self.eval_math(math)?,
            ast::Expr::MathText(text) => match text.get() {
                ast::MathTextKind::Grapheme(text) => Content::Symbol(text.to_string()),
                ast::MathTextKind::Number(text) => Content::Text(text.to_string()),
            },
            ast::Expr::MathIdent(ident) => return self.math_variable(ident.as_str()),
            ast::Expr::MathFieldAccess(access) => return self.eval_math_field(access),
            ast::Expr::MathShorthand(shorthand) => Content::symbol(shorthand.get()),
            ast::Expr::MathAlignPoint(_) => Content::Align,
            ast::Expr::MathCall(call) => return self.eval_math_call(call),
            ast::Expr::MathDelimited(delimited) => {
                let open = self.eval_display(delimited.open())?;
                let body = self.eval_math(delimited.body())?;
                let close = self.eval_display(delimited.close())?;
                Content::Lr {
                    body: Box::new(open.join(body).join(close)),
                    size: None,
                }
            }
            ast::Expr::MathAttach(attach) => self.eval_attach(attach)?,
            ast::Expr::MathPrimes(primes) => Content::Primes(primes.count()),
            ast::Expr::MathFrac(frac) => {
                let lost_parens = |expr: ast::Expr| matches!(expr, ast::Expr::Math(math) if math.was_deparenthesized());
                Content::Frac {
                    num: Box::new(self.eval_display(frac.num())?),
                    denom: Box::new(self.eval_display(frac.denom())?),
                    style: None,
                    num_deparen: lost_parens(frac.num()),
                    denom_deparen: lost_parens(frac.denom()),
                }
            }
            ast::Expr::MathRoot(root) => Content::Root {
                index: root.index().map(|i| Box::new(Content::Text(i.to_string()))),
                radicand: Box::new(self.eval_display(root.radicand())?),
            },

            // Shared by math and markup.
            ast::Expr::Space(_) => Content::Space,
            ast::Expr::Linebreak(_) => Content::Linebreak,
            ast::Expr::Escape(escape) => Content::symbol(escape.get()),
            ast::Expr::Equation(equation) => Content::Equation {
                block: equation.block(),
                body: Box::new(self.eval_math(equation.body())?),
            },

            // Markup.
            ast::Expr::Text(text) => Content::Text(text.get().to_string()),
            ast::Expr::Shorthand(shorthand) => Content::symbol(shorthand.get()),
            ast::Expr::Parbreak(_) => Content::Absent {
                hidden: None,
                name: "parbreak",
                spaced: true,
            },
            ast::Expr::Label(_) => return Ok(Value::None),
            ast::Expr::SmartQuote(quote) => Content::Quote(quote.double()),
            ast::Expr::Strong(strong) => {
                library::inline_html("strong", self.eval_markup(strong.body())?)?
            }
            ast::Expr::Emph(emph) => library::inline_html("emph", self.eval_markup(emph.body())?)?,
            ast::Expr::Raw(raw) if !raw.block() => {
                let lines: Vec<&str> = raw.lines().map(|line| line.get().as_str()).collect();
                library::inline_html("raw", Content::Text(lines.join("\n")))?
            }
            ast::Expr::Link(link) => library::link(link.get(), None)?,
            ast::Expr::Raw(_)
            | ast::Expr::Ref(_)
            | ast::Expr::Heading(_)
            | ast::Expr::ListItem(_)
            | ast::Expr::EnumItem(_)
            | ast::Expr::TermItem(_) => {
                return Err(Error::unsupported("markup other than text in an equation"));
            }

            other => return self.eval_code(other),
        }))
    }

    // Variables.

    fn define(&mut self, name: &str, value: Value) {
        let scope = self.scopes.last_mut().expect("there is always a scope");
        match scope.iter_mut().find(|(existing, _)| existing == name) {
            Some(binding) => binding.1 = value,
            None => scope.push((name.to_string(), value)),
        }
    }

    /// Reads a variable defined in the equation. Copying it counts against
    /// the limit on work, so that repeated doubling cannot exhaust memory.
    fn local(&mut self, name: &str) -> Result<Option<Value>> {
        let found = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.iter().rev().find(|(existing, _)| existing == name));
        let Some((_, value)) = found else {
            return Ok(None);
        };
        let value = value.clone();
        self.account(&value)?;
        Ok(Some(value))
    }

    /// Counts a copied value against the limits on work and on nesting.
    fn account(&mut self, value: &Value) -> Result<()> {
        let (weight, depth) = value.measure();
        self.work += weight;
        if self.work > MAX_WORK {
            return Err(Error::new("the equation builds values that are too large"));
        }
        if depth > MAX_DEPTH {
            return Err(Error::new(format!(
                "the equation is nested more than {MAX_DEPTH} levels deep"
            )));
        }
        Ok(())
    }

    fn math_variable(&mut self, name: &str) -> Result<Value> {
        if let Some(value) = self.local(name)? {
            return Ok(value);
        }
        if let Some(message) = codex::SYM.get(name).and_then(|binding| binding.deprecation) {
            self.warnings
                .push(format!("`{name}` is deprecated: {message}"));
        }
        library::math(name).ok_or_else(|| Error::new(format!("unknown variable: {name}")))
    }

    fn code_variable(&mut self, name: &str) -> Result<Value> {
        if let Some(value) = self.local(name)? {
            return Ok(value);
        }
        library::std(name).ok_or_else(|| Error::new(format!("unknown variable: {name}")))
    }

    /// Runs `f` one level deeper, within the limit on nesting.
    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= MAX_DEPTH {
            return Err(Error::new(format!(
                "the equation is nested more than {MAX_DEPTH} levels deep"
            )));
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    /// Evaluates a preamble: definitions stay in scope, and the set and
    /// show rules are returned to be applied to the equation. What the
    /// preamble would show in a document is dropped.
    /// Evaluates a preamble: its rules, and the content it would show,
    /// which is not drawn but can update states.
    pub fn eval_preamble(&mut self, markup: ast::Markup) -> Result<(Vec<Rule>, Content)> {
        let mut rules = Vec::new();
        let mut shown = Vec::new();
        for expr in markup.exprs() {
            match self.eval_rule(expr)? {
                Some(rule) => rules.push(rule),
                None => {
                    if let Value::Content(content) = self.eval(expr)? {
                        shown.push(content);
                    }
                }
            }
            if self.flow.is_some() {
                break;
            }
        }
        Ok((rules, Content::Seq(shown)))
    }

    fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.scopes.push(Vec::new());
        let result = f(self);
        self.scopes.pop();
        result
    }

    /// Binds a value to a pattern: a name, `_`, or a destructuring of an
    /// array or a dictionary.
    fn bind(&mut self, pattern: ast::Pattern, value: Value) -> Result<()> {
        match pattern {
            ast::Pattern::Normal(ast::Expr::Ident(ident)) => self.define(ident.as_str(), value),
            ast::Pattern::Placeholder(_) => {}
            ast::Pattern::Parenthesized(inner) => self.bind(inner.pattern(), value)?,
            ast::Pattern::Destructuring(destructuring) => match value {
                Value::Array(values) => self.destructure_array(destructuring, values)?,
                Value::Dict(pairs) => self.destructure_dict(destructuring, pairs)?,
                other => {
                    return Err(Error::new(format!("cannot destructure {}", other.kind())));
                }
            },
            ast::Pattern::Normal(_) => return Err(Error::new("cannot destructure this pattern")),
        }
        Ok(())
    }

    /// Binds the elements of an array. One `..rest` takes what the patterns
    /// before and after it leave over.
    fn destructure_array(
        &mut self,
        destructuring: ast::Destructuring,
        values: Vec<Value>,
    ) -> Result<()> {
        let items: Vec<ast::DestructuringItem> = destructuring.items().collect();
        let sinks = items
            .iter()
            .filter(|item| matches!(item, ast::DestructuringItem::Spread(_)))
            .count();
        let fixed = items.len() - sinks;
        if values.len() < fixed {
            return Err(Error::new("not enough elements to destructure"));
        }
        if sinks == 0 && values.len() > fixed {
            return Err(Error::new("too many elements to destructure"));
        }

        let mut rest_len = values.len() - fixed;
        let mut values = values.into_iter();
        for item in items {
            match item {
                ast::DestructuringItem::Pattern(pattern) => {
                    let value = values.next().expect("the count was checked");
                    self.bind(pattern, value)?;
                }
                ast::DestructuringItem::Spread(spread) => {
                    let rest: Vec<Value> = values.by_ref().take(rest_len).collect();
                    rest_len = 0;
                    if let Some(name) = spread.sink_ident() {
                        self.define(name.as_str(), Value::Array(rest));
                    }
                }
                ast::DestructuringItem::Named(_) => {
                    return Err(Error::new("cannot destructure named pattern from an array"));
                }
            }
        }
        Ok(())
    }

    /// Binds the entries of a dictionary by key. `..rest` takes the others.
    fn destructure_dict(
        &mut self,
        destructuring: ast::Destructuring,
        mut pairs: Vec<(String, Value)>,
    ) -> Result<()> {
        let mut take = |key: &str| {
            let at = pairs.iter().position(|(existing, _)| existing == key);
            at.map(|at| pairs.remove(at).1)
                .ok_or_else(|| Error::new(format!("dictionary does not contain key \"{key}\"")))
        };
        let mut sink = None;
        for item in destructuring.items() {
            match item {
                ast::DestructuringItem::Pattern(ast::Pattern::Normal(ast::Expr::Ident(name))) => {
                    let value = take(name.as_str())?;
                    self.define(name.as_str(), value);
                }
                ast::DestructuringItem::Named(named) => {
                    let value = take(named.name().as_str())?;
                    self.bind(named.pattern(), value)?;
                }
                ast::DestructuringItem::Spread(spread) => sink = Some(spread.sink_ident()),
                ast::DestructuringItem::Pattern(_) => {
                    return Err(Error::new(
                        "cannot destructure unnamed pattern from dictionary",
                    ));
                }
            }
        }
        if let Some(Some(name)) = sink {
            self.define(name.as_str(), Value::Dict(pairs));
        }
        Ok(())
    }

    // Fields.

    fn field(&mut self, value: Value, name: &str) -> Result<Value> {
        match value {
            Value::Symbol(symbol) => {
                let symbol = symbol.modified(name)?;
                if let Some(message) = symbol.deprecation() {
                    self.warnings.push(message.to_string());
                }
                Ok(Value::Symbol(symbol))
            }
            Value::Module(module) => library::member(module, name),
            Value::Func(Func::Native(native)) => native
                .constant(name)
                .ok_or_else(|| Error::new(format!("function does not contain field `{name}`"))),
            Value::Dict(pairs) => pairs
                .into_iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value)
                .ok_or_else(|| Error::new(format!("dictionary does not contain key \"{name}\""))),
            Value::Content(content) => content
                .field(name)
                .ok_or_else(|| Error::new(format!("content does not contain field \"{name}\""))),
            other => Err(Error::new(format!(
                "cannot access `{name}` on {}",
                other.kind()
            ))),
        }
    }

    fn eval_math_access(&mut self, access: ast::MathAccess) -> Result<Value> {
        match access {
            ast::MathAccess::MathIdent(ident) => self.math_variable(ident.as_str()),
            ast::MathAccess::MathFieldAccess(access) => self.eval_math_field(access),
        }
    }

    fn eval_math_field(&mut self, access: ast::MathFieldAccess) -> Result<Value> {
        let target = self.eval_math_access(access.target())?;
        self.field(target, access.field().as_str())
    }

    // Math.

    fn eval_attach(&mut self, attach: ast::MathAttach) -> Result<Content> {
        let mut elem = Attach::new(self.eval_display(attach.base())?);
        if let Some(expr) = attach.top() {
            elem.t = Some(self.eval_display(expr)?);
        }
        // Primes always go to the top right, never above.
        if let Some(primes) = attach.primes() {
            elem.tr = Some(Content::Primes(primes.count()));
        }
        if let Some(expr) = attach.bottom() {
            elem.b = Some(self.eval_display(expr)?);
        }
        Ok(Content::Attach(Box::new(elem)))
    }

    fn eval_math_call(&mut self, call: ast::MathCall) -> Result<Value> {
        let callee = call.callee();
        let value = match self.eval_math_access(callee)? {
            Value::Symbol(symbol) => match Native::of_symbol(symbol.get()) {
                Some(function) => Value::Func(Func::Native(function)),
                None => Value::Symbol(symbol),
            },
            value => value,
        };
        match value {
            Value::Func(function) => {
                let name = callee.to_untyped().full_text().to_string();
                let args = self.eval_math_args(call.args(), name)?;
                self.call(function, args)
            }
            // Anything else is written next to its arguments.
            value => {
                let parens = self.unparse_math_args(call.args())?;
                Ok(Value::Content(value.display()?.join(parens)))
            }
        }
    }

    /// Evaluates the arguments of a function in math. A semicolon turns the
    /// arguments since the previous one into an array, which is how matrices
    /// get rows.
    fn eval_math_args(&mut self, args: ast::MathArgs, callee: String) -> Result<Args> {
        fn drain_into_array(positional: &mut Vec<Value>, start: usize) {
            let array = positional.drain(start..).collect();
            positional.push(Value::Array(array));
        }

        let mut named = Vec::new();
        let mut positional = Vec::new();
        let mut two_dim_start: Option<usize> = None;

        for ast::MathArg {
            arg,
            ends_in_semicolon,
        } in args.arg_items()
        {
            self.eval_arg(arg, &mut positional, &mut named)?;
            if ends_in_semicolon {
                drain_into_array(&mut positional, two_dim_start.unwrap_or(0));
                two_dim_start = Some(positional.len());
            }
        }

        if let Some(start) = two_dim_start
            && start != positional.len()
        {
            drain_into_array(&mut positional, start);
        }

        Ok(Args {
            callee,
            positional: positional.into(),
            named,
        })
    }

    fn eval_arg(
        &mut self,
        arg: ast::Arg,
        positional: &mut Vec<Value>,
        named: &mut Vec<(String, Value)>,
    ) -> Result<()> {
        match arg {
            ast::Arg::Pos(expr) => positional.push(self.eval(expr)?),
            ast::Arg::Named(arg) => {
                named.push((arg.name().as_str().to_string(), self.eval(arg.expr())?));
            }
            ast::Arg::Spread(spread) => match self.eval(spread.expr())? {
                Value::None => {}
                Value::Array(values) => positional.extend(values),
                Value::Dict(pairs) => named.extend(pairs),
                Value::Args(values, pairs) => {
                    positional.extend(values);
                    named.extend(pairs);
                }
                other => return Err(Error::new(format!("cannot spread {}", other.kind()))),
            },
        }
        Ok(())
    }

    /// Turns the arguments of a call to something that is not a function
    /// back into content between parentheses.
    fn unparse_math_args(&mut self, args: ast::MathArgs) -> Result<Content> {
        let mut body = Vec::new();
        for item in args.content_items() {
            body.push(match item {
                ast::MathArgItem::Space(_) => Content::Space,
                ast::MathArgItem::Comma(c, _)
                | ast::MathArgItem::Semicolon(c, _)
                | ast::MathArgItem::LeftParen(c, _)
                | ast::MathArgItem::RightParen(c, _) => Content::symbol(c),
                ast::MathArgItem::Arg(ast::Arg::Pos(expr)) => self.eval_display(expr)?,
                ast::MathArgItem::Arg(_) => {
                    return Err(Error::new(
                        "named and spread arguments can only be used with functions",
                    ));
                }
            });
        }
        Ok(Content::Lr {
            body: Box::new(Content::Seq(body)),
            size: None,
        })
    }

    // Calls.

    pub(crate) fn call(&mut self, function: Func, args: Args) -> Result<Value> {
        match function {
            Func::Native(Native::Numbering) => self.numbering(args),
            Func::Native(Native::Eval) => self.eval_string(args),
            Func::Native(Native::Json | Native::Csv | Native::Read) => {
                let Func::Native(native) = function else {
                    unreachable!("matched above")
                };
                self.load_data(native, args)
            }
            Func::Native(native) => native.call(args),
            Func::Closure(closure) => self.call_closure(closure, args),
            // The arguments given ahead come first, so a later named one wins.
            Func::With(with) => {
                let (function, ahead) = &*with;
                let mut merged = ahead.clone();
                merged.callee = args.callee;
                merged.positional.extend(args.positional);
                merged.named.extend(args.named);
                self.call(function.clone(), merged)
            }
        }
    }

    /// The number of the `n`th numbered equation, as text, if equations
    /// are numbered.
    pub fn equation_number(&mut self, n: u64) -> Result<Option<String>> {
        let text = match self.equation_numbering.clone() {
            Value::None => return Ok(None),
            Value::Str(pattern) => crate::numbering::apply(&pattern, &[n], &mut self.warnings)?,
            Value::Func(function) => {
                let args = Args {
                    callee: "numbering".into(),
                    positional: vec![Value::Int(n as i64)].into(),
                    named: Vec::new(),
                };
                match self.call(function, args)? {
                    Value::Str(text) => text,
                    Value::Int(n) => crate::value::format_int(n),
                    Value::Content(content) => content
                        .plain_text()
                        .ok_or_else(|| Error::unsupported("an equation number that is not text"))?,
                    other => {
                        return Err(Error::new(format!(
                            "expected string or content, found {}",
                            other.kind()
                        )));
                    }
                }
            }
            other => {
                return Err(Error::new(format!(
                    "expected none, string or function, found {}",
                    other.kind()
                )));
            }
        };
        Ok(Some(text))
    }

    /// `numbering(pattern, ..numbers)`: a string from a pattern, or what a
    /// function returns for the numbers.
    fn numbering(&mut self, mut args: Args) -> Result<Value> {
        let pattern = args.expect_value("numbering")?;
        let numbers = std::mem::take(&mut args.positional)
            .into_iter()
            .map(|value| {
                u64::try_from(value.int()?).map_err(|_| Error::new("number must be at least zero"))
            })
            .collect::<Result<Vec<u64>>>()?;
        args.finish()?;
        match pattern {
            Value::Str(pattern) => {
                crate::numbering::apply(&pattern, &numbers, &mut self.warnings).map(Value::Str)
            }
            Value::Func(function) => {
                let positional = numbers.iter().map(|&n| Value::Int(n as i64)).collect();
                let args = Args {
                    callee: "numbering".into(),
                    positional,
                    named: Vec::new(),
                };
                self.call(function, args)
            }
            other => Err(Error::new(format!(
                "expected string or function, found {}",
                other.kind()
            ))),
        }
    }

    fn call_value(&mut self, value: Value, args: Args) -> Result<Value> {
        match value {
            Value::Func(function) => self.call(function, args),
            Value::Symbol(symbol) => match Native::of_symbol(symbol.get()) {
                Some(native) => native.call(args),
                None => Err(Error::new(format!(
                    "symbol {} is not callable",
                    symbol.get()
                ))),
            },
            other => Err(Error::new(format!(
                "expected function, found {}",
                other.kind()
            ))),
        }
    }

    fn call_closure(&mut self, closure: Rc<Closure>, mut args: Args) -> Result<Value> {
        if self.calls >= MAX_CALLS {
            return Err(Error::new("maximum function call depth exceeded"));
        }
        let node = closure.node.clone();
        let Some(syntax) = node.cast::<ast::Closure>() else {
            return Err(Error::new("expected function"));
        };

        for (_, value) in &closure.captured {
            self.account(value)?;
        }
        let outer = std::mem::replace(&mut self.scopes, vec![closure.captured.clone(), vec![]]);
        let outer_captured = std::mem::replace(&mut self.captured, 1);
        let outer_flow = self.flow.take();
        self.calls += 1;

        let result = self
            .run_closure(&closure, syntax, &mut args)
            .and_then(|value| {
                // Whatever is left over was not asked for.
                std::mem::replace(
                    &mut args,
                    Args {
                        callee: String::new(),
                        positional: Default::default(),
                        named: Vec::new(),
                    },
                )
                .finish()
                .map(|()| value)
            });

        self.calls -= 1;
        self.flow = outer_flow;
        self.scopes = outer;
        self.captured = outer_captured;
        let value = result?;
        self.account(&value)?;
        Ok(value)
    }

    fn run_closure(
        &mut self,
        closure: &Rc<Closure>,
        syntax: ast::Closure,
        args: &mut Args,
    ) -> Result<Value> {
        // A named function can call itself.
        if let Some(name) = syntax.name() {
            self.define(name.as_str(), Value::Func(Func::Closure(closure.clone())));
        }
        // A sink takes the positional arguments that the parameters before
        // and after it leave over, and the named ones nobody asked for.
        let params: Vec<ast::Param> = syntax.params().children().collect();
        let positional = params
            .iter()
            .filter(|p| matches!(p, ast::Param::Pos(_)))
            .count();
        let mut sink_len = args.positional.len().saturating_sub(positional);
        let mut sink = None;
        for param in params {
            match param {
                ast::Param::Pos(pattern) => {
                    let value = args.next().ok_or_else(|| Error::new("missing argument"))?;
                    self.bind(pattern, value)?;
                }
                ast::Param::Named(named) => {
                    let name = named.name();
                    let value = match args.named(name.as_str()) {
                        Some(value) => value,
                        None => self.eval(named.expr())?,
                    };
                    self.define(name.as_str(), value);
                }
                ast::Param::Spread(spread) => {
                    let rest: Vec<Value> = args.positional.drain(..sink_len).collect();
                    sink_len = 0;
                    sink = Some((spread.sink_ident(), rest));
                }
            }
        }
        match sink {
            Some((name, rest)) => {
                let named = std::mem::take(&mut args.named);
                if let Some(name) = name {
                    self.define(name.as_str(), Value::Args(rest, named));
                }
            }
            None if !args.positional.is_empty() || !args.named.is_empty() => {
                return Err(Error::new("unexpected argument"));
            }
            None => {}
        }

        let output = self.eval(syntax.body())?;
        match self.flow.take() {
            Some(Flow::Return(Some(value))) => Ok(value),
            Some(Flow::Return(None)) | None => Ok(output),
            Some(Flow::Break) => Err(Error::new("cannot break outside of loop")),
            Some(Flow::Continue) => Err(Error::new("cannot continue outside of loop")),
        }
    }
}
