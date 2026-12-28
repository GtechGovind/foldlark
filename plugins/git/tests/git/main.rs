//! Compares our answers with those of Git itself, in repositories made for it. Without Git on this PC there is
//! nothing to compare with, and these tests pass.

#![allow(clippy::unwrap_used, clippy::panic)]

mod compare;
mod project;
mod safety;
mod speed;
