# backend/core/src/preview

Turns bytes into text. Hex and differences come with later stories.

- `encoding.rs`: is it text, and in which encoding.
- `lines.rs`: serves lines of a file of any size by byte position, without reading the rest.
- `table.rs`: CSV and its likes as rows of cells.
- `json.rs`: JSON as lines that can be folded.

It never opens a file. The caller passes a function that reads bytes.
