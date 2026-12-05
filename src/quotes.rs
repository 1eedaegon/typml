//! Typographic quotes, following `typst-library/src/text/smartquote.rs`.

/// Stands for anything that is not text, such as a symbol of an equation.
const OBJECT: char = '\u{FFFC}';

/// Chooses each quote from what came before it.
#[derive(Default)]
pub struct Quotes {
    /// Whether each quotation that is open is a double one.
    opened: Vec<bool>,
    /// The last character before this point.
    before: Option<char>,
}

impl Quotes {
    pub fn text(&mut self, text: &str) {
        self.before = text.chars().next_back().or(self.before);
    }

    pub fn space(&mut self) {
        self.before = Some(' ');
    }

    pub fn object(&mut self) {
        self.before = Some(OBJECT);
    }

    pub fn quote(&mut self, double: bool) -> &'static str {
        let quote = self.choose(double);
        self.text(quote);
        quote
    }

    fn choose(&mut self, double: bool) -> &'static str {
        let opened = self.opened.last().copied();
        let before = self.before.unwrap_or(' ');
        // After a number, a prime.
        if before.is_numeric() && opened != Some(double) {
            return if double { "″" } else { "′" };
        }
        // After a letter or an object, an apostrophe.
        if !double && opened != Some(false) && (before.is_alphabetic() || before == OBJECT) {
            return "’";
        }
        let nests = before.is_whitespace() || matches!(before, '(' | '[' | '{');
        if opened == Some(double) && !nests {
            self.opened.pop();
            return if double { "”" } else { "’" };
        }
        self.opened.push(double);
        if double { "“" } else { "‘" }
    }
}
