//! JSON as lines that can be folded. Names keep their order, and numbers stay as they are written.

/// More lines than anybody unfolds. Such a file is shown as text.
const MAX_LINES: usize = 200_000;
const DEEPEST: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonLine {
    /// How many objects and lists it is in.
    pub depth: usize,
    /// Its name in an object, or `None`, in a list too.
    pub name: Option<String>,
    pub value: JsonValue,
    /// How many of the next lines are inside this one.
    pub inside: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonValue {
    Text(String),
    Number(String),
    /// `true`, `false` or `null`.
    Word(&'static str),
    /// How many values are right inside.
    List(usize),
    Object(usize),
}

/// The lines of `text`. `None` when it is no correct JSON, or too large.
pub fn read_json(text: &str) -> Option<Vec<JsonLine>> {
    let mut reader = Reader { rest: text.trim_start_matches('\u{FEFF}'), lines: Vec::new() };
    reader.value(None, 0)?;
    reader.skip_space();
    reader.rest.is_empty().then_some(reader.lines)
}

/// `lines` as JSON again, with two spaces for each step. The first one may be from anywhere in a file. Then only what
/// is inside it counts, and its own name is left out.
pub fn write_json(lines: &[JsonLine]) -> String {
    let Some(first) = lines.first() else { return String::new() };
    let mut text = String::new();
    let mut open: Vec<(usize, char)> = Vec::new();
    for (at, line) in lines.iter().take(first.inside + 1).enumerate() {
        if at > 0 {
            // What ends before this line, and a comma after the one before it.
            let is_first = line.depth > lines[at - 1].depth;
            close(&mut text, &mut open, at);
            text.push_str(if is_first { "\n" } else { ",\n" });
            indent(&mut text, open.len());
            if let Some(name) = &line.name {
                quote(&mut text, name);
                text.push_str(": ");
            }
        }
        match &line.value {
            JsonValue::Text(value) => quote(&mut text, value),
            JsonValue::Number(value) => text.push_str(value),
            JsonValue::Word(word) => text.push_str(word),
            JsonValue::List(0) => text.push_str("[]"),
            JsonValue::Object(0) => text.push_str("{}"),
            JsonValue::List(_) => {
                text.push('[');
                open.push((at + line.inside, ']'));
            }
            JsonValue::Object(_) => {
                text.push('{');
                open.push((at + line.inside, '}'));
            }
        }
    }
    close(&mut text, &mut open, usize::MAX);
    text
}

/// Writes the brackets of everything that ends before the line `at`.
fn close(text: &mut String, open: &mut Vec<(usize, char)>, at: usize) {
    while let Some((_, bracket)) = open.pop_if(|(last, _)| *last < at) {
        text.push('\n');
        indent(text, open.len());
        text.push(bracket);
    }
}

fn indent(text: &mut String, steps: usize) {
    text.extend(std::iter::repeat_n("  ", steps));
}

fn quote(text: &mut String, value: &str) {
    text.push('"');
    for letter in value.chars() {
        match letter {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\t' => text.push_str("\\t"),
            '\r' => text.push_str("\\r"),
            letter if letter < ' ' => text.push_str(&format!("\\u{:04x}", u32::from(letter))),
            letter => text.push(letter),
        }
    }
    text.push('"');
}

struct Reader<'a> {
    rest: &'a str,
    lines: Vec<JsonLine>,
}

impl Reader<'_> {
    fn skip_space(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\r', '\n']);
    }

    /// Whether `sign` comes next. It is taken then.
    fn takes(&mut self, sign: &str) -> bool {
        self.skip_space();
        let rest = self.rest.strip_prefix(sign);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn value(&mut self, name: Option<String>, depth: usize) -> Option<()> {
        if depth > DEEPEST || self.lines.len() >= MAX_LINES {
            return None;
        }
        let at = self.lines.len();
        self.lines.push(JsonLine { depth, name, value: JsonValue::Word("null"), inside: 0 });
        self.skip_space();
        let value = match self.rest.chars().next()? {
            '{' => JsonValue::Object(self.all("{", "}", |reader| {
                let name = reader.text()?;
                reader.takes(":").then(|| reader.value(Some(name), depth + 1))?
            })?),
            '[' => JsonValue::List(self.all("[", "]", |reader| reader.value(None, depth + 1))?),
            '"' => JsonValue::Text(self.text()?),
            '-' | '0'..='9' => JsonValue::Number(self.number()?),
            _ => JsonValue::Word(["true", "false", "null"].into_iter().find(|word| self.takes(word))?),
        };
        let inside = self.lines.len() - at - 1;
        let line = &mut self.lines[at];
        (line.value, line.inside) = (value, inside);
        Some(())
    }

    /// Everything between two brackets. Returns how many there are.
    fn all(&mut self, open: &str, close: &str, mut one: impl FnMut(&mut Self) -> Option<()>) -> Option<usize> {
        self.takes(open);
        if self.takes(close) {
            return Some(0);
        }
        let mut count = 0;
        loop {
            one(self)?;
            count += 1;
            if self.takes(close) {
                return Some(count);
            }
            self.takes(",").then_some(())?;
        }
    }

    fn number(&mut self) -> Option<String> {
        let end = self.rest.find(|letter| !matches!(letter, '0'..='9' | '+' | '-' | '.' | 'e' | 'E'));
        let (number, rest) = self.rest.split_at(end.unwrap_or(self.rest.len()));
        number.parse::<f64>().ok()?;
        self.rest = rest;
        Some(number.into())
    }

    fn text(&mut self) -> Option<String> {
        self.takes("\"").then_some(())?;
        let mut text = String::new();
        loop {
            let end = self.rest.find(['"', '\\'])?;
            text.push_str(&self.rest[..end]);
            let sign = self.rest[end..].chars().next();
            self.rest = &self.rest[end + 1..];
            if sign == Some('"') {
                return Some(text);
            }
            let sign = self.rest.chars().next()?;
            self.rest = &self.rest[sign.len_utf8()..];
            text.push(match sign {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                'b' => '\u{8}',
                'f' => '\u{C}',
                'u' => self.unicode()?,
                '"' | '\\' | '/' => sign,
                _ => return None,
            });
        }
    }

    /// The letter of `00e9`, or of two such numbers together.
    fn unicode(&mut self) -> Option<char> {
        let first = self.hex()?;
        if !(0xD800..0xDC00).contains(&first) {
            return Some(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        let before = self.rest;
        if let Some(rest) = self.rest.strip_prefix("\\u") {
            self.rest = rest;
            let second = self.hex()?;
            if (0xDC00..0xE000).contains(&second) {
                return char::from_u32(0x1_0000 + ((first - 0xD800) << 10) + (second - 0xDC00));
            }
            self.rest = before;
        }
        // Half a letter.
        Some(char::REPLACEMENT_CHARACTER)
    }

    fn hex(&mut self) -> Option<u32> {
        let number = u32::from_str_radix(self.rest.get(..4)?, 16).ok()?;
        self.rest = &self.rest[4..];
        Some(number)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/json.rs"]
mod tests;
