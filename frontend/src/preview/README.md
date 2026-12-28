# frontend/src/preview

The large preview over the window, opened with Space.

- `mod.rs`: opens, replaces and closes it, and its keys.
- `content.rs`: every kind of file that it shows: which view, which buttons and facts.
- `opening.rs`: takes what the engine sends of a file.
- `panel.rs`: the frame and its sizes, and the words when a file cannot be shown.
- `header.rs`: name, facts and buttons.
- `tools.rs`: the buttons on the preview, how far a file is here, and placeholders.
- `strip.rs`: small pictures of the files around.
- `picture.rs`: one picture, with zoom, moving and rotating.
- `pixels.rs`: makes and turns the pictures that GPUI draws.
- `pages.rs`: PDF files and fonts. Only the pages around the visible ones are drawn and kept. `fetching.rs` gets them,
  `paper.rs` knows where they lie, `letters.rs` and `selecting.rs` select text, and `find.rs` looks for words.
- `password.rs`: asks for the password of a protected file. It is kept nowhere.
- `player.rs`: sound and video. A video waits while the window is hidden.
- `model.rs`: a 3D model that turns with the mouse.
- `sizes.rs`: all sizes of an icon.
- `written.rs`: Markdown. Pictures and links to other computers are never loaded by themselves.
- `table.rs`, `tree.rs`: CSV as a table, and JSON as lines that fold.
- `text.rs`: text of any size. It holds only the rows around the visible ones.
- `closer.rs`: the other ways to look at a file, and copying the text in a picture.
- `bytes.rs`: any file as bytes, at any size.
- `sheet.rs`: the details of a photo, a song or a document.
- `folder.rs`: what a folder holds, and its newest files.
- `archive.rs`: what is in an archive, as one list with its folders.
- `scroll_bar.rs`: lets the scroll bar show a place in something that is not all drawn.
- `cover.rs`: what an item looks like inside, for cards on Home and in the search box.

It never opens a file. The engine does, and sends what to show. Risky files are opened by `plugins/viewer-host`.

Tests with real files need its program first: `cargo build -p plugin-viewer-host`. A test of the whole workspace
builds it by itself.
