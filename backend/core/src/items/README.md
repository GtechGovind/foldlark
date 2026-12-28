# backend/core/src/items

What a file or folder is; sort, group, filter, select, columns.

| File | Does |
|---|---|
| `mod.rs` | what an item is, and how the lists of a folder fit together |
| `names.rs` | endings, and natural order such as file2 before file10 |
| `kinds.rs` | what sort of file something is, told by its ending |
| `disguise.rs` | names that pretend, such as a program that looks like a photo |
| `sort.rs` | sorts by name, date, type or size |
| `groups.rs` | groups by date, type, size or first letter |
| `filter.rs` | words, wildcards, regex, hidden and system items |
| `selection.rs` | click, Ctrl, Shift, box, all and invert |
| `saved.rs` | remembers a selection by name for history and relisting |
| `removal.rs` | takes items out and keeps rows and selection right |
| `photos.rs` | which files are photos, the day in a name, and the folders for a day |
| `jump.rs` | typed letters go to a name |
| `basket.rs` | items collected from many folders, to do one thing with all of them |
| `export.rs` | writes the list of a folder as text |
| `path_text.rs` | a path as text, the way other programs want it |

The speed limits are in `tests/unit/items/speed.rs`. They are checked in release builds.

It does not read folders or draw them.
