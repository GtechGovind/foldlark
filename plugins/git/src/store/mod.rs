//! Git's own files: where they are, which commit is checked out, and what is in it.

mod head;
mod index;
mod objects;
mod pack;
mod place;

pub use head::{checked_out, tree_of};
pub use index::{Entry, Index, Kept, split_time};
pub use objects::{Id, Objects, tree_entries};
pub use place::{Repository, read_small, setting};

/// Why Git's files cannot be used, as a short fixed code.
pub type Problem = &'static str;

/// The file is cut off, or is not what its name says.
pub const DAMAGED: Problem = "damaged_repository";
/// A newer or rare way to store things, which we do not read.
pub const UNKNOWN: Problem = "unknown_repository";
