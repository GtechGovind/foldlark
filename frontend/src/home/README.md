# frontend/src/home

The Home page: cards to continue with, apps, recent files, and drives on the first day.

- `mod.rs`: asks the engine for the page and keeps it.
- `choices.rs`: what the user hides, pins and brings back.
- `draw.rs`: the page and its sections. `parts.rs`: one card, app or line.
- `moment.rs`: what one click opens together again, and the drives that were plugged in.
- `downloads.rs`: new downloads, and one click to put each in its folder.
- `drives.rs`: the drives, their space, and Eject.
- `menu.rs`: the right-click menus, also on Shift+F10.
- `message.rs`: messages at the end of the page, with undo.
- `words.rs`: names, dates and colours.
