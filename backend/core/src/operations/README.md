# backend/core/src/operations

The rules for changing files. Nothing here touches a file: `backend/system/src/operations` carries out the steps.

| File | Decides |
|---|---|
| `mod.rs` | What one step is, and that a folder never goes into itself |
| `names.rs` | Allowed names, "keep both" names, renaming |
| `rename_rules.rs`, `rename_many.rs` | New names for many items, and an order of renames that works |
| `received.rs` | Safe names for files that come from another device |
| `conflicts.rs` | Questions and answers for the same name |
| `duplicates.rs` | Which copies of a file go, and that one always stays |
| `blake3.rs`, `checksums.rs` | The hash BLAKE3, and lists of checksums as other programs write them |
| `compare.rs` | What differs between two folders |
| `sync.rs` | What a sync of two folders does, and what only the user can decide |
| `danger.rs` | Which deletes need a question, or two |
| `download.rs` | When to ask before files come from the cloud |
| `queue.rs` | Which jobs may run side by side, and which waits for which |
| `admin.rs` | The fixed list of jobs that need admin rights, as `plugins/admin-helper` gets them |
| `split.rs`, `pictures.rs` | Names of the parts of a split file, and changes to many pictures at once |
| `journal.rs`, `journal_many.rs`, `rows.rs` | The undo history in the database |
| `undo.rs` | How to take a step back, and whether that is safe now |
| `edits.rs` | What can be changed about a file besides its name, place and content |
| `paths.rs` | Comparing paths as Windows does |

## The order that keeps files safe

1. `journal::begin`, then `journal::plan` with the steps. If that fails, do nothing.
2. Do one step, then `journal::mark_done`, or `mark_not_done` if it failed.
3. Undo: `journal::undo_plan`, then `plan_reverse`. Before each step ask `undo::check`, then go on as in 2.
4. At the next start: for each `journal::cut_off` step, look at the disk and ask `undo::was_done`, then mark it.
