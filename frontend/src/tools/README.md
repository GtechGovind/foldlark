# frontend/src/tools

Full-page tools and tools for chosen files. Batch rename, storage, duplicates and compare come here too. A full page is
a place like a folder, so it opens in a tab and has a history.

- `import`: brings photos from a camera, a phone or a memory card. `mod.rs` follows what is plugged in and starts the
  import, `draw.rs` draws the page, `browse.rs` shows the files of a phone.
- `archive.rs`: the dialog that makes an archive.
- `versions.rs`: older copies that Windows kept, to look at and to restore.
- `scan.rs`: lets the antivirus look at files, and shows what it says.
- `properties/`: the properties window. Changes are collected there and become one job that can be undone.
