//! Search words, matching and the order of results.
//!
//! Holds only the rules. `backend/index` keeps the names and finds candidates fast.

mod letters;
mod rank;
mod words;

pub use letters::small_letter;
pub use rank::rank;
pub use words::{Place, Words};
