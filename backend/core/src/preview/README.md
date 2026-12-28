# backend/core/src/preview

Turns bytes into text and tables, and compares two texts.

- `encoding.rs`: is it text, and in which encoding.
- `hex.rs`: rows of bytes with their numbers and letters.
- `taken.rs`: when a photo was taken, from its first bytes.
- `written.rs`: puts words read from a picture together.
- `lines.rs`: serves lines of a file of any size by byte position, without reading the rest.
- `diff.rs`: which lines of two texts belong together.
- `table.rs`: CSV and its likes as rows of cells.
- `json.rs`: JSON as lines that can be folded.

It never opens a file. The caller passes a function that reads bytes.
