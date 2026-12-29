# Changelog

What changed for people who use the app, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org). Before 1.0.0, a new middle number may change how things work.

## 0.1.3 (beta, 2026-12-29)

Two PCs with Undofold can remember each other for sharing, and a transfer that was cut off goes on from where it
stopped. Still a beta. The [release page](https://github.com/GtechGovind/undofold/releases/tag/v0.1.3) has
`Undofold-0.1.3-x64-setup.exe`, `Undofold-0.1.3-x64.zip` and `SHA256SUMS.txt`.

The app does not find this beta by itself. Download it and install it over 0.1.2 by hand. With the zip, close the
app and replace the old files with the new ones. Your settings stay.

### Added

- **Remembered devices.** After a transfer between two PCs that both have Undofold, press **Remember** on both, if
  both showed the same code. Next time no code is needed, and the PC is marked "Remembered device". Settings, page
  "Network", lists them, with the switch "Save its files without asking", which is off at first, and a bin to forget
  one. Up to 24 PCs are remembered. Phones cannot be, and a private window and a copy that runs from a folder
  remember nobody.
- **Sharing goes on after a lost connection.** Between two PCs with Undofold, send the same files again and they go
  on from there. Files that had arrived whole are not sent twice. A folder starts again. A phone's browser that
  sends to the PC tries again by itself for about a minute. Quick Share with an Android phone starts again, as
  before.

### Good to know

- The key of each remembered PC is in the Credential Manager of Windows, under `Undofold:nearby://`. Its name and a
  number are in `settings.json`, on this PC only.
- An unfinished file stays in Downloads under a name that ends with `.part`, for 7 days, and `sharing.json` in the
  app's folder notes where it is.
- A PC with Undofold adds a short text to what it announces in the local network. Others can see from it that the
  PC runs Undofold, but not whom it remembered. [docs/privacy.md](docs/privacy.md#sharing-with-devices-nearby) has
  the details.

### Tried

- Not tried yet on two real PCs: remembering a device, and going on after a lost connection.

## 0.1.2 (beta, 2026-12-29)

Folders with many small files are copied faster, and a new window shows its folder at once. Still a beta. The
[release page](https://github.com/GtechGovind/undofold/releases/tag/v0.1.2) has `Undofold-0.1.2-x64-setup.exe`,
`Undofold-0.1.2-x64.zip` and `SHA256SUMS.txt`.

The app does not find this beta by itself. Download it and install it over 0.1.1 by hand. With the zip, close the
app and replace the old files with the new ones. Your settings stay.

### Changed

- Copying folders with many small files is faster: the files are taken from many folders at once. Files that all
  lie in one folder are not faster yet.
- A new window or tab shows its folder at once, without fading in.

### Fixed

- A file without an ending, such as `LICENSE` or `.gitignore`, has the plain file icon. It could have a wrong one.
- "Recent folders" in Open and Save windows tries again when the window misses the first click.

### Measured

On one PC (Intel Core Ultra 9 285H, 31 GB of memory, NVMe drive, Windows 11 26H2), on battery at least for a part of it.
[tools/bench](tools/bench/README.md#what-we-measured) says how.

| Copy 10,000 files of 0 to 10 KB in 100 folders | |
|---|---|
| Undofold 0.1.1 | 5.7 s |
| Undofold 0.1.2 | 2.5 s |
| The copy engine of Windows | 31 s |

Medians of 3 runs, inside the program, without a window. That is about 12 times as fast as the copy engine of
Windows. It was about 5 times before.

| Open a new window, the app already running | 0.1.1 | 0.1.2 |
|---|---|---|
| Folder with 20 files | 198 ms | 90 ms |
| Folder with 10,000 files | 215 ms | 87 ms |
| Folder with 100,000 files | 205 ms | 135 ms |

Medians of 7 runs, until the content of the new window stands still, with the list of all names off.

- The window is asked for its picture about every 50 ms. So the time does not count the opening animation of
  Windows itself.
- This is another test than the one beside File Explorer in the notes of 0.1.1, which looks at the screen. That one
  was not repeated, and its numbers are still of version 0.1.0. Do not compare the two.

## 0.1.1 (beta, 2026-12-29)

The app has a new name: **Undofold**. Version 0.1.0 was called Foldlark, and another app has that name. This is
the same program as 0.1.0, and still a beta. Its
[release page](https://github.com/GtechGovind/undofold/releases/tag/v0.1.1) has `Undofold-0.1.1-x64-setup.exe`,
`Undofold-0.1.1-x64.zip` and `SHA256SUMS.txt`.

### Changed

- **The new name is everywhere:** the program `Undofold.exe`, the command `undofold`, the installer, the folder
  `Undofold data` of a copy that runs from a folder, and the folder with the settings. Windows sees Undofold as a new
  app, so it starts with fresh settings.
- The app does not find this beta when it looks for a newer version, and does not offer it.

### Moving over from Foldlark 0.1.0

1. In Foldlark, open Settings, page "Windows", and turn off "Open folders with this app".
2. To keep your settings, press **Export** on the same page and save the file.
3. Uninstall Foldlark. With the zip, type `foldlark --remove-from-path` if you added the command, and delete its
   folder.
4. Install Undofold, and press **Import** in its Settings, page "Windows".

### Measured

The speed beside File Explorer is measured now, with [tools/bench](tools/bench/README.md#what-we-measured): medians of
11 runs on one PC (Intel Core Ultra 9 285H, 31 GB of memory, NVMe drive, Windows 11 26H2), with version 0.1.0, both
programs already running, until the picture stands still.

| | Undofold | File Explorer |
|---|---|---|
| Open a folder with 20 files | 0.37 s | 0.73 s |
| Open a folder with 10,000 files | 0.37 s | 0.73 s |
| Open a folder with 100,000 files | 0.39 s | 0.95 s |
| Find one name among 10,000 files | 0.14 s | 1.42 s |
| Memory with one window, reserved in all | 340 MB | 125 MB |

- The search is not the same work. Undofold looks in its own list of names, which it made before. File Explorer
  looks in the folder.
- Undofold needs more memory, because the list of all file names stays in memory.
- Started from nothing, the app shows the first picture of its window after 144 ms (median of 46 starts). An open
  window at rest uses 0.1 % of one processor core.
- Inside the program, finding "report" among 5,000,000 made-up names takes 8 ms, and sorting 100,000 files by name
  takes 24 ms.

### Tried

- Sending files to one Android phone with Quick Share works.
- Not tried yet: receiving from a phone, sharing with many phones, and work as administrator on many PCs.

## 0.1.0 (beta, 2026-12-28)

The first version, as a beta for trying it out, under the name Foldlark. Everything below is in it, but expect
mistakes, and keep a backup of important files. [Good to know](#good-to-know) says what else to know about this
beta.

### Added

#### The window and getting around

- **Folders as layers.** The open folder is a sheet, and the folders above it lie behind it, so the way back is in
  sight. Scrolling over the sheets behind slides them apart and shows their folders.
- **Tabs and two sides.** Tabs can be pinned, duplicated and dragged between windows. A tab can show up to four
  folders beside and below each other, with keys to copy and move between them.
- **Workspaces.** Sets of tabs with a name, which Ctrl+K switches between. Each one remembers how you left it.
- **Everything comes back.** The next start opens your windows and tabs as they were, and Ctrl+Shift+T opens closed
  tabs again.
- **An address bar that helps.** It offers folders, names such as %APPDATA% and shell:Startup, network and Linux paths,
  and opens a terminal when you type its name. Ctrl+G finds a visited folder by pieces of its name.
- **Quick ways around.** Right-click Back for a list of places, Ctrl+U swaps the two sides, the icon of the open
  folder can be dragged, and a new folder named `a\b\c` makes all three.
- **Home** shows the files, folders and apps you may need next, and says why. Anything can be hidden from it for
  good.
- **Pins and drives in the sidebar,** with free space. Pins can be in groups, and Alt+1 to Alt+9 open them. The icon
  on the taskbar lists pins and recent folders, and shows how far a copy is.
- **A folder tree in the sidebar,** if you unfold it. It follows the open folder.
- **Five views:** list, icons, only names, tiles and columns. Sorted by name, date, type or size, in groups, with a
  filter that takes words, wildcards and regular expressions. A folder in the list unfolds in place, and "Everything
  below" shows a folder with all that is under it as one list.
- **Each folder remembers its view,** and a view can count for all folders below or for all folders with the same
  kind of files.
- **Columns you choose:** every detail that Windows knows, such as artist or date taken. The Size column also shows
  the size of folders.
- **Touchpad and touch screen.** The list follows two fingers exactly, and pinching makes icons and pictures larger
  or smaller. With fingers on the screen, rows and buttons grow, and a bar holds what is done most.
- **A pen** shows what is in a file when it rests above it, and its button opens the menu.

#### Working with files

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
- **Edit many names as text**, one name on each line.
- **Select by name, type or date**, and a **shelf** that collects files from many folders.
- **Checksums** in SHA-256, BLAKE3 and MD5: make them, compare one from a web page, save a list and check with it.
- **Change many pictures at once:** size, direction, file type, or without private details.
- **Rules that sort files** of a folder, when you ask or as they arrive, after a trial that shows what would happen.
- **Split large files** into parts and join them again, with a checksum that tells whether all is right.
- **Your own commands** in the menu and in Ctrl+K, and the list of files as text, CSV or JSON, or printed.
- **Recycle Bin** with restore, delete for good and empty.
- **Properties** of one or many files, with title, artist, stars and other details to change and undo.
- **Folders in colours,** or with an icon of your choice. Shortcuts and libraries are edited in the same window.
- **Burn to disc** in Send to, with the disc burner of Windows, when a disc is in the drive.

#### Finding and organising

- **Search by name on every drive while you type,** with Ctrl+K. The same box finds apps, pages of Windows Settings
  and every command of the app. The list of names is made and kept on your PC, and can be turned off.
- **Search inside files,** also in PDF and Office documents, and filters for kind, size, date, tag and details such
  as artist or camera. A search can be saved, and its results open like a folder.
- **Tags, collections and notes** for files and folders. They follow an item that is moved or renamed and are not
  written into your files.
- **Find duplicates, compare and sync.** Files with the same content in a folder, two folders or two files side by
  side, and a sync of two folders that shows its plan first.
- **What changed and Where the space went.** The files that were added, renamed or deleted on your drives, and a map
  of what fills a drive, with a clean-up that asks before it deletes.
- **Photos** of all your picture folders by day, and an import from cameras, memory cards and phones that skips what is
  here already.

#### Looking inside

- **Preview with Space** for pictures, text of any size, Markdown, tables, JSON, PDF, fonts, icons, 3D models,
  sound and video, and a details panel beside the files. Risky kinds are opened by a program without rights.
- **More looks at a file:** its bytes, its details, all that a folder holds, and the text in a picture to copy.
- **Archives open like folders:** zip, 7z, rar, tar, zst, xz, cab and iso. Extract, make and test them, with
  passwords for zip files, and change zip, 7z and tar files in place.
- **Hidden parts.** Hidden data and other names of a file, where a link leads, and checksums, also as a column.

#### Other places

- **Cloud folders** of OneDrive, Dropbox, iCloud and others. A sign says where each file is, with "Keep on this PC"
  and "Free up space". Nothing is downloaded by accident, and a download of 100 MB or more asks first.
- **This PC, Network and Libraries** as pages of the app. Connect a network drive, unlock a BitLocker drive, show a
  disc image as a drive, eject a drive, and reach the tools of Windows for a drive.
- **Folders on servers,** beside your own: SFTP, FTP, WebDAV and S3, with copying in both directions that goes on after
  a lost connection. Windows keeps the passwords, and a server that is not the one it was stops with a warning.
- **Linux systems on this PC** in the sidebar, with the rights and the owner of their files.
- **Share with devices nearby,** with nothing to install there: Android phones through Quick Share, any phone
  through a QR code and its browser, and Windows PCs through the sharing of Windows. Receiving asks first.
- **Git.** The head shows the branch, and marks show what is new, changed, ready for the next commit or in conflict.
  Ignored files are pale, and the search can leave them out. Git itself is not needed, and a strange repository cannot
  start anything.
- **Health of drives** in their properties, in plain words, where the drive reports it.

#### Safety and privacy

- **Safe files.** Where a download came from, with Unblock, and a check for viruses with Microsoft Defender. Who can
  use a file, who signed a program, and a warning before names that pretend to be another kind of file.
- **Older versions.** Look at copies that Windows kept, and restore them next to the current file.
- **Private window.** Remembers nothing after it closes.
- **A list of connections.** Settings shows every connection the app or a plugin makes. It stays on your PC and can be
  cleared.
- **Diagnostics.** What went wrong is kept on your PC, and you see the report before you save it.
- **Updates that are signed.** The app looks for them only if you want, and installs one only after you press the
  button, never while files are being copied. The zip version shows where to download the new one.

#### Together with Windows and other programs

- **In place of File Explorer, if you want.** Off at first. Folders, drives and Win+E then open here. One switch, a
  script, or removing the app gives them back exactly as they were.
- **Menus, icons and previews of your other programs,** such as Office. They run in a program of their own, so one
  that crashes or hangs is left out and the app goes on. The right-click menus are short, with the rest in "More" and
  "Other apps", and can be changed to your taste.
- **Recent folders in Open and Save windows** of other apps, if you turn that on.
- **Keys that work from every app** show or hide Foldlark, if you choose some.
- **Ready in the background.** After the last window closes, the app stays in memory without drawing, so that the
  next window opens at once. This can be turned off.
- **The command `foldlark`** opens and controls the app from a terminal. The installer asks whether to add
  it. With the zip, type `.\foldlark --add-to-path` once in its folder.
- **Terminal in the open folder,** also as administrator.
- **Terminal below the files.** Ctrl+J shows PowerShell in the window. It goes along with the folder on screen, but
  never while something runs in it.
- **Runs from a folder.** With a folder `Foldlark data` beside the program, everything stays in there and Windows is
  not changed.
- **An installer for one user that needs no administrator rights, and a zip that needs no installation.** With the
  zip, unpack the whole folder and start `Foldlark.exe`.

#### Make it yours

- **Light and dark,** six accent colours, and settings for size, movement and see-through.
- **Themes of your own,** made in the app or from a file, and shared as a file. Contrast themes and the text size of
  Windows are followed.
- **German,** beside English.
- **Keyboard and screen readers.** Actions have shortcuts or are in the Ctrl+K box, and controls have names for
  screen readers. F1 shows the most important keys.
- **Shortcuts, toolbar and Home** as you like them. The shortcuts of other file managers can be taken over.
- **Settings that move with you,** in a file or in a folder that your PCs share. What you had set in File Explorer can
  be brought over.
- **Add-ons** from a zip file add rows to the right-click menu, columns and previews. Each runs shut in, without the
  network and without your other files, and is switched off when it keeps failing.
- **Your own PowerShell scripts** in the right-click menu.

### Good to know

**About this beta**

- Its [release page](https://github.com/GtechGovind/undofold/releases/tag/v0.1.0) has three files:
  `Foldlark-0.1.0-x64-setup.exe`, `Foldlark-0.1.0-x64.zip` and `SHA256SUMS.txt`.
- The files have no Windows certificate yet, so Windows may warn before the first start. Compare the checksum first,
  as [SECURITY.md](SECURITY.md#check-what-you-downloaded) shows. GitHub built the files from the tag `v0.1.0`, and
  tried installing, updating and uninstalling on its own machine, so `gh attestation verify` works for them too.
- The app does not find this beta when it looks for a newer version, and does not offer it. Later versions will
  have a higher number.
- Sharing, touch, work as administrator, and drives and discs are new and were tried on few devices. Not tried
  yet: sharing with many phones, work as administrator on many PCs, and the speed beside File Explorer. The
  [user guide](docs/user-guide.md#new-and-little-tried) says where to report what you find.

**About the app**

- Only for Windows 10 and 11, on PCs with an Intel or AMD processor.
- The app sends nothing by itself and has no account. It looks for a new version only when you ask, or once a day if
  you turn that on. [docs/privacy.md](docs/privacy.md) lists what it stores.
- The desktop, the taskbar and the Control Panel stay with File Explorer. Phones and cameras do not open like a
  folder yet.
- [docs/user-guide.md](docs/user-guide.md) describes everything in this version. Its last part lists the
  [known limits](docs/user-guide.md#known-limits) and the known mistakes.
