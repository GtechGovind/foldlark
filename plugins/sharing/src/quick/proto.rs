//! Reads and writes protocol buffers, as far as these messages need it (protobuf.dev, "Encoding").

/// A message from outside has no reason to be longer.
const MOST_FIELDS: usize = 4096;

#[derive(Clone, Copy, Debug)]
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

/// A message that was read. A field that is there twice counts as its last one.
#[derive(Debug, Default)]
pub struct Message<'a>(Vec<(u64, Value<'a>)>);

impl<'a> Message<'a> {
    /// `None` when these bytes are no message.
    pub fn read(mut bytes: &'a [u8]) -> Option<Self> {
        let mut fields = Vec::new();
        while !bytes.is_empty() {
            if fields.len() == MOST_FIELDS {
                return None;
            }
            let key = number(&mut bytes)?;
            let value = match key & 7 {
                0 => Value::Number(number(&mut bytes)?),
                1 => Value::Bytes(bytes.split_off(..8)?),
                2 => {
                    let size = usize::try_from(number(&mut bytes)?).ok()?;
                    Value::Bytes(bytes.split_off(..size)?)
                }
                5 => Value::Bytes(bytes.split_off(..4)?),
                _ => return None,
            };
            fields.push((key >> 3, value));
        }
        Some(Self(fields))
    }

    pub fn number(&self, field: u64) -> Option<u64> {
        self.0.iter().rev().find_map(|(name, value)| match value {
            Value::Number(number) if *name == field => Some(*number),
            _ => None,
        })
    }

    pub fn bytes(&self, field: u64) -> Option<&'a [u8]> {
        self.every(field).last()
    }

    pub fn text(&self, field: u64) -> Option<&'a str> {
        std::str::from_utf8(self.bytes(field)?).ok()
    }

    pub fn message(&self, field: u64) -> Option<Message<'a>> {
        Self::read(self.bytes(field)?)
    }

    /// A field that can be there many times.
    pub fn every(&self, field: u64) -> impl Iterator<Item = &'a [u8]> {
        self.0.iter().filter_map(move |(name, value)| match value {
            Value::Bytes(bytes) if *name == field => Some(*bytes),
            _ => None,
        })
    }
}

fn number(bytes: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for at in 0..10 {
        let byte = *bytes.split_off_first()?;
        number |= u64::from(byte & 127) << (7 * at);
        if byte < 128 {
            return Some(number);
        }
    }
    None
}

/// A message that is written, field by field.
#[derive(Default)]
pub struct Out(Vec<u8>);

impl Out {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn number(mut self, field: u64, number: u64) -> Self {
        self.put(field << 3);
        self.put(number);
        self
    }

    pub fn bytes(mut self, field: u64, bytes: impl AsRef<[u8]>) -> Self {
        let bytes = bytes.as_ref();
        self.put(field << 3 | 2);
        self.put(bytes.len() as u64);
        self.0.extend(bytes);
        self
    }

    pub fn done(self) -> Vec<u8> {
        self.0
    }

    fn put(&mut self, mut number: u64) {
        while number > 127 {
            self.0.push(number as u8 | 128);
            number >>= 7;
        }
        self.0.push(number as u8);
    }
}

impl AsRef<[u8]> for Out {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[cfg(test)]
#[path = "../../tests/unit/quick/proto.rs"]
mod tests;
