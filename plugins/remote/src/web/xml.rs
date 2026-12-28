//! Reads the small XML answers of servers. Names lose what is before the colon, and attributes are left out. What
//! a document says about itself, such as its own short forms for long texts, is never followed.

#[derive(Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Start(&'a str),
    Text(String),
    End(&'a str),
}

/// Stops at the first thing that is no XML.
pub struct Xml<'a> {
    rest: &'a str,
    /// The end of an element that has nothing inside.
    ends: Option<&'a str>,
}

impl<'a> Xml<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { rest: text, ends: None }
    }
}

impl<'a> Iterator for Xml<'a> {
    type Item = Part<'a>;

    fn next(&mut self) -> Option<Part<'a>> {
        if let Some(name) = self.ends.take() {
            return Some(Part::End(name));
        }
        loop {
            let Some(tag) = self.rest.strip_prefix('<') else {
                let end = self.rest.find('<')?;
                let (text, rest) = self.rest.split_at(end);
                self.rest = rest;
                return Some(Part::Text(plain(text)));
            };
            if let Some(comment) = tag.strip_prefix("!--") {
                self.rest = comment.split_once("-->")?.1;
            } else if let Some(raw) = tag.strip_prefix("![CDATA[") {
                let (text, rest) = raw.split_once("]]>")?;
                self.rest = rest;
                return Some(Part::Text(text.to_owned()));
            } else {
                let (tag, rest) = tag.split_once('>')?;
                self.rest = rest;
                if tag.starts_with(['?', '!']) {
                    continue;
                }
                if let Some(name) = tag.strip_prefix('/') {
                    return Some(Part::End(local(name)));
                }
                let name = local(tag.trim_end_matches('/'));
                if tag.ends_with('/') {
                    self.ends = Some(name);
                }
                return Some(Part::Start(name));
            }
        }
    }
}

fn local(tag: &str) -> &str {
    let name = tag.split(char::is_whitespace).next().unwrap_or_default();
    name.rsplit(':').next().unwrap_or_default()
}

fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        plain.push_str(before);
        let letter = after.split_once(';').and_then(|(name, after)| Some((letter(name)?, after)));
        match letter {
            Some((letter, after)) => {
                plain.push(letter);
                rest = after;
            }
            None => {
                plain.push('&');
                rest = after;
            }
        }
    }
    plain.push_str(rest);
    plain
}

fn letter(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => {
            let number = name.strip_prefix('#')?;
            let number = match number.strip_prefix(['x', 'X']) {
                Some(digits) => u32::from_str_radix(digits, 16),
                None => number.parse(),
            };
            char::from_u32(number.ok()?)?
        }
    })
}

/// The text of every element called `name`.
pub fn texts(document: &str, name: &str) -> Vec<String> {
    let mut texts = Vec::new();
    let mut inside: Option<String> = None;
    for part in Xml::new(document) {
        match part {
            Part::Start(own) if own == name => inside = Some(String::new()),
            Part::Text(text) => {
                if let Some(inside) = &mut inside {
                    inside.push_str(&text);
                }
            }
            Part::End(own) if own == name => texts.extend(inside.take()),
            _ => {}
        }
    }
    texts
}

/// Text that is safe inside an element.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
#[path = "../../tests/unit/web/xml.rs"]
mod tests;
