//! `state` and `context`, with Typst's order: an update counts from where
//! it is in the equation, and a `context` is evaluated there, after the
//! updates before it, when the show rules are applied.

use std::rc::Rc;

use typst_syntax::ast::{self, AstNode};

use super::Vm;
use crate::Error;
use crate::content::Content;
use crate::ops;
use crate::value::{Args, Closure, Func, Result, Value};

/// An update that is waiting for its place in the equation.
#[derive(Clone)]
pub(crate) struct Update {
    key: String,
    init: Value,
    change: Change,
}

#[derive(Clone)]
enum Change {
    Set(Value),
    Apply(Func),
}

/// What is known of one key of state.
pub(crate) struct KeyState {
    pub(crate) track: Track,
    /// Whether an earlier equation of the document updated it.
    pub(crate) carried: bool,
    /// The updates of this equation, in order.
    history: Vec<usize>,
}

impl KeyState {
    pub(crate) fn carried(track: Track) -> Self {
        Self {
            track,
            carried: true,
            history: Vec::new(),
        }
    }
}

/// The value of a key: one value once something set it, or else the value
/// for each init that asked, as functions only change the value they get.
pub(crate) enum Track {
    Set(Value),
    Applied(Vec<(Value, Value)>),
}

/// How many `context` expressions and updates one equation may make.
const MAX_INTROSPECTIONS: usize = 100_000;

impl Vm {
    /// Whether any content waits for a context or an update.
    pub(crate) fn introspects(&self) -> bool {
        !self.contexts.is_empty() || !self.updates.is_empty()
    }

    fn check_introspections(&self) -> Result<()> {
        if self.contexts.len() + self.updates.len() >= MAX_INTROSPECTIONS {
            return Err(Error::new("too many contexts and state updates"));
        }
        Ok(())
    }

    /// `context body`: kept with the variables in view, evaluated later.
    pub(super) fn eval_contextual(&mut self, contextual: ast::Contextual) -> Result<Value> {
        self.check_introspections()?;
        let captured: Vec<(String, Value)> = self.scopes.iter().flatten().cloned().collect();
        for (_, value) in &captured {
            self.account(value)?;
        }
        self.contexts.push(Rc::new(Closure {
            node: contextual.to_untyped().clone(),
            captured,
        }));
        Ok(Value::Content(Content::Context(self.contexts.len() - 1)))
    }

    /// The methods of a state: `update` and, in a context, `get`.
    pub(crate) fn state_method(
        &mut self,
        key: String,
        init: Value,
        name: &str,
        args: &mut Args,
    ) -> Result<Option<Value>> {
        Ok(Some(match name {
            "update" => {
                self.check_introspections()?;
                let change = match args.expect_value("update")? {
                    Value::Func(function) => Change::Apply(function),
                    value => Change::Set(value),
                };
                self.updates.push(Update {
                    key: key.clone(),
                    init,
                    change,
                });
                Value::Content(Content::StateUpdate {
                    key,
                    id: self.updates.len() - 1,
                })
            }
            "get" => {
                if self.in_context == 0 {
                    return Err(Error::new("can only be used when context is known"));
                }
                self.state_value(&key, init)?
            }
            "final" | "at" => {
                return Err(Error::unsupported(format!(
                    "state.{name}, which needs the rest of the document"
                )));
            }
            _ => return Ok(None),
        }))
    }

    /// The value of a state here. As in Typst, it is the updates so far
    /// applied to the init of the state that asks, so states with one key
    /// and different inits can differ while only functions updated them.
    fn state_value(&mut self, key: &str, init: Value) -> Result<Value> {
        let Some(at) = self.states.iter().position(|(existing, _)| existing == key) else {
            return Ok(init);
        };
        let tracks = match &self.states[at].1.track {
            Track::Set(value) => return Ok(value.clone()),
            Track::Applied(tracks) => tracks,
        };
        if let Some((_, value)) = tracks.iter().find(|(from, _)| ops::equal(from, &init)) {
            return Ok(value.clone());
        }
        if self.states[at].1.carried {
            return Err(Error::unsupported(
                "a state whose init differs from the one an earlier equation updated it from",
            ));
        }
        let mut value = init.clone();
        for id in self.states[at].1.history.clone() {
            if let Change::Apply(function) = self.updates[id].change.clone() {
                value = self.apply(&function, vec![value])?;
            }
        }
        if let Track::Applied(tracks) = &mut self.states[at].1.track {
            tracks.push((init, value.clone()));
        }
        Ok(value)
    }

    /// Evaluates a `context` where it is in the equation.
    pub(super) fn run_context(&mut self, id: usize) -> Result<Content> {
        let closure = self.contexts[id].clone();
        let contextual = closure
            .node
            .cast::<ast::Contextual>()
            .ok_or_else(|| Error::new("expected context"))?;
        let outer = std::mem::replace(&mut self.scopes, vec![closure.captured.clone(), vec![]]);
        let outer_captured = std::mem::replace(&mut self.captured, 1);
        let outer_flow = self.flow.take();
        let value = self.in_context(|vm| vm.deeper(|vm| vm.eval(contextual.body())));
        self.flow = outer_flow;
        self.scopes = outer;
        self.captured = outer_captured;
        value?.display()
    }

    /// Applies an update where it is in the equation.
    pub(super) fn apply_update(&mut self, id: usize) -> Result<()> {
        let Update { key, init, change } = self.updates[id].clone();
        if !self.states.iter().any(|(existing, _)| *existing == key) {
            self.states.push((
                key.clone(),
                KeyState {
                    track: Track::Applied(Vec::new()),
                    carried: false,
                    history: Vec::new(),
                },
            ));
        }
        let at = self
            .states
            .iter()
            .position(|(existing, _)| *existing == key)
            .expect("added above");
        // A function updates the value for the init of its own state too,
        // when the updates before can be replayed for it.
        if matches!(change, Change::Apply(_)) && !self.states[at].1.carried {
            self.state_value(&key, init)?;
        }
        let track = std::mem::replace(&mut self.states[at].1.track, Track::Applied(Vec::new()));
        let track = match (change, track) {
            (Change::Set(value), _) => Track::Set(value),
            (Change::Apply(function), Track::Set(value)) => {
                Track::Set(self.apply(&function, vec![value])?)
            }
            (Change::Apply(function), Track::Applied(tracks)) => Track::Applied(
                tracks
                    .into_iter()
                    .map(|(from, value)| Ok((from, self.apply(&function, vec![value])?)))
                    .collect::<Result<_>>()?,
            ),
        };
        let state = &mut self.states[at].1;
        state.track = track;
        state.history.push(id);
        Ok(())
    }

    /// Runs `f` where the context is known.
    fn in_context<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.in_context += 1;
        let result = f(self);
        self.in_context -= 1;
        result
    }
}
