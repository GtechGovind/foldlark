# backend/core/src/preview

Turns bytes into text. Tables, hex and differences come with later stories.

- `encoding.rs`: is it text, and in which encoding.
- `lines.rs`: serves lines of a file of any size by byte position, without reading the rest.

It never opens a file. The caller passes a function that reads bytes.
