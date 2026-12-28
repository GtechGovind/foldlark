# frontend/src/tools

Pages and questions that work on chosen files.

- `mod.rs`: keeps tags, notes and collections ready for every screen, and carries out what a screen asks for.
- `tags.rs`: how tags look: their shapes, beside a name and in the details panel.
- `menu.rs`: the rows for tags and collections in the right-click menus.
- `list_dialog.rs`: asks for the name and the look of a tag or a collection.
- `note_dialog.rs`: asks for a note.
- `view.rs`: the page of a tool in a pane. `page.rs` and `rows.rs` are what all pages share.
- `duplicates.rs`: finds files with the same content and deletes the copies.
- `compare.rs`: two folders and what differs. `side.rs`: two texts or pictures beside each other.
- `sync.rs`: keeps two folders the same, and shows every change before it happens.
- `duplicates_draw.rs`, `compare_draw.rs`, `sync_draw.rs`: how these three pages look.
- `archive.rs`: the dialog that makes an archive.
- `versions.rs`: older copies that Windows kept, to look at and to restore.
- `scan.rs`: lets the antivirus look at files, and shows what it says.
- `properties/`: the properties window. Changes are collected there and become one job that can be undone.
