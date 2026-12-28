# Changelog

What changed for people who use the app, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org). Before 1.0.0, a new middle number may change how things work.

## 0.1.0 (beta, 2026-12-28)

The first version, as a beta for trying it out. Everything below is in it, but expect mistakes, and keep a backup
of important files.

### Added

- **Folders as layers.** The open folder is a sheet, and the folders above it lie behind it, so the way back is in
  sight. Scrolling over the sheets behind slides them apart and shows their folders.
- **Tabs and two sides.** Tabs can be pinned, duplicated and dragged between windows. A tab can show up to four
  folders beside and below each other, with keys to copy and move between them.
- **Workspaces.** Sets of tabs with a name, which Ctrl+K switches between. Each one remembers how you left it.
- **Terminal below the files.** Ctrl+J shows PowerShell in the window. It goes along with the folder on screen, but
  never while something runs in it.
- **Runs from a folder.** With a folder `Foldlark data` beside the program, everything stays in there and Windows is
  not changed.
- **Everything comes back.** The next start opens your windows and tabs as they were, and Ctrl+Shift+T opens closed
  tabs again.
- **An address bar that helps.** It offers folders, names such as %APPDATA% and shell:Startup, network and Linux paths,
  and opens a terminal when you type its name. Ctrl+G finds a visited folder by pieces of its name.
- **Quick ways around.** Right-click Back for a list of places, Ctrl+U swaps the two sides, the icon of the open
  folder can be dragged, and a new folder named `a\b\c` makes all three.
- **A list of connections.** Settings shows every connection the app or a plugin makes. It stays on your PC and can be
  cleared.
- **Touchpad and touch screen.** The list follows two fingers exactly, and pinching makes icons and pictures larger
  or smaller. With fingers on the screen, rows and buttons grow, and a bar holds what is done most.
- **Five views:** list, icons, only names, tiles and columns. Sorted by name, date, type or size, in groups, with a
  filter that takes words, wildcards and regular expressions. A folder in the list unfolds in place, and "Everything
  below" shows a folder with all that is under it as one list.
- **Each folder remembers its view,** and a view can count for all folders below or for all folders with the same
  kind of files.
- **Columns you choose:** every detail that Windows knows, such as artist or date taken. The Size column also shows
  the size of folders.
- **Cloud folders** of OneDrive, Dropbox, iCloud and others. A sign says where each file is, with "Keep on this PC"
  and "Free up space". Nothing is downloaded by accident, and a download of 100 MB or more asks first.
- **This PC, Network and Libraries** as pages of the app. Connect a network drive, unlock a BitLocker drive, show a
  disc image as a drive, eject a drive, and reach the tools of Windows for a drive.
- **What changed and Where the space went.** The files that were added, renamed or deleted on your drives, and a map
  of what fills a drive, with a clean-up that asks before it deletes.
- **Search by name on every drive while you type,** with Ctrl+K. The same box finds apps, pages of Windows Settings
  and every command of the app. The list of names is made and kept on your PC, and can be turned off.
- **Search inside files,** also in PDF and Office documents, and filters for kind, size, date, tag and details such
  as artist or camera. A search can be saved, and its results open like a folder.
- **Tags, collections and notes** for files and folders. They follow an item that is moved or renamed and are not
  written into your files.
- **Find duplicates, compare and sync.** Files with the same content in a folder, two folders or two files side by
  side, and a sync of two folders that shows its plan first.
- **Share with devices nearby,** with nothing to install there: Android phones through Quick Share, any phone
  through a QR code and its browser, and Windows PCs through the sharing of Windows. Receiving asks first.
- **Copy, move, rename and delete with undo.** Undo still works after a restart, and each entry of the history can
  be taken back on its own. Nothing is replaced without asking, and a replaced file goes to the Recycle Bin, where
  the drive has one.
- **Jobs side by side,** with pause, and a copy that goes on after the app was closed or the drive was away. A copy
  can be checked against its original.
- **When Windows says no,** the job can be done as administrator, after a question. The app itself never runs as
  administrator.
