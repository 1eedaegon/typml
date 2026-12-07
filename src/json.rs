//! The little JSON that the batch mode of the command line reads and writes:
//! a string, or an object with a string `source` and a boolean `block`.

use typml::MathDisplay;

/// Reads a request: the source of an equation and how to display it.
pub fn request(line: &str, display: MathDisplay) -> Result<(String, MathDisplay), String> {
    let mut parser = Parser {
        chars: line.trim().chars().collect(),
        at: 0,
    };
    let request = if parser.peek() == Some('{') {
        parser.object(display)?
    } else {
        (parser.string()?, display)
    };
    parser.whitespace();
    if parser.at != parser.chars.len() {
        return Err("expected the end of the line after the request".into());
    }
    Ok(request)
}

pub fn output(mathml: &str, warnings: &[String], number: Option<&str>) -> String {
    let warnings: Vec<String> = warnings.iter().map(|warning| quote(warning)).collect();
    let number = number.map_or(String::new(), |number| {
        format!(",\"number\":{}", quote(number))
    });
    format!(
        "{{\"mathml\":{},\"warnings\":[{}]{number}}}",
        quote(mathml),
        warnings.join(",")
    )
}

pub fn error(message: &str) -> String {
    format!("{{\"error\":{}}}", quote(message))
}

fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn whitespace(&mut self) {
        while self
            .peek()
            .is_some_and(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
        {
            self.at += 1;
        }
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        self.whitespace();
        if self.peek() != Some(c) {
            return Err(format!("expected `{c}` at character {}", self.at + 1));
        }
        self.at += 1;
        Ok(())
    }

    fn object(&mut self, display: MathDisplay) -> Result<(String, MathDisplay), String> {
        self.expect('{')?;
        let (mut source, mut display) = (None, display);
        loop {
            self.whitespace();
            if self.peek() == Some('}') && source.is_none() {
                break;
            }
            let key = self.string()?;
            self.expect(':')?;
            self.whitespace();
            match key.as_str() {
                "source" => source = Some(self.string()?),
                "block" => {
                    display = if self.boolean()? {
                        MathDisplay::Block
                    } else {
                        MathDisplay::Inline
                    }
                }
                other => return Err(format!("unknown key \"{other}\"")),
            }
            self.whitespace();
            match self.peek() {
                Some(',') => self.at += 1,
                Some('}') => break,
                _ => return Err(format!("expected `,` or `}}` at character {}", self.at + 1)),
            }
        }
        self.expect('}')?;
        let source = source.ok_or("the object has no \"source\"")?;
        Ok((source, display))
    }

    fn boolean(&mut self) -> Result<bool, String> {
        for (word, value) in [("true", true), ("false", false)] {
            let end = self.at + word.len();
            if self
                .chars
                .get(self.at..end)
                .is_some_and(|w| w.iter().copied().eq(word.chars()))
            {
                self.at = end;
                return Ok(value);
            }
        }
        Err(format!(
            "expected true or false at character {}",
            self.at + 1
        ))
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            let c = self.peek().ok_or("the string does not end")?;
            self.at += 1;
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let escaped = self.peek().ok_or("the string does not end")?;
                    self.at += 1;
                    match escaped {
                        '"' | '\\' | '/' => out.push(escaped),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => out.push(self.unicode()?),
                        other => return Err(format!("unknown escape `\\{other}`")),
                    }
                }
                c if (c as u32) < 0x20 => return Err("a control character in a string".into()),
                c => out.push(c),
            }
        }
    }

    /// Reads the four hex digits after `\u`, and a second escape for the low
    /// half of a surrogate pair.
    fn unicode(&mut self) -> Result<char, String> {
        let high = self.hex()?;
        if !(0xD800..0xDC00).contains(&high) {
            return char::from_u32(high).ok_or_else(|| "a lone surrogate".to_string());
        }
        if self.chars.get(self.at..self.at + 2) != Some(&['\\', 'u']) {
            return Err("a lone surrogate".into());
        }
        self.at += 2;
        let low = self.hex()?;
        if !(0xDC00..0xE000).contains(&low) {
            return Err("a lone surrogate".into());
        }
        char::from_u32(0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00))
            .ok_or_else(|| "an invalid surrogate pair".to_string())
    }

    fn hex(&mut self) -> Result<u32, String> {
        let digits: String = self
            .chars
            .get(self.at..self.at + 4)
            .ok_or("a short `\\u` escape")?
            .iter()
            .collect();
        self.at += 4;
        u32::from_str_radix(&digits, 16).map_err(|_| format!("`\\u{digits}` is not hexadecimal"))
    }
}
