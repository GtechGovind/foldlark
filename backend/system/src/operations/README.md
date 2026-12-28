# backend/system/src/operations

Copy, move, delete, Recycle Bin, links, fast copy.

- `edits.rs`: changes what is known about a file. All edits of one file are done, or none.
- `hash.rs`: the SHA-256 checksum of a file.
- `safely.rs`: changes a copy first and then puts it in place, so a crash never costs the file.
