# backend/core/src/organise

What people add to their files: tags, notes, collections and saved searches.

- `list.rs`: tags, collections and saved searches. All three are lists of items that open like a folder.
- `marks.rs`: the items that have a tag, a collection or a note, and quick answers for the rows on screen.

`backend/core/src/store/organise.rs` saves them. The files themselves are never touched.
