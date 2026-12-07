//! Set and show rules: what they are and how they change the content that
//! follows them.
//!
//! A show rule is not applied where it stands. It marks the content after it
//! and is applied when the equation is complete, outermost rule first, so
//! that what one rule produces still goes through the rules declared after
//! it. That is the order in which Typst realizes content.

use typst_syntax::ast;

use super::Vm;
use crate::Error;
use crate::content::{Content, StyleChange};
use crate::library::Native;
use crate::pattern::Pattern;
use crate::value::{Args, Func, Result, Value};

/// A rule that applies to the rest of its block.
pub enum Rule {
    /// `set element(..)`.
    Set(Vec<StyleChange>),
    /// `show: transform`, which receives everything that follows.
    ShowAll(Value),
    /// `show selector: transform`, by its index in the list of show rules.
    Show(usize),
}

/// What a show rule replaces.
enum Selector {
    /// Text or a regular expression, matched within one symbol or one piece
    /// of text at a time, as Typst does in math.
    Text(Pattern),
    /// Every element of one kind.
    Element(Native),
}

pub(super) struct ShowRule {
    selector: Selector,
    transform: Value,
}

/// Whether a show rule for the element `native` selects this content.
fn selects(native: Native, node: &Content) -> bool {
    match (native, node) {
        (Native::Frac, Content::Frac { .. })
        | (Native::Root, Content::Root { .. })
        | (Native::Binom, Content::Binom { .. })
        | (Native::Vector, Content::Vector { .. })
        | (Native::Matrix, Content::Matrix { .. })
        | (Native::Cases, Content::Cases { .. })
        | (Native::Lr, Content::Lr { .. })
        | (Native::Mid, Content::Mid(_))
        | (Native::Attach, Content::Attach(_))
        | (Native::Scripts, Content::Scripts(_))
        | (Native::Limits, Content::Limits { .. })
        | (Native::Op, Content::Op { .. })
        | (Native::Class, Content::Class(..))
        | (Native::Stretch, Content::Stretch { .. })
        | (Native::Cancel, Content::Cancel { .. })
        | (Native::AnyAccent, Content::Accent { .. })
        | (Native::Primes, Content::Primes(_))
        | (Native::Equation, Content::Equation { .. }) => true,
        (Native::Line { below }, Content::Line { below: found, .. }) => below == *found,
        (Native::Spreader(c, _), Content::Spreader { c: found, .. }) => c == *found,
        _ => false,
    }
}

impl Vm {
    /// Evaluates a set or show rule. `None` for any other expression.
    pub(super) fn eval_rule(&mut self, expr: ast::Expr) -> Result<Option<Rule>> {
        Ok(Some(match expr {
            ast::Expr::SetRule(set) => Rule::Set(self.eval_set(set)?),
            ast::Expr::ShowRule(show) => self.eval_show(show)?,
            _ => return Ok(None),
        }))
    }

    fn eval_show(&mut self, show: ast::ShowRule) -> Result<Rule> {
        let transform = show.transform();
        let Some(selector) = show.selector() else {
            // `show: set ..` is a set rule.
            if let ast::Expr::SetRule(set) = transform {
                return Ok(Rule::Set(self.eval_set(set)?));
            }
            return Ok(Rule::ShowAll(self.eval(transform)?));
        };

        let selector = match self.eval(selector)? {
            Value::Str(text) if text.is_empty() => {
                return Err(Error::new("text selector is empty"));
            }
            Value::Str(text) => Selector::Text(Pattern::Str(text)),
            Value::Regex(regex) => {
                if regex.as_str().is_empty() {
                    return Err(Error::new("regex selector is empty"));
                }
                let pattern = Pattern::Regex(regex);
                if pattern.find("").is_some() {
                    return Err(Error::new("regex matches empty text"));
                }
                Selector::Text(pattern)
            }
            Value::Func(Func::Native(native)) => Selector::Element(native),
            other => {
                return Err(Error::unsupported(format!(
                    "show rules that select {}",
                    other.kind()
                )));
            }
        };
        if let ast::Expr::SetRule(_) = transform {
            return Err(Error::unsupported("show rules that set"));
        }
        let transform = self.eval(transform)?;
        if !matches!(
            transform,
            Value::None | Value::Content(_) | Value::Str(_) | Value::Symbol(_) | Value::Func(_)
        ) {
            return Err(Error::new(format!(
                "expected content or function, found {}",
                transform.kind()
            )));
        }
        self.shows.push(ShowRule {
            selector,
            transform,
        });
        Ok(Rule::Show(self.shows.len() - 1))
    }

    /// Calls a transform with the content it applies to, or shows the
    /// value it is.
    fn transform(&mut self, transform: &Value, content: Content) -> Result<Content> {
        match transform {
            Value::Func(function) => {
                let args = Args {
                    callee: "show rule".into(),
                    positional: vec![Value::Content(content)].into(),
                    named: Vec::new(),
                };
                self.call(function.clone(), args)?.display()
            }
            other => other.clone().display(),
        }
    }

