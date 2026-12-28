# backend/core/src/navigation

History, visited folders, tabs, panes, the folder tree, saved session.

| File | Does |
|---|---|
| `history.rs` | back, forward and up, with scroll and selection |
| `panes.rs` | one to four panes in a tab, and the folder of the other side |
| `tabs.rs` | the tabs of a window |
| `saved.rs` | windows and tabs as they are saved between two starts |
| `address.rs` | cleans typed paths and splits them into parts |
| `typed.rs` | what is typed in the address bar, and which list fits it |
| `visited.rs` | finds a visited folder from pieces of its path |
| `tree.rs` | the folder tree as a flat list of lines |
| `remote.rs` | places on other computers as paths, such as `\\.\@Office\folder` |

It does not look at the disk. The caller says whether a folder exists.
