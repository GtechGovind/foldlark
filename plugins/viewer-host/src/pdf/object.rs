//! Reads the values that a PDF file is made of.

use std::collections::HashMap;

/// Lists in lists deeper than this are rubbish.
const DEEPEST: u32 = 40;

#[derive(Clone, Debug, PartialEq)]
pub enum Object {
    Nothing,
    Number(f64),
    Name(String),
    Text(Vec<u8>),
    List(Vec<Object>),
    Dict(Dict),
    /// Its facts, and where its bytes begin in the file.
    Stream(Dict, usize),
    Reference(u32),
    /// An instruction in the content of a page, or `true`, `obj` and the like.
    Word(Vec<u8>),
}

pub type Dict = HashMap<String, Object>;

impl Object {
    pub fn number(&self) -> Option<f64> {
        if let Self::Number(number) = self { Some(*number) } else { None }
    }

    pub fn name(&self) -> Option<&str> {
        if let Self::Name(name) = self { Some(name) } else { None }
    }

    pub fn text(&self) -> Option<&[u8]> {
        if let Self::Text(text) = self { Some(text) } else { None }
    }

    pub fn list(&self) -> &[Object] {
        if let Self::List(list) = self { list } else { &[] }
    }

    pub fn dict(&self) -> Option<&Dict> {
        if let Self::Dict(dict) | Self::Stream(dict, _) = self { Some(dict) } else { None }
    }
}