    /// Applies a rule to the content that follows it.
    pub(super) fn apply_rule(&mut self, rule: Rule, content: Content) -> Result<Content> {
        match rule {
            Rule::Set(changes) => Ok(content.styled_with(&changes)),
            Rule::ShowAll(transform) => self.transform(&transform, content),
            Rule::Show(rule) => Ok(Content::Shown(rule, Box::new(content))),
        }
    }

    /// Applies the rules of a preamble to an equation. A later rule is
    /// closer to the equation.
    pub fn apply_rules(&mut self, rules: Vec<Rule>, content: Content) -> Result<Content> {
        rules
            .into_iter()
            .rev()
            .try_fold(content, |content, rule| self.apply_rule(rule, content))
    }

    /// Applies the show rules that were marked in the content.
    pub fn realize(&mut self, content: Content) -> Result<Content> {
        if self.shows.is_empty() && !self.introspects() {
            return Ok(content);
        }
        self.show(content, &mut Vec::new())
    }

    /// Applies the updates and evaluates the contexts of content that is not
    /// drawn, such as what a preamble shows.
    pub fn introspect(&mut self, content: Content) -> Result<()> {
        if self.introspects() {
            self.show(content, &mut Vec::new())?;
        }
        Ok(())
    }

    /// Applies the rules in `active` to content. What a rule produces goes
    /// through all rules again, except that a rule is not applied a second
    /// time to the very content it was given.
    fn show(&mut self, content: Content, active: &mut Vec<usize>) -> Result<Content> {
        self.deeper(|vm| vm.show_node(content, active))
    }

    fn show_node(&mut self, mut content: Content, active: &mut Vec<usize>) -> Result<Content> {
        // The rules this content has already been through.
        let mut done = Vec::new();
        loop {
            match content {
                Content::Shown(rule, body) => {
                    active.push(rule);
                    let shown = self.show(*body, active);
                    active.pop();
                    return shown;
                }
                Content::Guarded(rule, body) => {
                    done.push(rule);
                    content = *body;
                }
                _ => break,
            }
        }

        // Typst marks where these are with tags, which group like items.
        match content {
            Content::Context(id) => {
                let produced = self.run_context(id)?;
                let shown = self.show(produced, active)?;
                return Ok(Content::Seq(vec![Content::Tag, shown, Content::Tag]));
            }
            Content::StateUpdate { id, .. } => {
                self.apply_update(id)?;
                return Ok(Content::Seq(vec![Content::Tag, Content::Tag]));
            }
            _ => {}
        }

        // Text: the leftmost match of any rule, the innermost rule on a tie.
        // A rule whose first match is empty does not apply.
        if let Content::Symbol(text) | Content::Text(text) = &content {
            let mut leftmost: Option<(usize, usize, usize)> = None;
            for &id in active.iter().rev() {
                if done.contains(&id) {
                    continue;
                }
                let Selector::Text(pattern) = &self.shows[id].selector else {
                    continue;
                };
                let Some((start, end)) = pattern.find(text) else {
                    continue;
                };
                if start == end || leftmost.is_some_and(|(at, ..)| at <= start) {
                    continue;
                }
                leftmost = Some((start, end, id));
            }
            if let Some((start, end, id)) = leftmost {
                let symbol = matches!(content, Content::Symbol(_));
                let piece = |text: &str| {
                    if symbol {
                        Content::Symbol(text.into())
                    } else {
                        Content::Text(text.into())
                    }
                };
                let (before, matched, after) = (&text[..start], &text[start..end], &text[end..]);
                let mut parts = Vec::new();
                if !before.is_empty() {
                    parts.push(self.show(piece(before), active)?);
                }
                let transform = self.shows[id].transform.clone();
                let guarded = done.iter().fold(
                    Content::Guarded(id, Box::new(piece(matched))),
                    |content, &rule| Content::Guarded(rule, Box::new(content)),
                );
                let replaced = self.transform(&transform, guarded)?;
                // The rule is revoked in what it produced, as in Typst.
                let mut others: Vec<usize> = active.iter().copied().filter(|&r| r != id).collect();
                parts.push(self.show(replaced, &mut others)?);
                if !after.is_empty() {
                    parts.push(self.show(piece(after), active)?);
                }
                return Ok(Content::sequence(parts));
            }
        }

        for &id in active.iter() {
            if done.contains(&id) {
                continue;
            }
            let rule = &self.shows[id];
            if let (Selector::Element(native), node) = (&rule.selector, &content)
                && selects(*native, node)
            {
                let transform = rule.transform.clone();
                let guarded = done
                    .iter()
                    .fold(Content::Guarded(id, Box::new(content)), |content, &rule| {
                        Content::Guarded(rule, Box::new(content))
                    });
                let replaced = self.transform(&transform, guarded)?;
                return self.show(replaced, active);
            }
        }

        let mut result = Ok(());
        content.for_each_child_mut(&mut |child| {
            if result.is_ok() {
                let taken = std::mem::replace(child, Content::empty());
                match self.show(taken, active) {
                    Ok(shown) => *child = shown,
                    Err(error) => result = Err(error),
                }
            }
        });
        result.map(|()| content)
    }
}
