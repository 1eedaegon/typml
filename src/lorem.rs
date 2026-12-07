//! Blind text, ported from `typst-library/src/text/lorem.rs`, which is based
//! on the `lipsum` crate (MIT, Copyright (c) 2017 Martin Geisler).

use std::sync::LazyLock;

use lipsum::{LIBER_PRIMUS, LOREM_IPSUM, MarkovChain};

static CHAIN: LazyLock<MarkovChain<'static>> = LazyLock::new(|| {
    let mut chain = MarkovChain::new();
    chain.learn(LOREM_IPSUM);
    chain.learn(LIBER_PRIMUS);
    chain
});

/// The punctuation that ends a sentence.
const PUNCTUATION: [char; 3] = ['.', '!', '?'];

/// `n` words of Lorem Ipsum, always the same ones. `--` in the chain is an
/// en dash that does not count as a word.
pub fn lorem(n: usize) -> String {
    let mut text = String::new();
    if n == 0 {
        return text;
    }
    let mut words = CHAIN.iter_from(("Lorem", "ipsum"));
    let mut count = 0;
    let mut capital = false;
    while count < n {
        let Some(word) = words.next() else { break };
        if count > 0 {
            text.push(' ');
        }
        if word == "--" {
            text.push('\u{2013}');
            continue;
        }
        match word.chars().next() {
            Some(first) if capital => {
                text.extend(first.to_uppercase());
                text.push_str(&word[first.len_utf8()..]);
            }
            _ => text.push_str(word),
        }
        capital = text.ends_with(PUNCTUATION);
        count += 1;
    }
    // The text ends a sentence, without punctuation before the full stop.
    if !text.ends_with(PUNCTUATION) {
        let end = text
            .trim_end_matches(|c: char| c.is_ascii_punctuation())
            .len();
        text.truncate(end);
        text.push('.');
    }
    text
}
