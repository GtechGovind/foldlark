# assets/languages

All text the user reads, one file for each language and part of the screen. The files are built into the programs.

English comes first. Every other language has the same keys, with the same gaps such as `{}`, and a test names what is
missing.

A new language needs its files here and:

- one value of `Language` in `backend/core/src/settings/mod.rs`, with its short name in `best_of`,
- its files and its line in `frontend/src/ui/language.rs`, and its choice in `frontend/src/settings/look.rs`,
- its line in `plugins/command-line/src/texts.rs` for `*-command-line.json`,
- its line in `plugins/sharing/src/page/mod.rs` for `*-phone.json`,
- its files in the test `frontend/tests/unit/ui/language.rs`.
