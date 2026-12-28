# Architecture

Foldlark is a file manager for Windows, written in Rust. The window is drawn with [GPUI](https://www.gpui.rs).
This page explains the parts of the program, which part may use which, and how the main jobs work. It describes the
code as it is. Where something is planned but not built, it says so.

Three ideas hold the design together:

- **The window never waits.** The frontend asks the engine, and the answer comes later as events.
- **File work is written down first.** Every step is in the undo journal before it is done.
- **Risky work runs outside.** A plugin is a program of its own, which can crash without the app.

| To learn | Read |
|---|---|
| Which code is where, and who may use whom | [The parts](#the-parts), [Who may use whom](#who-may-use-whom), [Where things go](#where-things-go) |
| How a click becomes rows on the screen | [From a click to an event](#from-a-click-to-an-event) |
| What a plugin is, and which programs exist | [Plugins](#plugins), [The programs](#the-programs) |
| How search finds a name on every drive | [The index](#the-index) |
| Why a file is not lost | [Safety of file operations](#safety-of-file-operations) |
| What is stored, and how the app runs without a window | [Settings and data](#settings-and-data), [Running without a window](#running-without-a-window) |
| How it takes the place of File Explorer | [In place of File Explorer](#in-place-of-file-explorer) |

## The parts

| Folder | Package | What it does |
|---|---|---|
| `frontend` | `frontend` | Draws the window and listens to the user. It never touches a disk, the network or Windows. |
| `backend/engine` | `backend-engine` | The one door to everything behind the window. It takes a request, uses the parts below, and sends events back. |
| `backend/core` | `backend-core` | Rules only: sorting, selection, search words, undo rules, settings, the database, logs. No Windows calls, no drawing. |
| `backend/system` | `backend-system` | Everything that calls Windows: folders, file operations, the shell, drives, pictures, the clipboard. |
| `backend/index` | `backend-index` | The list of all file names in memory, for search on every drive. |
| `plugins/api` | `plugin-api` | The messages between the app and a plugin, and starting and ending plugin programs. |
| `plugins/<name>` | `plugin-<name>` | One extra service each, as a separate program. [The list](#the-programs) is below. |
| `tests` | `app-tests` | Tests of the whole workspace, such as the dependency rules below. |
| `tools` | | Helpers for developers. They are never shipped. |
| `installer` | | The installer, the uninstaller and the release package. |
| `vendor` | | Libraries of others that had to be changed. [Why](../vendor/README.md). |
| `assets` | | Icons and all text the user reads. |

The split has one purpose. Code that decides (`core`) can be tested in seconds without Windows. Code that waits for a
disk or for Windows (`system`, `index`) is out of reach of the frontend, so slow work cannot be called from the thread
that draws by mistake.

## Who may use whom

```mermaid
flowchart TD
    frontend --> engine[backend/engine]
    frontend -. plain types .-> core[backend/core]
    engine --> core
    engine --> system[backend/system]
    engine --> index[backend/index]
    engine --> api[plugins/api]
    system --> core
    index --> core
    index --> system
    api --> core
    api --> system
    plugin[each plugin] --> api
    plugin --> core
    plugin --> system
    plugin --> index
```

| Part | May use | Must never use |
|---|---|---|
| `frontend` | `backend-engine`, `backend-core` | `backend-system`, `backend-index`, any plugin, direct disk, network or Windows calls |
| `backend-engine` | `backend-core`, `backend-system`, `backend-index`, `plugin-api` | `frontend`, any plugin program |
| `backend-core` | none of our packages | the `windows` crates, GPUI |
| `backend-system` | `backend-core` | everything else of ours |
| `backend-index` | `backend-core`, `backend-system` | everything else of ours |
| `plugin-api` | `backend-core`, `backend-system` | everything else of ours |
| each plugin | `plugin-api`, `backend-core`, `backend-system`, `backend-index` | `frontend`, `backend-engine`, another plugin |
| `tests`, `tools` | anything | |

`tests/structure.rs` reads every `Cargo.toml` under `frontend`, `backend` and `plugins` and fails when a package
depends on one it may not use. It also fails when `backend-core` depends on a crate whose name starts with `windows`
or `gpui`, when a view names a colour of its own, when a test is placed in `src`, and when code opens a connection
without adding it to the list of connections. Dependencies that are only for tests (`dev-dependencies`) are free.
When the table and the test disagree, the test is right, and this page must be corrected.

The test checks package dependencies. It cannot see that the frontend avoids `std::fs`. That rule is kept by review.

The frontend uses `backend-core` only for plain types and pure rules, such as `ItemPath`, `Place`, `ActionId` and
`Settings`. All work goes through `backend-engine`.

## From a click to an event

The window's thread does not wait for a disk, the network or a plugin. A method of the engine that needs one of them
returns at once, and the result arrives later. The few direct answers are short calls that Windows only allows on the
calling thread or answers from memory: the clipboard (copy, cut, "is there something to paste") and the start of a
drag out of the window.

```mermaid
sequenceDiagram
    participant U as User
    participant V as View (frontend)
    participant W as MainWindow (frontend)
    participant E as Engine
    participant T as Worker thread
    participant S as backend/system
    U->>V: double-click a folder
    V->>W: Command::Go(place)
    W->>V: show the new place
    V->>E: files.open(place, look)
    E-->>V: Running<FolderEvent>, at once
    E->>T: start a thread
    T->>S: list_folder, watch
    S-->>T: items in batches
    T-->>V: FolderEvent::Rows
    V->>V: keep the rows, cx.notify()
    Note over V: the next frame draws them
    S-->>T: the folder changed
    T-->>V: FolderEvent::Rows
```

The same steps in words:

1. **A key or a click becomes an action.** `backend/core/src/actions/list.rs` is the one list of everything the app
   can do: its name, its shortcut and what it needs, such as a selection. Menus, buttons, keys and the Ctrl+K box all
   read this list. `frontend/src/app/keys.rs` turns a key press into an `ActionId`.
2. **A screen asks the window.** Screens never call each other. Each one gets a `Run` function and sends a `Command`
   (`frontend/src/app/commands.rs`), for example `Command::Action(id)` or `Command::Go(place)`.
   `frontend/src/window/actions.rs` carries it out. An action that cannot run now is not started, and the window says
   why.
3. **The window asks the engine.** `Engine` (`backend/engine/src/lib.rs`) has one field for each area, such as
   `files`, `operations`, `search`, `media`, `home`, `drives`, `remote`, `sharing` and `settings`. A method starts a
   worker thread and returns a `Running<T>` (`backend/engine/src/running.rs`).
4. **The worker sends events.** A `Running<T>` is the receiving end of a channel with room for 64 events. When the
   window is slower than the worker, the worker pauses. It never fills memory.
5. **The view takes the events.** It awaits `running.next()` in a GPUI task, stores what arrived and calls
   `cx.notify()`. Drawing only puts stored data on the screen.
6. **Dropping cancels.** When the view drops its `Running`, the worker is told to stop. Leaving a folder therefore
   ends the reading of that folder with no extra code.

Results arrive in batches. A folder with 100,000 items shows its first rows while the rest is still being read. Items,
order and filter always arrive together in one event, so a row can never point into an older list.

## Plugins

A plugin is a separate program, named `foldlark-<name>.exe`, beside the app's own program file, `Foldlark.exe`. The
app holds one `Plugin` value for each and talks to it through `plugins/api`.

Why separate programs:

- **A crash stays outside.** A plugin that crashes, hangs or sends nonsense is ended. The app goes on and reports
  that the service is not available.
- **Risky input stays outside.** Parsers for archives, documents and network data handle untrusted bytes. In their
  own process they can be given fewer rights than the app.
- **Nobody pays for what they do not use.** A plugin starts with the first question and closes itself after one
  minute without one. The few exceptions are in the table below.
- **Other licences and other needs stay separate.** A service that needs administrator rights or a driver does not
  force them on the app.

How they talk:

- The plugin's standard input and output carry the messages. Only the app holds these two handles, so no other
  program can ask a plugin anything, and no code is needed to check who is asking.
- A message is four bytes of length and then JSON, at most 16 MB. The first message from the plugin carries a
  protocol version. A plugin with another version is refused. Add-ons of other people keep a version of their own.
- Each question has a time limit for silence. A plugin that is silent for too long, crashes or sends an invalid
  message is ended and started again with the next question. After three new starts in a row that also failed, it
  stays off until the app starts again.
- The plugin runs in a Windows job object that is closed with the app. When the app ends or crashes, Windows ends
  its plugins.

The `README.md` in each folder under `plugins` says what that plugin does and what it may touch. A folder without
a `Cargo.toml` holds only a description. [plugins.md](plugins.md) explains how to write a plugin.

### The programs

| Program | What it does | Good to know |
|---|---|---|
| `foldlark-archives` | Looks into archives, extracts, makes, changes and tests them | Uses the archive library of Windows. Never writes over a file. |
| `foldlark-viewer-host` | Shows PDF, fonts, icons, 3D models, sound and video | Locked in an app container without rights. Gets only open files. |
| `foldlark-shell-host` | Runs code of other installed programs: their menu entries, icons and previews | So that such code never runs inside the app |
| `foldlark-git` | Reads the branch and the changes of a Git repository | Reads Git's files itself. Runs nothing. |
| `foldlark-remote` | Folders on servers: SFTP, FTP, WebDAV and S3 | Connects only to servers the user added |
| `foldlark-sharing` | Sends files to devices nearby and receives them | Stays in the local network. With "Always receive" it starts with the first window. |
| `foldlark-text-index` | Looks for text inside files, and keeps the optional list for it | Documents are read in a second process |
| `foldlark-updater` | Fetches the signed note about the newest release, and its setup | The app checks the signature, not this program |
| `foldlark-dialog-helper` | Recent folders in the Open and Save windows of other programs | Runs as long as the app, when the setting is on |
| `foldlark-admin-helper` | Does one job as administrator, then ends | Started through Windows' own question. Talks through a named pipe, not through `plugins/api`'s messages. |
| `foldlark.com` (`plugins/command-line`) | Opens and controls the app from a terminal, as the command `foldlark` | Started by the user. Asks the running app through its pipe. Built as `foldlark-command.exe`, because a build folder cannot hold two programs with one name. |

`plugins/extensions` is the example add-on and the tests for add-ons. `plugins/airdrop` and
`plugins/index-service` hold no program.

### Add-ons and scripts

An add-on is a program of somebody else, installed from a zip file. `backend/engine/src/extensions` starts it with
`Plugin::locked`, in an app container without rights, and hands it only the files it is asked about, already open.
Its answers are checked for size and form before they are shown. [add-ons.md](add-ons.md) is its interface. The
user's own PowerShell scripts run with all rights of the user (`backend/system/src/shell/script.rs`).

### Folders on servers

A folder on a server is a path like every other: `\\.\@Office\docs` is the folder `docs` on the server that the user
calls "Office". Windows cannot have such a path, so none is ever handed to it by mistake: `long_path` in
`backend/system` refuses it. `backend/core/src/navigation` makes these paths and takes them apart.

- `backend/engine/src/remote` keeps the list of servers and asks `foldlark-remote.exe`. Reading a folder, an
  operation or a preview goes there when the path is on a server, so the frontend has one way for all folders.
- Signing in is a talk: `connect` answers with the folder, or with what is missing. That is a password, a yes to the key
  of the server, or a reason why it does not work.
- The password goes from the box to the store of Windows. The plugin reads it there and gets only the name of the entry.

## The index

Search by name works on every drive at once because the app keeps a list of all file names in memory
(`backend/index`).

- **What it holds.** For each file and folder: its name, size, date of the last change, its parent folder, and
  whether it is hidden or only online. For each drive also the last 10,000 changes, for the page "What changed". It
  does not hold or read file contents.
- **How it is stored.** All names lie in one block of bytes, in lower case, with one bit per byte that remembers the
  capitals. Size, date and parent are plain lists side by side. A search is one fast pass over the block.
- **How it is built.** Each drive has its own thread. It loads the saved copy from the last run. Then it catches up
  with the list of changes that Windows keeps for each fixed NTFS or ReFS drive, which every user may read. The
  whole drive is read folder by folder only the first time, when that list does not reach back far enough, or when
  the last full reading is a week old. Reading uses normal folder listing, so it needs no administrator rights.
  The threads that read whole drives run in the background mode of Windows, so other work goes first.
- **How it stays current.** Windows reports changes below the drive's root. A report only says where to look. The
  app then reads that file or folder again, so mixed or lost reports cannot leave the index wrong. When too much
  changed at once, the drive is read again.
- **What is saved.** One file per drive in `%LOCALAPPDATA%\Foldlark\index`, with a version and a checksum. A file that
  does not fit is ignored, and the drive is read again. It is written after the first scan, every six hours while
  there are changes, and when the app ends.
- **Which drives.** Fixed and removable drives that are ready. Network drives are not indexed. The user can leave out
  single drives.
- **Nothing polls.** Every thread sleeps until Windows or the engine wakes it.

The engine starts the index a few seconds after the first frame, or at once when the user searches. Results of a
search during the first scan grow as names arrive.

The index is a setting. Turned off, it leaves no thread, no names in memory and no watch on a drive. Search then reads
the open folder and the folders below it from the disk. The rules of a search are in `backend/core/src/search`: a name
matches when it contains every typed word, in any order, and capitals do not matter.

Limits: the first scan of a large drive takes time, and names that it has not reached are not found yet. A search
returns the best 200 results.

### Text inside files

Looking inside files is a job of `foldlark-text-index`, asked through `backend/engine/src/text_index.rs`. Without
more, it reads the files of the folder one by one. When the user turns the setting on and adds folders, it keeps a
SQLite file that says which groups of three letters each file holds. That list only names files that may fit. Each
one is read again before it is shown, so a result is never out of date. Documents are read by the filters that
Windows and Office install, in a second process, because such a filter can crash.

A plain search by name can also go to the search of Windows first, if the user chose that
(`backend/system/src/apps/windows_search.rs`).

## Safety of file operations

Changes to the user's files go through `backend/engine/src/operations`. It joins three parts:

- `backend/core/src/operations` decides. It describes work as a list of `Step`s (copy, move, rename, new, recycle,
  restore, delete, link, unpack, edit) and touches no file.
- `backend/system/src/operations` carries out steps with the copy engine of Windows (`IFileOperation`). Windows never
  shows a question of its own. Every conflict is decided before a step is handed over.
- The undo journal in the database (`%LOCALAPPDATA%\Foldlark\app.db`) records every step.

The order is always the same:

1. Save the planned steps in the journal. If that fails, nothing is done.
2. Do one step, then mark it as done, or forget it when it failed.
3. To undo, build the opposite steps, check each one against the disk, and go on as in 1 and 2.
4. At the next start, look at every step that was saved but never marked, and decide from the disk whether it
   happened. When in doubt the answer is no, so undo never removes a file that may not be ours.

The life of one job, such as a copy:

```mermaid
sequenceDiagram
    participant W as Window
    participant E as engine/operations
    participant C as core/operations
    participant J as Journal in app.db
    participant S as system/operations
    W->>E: copy these items to that folder
    E->>J: begin an entry in the undo history
    Note over E,J: if that fails, nothing is done
    loop the items, some at a time
        E->>C: which steps are these?
        C-->>E: a list of Steps
        opt a name is taken
            E-->>W: a question, while the other items go on
            W->>E: the answer
        end
        E->>J: save the steps before they are done
        E->>S: do the steps
        S-->>E: each one done, or failed with a code
        E->>J: mark it done, or forget it
        E-->>W: progress
    end
    Note over W,J: undo builds the opposite steps and takes the same way
```

Rules that follow from this:

- **Nothing is replaced without an answer.** Two items with the same name become a question, while the other items
  go on. The setting "Same name" can give a fixed answer instead.
- **A replaced file can come back.** Where the target has a Recycle Bin, replacing is three steps: bring the new file
  in under a free name, move the old file to the Recycle Bin, rename the new one. Cut off in between, both files are
  there. Where there is no Recycle Bin, such as on most USB and network drives, the question says that the old file
  is lost.
- **Deletes that cannot come back ask first.** This covers Shift+Delete and places without a Recycle Bin. Deleting a
  whole drive, a folder Windows needs, a program folder, a main folder of the user, or more than 1,000 items asks a
  second time and names the reason.
- **Undo does not destroy newer work.** The journal stores how each new item looked (kind, size, date). If the item
  was changed since, or its old folder is gone, or the name is taken, undo asks first.
- **A folder never goes into itself.**
- **Cloud files are not downloaded by accident.** Comparing and looking at items skips files that are only online.
- **Jobs that disturb each other wait.** Two jobs on the same files, or on the same slow drive, run in the order
  the user started them. All others run side by side (`backend/core/src/operations/queue.rs`). A job goes on when
  its window closes, and another window takes over its questions.
- **Work as administrator is outside the journal.** `foldlark-admin-helper` does it, after the app's question and
  the one of Windows. It checks every item again before the first one is changed, and undo does not know this
  work. Its README names who could attack it and what stops that.
- **What comes from outside never replaces a file.** Files from an archive, from a device nearby or from an add-on
  are written as new files, and a name that is taken gets a number or a question.

What survives: the database uses SQLite's write-ahead log, so a killed app loses nothing that was saved. Journal steps
are written with a full sync before the file change, so they also survive a power cut.

What cannot be undone: deleting for good, replacing where there is no Recycle Bin, and emptying the Recycle Bin. The
app asks before each of them. The undo history keeps the newest 1,000 pieces of work. Older ones are dropped at the
start, and the user can clear it.

## Settings and data

- Settings are one JSON file, `%LOCALAPPDATA%\Foldlark\settings.json`. A missing field means its default. Fields the
  app does not know are kept, so an older version does not lose what a newer one saved. Saving writes a new file and
  renames it over the old one. The app follows edits made by hand while a window is open. A file with a mistake is
  not used, and a broken one is kept as `settings.json.broken-1`.
- The database is one SQLite file, `app.db`. Table changes are numbered in `backend/core/src/store/upgrades.rs` and
  applied in one transaction. A damaged file is renamed to `app.db.damaged-1` and a new one is made.
- Logs are one line of JSON per event. A line can hold only numbers and text that is written in the source code, so a
  file name or a search word cannot be logged by mistake. The list of events is `backend/core/src/logs/events.rs`.

[privacy.md](privacy.md) lists everything that is stored.

## Running without a window

By default the app stays in memory after its last window closes, so the next window opens at once. This is a normal
program of the signed-in user. It is not a Windows service and has no extra rights.

- **One copy.** The first copy owns a named pipe that only the same user can open. A later start sends what it was
  asked to do (open a folder, select a file, or only be ready) through the pipe and ends. The running copy opens the
  window. It answers from a thread of its own, also before its first window is there. When it does not answer at all,
  the later start says so and closes, because two copies would write to the same files. Each copy also holds a file
  open in `running`, and whoever is not alone there cleans up nothing.
- **Going to rest.** Five seconds after the last window closes, the app releases the graphics resources and the frame
  clock of GPUI stops. It stops watching the settings file and gives its memory back to Windows three times: after
  1 second, 1 minute and 5 minutes. After that no timer runs.
- **What still runs.** A copy, move or delete that is not finished goes on. The index keeps following changes on
  the drives, because Windows wakes its threads only when something changes.
- **Updates.** When a newer program file is started and the old copy has no window and no work, the old copy saves
  its data and ends, and the new one takes its place.
- **Start with Windows** is off by default. Turned on, it adds one value under the user's `Run` key that starts the
  app with `--background`.
- **Ending it.** Settings, page "Windows", "Quit completely". With "Keep ready in the background" turned off, the app
  ends with its last window.

Command line of `Foldlark.exe`:

| Argument | Effect |
|---|---|
| none | Opens a window |
| a path | Opens that folder |
| `/select,<path>` | Opens the folder of the item and selects it |
| `/e`, `/n`, `/root`, `/separate` | Accepted and ignored, for programs that call it like `explorer.exe` |
| `--background` | Starts without a window |
| `--private` | Opens a private window, which remembers nothing after it closes |
| `--import` | Opens the page that imports photos. AutoPlay starts the app this way |
| `--give-back` | Lets folders open in File Explorer again, then ends |

## In place of File Explorer

This is off until the user turns it on. Then the app copies its program to `%LOCALAPPDATA%\Programs\Foldlark` and
registers that copy for the signed-in user, under `HKCU\Software\Classes`, for the verbs `open` and `explore` of
`Directory` and `Drive`, and for Win+E. No administrator rights are needed.

- The values that were there before are copied to `HKCU\Software\Foldlark\Before` and put back exactly when the user
  switches back.
- The Control Panel, phones, libraries, zip files and network places are not `Directory` or `Drive` in the registry,
  so they still open in File Explorer. A place that Foldlark cannot show is passed on to File Explorer.
- File Explorer itself is never changed or removed. The desktop and the taskbar stay with Windows.
- There are three ways back: the switch in Settings, `Foldlark.exe --give-back`, and the script
  `Give folders back to File Explorer.cmd` beside the program, which works without the app. See
  [installer/README.md](../installer/README.md).

## Photos and cameras

- The timeline (`backend/engine/src/photos.rs`) goes through the chosen folders and reads the date of each photo once.
  The dates are kept in the table `photo_dates` and used as long as size and time of the file are the same.
- Phones and cameras are read through Windows' portable devices, with read-only access
  (`backend/system/src/drives/phone.rs`). Memory cards are drives with a folder `DCIM`.
- An import (`backend/engine/src/operations/import.rs`) is file work like a copy. A photo is written beside its place
  with the ending `.part` and gets its name when it is complete.
- The choice in AutoPlay is written for the signed-in user only, and which program Windows starts is not changed
  (`backend/system/src/shell/autoplay.rs`).

## Where things go

1. Is it drawn or clicked? `frontend`, in the folder for that part of the screen.
2. Is it a decision that needs no Windows call, such as sorting, ranking or an undo rule? `backend/core`.
3. Does it call Windows? `backend/system`.
4. Is it about finding names fast? `backend/index`.
5. Does it join two of these? `backend/engine`.
6. Is it an extra service that is risky, slow, optional or needs more rights? A plugin.

Text for the user is in `assets/languages`. The backend returns short fixed codes, such as `access_denied`, and the
frontend turns them into sentences.

Tests are not placed between the code. Each package has a `tests` folder. `tests/unit` has the same folders as `src`,
and each source file names its test file in its last lines, so tests can still reach private items.
`tests/structure.rs` fails when a test is placed in `src`.
