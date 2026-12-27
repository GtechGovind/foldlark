//! Copies, moves, deletes and renames, with undo.

use crate::Shared;

/// Everything that changes files. Nothing else in the app may.
#[derive(Clone)]
pub struct Operations {
    #[expect(dead_code, reason = "used once operations are built")]
    shared: Shared,
}

impl Operations {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self { shared: shared.clone() }
    }
}
