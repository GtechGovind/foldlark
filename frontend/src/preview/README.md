# frontend/src/preview

The large preview over the window, opened with Space.

- `mod.rs`: opens, replaces and closes it, and its keys.
- `panel.rs`: the frame with its buttons and its sizes, and the words when a file cannot be shown.
- `tools.rs`: the buttons on the preview, how far a file is here, and placeholders.
- `strip.rs`: small pictures of the files around.
- `picture.rs`: one picture, with zoom, moving and rotating.
- `pixels.rs`: makes and turns the pictures that GPUI draws.
- `text.rs`: text of any size. It holds only the rows around the visible ones.
- `scroll_bar.rs`: lets the scroll bar show a place in a text that is not in memory.
- `cover.rs`: what an item looks like inside, for cards on Home and in the search box.

It never opens a file. The engine does, and sends what to show.
