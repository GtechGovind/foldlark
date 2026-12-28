//! Search words, matching and the order of results.
//!
//! Holds only the rules. `backend/index` keeps the names and finds candidates fast.

mod dates;
mod filter;
mod inside;
mod letters;
mod near;
mod pattern;
mod rank;
mod typed;
mod words;

pub use filter::{Detail, Filter, Media, Mistake, Wanted};
pub use inside::{
    Build, BuildDone, BuildPart, Find, Hit, Inside, Looked, MatchLine, TextAsk, TextDone, TextPart, Touched, WaitsFor,
    is_within,
};
pub use letters::small_letter;
pub use rank::{is_aside, is_near, is_of_system, rank};
pub use typed::{filter_value, with_filter, with_inside};
pub use words::{Place, Words};
