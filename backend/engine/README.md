# backend/engine

The one door: takes a request, uses the parts below, sends events back.

`text-index` is the first plugin it talks to: `inside.rs` asks it to look inside files, `text_index.rs` is the switch
of its index, and `text_session.rs` follows the chosen folders. Without the plugin only that search is missing.

May use: core, system, index, plugins/api.
Must never use: frontend.
