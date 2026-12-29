# Privacy

Undofold has no account and no telemetry, and it sends no crash reports. It sends nothing to the project or to
anybody else. It looks for a new version only when you press the button for that, or once a day if you turn that on.
Everything it remembers is in files on your PC, in your own Windows account, and this page lists all of them and how
to remove them.

The statements here name the code they come from, so that they can be checked.

| Question | Short answer | More |
|---|---|---|
| Does it send anything? | No. It connects only for what you ask, and Settings lists every connection. | [Nothing is sent](#nothing-is-sent) |
| What does it remember? | Settings, tabs, the undo history, what Home shows, tags, and a list of file names for search. | [What is stored](#what-is-stored) |
| Where is that? | Normally in `%LOCALAPPDATA%\Undofold`, in your own Windows account. | [What is stored](#what-is-stored) |
| Can a log hold a file name? | No. A line holds only numbers and words from the source code. | [Logs](#logs) |
| What does it change in Windows? | Only things in your own account, and most of them only when you turn a setting on. | [What is changed in Windows](#what-is-changed-in-windows) |
| How do I remove all of it? | With the uninstaller, or by hand in four steps. | [Remove everything](#remove-everything) |

## Nothing is sent

The app connects to nothing by itself. Three programs of ours can open a connection, each only for what you ask:

| Program | Connects to | When |
|---|---|---|
| `undofold-remote.exe` | A server that you added | When you open it |
| `undofold-sharing.exe` | Devices near you, in your own network | While you share |
| `undofold-updater.exe` | The releases page on GitHub | When you look for a new version |

The window library (GPUI) defines an interface for an HTTP client, and the app does not supply one.

- The page "Network" of Settings lists every connection of these three: when, with which computer, what for, and how
  much went each way. A test fails when code opens a connection in one of the usual ways without adding its line
  (`tests/structure.rs`). The list stays on this PC, and **Clear list** there removes it from the disk. Git and
  Windows itself are other programs. What they connect to is not in the list. A private window has a list of its
  own, which goes with it.
- With "Recent folders in Open and Save windows" on, a small program of ours hears from Windows which window is in
  front. It looks only at Open and Save windows, and it reads no keys and no files. It is off at first.
- The app looks for a new version only when you press the button in Settings, page "Windows", or turn on "Look for a
  newer version once a day" there. It is off at first. A separate program (`plugins/updater`) then reads a small file
  from the releases page on GitHub. It gives its name, "Undofold", but does not say which version you have, and sends
  no cookie. GitHub sees your IP address, as for every page you open. Nothing is downloaded or installed until you
  press the button for it, and only a file that the owner of the project signed is installed
  (`backend/engine/src/updates.rs`).
- Logs stay on the PC and cannot hold file names. See [Logs](#logs).

### Sharing with devices nearby

Sharing stays in your own network and never uses the internet (`plugins/sharing`). While the Share panel is open:

- The PC can be found. It answers on one port of its address in the local network, announces its name there, and,
  when Bluetooth is on, sends a short Bluetooth signal that holds only random numbers. It also looks for phones and
  for Windows PCs nearby.
- With "Always receive" on, which is off at first, the same is true whenever a window of Undofold is open.
- A QR code opens a small web page on the PC for one phone, for ten minutes. Its address has a long secret. The page
  is not encrypted, so somebody who can listen to the Wi-Fi could read the files. The panel says so. Quick Share is
  encrypted between the two devices.
- Nothing is saved before you accept. You see who sends, what and how much. Received files go to Downloads. The
  one exception is a remembered PC for which you turned on "Save its files without asking".
- **Remembered devices.** Two PCs with Undofold can remember each other, when you press **Remember** on both after
  a transfer. Each then keeps the same key, which was made in that connection and never left the two PCs. Windows
  keeps the key in its Credential Manager, as `Undofold:nearby://` and a number. `settings.json` keeps that number,
  the name the other PC had, and the switch. At most 24 are kept, and the oldest goes first. Settings that your
  PCs share do not carry them. Phones cannot be remembered. A private window and a copy that
  runs from a folder remember nobody.
- **What others in the network see of that.** A PC with Undofold adds a short text to its announcement. It always
  has the same length: 24 places, one for each remembered PC and random numbers in the rest. It is made anew each
  time the PC becomes visible or its network changes, and stays the same in between. A remembered PC finds its
  place in it with the key. Everybody else in the network can see from the text that this PC runs Undofold, beside
  its name, but not whom it remembered, nor how many. Somebody could copy an announcement and so stand in the
  list as "Remembered device". Before anything is sent to it, and before its files are saved without asking, the
  other side must prove inside the encrypted connection that it has the key. That proof counts for one connection
  only.
- **After a lost connection** between two PCs with Undofold, the unfinished file stays in Downloads under a name that
  ends with `.part`, so that it can go on. `sharing.json` in the app's folder notes where it is. See [What is
  stored](#what-is-stored). A private window and a copy that runs from a folder keep neither of them. The sending PC
  names each file by a number made from its path, size and date with a key of its own. The other PC cannot read the
  path from it.
- Sending to a Windows PC is done by Windows' own sharing, under its rules.
- The firewall of Windows is never changed.

### Through Windows

What uses the network through Windows, and only for places you use:

- **Network folders and drives.** Opening one, copying to one, or typing a path such as `\\server\share` makes
  Windows talk to that server.
- **Servers you added** (SFTP, FTP, WebDAV and S3). The server gets your user name, the password or a signature made
  with your key, and what you do there. FTP, and "Without encryption", let everybody on the way read this, and the
  app says so. Every other connection is encrypted, and the server has to prove who it is first
  (`plugins/remote`).
- **Pins and Home.** To show whether a pinned or recently used item on a network place still exists, the app asks
  that place. It waits at most a third of a second for the answer (`backend/system/src/apps/recent.rs`).
- **The page "Network".** To list the PCs around you and what they share, the app asks Windows, which asks those
  PCs. Signing in to one, and giving a network folder a drive letter, is done by Windows too.
- **Windows Search.** With "Windows Search first", the words you type go to the search of Windows on this PC.
- **Other programs.** A file opened with its app, a terminal, or a page of Windows Settings is run by that program,
  under its own rules.

Files that are only online, such as OneDrive files that are not on the PC, are not read for previews, thumbnails or
comparisons, because reading would download them (`backend/system/src/media/file.rs`,
`backend/engine/src/operations/look.rs`). Opening or copying such a file downloads it, as in File Explorer.

In a Git repository, `undofold-git.exe` reads Git's own files and compares your files with the last commit. It runs no
other program, uses no network and stores nothing (`plugins/git`).

Add-ons that you install get the names or the content of files only when you agreed to that, and only of files they are
asked about. They run without access to the network, so they can send nothing (`plugins/api/src/locked.rs`). An add-on
can still find out three things: the path behind a file that it was given, the path of its own program, which has
your Windows user name in it, and what Windows lets every app container read, such as its own system files. What an
add-on answers is shown or saved on this PC only. [add-ons.md](add-ons.md#what-an-add-on-can-still-learn) has more
about this. Your own scripts can do everything you can do.

Menus, icons and previews of your other programs are run by `undofold-shell-host.exe`. Those programs work under
their own rules, as they do in File Explorer.

An SVG drawing is shown without loading anything it links to. Links to other files or computers are removed before
it is drawn (`backend/engine/src/media/preview.rs`).

## What is stored

Everything is in one folder: `%LOCALAPPDATA%\Undofold`. This is inside your user profile. Other users of the PC
cannot read it unless they are administrators. Nothing in it is encrypted by the app.

A copy that [runs from a folder](user-guide.md#run-it-from-a-folder) uses `Undofold data` beside the program instead.
Only when that folder is read-only, it works on a copy in the temporary folder, which it removes when it ends. After a
crash the copy stays until the next start from a read-only folder.

| File or folder | What it holds | Limit |
|---|---|---|
| `settings.json` | Your settings, the folders that have a rule for their view, the size and place of the last window, the order of the sidebar sections, your servers: name, address, port, user name, first folder, place of the key file, and the key that proves who the server is, and the PCs you remembered for sharing: name and a number. Never a password or a key for sharing. Readable text. | One small file |
| `session.json` | The open windows and tabs, with the folders of their way back and the names of selected files, and the last closed tabs. Readable text. | One small file |
| `workspaces.json` | The same for the workspaces you made, with their names. Not there without one. | One small file |
| `connections.jsonl`, `connections.1.jsonl` | The list of connections, with the names or addresses of the other computers. Not there while nothing has connected. | 4 MB, oldest removed first |
| `app.db` | The undo history, what Home remembers, how you left each folder, your pins and "never suggest" rules, tags, collections, notes, saved searches, and what Sync folders saw last. See below. | The newest 1,000 changes of the undo history |
| `text-index\*` | Only with "Find text inside files at once" on: for the folders you added, the names of the files, which groups of letters each file holds, and the text of documents. | Grows with these folders |
| `index\*.names` | One file per drive with the name, size, date and folder of every file on it, and the last 10,000 changes: what was added, renamed or deleted, and when. No file contents. | Grows with the number of files |
| `folder-icons\*.ico` | Icons for folders that you gave a colour. No names. | One small file per colour |
| `thumbnails\*.thumb` | Small copies of your pictures, about 256 pixels on the longest side. The file names are numbers, not the names of your pictures. | 256 MB, oldest removed first |
| `logs\crash-*.txt` | One for each time the app crashed: the version, the place in our source code and a message without any names. See [Logs](#logs). | The newest 5 |
| `addons\*` | The add-ons that you installed. Files that one made wait in `addons\work` until you decide, for a day at most after that. | 64 MB for each add-on |
| `scripts\*` | The scripts that you put there. | Yours |
| `opened\*` | Copies of files that you opened or previewed on a server. | Emptied with the first file after the next start |
| `archives\*` | Copies of files that you opened, previewed or dragged out of an archive, and notes about archive work that was cut off. The copies are not encrypted, also when the archive has a password. | Copies older than a day are removed at the next start. Those from an archive with a password go when the last window closes, or at the next start when another app still uses them |
| `sharing.json` | There after the first time you send to a phone with Quick Share or to a PC with Undofold. A random key that names the files this PC sends. For a transfer from a PC with Undofold that was cut off: the full path of each file that arrived in Downloads, whole or as `.part`, its size, when, and the number the sender gave it. Readable text. | An entry goes when the transfer is finished or cancelled, or after 7 days, at the next time sharing starts. The newest 5,000 are kept. A `.part` file that goes with its entry is deleted, unless it was changed |
| `running\*` | An empty file for each copy of the app that runs, so that two of them never take each other's work for their own. | Gone when the app ends |
| `updates\*` | The newest version that was found, and a setup file that you downloaded. | A few small files and one setup |
| `logs\*.log` | What the app and each of its programs did and how long it took, without names. See [Logs](#logs). | 5 files of 10 MB for each program |

When you share the settings of several PCs through a folder of yours, that folder has `undofold-settings.json`, and
sometimes copies such as `undofold-settings-copy-1.json`. `settings-shared.json` in the app's folder remembers what
this PC saw last. The PCs have made-up names in these files. `themes` in the app's folder holds your own theme files.

Beside these there can be short-lived or rescue files:

| File | When it is there |
|---|---|
| `settings.json.new`, `session.json.new`, `workspaces.json.new` | While that file is saved |
| `session.opening` | While tabs are brought back |
| `workspaces.json.damaged-1` | When that file could not be read |
| `settings.json.broken-1` | When a hand-edited file could not be read |
| `app.db-wal`, `app.db-shm` | From the database |
| `app.db.damaged-1` | When the database was damaged and replaced |

The terminal in the window is PowerShell. As in a window of its own, it keeps the commands you type in its history
file, in `%APPDATA%\Microsoft\Windows\PowerShell\PSReadLine`. What Undofold types there to change the folder is left
out, and a copy that runs from a folder and a private window keep no history at all. What the terminal shows is kept
only in memory.

**A private window** uses none of these. It reads your settings, keeps its database only in memory, and keeps
everything else in a folder in your temporary folder, which is deleted when it closes, or after a crash at the next
start of the app (`backend/engine/src/private.rs`). Only icons for folders that you give a colour go to
`folder-icons`, because the folder needs them later. Windows and other programs still remember what they did: an app
may list a file that you opened with it.

### The database

`app.db` is an SQLite file. Its tables are defined in `backend/core/src/store/upgrades.rs`.

- **Undo history** (`operations`, `steps`). For every copy, move, rename, new item and delete: the full paths before
  and after, the kind of step, when it started, and the size and date of the item that was made. Undo needs these
  paths. The newest 1,000 changes are kept. **Clear** in the undo history removes them all.
- **What you opened** (`home_uses`). The path of each file and folder you opened in Undofold, when, and whether it
  was edited afterwards. Entries older than 90 days are removed.
- **How you left each folder** (`folder_views`). The path of each folder whose view you changed, with its order,
  groups, view and column widths. The newest 5,000 are kept. **Forget this view** removes one, and with the setting
  "Remember the view of each folder" off nothing is added.
- **A copy of Windows' recent items** (`home_uses`, `home_apps`). Home reads the list of recently used files that
  Windows keeps, and when apps were last started, and stores a copy so that the page appears at once. The copy is
  replaced each time Home asks Windows again. The app only reads these lists of Windows. It never changes them. When
  you turned them off in Windows, they are empty for Undofold too.
- **The taskbar.** Windows keeps the list of the app's taskbar icon in its own file: your pinned folders and the last
  ten folders you opened. Turning off "Recent files" on Home leaves the recent folders out.
- **Dates of photos** (`photo_dates`). The path, size and date of the photos in the folders that Photos shows, so that
  each one is read only once. Photos that are gone are removed from it.
- **Pins** (`home_pins`) and **"never suggest" rules** (`home_never`): the paths, file types and apps you chose.
- **Tags, collections, notes and saved searches** (`lists`, `marked`, `listed`). The names of your tags and
  collections, the words and the folder of a saved search, and for each marked item its path, the number that
  Windows gives the file, and your note. Nothing is written into your files. A private window uses these too, so
  that a tag you set there is not lost.
- **Sync folders** (`syncs`, `synced`). The two folders of each pair, and the path, size and date of every file as
  it was after the last sync. Undoing a sync, or **Start anew**, removes it.

### Passwords of servers

Windows keeps them in its Credential Manager, under names that start with `Undofold:`. Only your Windows account can
read them. Removing a server removes its password. Without "Remember the password", Windows forgets it when you sign
out. A copy that runs from a folder never asks, and always has them forgotten then. A password that you type in a
private window is forgotten when that window closes. The app never writes a password into a file, a log or a command
line.

### Keys of remembered devices

Each PC that you remembered for sharing has one entry there too, under a name that starts with
`Undofold:nearby://`. It holds the key that the two PCs have in common. Windows keeps it until you forget the PC in
Settings, page "Network", or until a newer one takes its place. Whoever has this key counts as that PC, so the app
never writes it into a file or a log.

### The list of file names

For search, the app keeps the names of all files on your internal and USB drives in memory and saves them in
`index`. The list holds names, sizes, dates and folders, and for the page "What changed" the names of the last 10,000
files on each drive that were added, renamed or deleted. It never reads what is in a file. It includes files in
folders that only you can open. Network drives are not included.

You can leave out drives, or turn the list off, in Settings on the page "Search". Turned off, the list is removed
from memory, and **Delete** on the same page removes the saved files.

### Text inside files

Looking inside files reads them at that moment and keeps nothing. Only when you turn on "Find text inside files at
once" and add folders does a program of ours (`plugins/text-index`) keep a list for them in `text-index`. It never
reads a file that is only online. **Turn off and delete** on the page "Search" removes the list.

### Kept only in memory

- New downloads on Home: names, sizes and the website that the browser noted in the file's `Zone.Identifier`. Only the
  name of the website is shown, and nothing of it is saved (`backend/system/src/security/origin.rs`).
- Your last three searches in the search box, until the window closes. Search words are not written to the disk or
  the log.
- The clipboard holds what you copy: files, or a path as text. Other programs can read the clipboard, as always in
  Windows.
- When you open the box for typing a path, the app looks once whether the text on the clipboard is a path on this PC,
  to offer it. Any other text is not looked at further. Nothing of it is kept, logged or sent.

## Logs

The log says what the app did, how long it took and how many items were involved:

```json
{"time":"2026-12-27T14:02:11.052Z","level":"info","event":"folder.open.done","job":38482906972161,"ms":27,"count":318}
```

A log line can hold only numbers and words that are fixed in the source code. There is no field that could take a
file name, a path, a search word, file contents or a device name (`backend/core/src/logs/mod.rs`). Failures are
written as short fixed codes, such as `access_denied`.

A crash report names a place in the source code. A message that was put together while the app ran could hold a file
name, so it is left out before the report is written (`backend/core/src/logs/crash.rs`).

Logs and reports are for you, to attach to a bug report if you choose to. Settings, page "Windows", shows them and
saves exactly what it showed. Nothing sends them.

## What is changed in Windows

The app itself never runs as administrator, and everything in this table is in your own account
(`HKEY_CURRENT_USER` and your profile). There is one exception, in the last row.

| What | When | Where |
|---|---|---|
| The program | Installing with the setup file | `%LOCALAPPDATA%\Programs\Undofold`, an entry in "Installed apps", and a Start menu shortcut |
| A copy of the programs | Turning on "Open folders with this app" or "Start with Windows" from the zip version | `%LOCALAPPDATA%\Programs\Undofold` |
| Opening folders | Turning on "Open folders with this app" | `Software\Classes\Directory\shell`, `Software\Classes\Drive\shell`, and the Win+E entry under `Software\Classes\CLSID` |
| The values that were there before | The same | `Software\Undofold\Before` |
| The command `undofold` | Choosing it in the setup, or typing `undofold --add-to-path` | The program folder at the end of `Path` under `Environment`. The uninstaller or `undofold --remove-from-path` takes it out. |
| Start with Windows | Turning it on | One value, `Undofold`, under `Software\Microsoft\Windows\CurrentVersion\Run` |
| The choice in AutoPlay | Turning on "Offer import when a camera is plugged in" | `UndofoldImport` under `Software\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers` |
| The name of the app for Windows | Running the app | `Software\Classes\AppUserModelId\Undofold`. The uninstaller removes it. |
| A mark for the look of a folder | Giving a folder a colour or an icon | A hidden file `desktop.ini` in that folder, as File Explorer writes it |
| Notes for work as administrator | Only reserved for taking over a folder that belongs to somebody else, which no menu offers in this version | `Program Files\Undofold\rights`, written by the small program that Windows started as administrator after your yes |

"As administrator" and "Terminal as administrator" make Windows ask for your permission. The yes is for that one
job. Nothing with administrator rights stays behind.

A copy that runs from a folder writes none of this.

Turning a setting off removes what it wrote and puts back what was there before
(`backend/system/src/shell/takeover.rs`, `backend/system/src/shell/program.rs`).

## Running in the background

With "Keep ready in the background" on, which is the default, the app stays in memory after its last window closes.
In that state it draws nothing and sends nothing. It finishes running copies, and it keeps the list of file names up
to date when files change. "Quit completely" in Settings, page "Windows", ends it. With the setting off, it ends
with its last window.

## Remove everything

**With the uninstaller.** The zip version has none, so use the steps by hand below. With an installed app, remove
Undofold in "Installed apps". The uninstaller gives folders back to File Explorer, removes the start with Windows,
ends running copies and removes the program. Then it asks whether to remove your
settings, the undo history, the list of file names, your tags, notes, collections, workspaces, scripts and add-ons.
Answer **Yes** to delete all of `%LOCALAPPDATA%\Undofold`. Passwords of servers stay in Windows until you remove the
server in Undofold first, or the entry in Credential Manager. The same is true for the keys of remembered devices:
forget each PC in Settings, page "Network", first. Unfinished files of sharing, with names that end with `.part`,
stay in Downloads.

**By hand,** for the zip version or to be sure:

1. In Settings, turn off "Open folders with this app" (page "Windows") and "Start with Windows" (page "Start and
   Home"). Or run `Undofold.exe --give-back`.
2. Choose "Quit completely". If you typed `undofold --add-to-path`, type `undofold --remove-from-path`.
3. Delete the folder `%LOCALAPPDATA%\Undofold`.
4. Delete the folder `%LOCALAPPDATA%\Programs\Undofold`, if it exists, and the folder you unpacked.

**What version 0.1.0 left.** It was called Foldlark, and Undofold does not read or remove its files. Its uninstaller
asks the same question. By hand, the steps above are the same with the old name: `%LOCALAPPDATA%\Foldlark`,
`%LOCALAPPDATA%\Programs\Foldlark`, and entries in Credential Manager that start with `Foldlark:`.

**Only a part:**

| To remove | Do this |
|---|---|
| The list of file names | Settings, page "Search": turn off "Find files by name at once", then **Delete** |
| Thumbnails | Close the app and delete `%LOCALAPPDATA%\Undofold\thumbnails` |
| The undo history, Home's memory, pins and rules | Close the app and delete `app.db`, `app.db-wal` and `app.db-shm` |
| Servers and their passwords | Right-click the server in the sidebar and choose "Remove from the list". Do this before you remove the app, or remove the entries `Undofold:...` in the Credential Manager of Windows |
| Remembered devices and their keys | Settings, page "Network": the bin beside each PC. Do this before you remove the app, or remove the entries `Undofold:nearby://...` in the Credential Manager of Windows |
| Unfinished files of sharing | Delete the files in Downloads whose names end with `.part`. Close the app and delete `sharing.json` |
| Copies of files from servers | Close the app and delete `%LOCALAPPDATA%\Undofold\opened` |
| Logs | Close the app and delete `%LOCALAPPDATA%\Undofold\logs` |
| The list for text inside files | Settings, page "Search": **Turn off and delete** |
| The undo history alone | "Undo history" in the search box, then **Clear** |
| Tags, collections and notes | Remove each in its right-click menu, or delete `app.db` as above |
| One thing from Home | Right-click it on Home and choose a "Never suggest" rule |

The app makes a missing file again when it next needs it. Your own files are never part of any of this.

## Accounts and third parties

The app has no accounts and collects no personal data, so there is nothing to share, sell or hand over. The project
receives only what you choose to write in an issue or a pull request on GitHub.

## Changes to this page

This page describes version 0.1.3. A version that stores something new, or that can send anything, must say so here
and in the [changelog](../CHANGELOG.md) before it is released.
