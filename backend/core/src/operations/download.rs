//! When to ask before files come from the cloud.

/// Less than this is here in a moment, and a question would only be in the way.
const MUCH: u64 = 100 * 1024 * 1024;

/// What an action would download first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Download {
    pub files: u64,
    pub bytes: u64,
    /// There is more, or may be, and nobody knows how much.
    pub is_partial: bool,
}

impl Download {
    /// Whether the user should say yes first. What is not known may be a lot.
    pub fn must_ask(&self) -> bool {
        self.bytes >= MUCH || self.is_partial
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/download.rs"]
mod tests;
