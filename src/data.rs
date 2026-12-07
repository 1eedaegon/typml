//! Data files for `json` and `csv`, read as Typst reads them: JSON as with
//! `serde_json` and CSV as with the `csv` crate, without either.

use crate::Error;
use crate::value::{Result, Value};

/// Parses JSON. Objects keep the order of their keys, a later duplicate
/// replaces an earlier one, and numbers without a fraction or exponent that
/// fit are integers.
pub fn json(text: &str) -> Result<Value> {
    let mut parser = Json {
        chars: text.chars().collect(),
        at: 0,
        depth: 0,
    };
    if text.starts_with('\u{feff}') {
        return Err(parser.error("unexpected Byte Order Mark"));
    }
    parser.space();
    let value = parser.value()?;
    parser.space();
    if parser.at < parser.chars.len() {
        return Err(parser.error("trailing characters"));
    }
    Ok(value)
}

/// Nesting deeper than this is an error, as in `serde_json`.
const JSON_MAX_DEPTH: usize = 128;

struct Json {
    chars: Vec<char>,
    at: usize,
    depth: usize,
}

impl Json {
    fn error(&self, what: &str) -> Error {
        let before = &self.chars[..self.at.min(self.chars.len())];
        let line = before.iter().filter(|&&c| c == '\n').count() + 1;
        let column = before.iter().rev().take_while(|&&c| c != '\n').count() + 1;
        Error::new(format!(
            "failed to parse JSON ({what} at line {line} column {column})"
        ))
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn space(&mut self) {
        while self
            .peek()
            .is_some_and(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
        {
            self.at += 1;
        }
    }

    fn eat(&mut self, word: &str) -> bool {
        let end = self.at + word.chars().count();
        if self
            .chars
            .get(self.at..end)
            .is_some_and(|w| w.iter().copied().eq(word.chars()))
        {
            self.at = end;
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Result<Value> {
        match self.peek() {
            Some('{') => self.nested(Self::object),
            Some('[') => self.nested(Self::array),
            Some('"') => self.string().map(Value::Str),
            Some('-' | '0'..='9') => self.number(),
            _ if self.eat("true") => Ok(Value::Bool(true)),
            _ if self.eat("false") => Ok(Value::Bool(false)),
            _ if self.eat("null") => Ok(Value::None),
            None => Err(self.error("EOF while parsing a value")),
            _ => Err(self.error("expected value")),
        }
    }

    fn nested(&mut self, parse: fn(&mut Self) -> Result<Value>) -> Result<Value> {
        self.depth += 1;
        if self.depth > JSON_MAX_DEPTH {
            return Err(self.error("recursion limit exceeded"));
        }
        let value = parse(self);
        self.depth -= 1;
        value
    }

    fn object(&mut self) -> Result<Value> {
        self.at += 1;
        let mut pairs: Vec<(String, Value)> = Vec::new();
        self.space();
        if self.eat("}") {
            return Ok(Value::Dict(pairs));
        }
        loop {
            self.space();
            if self.peek() != Some('"') {
                return Err(self.error("key must be a string"));
            }
            let key = self.string()?;
            self.space();
            if !self.eat(":") {
                return Err(self.error("expected `:`"));
            }
            self.space();
            let value = self.value()?;
            match pairs.iter_mut().find(|(existing, _)| *existing == key) {
                Some(pair) => pair.1 = value,
                None => pairs.push((key, value)),
            }
            self.space();
            if self.eat(",") {
                continue;
            }
            if self.eat("}") {
                return Ok(Value::Dict(pairs));
            }
            return Err(self.error("expected `,` or `}`"));
        }
    }

    fn array(&mut self) -> Result<Value> {
        self.at += 1;
        let mut values = Vec::new();
        self.space();
        if self.eat("]") {
            return Ok(Value::Array(values));
        }
        loop {
            self.space();
            values.push(self.value()?);
            self.space();
            if self.eat(",") {
                continue;
            }
            if self.eat("]") {
                return Ok(Value::Array(values));
            }
            return Err(self.error("expected `,` or `]`"));
        }
    }

    fn number(&mut self) -> Result<Value> {
        let start = self.at;
        let digits = |this: &mut Self| {
            let from = this.at;
            while this.peek().is_some_and(|c| c.is_ascii_digit()) {
                this.at += 1;
            }
            this.at > from
        };
        self.eat("-");
        let integer_start = self.at;
        if !digits(self) {
            return Err(self.error("invalid number"));
        }
        if self.chars[integer_start] == '0' && self.at - integer_start > 1 {
            return Err(self.error("invalid number"));
        }
        let mut float = false;
        if self.eat(".") {
            float = true;
            if !digits(self) {
                return Err(self.error("invalid number"));
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            float = true;
            self.at += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.at += 1;
            }
            if !digits(self) {
                return Err(self.error("invalid number"));
            }
        }
        let text: String = self.chars[start..self.at].iter().collect();
        if !float && let Ok(integer) = text.parse::<i64>() {
            return Ok(Value::Int(integer));
        }
        text.parse::<f64>()
            .map(Value::Float)
            .map_err(|_| self.error("invalid number"))
    }

    fn string(&mut self) -> Result<String> {
        self.at += 1;
        let mut out = String::new();
        loop {
            let c = self
                .peek()
                .ok_or_else(|| self.error("EOF while parsing a string"))?;
            self.at += 1;
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let escaped = self
                        .peek()
                        .ok_or_else(|| self.error("EOF while parsing a string"))?;
                    self.at += 1;
                    match escaped {
                        '"' | '\\' | '/' => out.push(escaped),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => out.push(self.unicode()?),
                        _ => return Err(self.error("invalid escape")),
                    }
                }
                c if (c as u32) < 0x20 => {
                    return Err(self.error("control character found while parsing a string"));
                }
                c => out.push(c),
            }
        }
    }

    fn hex(&mut self) -> Result<u32> {
        let digits: String = self
            .chars
            .get(self.at..self.at + 4)
            .ok_or_else(|| self.error("EOF while parsing a string"))?
            .iter()
            .collect();
        self.at += 4;
        u32::from_str_radix(&digits, 16).map_err(|_| self.error("invalid escape"))
    }

    fn unicode(&mut self) -> Result<char> {
        let high = self.hex()?;
        if !(0xD800..0xDC00).contains(&high) {
            return char::from_u32(high)
                .ok_or_else(|| self.error("lone leading surrogate in hex escape"));
        }
        if !self.eat("\\u") {
            return Err(self.error("unexpected end of hex escape"));
        }
        let low = self.hex()?;
        if !(0xDC00..0xE000).contains(&low) {
            return Err(self.error("lone leading surrogate in hex escape"));
        }
        char::from_u32(0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00))
            .ok_or_else(|| self.error("invalid escape"))
    }
}

/// Parses CSV into rows of fields. Quotes may hold the delimiter, line
/// breaks and doubled quotes. Empty lines are skipped, and every row must
/// have as many fields as the first.
pub fn csv(text: &str, delimiter: char) -> Result<Vec<Vec<String>>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut line = 1;
    let mut row_line = 1;
    let mut quoted = false;
    let mut started = false;
    let finish_row =
        |row: &mut Vec<String>, rows: &mut Vec<Vec<String>>, line: usize| -> Result<()> {
            if let Some(first) = rows.first()
                && first.len() != row.len()
            {
                return Err(Error::new(format!(
                    "failed to parse CSV (found {} instead of {} fields in line {line})",
                    row.len(),
                    first.len()
                )));
            }
            rows.push(std::mem::take(row));
            Ok(())
        };
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                '\n' => {
                    line += 1;
                    field.push(c);
                }
                c => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => {
                quoted = true;
                started = true;
            }
            c if c == delimiter => {
                row.push(std::mem::take(&mut field));
                started = true;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                if started || !field.is_empty() {
                    row.push(std::mem::take(&mut field));
                    finish_row(&mut row, &mut rows, row_line)?;
                }
                started = false;
                line += 1;
                row_line = line;
            }
            c => {
                field.push(c);
                started = true;
            }
        }
    }
    if started || !field.is_empty() {
        row.push(field);
        finish_row(&mut row, &mut rows, row_line)?;
    }
    Ok(rows)
}
