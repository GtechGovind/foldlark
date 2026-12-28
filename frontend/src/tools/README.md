# frontend/src/tools

Work with chosen files.

Pages lie over the open folder and do one larger job, such as renaming many files. The window shows one at a time and
closes it when the user goes elsewhere. Each page asks the window for the work with a `Command`.

A full page, such as the one that imports photos, is a place like a folder, so it opens in a tab and has a history.

The others are windows and dialogs of their own:

- `import`: brings photos from a camera, a phone or a memory card. `mod.rs` follows what is plugged in and starts the
  import, `draw.rs` draws the page, `browse.rs` shows the files of a phone.
- `archive.rs`: the dialog that makes an archive.
- `versions.rs`: older copies that Windows kept, to look at and to restore.
- `scan.rs`: lets the antivirus look at files, and shows what it says.
- `properties/`: the properties window. Changes are collected there and become one job that can be undone.
