# backend/engine

The one door: takes a request, uses the parts below, sends events back.

`text-index` is the first plugin it talks to: `inside.rs` asks it to look inside files, `text_index.rs` is the switch
of its index, and `text_session.rs` follows the chosen folders. Without the plugin only that search is missing.

A search by name goes from `search.rs` through `answers.rs`, which answers again while more becomes known, to
`names.rs`, which looks in the index, in the folders or among the tags. `saved.rs` shows the same as a folder.

May use: core, system, index, plugins/api.
Must never use: frontend.