/// Goes through bytes from `at`.
pub struct Reader<'a> {
    pub bytes: &'a [u8],
    pub at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8], at: usize) -> Self {
        Self { bytes, at }
    }

    /// The next value. `None` at the end.
    pub fn next(&mut self) -> Option<Object> {
        self.value(0)
    }

    fn value(&mut self, depth: u32) -> Option<Object> {
        self.skip_space();
        let first = *self.bytes.get(self.at)?;
        let second = self.bytes.get(self.at + 1).copied();
        if depth > DEEPEST {
            self.at = self.bytes.len();
            return None;
        }
        Some(match first {
            b'/' => {
                self.at += 1;
                Object::Name(self.name())
            }
            b'(' => Object::Text(self.text()),
            b'<' if second == Some(b'<') => {
                self.at += 2;
                self.dict(depth)
            }
            b'<' => Object::Text(self.hex()),
            b'[' => {
                self.at += 1;
                let mut list = Vec::new();
                loop {
                    self.skip_space();
                    if self.bytes.get(self.at).is_none_or(|byte| *byte == b']') {
                        self.at += 1;
                        break;
                    }
                    list.push(self.value(depth + 1)?);
                }
                Object::List(list)
            }
            b'0'..=b'9' | b'+' | b'-' | b'.' => self.number(depth),
            b']' | b'>' | b')' | b'{' | b'}' => {
                self.at += 1;
                Object::Word(vec![first])
            }
            _ => {
                let start = self.at;
                while self.bytes.get(self.at).is_some_and(|byte| is_letter(*byte)) {
                    self.at += 1;
                }
                match &self.bytes[start..self.at] {
                    b"null" => Object::Nothing,
                    word => Object::Word(word.to_vec()),
                }
            }
        })
    }

    pub fn skip_space(&mut self) {
        while let Some(byte) = self.bytes.get(self.at) {
            match byte {
                0 | 9 | 10 | 12 | 13 | 32 => self.at += 1,
                b'%' => {
                    while self.bytes.get(self.at).is_some_and(|byte| !matches!(byte, 10 | 13)) {
                        self.at += 1;
                    }
                }
                _ => return,
            }
        }
    }

    fn dict(&mut self, depth: u32) -> Object {
        let mut dict = Dict::new();
        loop {
            self.skip_space();
            if self.bytes[self.at.min(self.bytes.len())..].starts_with(b">>") {
                self.at += 2;
                break;
            }
            match self.value(depth + 1) {
                Some(Object::Name(key)) => {
                    let Some(value) = self.value(depth + 1) else { break };
                    dict.insert(key, value);
                }
                Some(_) => {}
                None => break,
            }
        }
        let after = self.at;
        self.skip_space();
        if !self.bytes[self.at.min(self.bytes.len())..].starts_with(b"stream") {
            self.at = after;
            return Object::Dict(dict);
        }
        self.at += b"stream".len();
        if self.bytes.get(self.at) == Some(&b'\r') {
            self.at += 1;
        }
        if self.bytes.get(self.at) == Some(&b'\n') {
            self.at += 1;
        }
        Object::Stream(dict, self.at)
    }

    /// A number, or three words such as `12 0 R` that name another object.
    fn number(&mut self, depth: u32) -> Object {
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(|byte| matches!(byte, b'0'..=b'9' | b'+' | b'-' | b'.')) {
            self.at += 1;
        }
        let digits = &self.bytes[start..self.at];
        // Some programs write numbers such as `0.-5` or `--3`. What is right of the last sign or nothing counts.
        let text = std::str::from_utf8(digits).unwrap_or_default();
        let number = text.parse().ok().or_else(|| text.rsplit(['+', '-']).next()?.parse().ok()).unwrap_or(0.);
        let is_whole = digits.iter().all(u8::is_ascii_digit);
        if is_whole && depth < DEEPEST {
            let mut ahead = Reader::new(self.bytes, self.at);
            if ahead.skip_digits() && {
                ahead.skip_space();
                ahead.bytes.get(ahead.at) == Some(&b'R')
                    && ahead.bytes.get(ahead.at + 1).is_none_or(|byte| !is_letter(*byte))
            } {
                self.at = ahead.at + 1;
                return Object::Reference(number as u32);
            }
        }
        Object::Number(number)
    }

    fn skip_digits(&mut self) -> bool {
        self.skip_space();
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        self.at > start && self.at - start <= 5
    }

    fn name(&mut self) -> String {
        let mut name = Vec::new();
        while let Some(byte) = self.bytes.get(self.at).copied().filter(|byte| is_letter(*byte)) {
            self.at += 1;
            let code = self.bytes.get(self.at..self.at + 2).filter(|_| byte == b'#');
            match code.and_then(|code| Some(digit(code[0])? << 4 | digit(code[1])?)) {
                Some(code) => {
                    self.at += 2;
                    name.push(code);
                }
                None => name.push(byte),
            }
        }
        String::from_utf8_lossy(&name).into_owned()
    }

    fn text(&mut self) -> Vec<u8> {
        self.at += 1;
        let (mut text, mut open) = (Vec::new(), 1);
        while let Some(byte) = self.take() {
            match byte {
                b'(' => open += 1,
                b')' => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                b'\\' => {
                    let Some(next) = self.take() else { break };
                    match next {
                        b'n' => text.push(b'\n'),
                        b'r' => text.push(b'\r'),
                        b't' => text.push(b'\t'),
                        b'b' => text.push(8),
                        b'f' => text.push(12),
                        // The line goes on.
                        b'\r' if self.bytes.get(self.at) == Some(&b'\n') => self.at += 1,
                        b'\r' | b'\n' => {}
                        b'0'..=b'7' => {
                            let mut code = u32::from(next - b'0');
                            for _ in 0..2 {
                                let Some(more @ b'0'..=b'7') = self.bytes.get(self.at) else { break };
                                code = code * 8 + u32::from(more - b'0');
                                self.at += 1;
                            }
                            text.push(code as u8);
                        }
                        other => text.push(other),
                    }
                    continue;
                }
                _ => {}
            }
            text.push(byte);
        }
        text
    }

    fn hex(&mut self) -> Vec<u8> {
        self.at += 1;
        let mut digits = Vec::new();
        while let Some(byte) = self.take().filter(|byte| *byte != b'>') {
            digits.extend(digit(byte));
        }
        digits.chunks(2).map(|pair| pair[0] << 4 | pair.get(1).copied().unwrap_or(0)).collect()
    }

    fn take(&mut self) -> Option<u8> {
        let byte = self.bytes.get(self.at).copied();
        self.at += 1;
        byte
    }
}

/// The value of a hexadecimal digit.
pub fn digit(letter: u8) -> Option<u8> {
    char::from(letter).to_digit(16).map(|digit| digit as u8)
}

fn is_letter(byte: u8) -> bool {
    !matches!(byte, 0 | 9 | 10 | 12 | 13 | 32 | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}
