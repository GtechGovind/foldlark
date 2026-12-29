//! PCs that the user remembered for sharing. The key of each is not here, but in Windows' own store.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnownDevice {
    /// Made from the key, and says nothing about it.
    pub id: String,
    /// As it called itself when it was remembered.
    pub name: String,
    /// Its files are saved without a question.
    pub is_trusted: bool,
}

impl KnownDevice {
    /// The entry with its key in Windows' store of passwords.
    pub fn secret(&self) -> String {
        format!("Undofold:nearby://{}", self.id)
    }
}
