# backend/system/src/operations

Copy, move, delete, Recycle Bin, links, fast copy.

`arrive.rs` writes a file that comes in pieces, such as from a phone. It has its name only when it is complete.

- `edits.rs`: changes what is known about a file. All edits of one file are done, or none.
- `hash.rs`: checksums of files. SHA-256 and MD5 come from Windows, BLAKE3 from `core`.
- `fast.rs`: copies without Windows' copy engine. `verify.rs` compares a finished copy with the original.
- `safely.rs`: changes a copy first and then puts it in place, so a crash never costs the file.