- **Links:** shortcuts, symbolic links, junctions and hard links, also by dragging with Alt.
- **Copy to and Move to** a folder that you find by typing a few letters.
- **Rename many files at once** with steps for text, numbers, dates, photo details and capitals. The new names show
  while you type, and one undo brings the old ones back.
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
- **Preview with Space** for pictures, text of any size, Markdown, tables, JSON, PDF, fonts, icons, 3D models,
  sound and video, and a details panel beside the files. Risky kinds are opened by a program without rights.
- **Archives open like folders:** zip, 7z, rar, tar, zst, xz, cab and iso. Extract, make and test them, with
  passwords for zip files, and change zip, 7z and tar files in place.
- **Menus, icons and previews of your other programs,** such as Office. They run in a program of their own, so one
  that crashes or hangs is left out and the app goes on. The right-click menus are short, with the rest in "More" and
  "Other apps", and can be changed to your taste.
- **Keys that work from every app** show or hide Foldlark, if you choose some.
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
- **Pins and drives in the sidebar,** with free space. Pins can be in groups, and Alt+1 to Alt+9 open them. The icon
  on the taskbar lists pins and recent folders, and shows how far a copy is.
- **A folder tree in the sidebar,** if you unfold it. It follows the open folder.
- **In place of File Explorer, if you want.** Off at first. Folders, drives and Win+E then open here. One switch, a
  script, or removing the app gives them back exactly as they were.
- **Ready in the background.** After the last window closes, the app stays in memory without drawing, so that the
  next window opens at once. This can be turned off.
- **The command `foldlark`** opens and controls the app from a terminal. With the zip, type
  `.\foldlark --add-to-path` once in its folder.
- **Terminal in the open folder,** also as administrator.
- **Keyboard and screen readers.** Actions have shortcuts or are in the Ctrl+K box, and controls have names for
  screen readers. F1 shows the most important keys.
- **Light and dark,** six accent colours, and settings for size, movement and see-through.
- **Themes of your own,** made in the app or from a file, and shared as a file. Contrast themes and the text size of
  Windows are followed.
- **German,** beside English.
- **Photos** of all your picture folders by day, and an import from cameras, memory cards and phones that skips what is
  here already.
- **More looks at a file:** its bytes, its details, all that a folder holds, and the text in a picture to copy.
- **Shortcuts, toolbar and Home** as you like them. The shortcuts of other file managers can be taken over.
- **Settings that move with you,** in a file or in a folder that your PCs share. What you had set in File Explorer can
  be brought over.
- **Diagnostics.** What went wrong is kept on your PC, and you see the report before you save it.
- **Updates that are signed.** The app looks for them only if you want, and installs one only after you press the
  button, never while files are being copied. The zip version shows where to download the new one.
- **Recent folders in Open and Save windows** of other apps, if you turn that on.
- **A pen** shows what is in a file when it rests above it, and its button opens the menu.
- **A zip that needs no installation.** Unpack the whole folder and start `Foldlark.exe`.

### Good to know

- This beta is only a zip file, `Foldlark-0.1.0-x64.zip`, with `SHA256SUMS.txt` beside it on its
  [release page](https://github.com/GtechGovind/foldlark/releases/tag/v0.1.0). It has no installer. The installer
  for one user comes with a later version.
- The app does not find this beta when it looks for a newer version, and does not offer it. Later versions will
  have a higher number.
- The app sends nothing by itself and has no account. It looks for a new version only when you ask, or once a day if
  you turn that on. [docs/privacy.md](docs/privacy.md) lists what it stores.
- The files have no Windows certificate yet, so Windows may warn before the first start. Compare the checksum first,
  as [SECURITY.md](SECURITY.md) shows. This beta was built on the PC of the owner of the project and not by GitHub,
  so `gh attestation verify` does not work for it.
- Only for PCs with an Intel or AMD processor.
- The desktop, the taskbar and the Control Panel stay with File Explorer. Phones and cameras do not open like a
  folder yet.
- Sharing, touch, work as administrator, and drives and discs are new and were tried on few devices. Not tried
  yet: sharing with many phones, work as administrator on many PCs, and the speed beside File Explorer. The
  [user guide](docs/user-guide.md#new-and-little-tried) says where to report what you find.
- Known mistakes are listed under [Known limits](docs/user-guide.md#known-limits).
- [docs/user-guide.md](docs/user-guide.md) describes everything in this version and its known limits.
