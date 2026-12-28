# Changelog

What changed for people who use the app, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org). Before 1.0.0, a new middle number may change how things work.

## 0.1.0 (not published yet)

The first version.

### Added

- **Folders as layers.** The open folder is a sheet, and the folders above it lie behind it, so the way back is in
  sight. Scrolling over the sheets behind slides them apart and shows their folders.
- **Tabs and two sides.** Tabs can be pinned, duplicated and dragged between windows. A tab can show two folders
  side by side, with keys to copy and move between them.
- **List and icons,** sorted by name, date, type or size, in groups by the date of the last change, with a filter
  that takes words, wildcards and regular expressions.
- **Search by name on every drive while you type,** with Ctrl+K. The same box finds apps, pages of Windows Settings
  and every command of the app. The list of names is made and kept on your PC, and can be turned off.
- **Copy, move, rename and delete with undo.** Undo still works after a restart, and each entry of the history can
  be taken back on its own. Nothing is replaced without asking, and a replaced file goes to the Recycle Bin.
- **Rename many files at once** with steps for text, numbers, dates, photo details and capitals. The new names show while
  you type, and one undo brings the old ones back.
- **Select by name, type or date**, and a **shelf** that collects files from many folders.
- **Checksums** in SHA-256, BLAKE3 and MD5: make them, compare one from a web page, save a list and check with it.
- **Change many pictures at once:** size, direction, file type, or without private details.
- **Rules that sort files** of a folder, when you ask or as they arrive, after a trial that shows what would happen.
- **Edit many names as text**, one name on each line.
- **Split large files** into parts and join them again, with a checksum that tells whether all is right.
- **Your own commands** in the menu and in Ctrl+K, and the list of files as text, CSV or JSON, or printed.
- **Recycle Bin** with restore, delete for good and empty.
- **Git.** The head shows the branch, and marks show what is new, changed, ready for the next commit or in conflict.
  Ignored files are pale, and the search can leave them out. Git itself is not needed, and a strange repository cannot
  start anything.
- **Folders on servers,** beside your own: SFTP, FTP, WebDAV and S3, with copying in both directions that goes on after
  a lost connection. Windows keeps the passwords, and a server that is not the one it was stops with a warning.
- **Linux systems on this PC** in the sidebar, with the rights and the owner of their files.
- **Add-ons** from a zip file add rows to the right-click menu, columns and previews. Each runs shut in, without the
  network and without your other files, and is switched off when it keeps failing.
- **Your own PowerShell scripts** in the right-click menu.
- **Preview with Space** for pictures and for text of any size, and a details panel beside the files.
- **Archives open like folders:** zip, 7z, rar, tar, zst, xz, cab and iso. Extract, make and test them, with
  passwords for zip files, and change zip, 7z and tar files in place.
- **Menus, icons and previews of your other programs,** such as Office. They run in a program of their own, so one
  that crashes or hangs is left out and the app goes on. The right-click menus are short, with the rest in "More" and
  "Other apps", and can be changed to your taste.
- **The command `lark`** opens folders, shows files and runs actions from a terminal. Keys of your choice show or
  hide the app.
- **Properties** of one or many files, with title, artist, stars and other details to change and undo.
- **Health of drives** in their properties, in plain words, where the drive reports it.
- **Burn to disc** in Send to, with the disc burner of Windows, when a disc is in the drive.
- **Folders in colours,** or with an icon of your choice. Shortcuts and libraries are edited in the same window.
- **Older versions.** Look at copies that Windows kept, and restore them next to the current file.
- **Private window.** Remembers nothing after it closes.
- **Hidden parts.** Hidden data and other names of a file, where a link leads, and checksums, also as a column.
- **Safe files.** Where a download came from, with Unblock, and a check for viruses with Microsoft Defender. Who can
  use a file, who signed a program, and a warning before names that pretend to be another kind of file.
- **Home** shows the files, folders and apps you may need next, and says why. Anything can be hidden from it for
  good.
- **Pins and drives in the sidebar,** with free space.
- **In place of File Explorer, if you want.** Off at first. Folders, drives and Win+E then open here. One switch, a
  script, or removing the app gives them back exactly as they were.
- **Ready in the background.** After the last window closes, the app stays in memory without drawing, so that the
  next window opens at once. This can be turned off.
- **The command `lark`** opens and controls the app from a terminal. The installer asks whether to add it.
- **Terminal in the open folder,** also as administrator.
- **Keyboard and screen readers.** Actions have shortcuts or are in the Ctrl+K box, and controls have names for
  screen readers. F1 shows the most important keys.
- **Light and dark,** six accent colours, and settings for size, movement and see-through.
- **Updates that are signed.** The app looks for them only if you want, and installs one only after you press the
  button, never while files are being copied.
- **Recent folders in Open and Save windows** of other apps, if you turn that on.
- **A pen** shows what is in a file when it rests above it, and its button opens the menu.
- **An installer for one user** that needs no administrator rights, and a zip that needs no installation.

### Good to know

- The app sends nothing by itself and has no account. It looks for a new version only when you ask, or once a day if
  you turn that on.
  [docs/privacy.md](docs/privacy.md) lists what it stores.
- The files are not signed yet, so Windows may warn before the first start. Compare the checksum first, as
  [SECURITY.md](SECURITY.md) shows.
- Only for PCs with an Intel or AMD processor, and only in English.
- The desktop, the taskbar, phones and the Control Panel stay with File Explorer.
- Shortcuts to files cannot be made yet.
- The preview shows pictures, text, archives, and what your other programs can preview.
- [docs/user-guide.md](docs/user-guide.md) describes everything in this version and its known limits.
