# backend/core/src/preview

Turns bytes into text, and compares two texts. Hex comes with a later story.

- `encoding.rs`: is it text, and in which encoding.
- `lines.rs`: serves lines of a file of any size by byte position, without reading the rest.
- `diff.rs`: which lines of two texts belong together.
- `table.rs`: CSV and its likes as rows of cells.
- `json.rs`: JSON as lines that can be folded.

It never opens a file. The caller passes a function that reads bytes.
