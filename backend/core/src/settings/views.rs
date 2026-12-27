//! The ways to show a folder.

use serde::{Deserialize, Serialize};

/// How the items of a folder are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewAs {
    /// One item on each line, with its columns.
    #[default]
    Rows,
    /// Many columns of names, which scroll sideways.
    Names,
    Icons,
}
