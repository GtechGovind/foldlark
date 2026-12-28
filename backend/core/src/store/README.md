# backend/core/src/store

The one local database, in SQLite.

- `mod.rs` opens it. A damaged file is renamed to `<name>.damaged-1` and a new one is made.
- `upgrades.rs` lists the changes to the tables, by number. A new table is a new line at the end.
- `home.rs`, `organise.rs`, `views.rs`, `sync.rs` and `photos.rs` save what Home knows, tags and notes, how each
  folder was left, how two synced folders looked, and when photos were taken.
- The undo journal is read and written by its owner, `operations/journal.rs`.

What survives: a killed app loses nothing that was saved. Steps written before a file change also survive a power cut.
