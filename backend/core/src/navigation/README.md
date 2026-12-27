# backend/core/src/navigation

History, visited folders, pins, tabs, panes, saved session.

| File | Does |
|---|---|
| `history.rs` | back, forward and up, with scroll and selection |
| `panes.rs` | one or two sides, and the folder of the other side |
| `tabs.rs` | the tabs of a window |
| `saved.rs` | windows and tabs as they are saved between two starts |
| `address.rs` | cleans typed paths and splits them into parts |

It does not look at the disk. The caller says whether a folder exists.
