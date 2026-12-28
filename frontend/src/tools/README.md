# frontend/src/tools

Work with chosen files.

There are two kinds of pages. Both ask the window for the work with a `Command`.

- A `CoverPage` (`cover.rs`) lies over the open folder and works on what is selected there, such as renaming many files.
  The window shows one at a time and closes it when the user goes elsewhere.
- A `PanePage` (`pages.rs`) is a place of its own in a pane, such as two folders beside each other. Back and Forward know
  it, a split view can show it, and it comes back after a restart.

- `mod.rs`: keeps tags, notes and collections ready for every screen, and carries out what a screen asks for.
- `tags.rs`: how tags look: their shapes, beside a name and in the details panel.
- `menu.rs`: the rows for tags and collections in the right-click menus.
- `list_dialog.rs`: asks for the name and the look of a tag or a collection.
- `note_dialog.rs`: asks for a note.
- `page.rs` and `rows.rs`: what all pages share.
- `duplicates.rs`: finds files with the same content and deletes the copies.
- `compare.rs`: two folders and what differs. `side.rs`: two texts or pictures beside each other.
- `sync.rs`: keeps two folders the same, and shows every change before it happens.
- `duplicates_draw.rs`, `compare_draw.rs`, `sync_draw.rs`: how these three pages look.
- `rename.rs` and the other `rename_*.rs`: renames many items in steps. `presets.rs` saves the steps under a name.
- `rules.rs`, `rules_draw.rs`: the rules of one folder, and where every file would go.
- `checksums.rs`, `checksums_draw.rs`: makes checksums of files, or checks files with a list of them.
- `pictures.rs`: makes many pictures smaller, turns them, or gives them another kind.
- `own_commands.rs`: where people add their own commands for the menu and Ctrl K.
- `drives.rs`, `places.rs`: This PC, and what Windows lists as Network, Libraries and Control Panel.
- `changes.rs`: files that came, went or got a new name.
- `space.rs`: where the space of a drive went. `space_map.rs` and `space_lists.rs` draw it.
- `import`: brings photos from a camera, a phone or a memory card. `mod.rs` follows what is plugged in and starts the
  import, `draw.rs` draws the page, `browse.rs` shows the files of a phone.
- `archive.rs`: the dialog that makes an archive.
- `versions.rs`: older copies that Windows kept, to look at and to restore.
- `scan.rs`: lets the antivirus look at files, and shows what it says.
- `properties/`: the properties window. Changes are collected there and become one job that can be undone.
