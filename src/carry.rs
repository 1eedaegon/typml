//! State values that a [`crate::Document`] keeps from one equation to the
//! next. The values of an evaluation share memory without atomic counts, so
//! what a document keeps is a copy without functions or modules, which can go
//! to another thread with the document.

use crate::Error;
use crate::content::Content;
use crate::eval::{KeyState, Track};
use crate::ir::{Align, Rel};
use crate::library::Native;
use crate::pattern::Regex;
use crate::value::{Func, Result, Symbol, Value};

#[derive(Clone)]
pub(crate) enum Carried {
    None,
    Auto,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Rel(Rel),
    Fraction(f64),
    Angle(f64),
    Align(Align),
    Array(Vec<Carried>),
    Dict(Vec<(String, Carried)>),
    Content(Content),
    Symbol(Symbol),
    Native(Native),
    Relative(Rel),
    Regex(Regex),
    State(Box<(String, Carried)>),
    Opaque(&'static str),
    Color(crate::color::Rgba),
}

/// A key of state as the next equation gets it.
#[derive(Clone)]
pub(crate) enum CarriedTrack {
    Set(Carried),
    Applied(Vec<(Carried, Carried)>),
}

/// Copies the states of an equation for the next one.
pub(crate) fn freeze(states: Vec<(String, KeyState)>) -> Result<Vec<(String, CarriedTrack)>> {
    states
        .into_iter()
        .map(|(key, state)| {
            let track = match state.track {
                Track::Set(value) => CarriedTrack::Set(carry(value)?),
                Track::Applied(tracks) => CarriedTrack::Applied(
                    tracks
                        .into_iter()
                        .map(|(init, value)| Ok((carry(init)?, carry(value)?)))
                        .collect::<Result<_>>()?,
                ),
            };
            Ok((key, track))
        })
        .collect()
}

/// The states of the equations before, for the next one.
pub(crate) fn thaw(states: &[(String, CarriedTrack)]) -> Vec<(String, KeyState)> {
    states
        .iter()
        .map(|(key, track)| {
            let track = match track {
                CarriedTrack::Set(value) => Track::Set(restore(value)),
                CarriedTrack::Applied(tracks) => Track::Applied(
                    tracks
                        .iter()
                        .map(|(init, value)| (restore(init), restore(value)))
                        .collect(),
                ),
            };
            (key.clone(), KeyState::carried(track))
        })
        .collect()
}

fn carry(value: Value) -> Result<Carried> {
    Ok(match value {
        Value::None => Carried::None,
        Value::Auto => Carried::Auto,
        Value::Bool(v) => Carried::Bool(v),
        Value::Int(v) => Carried::Int(v),
        Value::Float(v) => Carried::Float(v),
        Value::Str(v) => Carried::Str(v),
        Value::Rel(v) => Carried::Rel(v),
        Value::Fraction(v) => Carried::Fraction(v),
        Value::Angle(v) => Carried::Angle(v),
        Value::Align(v) => Carried::Align(v),
        Value::Array(values) => {
            Carried::Array(values.into_iter().map(carry).collect::<Result<_>>()?)
        }
        Value::Dict(pairs) => Carried::Dict(
            pairs
                .into_iter()
                .map(|(key, value)| Ok((key, carry(value)?)))
                .collect::<Result<_>>()?,
        ),
        Value::Content(content) => {
            if !portable(&content) {
                return Err(not_carried("content with a context or a state update"));
            }
            Carried::Content(content)
        }
        Value::Symbol(v) => Carried::Symbol(v),
        Value::Func(Func::Native(native)) => Carried::Native(native),
        Value::Func(_) => return Err(not_carried("a function")),
        Value::Module(_) => return Err(not_carried("a module")),
        Value::Args(..) => return Err(not_carried("arguments")),
        Value::Relative(v) => Carried::Relative(v),
        Value::Regex(v) => Carried::Regex(v),
        Value::State(state) => {
            let (key, init) = *state;
            Carried::State(Box::new((key, carry(init)?)))
        }
        Value::Opaque(v) => Carried::Opaque(v),
        Value::Color(v) => Carried::Color(v),
    })
}

fn restore(value: &Carried) -> Value {
    match value {
        Carried::None => Value::None,
        Carried::Auto => Value::Auto,
        Carried::Bool(v) => Value::Bool(*v),
        Carried::Int(v) => Value::Int(*v),
        Carried::Float(v) => Value::Float(*v),
        Carried::Str(v) => Value::Str(v.clone()),
        Carried::Rel(v) => Value::Rel(*v),
        Carried::Fraction(v) => Value::Fraction(*v),
        Carried::Angle(v) => Value::Angle(*v),
        Carried::Align(v) => Value::Align(*v),
        Carried::Array(values) => Value::Array(values.iter().map(restore).collect()),
        Carried::Dict(pairs) => Value::Dict(
            pairs
                .iter()
                .map(|(key, value)| (key.clone(), restore(value)))
                .collect(),
        ),
        Carried::Content(v) => Value::Content(v.clone()),
        Carried::Symbol(v) => Value::Symbol(v.clone()),
        Carried::Native(v) => Value::Func(Func::Native(*v)),
        Carried::Relative(v) => Value::Relative(*v),
        Carried::Regex(v) => Value::Regex(v.clone()),
        Carried::State(state) => Value::State(Box::new((state.0.clone(), restore(&state.1)))),
        Carried::Opaque(v) => Value::Opaque(v),
        Carried::Color(v) => Value::Color(*v),
    }
}

/// Whether content means the same in another equation: contexts and
/// updates are numbered within their own.
fn portable(content: &Content) -> bool {
    let mut pending = vec![content.clone()];
    while let Some(mut node) = pending.pop() {
        if matches!(node, Content::Context(_) | Content::StateUpdate { .. }) {
            return false;
        }
        node.for_each_child_mut(&mut |child| {
            pending.push(std::mem::replace(child, Content::empty()))
        });
    }
    true
}

fn not_carried(what: &str) -> Error {
    Error::unsupported(format!(
        "a state that holds {what}, kept for the next equation"
    ))
}
