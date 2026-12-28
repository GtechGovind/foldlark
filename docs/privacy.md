# Privacy

Foldlark has no account, no telemetry, no crash reports and no update check. It sends nothing to the project or to
anybody else. Everything it remembers is in files on your PC, in your own Windows account, and this page lists all of
them and how to remove them.

The statements here name the code they come from, so that they can be checked.

## Nothing is sent

- The app's own code opens no network connection. It contains no HTTP client and no socket. The window library
  (GPUI) defines an interface for an HTTP client, and the app does not supply one.
- If a part of the app ever connects, it must add a line to the list on the page "Network" of Settings: when, with
  which computer, what for, and how much went each way. A test fails when code connects without that
  (`tests/structure.rs`). The list stays on this PC, and **Clear list** there removes it from the disk.
- The app does not look for new versions. You get a new version from the releases page.
- Logs stay on the PC and cannot hold file names. See [Logs](#logs).

What does use the network, through Windows file sharing and only for places you use:

- **Network folders and drives.** Opening one, copying to one, or typing a path such as `\\server\share` makes
  Windows talk to that server.
- **Pins and Home.** To show whether a pinned or recently used item on a network place still exists, the app asks
  that place. It waits at most a third of a second for the answer (`backend/system/src/apps/recent.rs`).
- **Other programs.** A file opened with its app, a terminal, or a page of Windows Settings is run by that program,
  under its own rules.

Files that are only online, such as OneDrive files that are not on the PC, are not read for previews, thumbnails or
comparisons, because reading would download them (`backend/system/src/media/file.rs`,
`backend/engine/src/operations/look.rs`). Opening or copying such a file downloads it, as in File Explorer.

An SVG drawing is shown without loading anything it links to. Links to other files or computers are removed before
it is drawn (`backend/engine/src/media/preview.rs`).

## What is stored

Everything is in one folder: `%LOCALAPPDATA%\Foldlark`. This is inside your user profile. Other users of the PC
cannot read it unless they are administrators. Nothing in it is encrypted by the app.

A copy that [runs from a folder](user-guide.md#run-it-from-a-folder) uses `Foldlark data` beside the program instead.
Only when that folder is read-only, it works on a copy in the temporary folder, which it removes when it ends. After a
crash the copy stays until the next start from a read-only folder.

| File or folder | What it holds | Limit |
|---|---|---|
| `settings.json` | Your settings, the size and place of the last window, and the order of the sidebar sections. Readable text. | One small file |
| `session.json` | The open windows and tabs, with the folders of their way back and the names of selected files, and the last closed tabs. Readable text. | One small file |
| `workspaces.json` | The same for the workspaces you made, with their names. Not there without one. | One small file |
| `connections.jsonl`, `connections.1.jsonl` | The list of connections, with the names or addresses of the other computers. Not there while nothing has connected. | 4 MB, oldest removed first |
| `app.db` | The undo history, what Home remembers, your pins and your "never suggest" rules. See below. | Grows with the undo history |
| `index\*.names` | One file per drive with the name, size, date and folder of every file on it. No file contents. | Grows with the number of files |
| `thumbnails\*.thumb` | Small copies of your pictures, about 256 pixels on the longest side. The file names are numbers, not the names of your pictures. | 256 MB, oldest removed first |
| `logs\app.log` | What the app did and how long it took, without names. See [Logs](#logs). | 5 files of 10 MB |

Beside these there can be short-lived or rescue files: `settings.json.new` and `session.json.new` while saving,
`session.opening` while tabs are brought back, `workspaces.json.new` while saving, `workspaces.damaged.json` when
that file could not be read, `settings.json.broken-1`
when a hand-edited file could not be read, `app.db-wal` and `app.db-shm` from the database, and `app.db.damaged-1`
when the database was damaged and replaced.

The terminal in the window is PowerShell. As in a window of its own, it keeps the commands you type in its history file,
`%APPDATA%\Microsoft\Windows\PowerShell\PSReadLine`. What Foldlark types there to change the folder is left out, and a
copy that runs from a folder keeps no history at all. What the terminal shows is kept only in memory.

### The database

`app.db` is an SQLite file. Its tables are defined in `backend/core/src/store/upgrades.rs`.

- **Undo history** (`operations`, `steps`). For every copy, move, rename, new item and delete: the full paths before
  and after, the kind of step, when it started, and the size and date of the item that was made. Undo needs these
  paths. This version never trims the history.
- **What you opened** (`home_uses`). The path of each file and folder you opened in Foldlark, when, and whether it
  was edited afterwards. Entries older than 90 days are removed.
- **A copy of Windows' recent items** (`home_uses`, `home_apps`). Home reads the list of recently used files that
  Windows keeps, and when apps were last started, and stores a copy so that the page appears at once. The copy is
  replaced each time Home asks Windows again. The app only reads these lists of Windows. It never changes them. When
  you turned them off in Windows, they are empty for Foldlark too.
- **Pins** (`home_pins`) and **"never suggest" rules** (`home_never`): the paths, file types and apps you chose.

### The list of file names

For search, the app keeps the names of all files on your internal and USB drives in memory and saves them in
`index`. The list holds names, sizes, dates and folders. It never reads what is in a file. It includes files in
folders that only you can open. Network drives are not included.

You can leave out drives, or turn the list off, in Settings on the page "Search". Turned off, the list is removed
from memory, and **Delete** on the same page removes the saved files.

### Kept only in memory

- Your last three searches in the search box, until the window closes. Search words are not written to the disk or
  the log.
- The clipboard holds what you copy: files, or a path as text. Other programs can read the clipboard, as always in
  Windows.

## Logs

The log says what the app did, how long it took and how many items were involved:

```json
{"time":"2026-12-27T14:02:11.052Z","level":"info","event":"folder.open.done","job":38482906972161,"ms":27,"count":318}
```

A log line can hold only numbers and words that are fixed in the source code. There is no field that could take a
file name, a path, a search word, file contents or a device name (`backend/core/src/logs/mod.rs`). Failures are
written as short fixed codes, such as `access_denied`.

The logs are for you, to attach to a bug report if you choose to. Nothing reads or sends them.

## What is changed in Windows

All of it is in your own account (`HKEY_CURRENT_USER`). The app never asks for administrator rights and never
writes to the system-wide registry.

| What | When | Where |
|---|---|---|
| The program | Installing with the setup file | `%LOCALAPPDATA%\Programs\Foldlark`, an entry in "Installed apps", and a Start menu shortcut |
| A copy of the program | Turning on "Open folders with this app" or "Start with Windows" from the zip version | `%LOCALAPPDATA%\Programs\Foldlark` |
| Opening folders | Turning on "Open folders with this app" | `Software\Classes\Directory\shell`, `Software\Classes\Drive\shell`, and the Win+E entry under `Software\Classes\CLSID` |
| The values that were there before | The same | `Software\Foldlark\Before` |
| Start with Windows | Turning it on | One value, `Foldlark`, under `Software\Microsoft\Windows\CurrentVersion\Run` |
| The name of the app for Windows | The first message of Windows from the app | `Software\Classes\AppUserModelId\Foldlark`. The uninstaller removes it. |

A copy that runs from a folder writes none of this.

Turning a setting off removes what it wrote and puts back what was there before
(`backend/system/src/shell/takeover.rs`, `backend/system/src/shell/program.rs`).

## Running in the background

With "Keep ready in the background" on, which is the default, the app stays in memory after its last window closes.
In that state it draws nothing and sends nothing. It finishes running copies, and it keeps the list of file names up
to date when files change. "Quit completely" in Settings, page "Windows", ends it. With the setting off, it ends
with its last window.

## Remove everything

**With the uninstaller.** Remove Foldlark in "Installed apps". The uninstaller gives folders back to File Explorer,
removes the start with Windows, ends running copies and removes the program. Then it asks whether to remove your
settings, the undo history and the list of file names. Answer **Yes** to delete `%LOCALAPPDATA%\Foldlark`.

**By hand,** for the zip version or to be sure:

1. In Settings, page "Windows", turn off "Open folders with this app" and "Start with Windows". Or run
   `Foldlark.exe --give-back`.
2. Choose "Quit completely".
3. Delete the folder `%LOCALAPPDATA%\Foldlark`.
4. Delete the folder `%LOCALAPPDATA%\Programs\Foldlark`, if it exists, and the folder you unpacked.

**Only a part:**

| To remove | Do this |
|---|---|
| The list of file names | Settings, page "Search": turn off "Find files by name at once", then **Delete** |
| Thumbnails | Close the app and delete `%LOCALAPPDATA%\Foldlark\thumbnails` |
| The undo history, Home's memory, pins and rules | Close the app and delete `app.db`, `app.db-wal` and `app.db-shm` |
| Logs | Close the app and delete `%LOCALAPPDATA%\Foldlark\logs` |
| One thing from Home | Right-click it on Home and choose a "Never suggest" rule |

The app makes a missing file again when it next needs it. Your own files are never part of any of this.

## Accounts and third parties

The app has no accounts and collects no personal data, so there is nothing to share, sell or hand over. The project
receives only what you choose to write in an issue or a pull request on GitHub.

## Changes to this page

This page describes version 0.1.0. A version that stores something new, or that can send anything, must say so here
and in the [changelog](../CHANGELOG.md) before it is released.
