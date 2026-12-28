# frontend/src/settings

The Settings page and the list of shortcuts.

`photos.rs` draws the folders for photos and imports. Each page is a plain list of settings (`look.rs`, `files.rs`, `home.rs`, `search.rs`, `work.rs`, `keys.rs`,
`preview.rs`, `windows.rs`), made from the types in `options.rs`. To add a setting, add the field in
`backend/core/src/settings`, one entry to a page, and its texts in `assets/languages/en-settings.json`.
