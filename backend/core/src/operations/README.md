# backend/core/src/operations

The rules for changing files. Nothing here touches a file: `backend/system/src/operations` carries out the steps.

| File | Decides |
|---|---|
| `mod.rs` | What one step is, and that a folder never goes into itself |
| `names.rs` | Allowed names, "keep both" names, renaming |
| `conflicts.rs` | Questions and answers for the same name |
| `duplicates.rs` | Which copies of a file go, and that one always stays |
| `compare.rs` | What differs between two folders |
| `sync.rs` | What a sync of two folders does, and what only the user can decide |
| `danger.rs` | Which deletes need a question, or two |
| `journal.rs`, `rows.rs` | The undo history in the database |
| `undo.rs` | How to take a step back, and whether that is safe now |
| `edits.rs` | What can be changed about a file besides its name, place and content |
| `paths.rs` | Comparing paths as Windows does |

## The order that keeps files safe

1. `journal::begin`, then `journal::plan` with the steps. If that fails, do nothing.
2. Do one step, then `journal::mark_done`, or `mark_not_done` if it failed.
3. Undo: `journal::undo_plan`, then `plan_reverse`. Before each step ask `undo::check`, then go on as in 2.
4. At the next start: for each `journal::cut_off` step, look at the disk and ask `undo::was_done`, then mark it.
