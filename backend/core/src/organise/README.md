# backend/core/src/organise

What people add to their files, and how they keep them in order.

- `list.rs`: tags, collections and saved searches. All three are lists of items that open like a folder.
- `marks.rs`: the items that have a tag, a collection or a note, and quick answers for the rows on screen.
- `rules.rs`: rules that say where the files of a folder belong. The first rule that fits decides.
- `workspaces.rs`: named sets of tabs and panes, as they are written to disk.

`backend/core/src/store/organise.rs` saves tags, notes, collections and saved searches. The files
themselves are never touched.
