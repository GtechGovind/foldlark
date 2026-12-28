//! What can be changed about a file besides its name, place and content.

use serde::{Deserialize, Serialize};

/// One thing to change. Its value is a text, and `None` means that there is none.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    /// A detail inside the file, by Windows' own name for it, such as `System.Title`. Several values
    /// have `; ` between them.
    Detail(String),
    // These are on or off: `Some` with any text means on.
    ReadOnly,
    Hidden,
    /// Windows keeps it smaller on the disk.
    Compressed,
    /// Only this user can read it.
    Encrypted,
    /// The mark of a download, as Windows wrote it.
    Origin,
    ShortcutTarget,
    ShortcutArguments,
    /// Where the program of a shortcut starts.
    ShortcutFolder,
    ShortcutComment,
    /// A file with icons, a comma and the number of the icon.
    FolderIcon,
    /// The folders of a library, one in each line.
    LibraryFolders,
}

/// The text that means "on".
pub const ON: &str = "1";

impl Field {
    /// Whether two texts mean the same value here.
    pub fn is_same(&self, one: Option<&str>, other: Option<&str>) -> bool {
        let clean = |text: Option<&str>| match self {
            // Spaces around the values do not count.
            Self::Detail(_) => {
                let parts = text.unwrap_or_default().split(';').map(str::trim);
                parts.filter(|part| !part.is_empty()).collect::<Vec<_>>().join(";")
            }
            Self::ShortcutTarget | Self::ShortcutFolder | Self::FolderIcon | Self::LibraryFolders => {
                text.unwrap_or_default().trim_end().to_lowercase()
            }
            Self::ShortcutArguments | Self::ShortcutComment | Self::Origin => text.unwrap_or_default().to_owned(),
            // Only on or off.
            _ => text.map_or("", |_| ON).to_owned(),
        };
        clean(one) == clean(other)
    }
}

/// A new value for a field, and the old one for undo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub field: Field,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl Edit {
    /// The edit that takes this one back.
    pub fn reversed(self) -> Self {
        Self { before: self.after, after: self.before, field: self.field }
    }
}
