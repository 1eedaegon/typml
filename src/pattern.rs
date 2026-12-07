//! What a string method or a text show rule looks for: a string, or a
//! regular expression when the `regex` feature is on.

use crate::Error;
use crate::value::Result;

/// A match, as byte offsets into the text, with the text of each capture
/// group that took part.
pub struct Match {
    pub start: usize,
    pub end: usize,
    pub captures: Vec<Option<String>>,
}

/// A regular expression. Without the `regex` feature there are none: the
/// type has no values, and `regex()` is an error.
#[cfg(feature = "regex")]
#[derive(Clone)]
pub struct Regex(regex::Regex);

#[cfg(not(feature = "regex"))]
#[derive(Clone)]
pub enum Regex {}

#[cfg(feature = "regex")]
impl Regex {
    pub fn new(pattern: &str) -> Result<Self> {
        regex::Regex::new(pattern)
            .map(Self)
            .map_err(|error| Error::new(error.to_string()))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    fn find_at(&self, text: &str, start: usize) -> Option<(usize, usize)> {
        self.0.find_at(text, start).map(|m| (m.start(), m.end()))
    }

    fn captures(&self, text: &str) -> Vec<Match> {
        self.0
            .captures_iter(text)
            .map(|captures| {
                let whole = captures.get(0).expect("a match has its whole text");
                Match {
                    start: whole.start(),
                    end: whole.end(),
                    captures: captures
                        .iter()
                        .skip(1)
                        .map(|group| group.map(|group| group.as_str().to_string()))
                        .collect(),
                }
            })
            .collect()
    }

    fn split<'a>(&self, text: &'a str) -> Vec<&'a str> {
        self.0.split(text).collect()
    }
}

#[cfg(not(feature = "regex"))]
impl Regex {
    pub fn new(_pattern: &str) -> Result<Self> {
        Err(Error::unsupported(
            "regular expressions, which need typml's `regex` feature",
        ))
    }

    pub fn as_str(&self) -> &str {
        match *self {}
    }

    fn find_at(&self, _text: &str, _start: usize) -> Option<(usize, usize)> {
        match *self {}
    }

    fn captures(&self, _text: &str) -> Vec<Match> {
        match *self {}
    }

    fn split<'a>(&self, _text: &'a str) -> Vec<&'a str> {
        match *self {}
    }
}

impl PartialEq for Regex {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl std::fmt::Debug for Regex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "regex({:?})", self.as_str())
    }
}

/// A string to look for, or a regular expression.
pub enum Pattern {
    Str(String),
    Regex(Regex),
}

impl Pattern {
    /// The first match at or after a byte offset.
    pub fn find_at(&self, text: &str, start: usize) -> Option<(usize, usize)> {
        match self {
            Self::Str(needle) => text[start..]
                .find(needle.as_str())
                .map(|at| (start + at, start + at + needle.len())),
            Self::Regex(regex) => regex.find_at(text, start),
        }
    }

    pub fn find(&self, text: &str) -> Option<(usize, usize)> {
        self.find_at(text, 0)
    }

    /// Every match that does not overlap an earlier one.
    pub fn matches(&self, text: &str) -> Vec<Match> {
        match self {
            Self::Str(needle) => text
                .match_indices(needle.as_str())
                .map(|(start, found)| Match {
                    start,
                    end: start + found.len(),
                    captures: Vec::new(),
                })
                .collect(),
            Self::Regex(regex) => regex.captures(text),
        }
    }

    pub fn split<'a>(&self, text: &'a str) -> Vec<&'a str> {
        match self {
            Self::Str(separator) => text.split(separator.as_str()).collect(),
            Self::Regex(regex) => regex.split(text),
        }
    }
}
