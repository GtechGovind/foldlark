# backend/core/src/items

What a file or folder is; sort, group, filter, select, columns.

| File | Does |
|---|---|
| `mod.rs` | what an item is, and how the lists of a folder fit together |
| `names.rs` | endings, and natural order such as file2 before file10 |
| `sort.rs` | sorts by name, date, type or size |
| `filter.rs` | words, wildcards, regex, hidden and system items |
| `selection.rs` | click, Ctrl, Shift, box, all and invert |
| `saved.rs` | remembers a selection by name for history and relisting |
| `removal.rs` | takes items out and keeps rows and selection right |
| `photos.rs` | which files are photos, the day in a name, and the folders for a day |
| `jump.rs` | typed letters go to a name |
| `speed.rs` | speed limits, checked in release builds |

It does not read folders or draw them.
