# Changelog

What changed for people who use the app, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org). Before 1.0.0, a new middle number may change how things work.

## 0.1.0 (not published yet)

The first version.

### Added

- **Folders as layers.** The open folder is a sheet, and the folders above it lie behind it, so the way back is in
  sight. Scrolling over the sheets behind slides them apart and shows their folders.
- **Tabs and two sides.** Tabs can be pinned, duplicated and dragged between windows. A tab can show up to four
  folders beside and below each other, with keys to copy and move between them.
- **Workspaces.** Sets of tabs with a name, which Ctrl+K switches between. Each one remembers how you left it.
- **Terminal below the files.** Ctrl+J shows PowerShell in the window. It goes along with the folder on screen, but never
  while something runs in it.
- **Runs from a folder.** With a folder `Foldlark data` beside the program, everything stays in there and Windows is not
  changed.
- **Everything comes back.** The next start opens your windows and tabs as they were, and Ctrl+Shift+T opens closed
  tabs again.
- **An address bar that helps.** It offers folders, names such as %APPDATA% and shell:Startup, network and Linux paths,
  and opens a terminal when you type its name. Ctrl+G finds a visited folder by pieces of its name.
- **Quick ways around.** Right-click Back for a list of places, Ctrl+U swaps the two sides, the icon of the open
  folder can be dragged, and a new folder named `a\b\c` makes all three.
- **A list of connections.** Settings shows every connection the app or a plugin makes. It stays on your PC and can be
  cleared.
- **Touchpad.** The list follows two fingers exactly, and pinching makes icons and pictures larger or smaller.
- **List and icons,** sorted by name, date, type or size, in groups by the date of the last change, with a filter
  that takes words, wildcards and regular expressions.
- **Search by name on every drive while you type,** with Ctrl+K. The same box finds apps, pages of Windows Settings
  and every command of the app. The list of names is made and kept on your PC, and can be turned off.
- **Copy, move, rename and delete with undo.** Undo still works after a restart, and each entry of the history can
  be taken back on its own. Nothing is replaced without asking, and a replaced file goes to the Recycle Bin.
- **Recycle Bin** with restore, delete for good and empty.
- **Preview with Space** for pictures and for text of any size, and a details panel beside the files.
- **Home** shows the files, folders and apps you may need next, and says why. Anything can be hidden from it for
  good.
- **Pins and drives in the sidebar,** with free space. Pins can be in groups, and Alt+1 to Alt+9 open them.
- **A folder tree in the sidebar,** if you unfold it. It follows the open folder.
- **In place of File Explorer, if you want.** Off at first. Folders, drives and Win+E then open here. One switch, a
  script, or removing the app gives them back exactly as they were.
- **Ready in the background.** After the last window closes, the app stays in memory without drawing, so that the
  next window opens at once. This can be turned off.
- **Terminal in the open folder,** also as administrator.
- **Keyboard and screen readers.** Actions have shortcuts or are in the Ctrl+K box, and controls have names for
  screen readers. F1 shows the most important keys.
- **Light and dark,** six accent colours, and settings for size, movement and see-through.
- **An installer for one user** that needs no administrator rights, and a zip that needs no installation.

### Good to know

- The app sends nothing and has no account. It does not look for new versions by itself.
  [docs/privacy.md](docs/privacy.md) lists what it stores.
- The files are not signed yet, so Windows may warn before the first start. Compare the checksum first, as
  [SECURITY.md](SECURITY.md) shows.
- Only for PCs with an Intel or AMD processor, and only in English.
- The desktop, the taskbar, phones, the Control Panel and zip files stay with File Explorer.
- Items that other programs add to the right-click menu are not shown.
- Shortcuts to files cannot be made yet.
- The preview shows pictures and text. Other files show their icon.
- [docs/user-guide.md](docs/user-guide.md) describes everything in this version and its known limits.
