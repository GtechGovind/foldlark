# backend/core/src/store

The one local database, in SQLite.

- `mod.rs` opens it. A damaged file is renamed to `<name>.damaged-1` and a new one is made.
- `upgrades.rs` lists the changes to the tables, by number. A new table is a new line at the end.
- `photos.rs` remembers when photos were taken.
- The tables are read and written by the part that owns them. The undo journal is in `operations/journal.rs`.

What survives: a killed app loses nothing that was saved. Steps written before a file change also survive a power cut.
