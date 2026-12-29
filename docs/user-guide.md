# User guide

Undofold is a file manager for Windows 10 and 11. This guide describes every screen, shortcut and setting of
version 0.1.3.

> [!TIP]
> In a hurry? Press Ctrl+K in the app and type what you want to do. Every action is there, with its shortcut, and
> F1 shows the most important keys.

## Contents

| Part | Sections |
|---|---|
| **Start** | [Install](#install) · [Run it from a folder](#run-it-from-a-folder) · [The first start](#the-first-start) · [The window](#the-window) · [The sidebar](#the-sidebar) · [The sheets behind](#the-sheets-behind) · [Typing a path](#typing-a-path) |
| **Folders** | [Going places](#going-places) · [Places of Windows](#places-of-windows) · [Files of cloud services](#files-of-cloud-services) · [Share a folder in the network](#share-a-folder-in-the-network) · [List and icons](#list-and-icons) · [Git](#git) · [Filter](#filter) · [Selecting](#selecting) · [With a pen](#with-a-pen) · [With fingers](#with-fingers) |
| **Files** | [Working with files](#working-with-files) · [The right-click menu](#the-right-click-menu) · [Cut, copy and paste](#cut-copy-and-paste) · [Links](#links) · [Rename one item or many](#rename-one-item-or-many) · [Select and collect](#select-and-collect) · [Tools for files](#tools-for-files) · [Open, run and pin](#open-run-and-pin) · [Check what is safe](#check-what-is-safe) · [Properties](#properties) · [Burning a disc](#burning-a-disc) |
| **Safety of file work** | [Same name](#same-name) · [Deleting](#deleting) · [Progress](#progress) · [Work as administrator](#work-as-administrator) · [Undo and the history](#undo-and-the-history) · [Recycle Bin](#recycle-bin) |
| **Find and organise** | [Search and commands](#search-and-commands) · [Filters](#filters) · [Text inside files](#text-inside-files) · [Saved searches](#saved-searches-and-results-as-a-folder) · [Windows Search](#windows-search) · [What changed](#what-changed) · [Where the space went](#where-the-space-went) · [The list of file names](#the-list-of-file-names) · [Tags and collections](#tags-and-collections) · [Home](#home) · [Photos](#photos) |
| **Look inside** | [Preview](#preview) · [Archives](#archives) · [Find duplicates](#find-duplicates) · [Compare](#compare) · [Sync folders](#sync-folders) |
| **Other places** | [Sharing with devices nearby](#sharing-with-devices-nearby) · [Servers and Linux](#servers-and-linux) · [Importing from a camera or phone](#importing-from-a-camera-or-phone) · [Ejecting a drive](#ejecting-a-drive) |
| **Your way of working** | [Tabs and two sides](#tabs-and-two-sides) · [Workspaces](#workspaces) · [Terminal](#terminal) · [The command undofold](#the-command-undofold) · [In place of File Explorer](#in-place-of-file-explorer) |
| **Settings** | [Look](#look) · [Files and folders](#files-and-folders) · [Start and Home](#start-and-home) · [Search](#search) · [Keys and mouse](#keys-and-mouse) · [Own themes](#own-themes) · [Shortcuts](#shortcuts) · [Preview](#preview-1) · [Copy and delete](#copy-and-delete) · [Network](#network) · [Add-ons](#add-ons) · [Windows](#windows) · [Updates](#updates) |
| **Reference** | [Keyboard shortcuts](#keyboard-shortcuts) · [New and little tried](#new-and-little-tried) · [Coming soon](#coming-soon) · [Known limits](#known-limits) |

## Install

Undofold is for Windows 10 (version 1809 or newer) and Windows 11, on PCs with an Intel or AMD processor. Download
it only from the [releases page](https://github.com/GtechGovind/undofold/releases) of the project on GitHub.

> [!WARNING]
> Version 0.1.3 is a beta for trying it out. Everything in the [changelog](../CHANGELOG.md) is in it, but expect
> mistakes, and keep a backup of important files.
>
> The files have no Windows certificate yet, so Windows may warn before the first start.
> [SECURITY.md](../SECURITY.md#check-what-you-downloaded) shows how to check a download.

Version 0.1.0 was called Foldlark. Windows sees Undofold as a new app with a new folder for its settings. If you have
Foldlark: turn off "Open folders with this app" there, press **Export** in its Settings, page "Windows", if you want
to keep your settings, and uninstall it. Then install Undofold and press **Import** on the same page.

Each release has two files to choose from, and `SHA256SUMS.txt`:

| File | What it is |
|---|---|
| `Undofold-<version>-x64-setup.exe` | Installs the app for the signed-in user. It needs no administrator rights and installs to `%LOCALAPPDATA%\Programs\Undofold`. It asks whether to open folders from a terminal with the command `undofold`. |
| `Undofold-<version>-x64.zip` | Needs no installation. Unpack it and start `Undofold.exe`. Keep all files together. For the command, type `.\undofold --add-to-path` once in that folder, and `undofold --remove-from-path` before you delete it. |

Both normally keep their data in `%LOCALAPPDATA%\Undofold`. [privacy.md](privacy.md) lists what is stored there.

**To remove the zip version,** follow the steps by hand in [privacy.md](privacy.md#remove-everything). It has no
uninstaller.

**To remove an installed app,** use "Installed apps" in Windows Settings. The uninstaller first lets folders open in
File Explorer again, then removes the program, and then asks whether your settings, the undo history, the list of file
names, your tags, notes, collections, workspaces, scripts and add-ons go too. Your own files are never touched.

### Run it from a folder

Undofold can run from a USB stick, or from any folder, without leaving anything on the PC. Unpack the zip version and
make a folder named `Undofold data` beside `Undofold.exe`. From the next start everything is kept in there: settings,
workspaces, tabs, pins, the undo history, the list of file names and the logs.

Such a copy writes nothing to Windows' registry. It cannot open folders in place of File Explorer or start with
Windows, so Settings does not offer that, and it always ends with its last window. `undofold --add-to-path` changes
nothing for it either: start the command by its full path. When its folder is read-only, it says so and runs without
saving anything.

### The first start

At the first start, one screen asks for the theme, whether folders open in Undofold, whether your pins and options of
File Explorer come over, whether it starts with Windows, and whether it looks for a newer version once a day. **Skip**
changes nothing. All of it is in Settings, too. A copy that runs from a folder does not ask about Windows.

## The window

- **Title bar.** The tabs, a button for a new tab, the search field, and the buttons of the window. Drag an empty
  part to move the window.
- **Sidebar.** Home, Downloads, Photos, Recycle Bin, and six sections: **Pinned** (your pins), **Drives**,
  **Elsewhere** (network drives, servers, Linux systems on this PC, and cloud folders), **Tags**, **Collections** and
  **Folders** (the folder tree). Sharing, Settings and the list of shortcuts are at the bottom. While files are
  copied, moved or deleted, a card with the progress appears above them.
- **Sheets.** The open folder is a sheet. The folders above it lie behind it as narrower sheets, so the way back
  stays in sight. Click a sheet behind to go there.
- **Head.** At the top of the open sheet: the name of the folder, how many items it has, and the tools used most.
- **Details.** A panel beside the files shows a first look at the selected item and facts about it: type, size, date,
  and for pictures the size in pixels and when they were taken. A link shows where it leads, and a file in a Linux
  system its rights and owner. For a folder or several items it adds up the size of everything inside, the room it
  takes on the drive, and the number of files and folders. Alt+P shows or hides it.

A right click on the icon on the taskbar lists your pins and the folders you used last. The icon also shows how far
copying, moving and deleting is.

In a window narrower than 900 pixels the sidebar shrinks to icons, only one sheet lies behind, and only the active
tab is shown. Pins, drives, and tags and collections then open as a list beside their icon. In a narrow head, tools
move into the menu with the three dots.

### The sidebar

- Click a place to open it. A click with the middle button opens it in a new tab or a new window, as chosen in
  Settings.
- Drag a pin to another position, or right-click it to move it up or down or to unpin it. A pin whose drive is not
  connected says "Offline". One that was moved or deleted says "Missing". Alt+1 to Alt+9 open the first nine.
- "Group" in a pin's menu puts it in a group with a name. A pin that is dropped in a group joins it. Right-click the
  name of a group to change it or to take the pins out.
- Unfold **Folders** to see the folder tree. It follows the open folder. With the keyboard, the arrows move, open and
  close folders, and Enter goes to one.
- Click the title of a section to fold it. Drag a title to change the order, or right-click it to move or hide the
  section. Right-click the sidebar to bring a hidden section back.
- Each drive shows its free space. This can be turned off in Settings.

### The sheets behind

- Scroll up over the sheets behind to slide them apart. Each then shows its folders, and a click opens one. Scroll
  down to close them. Alt with the wheel does the same anywhere in the window.
- Alt+Down opens and closes them too, and Escape closes them. A sheet that cannot be read says why.
- Each sheet behind shows its path as a line of names. Click a name to go to that folder.
- Click the arrow in front of a name to see the folders beside it.
- A long path shows its first folder and its last two. The three dots open a menu with the folders between.

Both the scrolling and the Alt key can be turned off with "Scrolling on the stack opens it".

### Typing a path

Press Alt+D, Ctrl+L or F4, or click the name in the head. Type a path, such as `D:\Photos`. While you type, up to
eight names that fit are offered: the arrow keys choose one, Tab writes it into the box, Enter goes there, and Esc
ends typing. If nothing is at the path, the box stays open so that you can correct it.

The box also knows:

- A name in the open folder, without a path.
- Names of Windows, such as `%APPDATA%` and `shell:Startup`. Places without a folder, such as the Control Panel, open
  in File Explorer.
- PCs in the network, such as `\\nas`, with their shared folders, and Linux paths, such as `/home`.
- `cmd`, `powershell`, `wt` and `wsl`, which open that terminal in the open folder. A file with the same name is
  offered below it.

Press Ctrl+G to find a folder you visited by pieces of its name: `wor pho` finds `D:\Work\Photos`. The most used
folders come first. Folders hidden from Home are left out here too.

When you have copied a path as text elsewhere, it is offered as soon as the box opens, and Enter goes there. Typing
anything else takes the offer away. Paths on other PCs are not offered.

## Folders

### Going places

| Do this | With |
|---|---|
| Open a folder or file | Enter, or a double-click |
| Open a folder in a new tab | Ctrl+Enter, or a click with the middle button |
| Back, forward | Alt+Left, Alt+Right, the side buttons of the mouse, or two fingers sideways on a touchpad |
| Several places back or forward | Right-click the arrow in the title bar |
| Up one folder | Alt+Up |
| Home | Alt+Home |
| Refresh | F5 |

Drag the name of the folder to take the folder itself to the other side or to another app.

Backspace goes back. A setting changes it to go up. Another setting goes up when you double-click the empty part of
a folder. A folder remembers its scroll position and selection when you come back to it.

A folder updates by itself when its content changes. If Windows cannot watch a place, a note says "Press F5 to see
new changes".

A slow place, such as a sleeping drive or a network folder, shows placeholders and then a count of the seconds, with
**Stop** and **Keep waiting**. A folder that cannot be opened says why and offers **Try again**. If the folder is
gone, the nearest folder above it that still exists is offered.

### Places of Windows

"This PC", "Network", "Libraries" and "Control Panel" are in the search box, and their names can be typed into the
address bar, as can "Desktop", "Recycle Bin" and names that Windows knows, such as `shell:Downloads` or `%TEMP%`.
This PC shows your own folders and all drives with their type and space. What only Windows can open, such as a part of
the Control Panel, says "Opens in Windows".

Network shows the PCs that Windows finds. A PC opens like a folder and shows what it shares. When a place needs a name
and password, "Sign in" opens the window of Windows for that. "Connect a network drive" gives a network folder a drive
letter, and "Disconnect" in the menu of such a drive takes it away.

When another PC is slow, its last known list is shown and says so, until the PC answers. After 20 seconds without an
answer you can try again. These lists are kept in memory only, until the app ends.

The menu of a drive, and "More" on This PC, open the tools of Windows: clean up, optimise, check for errors and format.
Each asks in its own window before it changes anything. For the check, choose the page "Tools" in the window that opens.

A drive that BitLocker has locked says "Locked". "Unlock" in its menu, or on the page that opens, brings up the
window of Windows that asks for the password. Undofold never sees it. "Lock" closes the drive again, for which
Windows wants an administrator. "Manage BitLocker" opens the page of Windows with everything else.

Drives that open as a folder on another drive are in their own list on This PC, with their space.

A disc image (ISO) opens like an archive, and an image of a hard disk (VHD, VHDX) as a drive. "Show as a drive" in
"More" gives both a drive letter, and Eject closes it again. Windows asks for an administrator for VHD and VHDX.

The folders of OneDrive, Dropbox, iCloud and other cloud services appear in the sidebar under "Elsewhere" as soon as
they are set up, and go when they are removed. Google Drive has a drive letter and is among the drives.

### Files of cloud services

In a folder of OneDrive, Dropbox, iCloud or another service that uses the cloud files of Windows, a small sign on each
file says where it is: only online, on this PC, always on this PC, on its way, or that the service has a problem with
it. The menu has "Keep on this PC", and its "More" has "Free up space", for all selected files and folders. The
service does the work, so space gets free once everything is online. "From the cloud service" in "More" has what the
service itself adds, such as its share link and older versions, in its own words. Listing, sorting, searching,
thumbnails and the preview never download a file.

Before a copy, a move, opening a file or "Keep on this PC" downloads 100 MB or more, Undofold says how much and
asks. When a service does not tell the size, it says that too.

### Share a folder in the network

"Share in the network" in the menu of a folder opens the window of Windows in which you choose who may use it.

### List and icons

- **List** (Ctrl+1) has the columns Name, Changed, Type and Size. Click a column name to sort by it, and click again
  to turn the order around. Shift+click another column name, or press Shift+Enter on it, to sort equal items by that
  one too. Drag the edge of a column name to change its width, or double-click the edge to fit the longest text. With
  the keyboard, move to a column name and press Shift+Left or Shift+Right.
  - Right-click a column name, or press the Menu key on it, to show or hide a column. Git and Checksum are columns
    too. "More columns…" lists every detail that Windows knows, such as artist or date taken. "Fit the columns" gives
    each the width of its longest text.
  - Drag a column name to another place, or press Ctrl+Left or Ctrl+Right on it. The name of the items stays first.
- **Icons** (Ctrl+2) shows tiles. Pictures show a small copy of themselves. Ctrl with the mouse wheel, or pinching
  on a touchpad, changes the size. A long name takes up to three lines.
- **Only names** (Ctrl+3) shows many columns of names, which scroll sideways.
- **Tiles** (Ctrl+4) show a small picture and beside it the name, the type, the size and the date.
- **Columns** (Ctrl+5) show the folders above the open one in columns to its left. The Right key or a double click
  goes into a folder, which opens as the next column. The Left key goes back. The panel on the right shows what is
  inside the selected file, also when the details panel is off. Going on to other folders keeps the columns, until you
  choose another view.
- In the list, a folder opens in place: click the arrow before it, or press the Right key. Right again goes into it.
  Left closes it, or goes to the folder around the item. In other views, open folders close.
- **Everything below** in the **View** menu lists all files and folders at any depth in one list. It fills in while it
  reads, and a button stops a long search. Links to other folders are not followed, and the list ends at 500,000
  items. It counts for the open folder until you leave it.
- **Sort and group** in the head sorts by name, date, type or size, and can divide the folder by any of them: by the
  last change (Today, Yesterday, Earlier this week, Last week, Earlier this month, then by month and by year), by
  type, by size, or by first letter. Ctrl+Shift+G turns the groups by date on and off. **Folders first** can be
  turned off, so that files and folders are sorted together. A click on the title of a group folds it, and **Fold or
  unfold all** does it for all.
- A name that is too long loses its middle, never its ending. The pointer shows it whole.
- In the settings under **Files and folders** you can have dates in full, as Windows writes them. You can also mark
  what changed today, files over 1 GB, and each type of file. Every mark is a sign with a colour.
- The details panel says where a link or a shortcut leads, and **Go there** goes to that place. Opening a link to a
  folder stays on the way through the link. A shortcut to a folder opens in this window.
- Ctrl+H shows or hides hidden files, Ctrl+Shift+H protected Windows files, and Ctrl+Shift+E the endings of file
  names.

The Size column shows folders too, with everything inside them, as soon as the drive is in
[the list of file names](#the-list-of-file-names). The sizes follow changes by themselves. A file with two names counts
once, and a link counts nothing. "over 2 GB" means that Windows did not let the app read all of it.

Each folder remembers its order, its groups, its view and the width of its columns, and opens as you left it. In
**Sort and group**, under **View**, the last line says where the view of the open folder comes from: from all folders,
from this folder, or from a rule. In its menu you can use the view for this folder and all below it, for all folders
with the same kind of files, such as pictures, or for every folder. **Forget this view** and **Remove this rule** go
back to what counts without it. Of several rules, the one for the closest folder wins, and a folder you changed
yourself comes before all rules. A setting turns the memory off. Then a change counts for every folder.

### Git

In a folder of a Git repository, the head shows the branch, and each item that differs from the last commit has a
mark:

| Mark | Meaning |
|---|---|
| Pencil | Changed since the last commit |
| Plus | Not in Git yet |
| Check mark | Ready for the next commit |
| Warning sign | Two versions to join |
| Pale name | Ignored by Git |

A folder has the mark of what is inside it. The head also says how many files of the last commit are missing here. The
marks follow every change by themselves. Undofold only reads the repository, never changes it, and does not need Git.
A switch in Settings, page "Files and folders", turns this off.

### Filter

Ctrl+F opens the filter bar. It narrows the open folder while you type:

- plain words: a name must contain every word
- wildcards: `*.jpg`, `report*2?.pdf`
- a regular expression between slashes: `/\d{3}\.png$/`

Capital letters do not matter. Enter moves to the rows that are left, and Esc closes the bar. The head shows how many
items the filter hides.

### Selecting

| Do this | With |
|---|---|
| Select one item | Click, or the arrow keys |
| Add or remove one | Ctrl+click, or Ctrl+arrows and then Ctrl+Space |
| Select a range | Shift+click, or Shift+arrows |
| Select with a box | Drag from an empty part of the list |
| Select all | Ctrl+A |
| Invert the selection | Ctrl+Shift+A |
| Clear the selection | Esc |
| First, last, a page up or down | Home, End, Page Up, Page Down |

Typing letters jumps to the next name that starts with them. A setting sends typed letters to the filter instead.

The Menu key or Shift+F10 opens the right-click menu for the selection.

### With a pen

Hold the pen still just above a file, and a card shows its picture or its first lines. Touch the file with the button
of the pen pressed to open its menu, as Windows does for a right click.

### With fingers

| To do | On a touch screen |
| --- | --- |
| Select | Tap |
| Open | Tap twice, or once if one click opens |
| Open the menu | Hold still, then lift |
| Move or copy items | Hold still, then drag them to a folder. A menu asks what to do |
| Scroll | Swipe. The list glides on |
| Back, forward | Swipe sideways |
| Larger or smaller icons, and zoom in the preview | Two fingers apart or together |
| Show the sheets behind, and close them | Two fingers down, and up |

A moment after the first touch, buttons and rows become large enough for fingers, and a bar at the bottom of the sheet
holds what is done most with files. **Select several** in that bar lets each tap add an item or take it away. Moving the
mouse brings the usual sizes back. In Settings, page "Look", **Large targets for fingers** is always on, always off, or
automatic.

## Working with files

Everything here can also be reached from the right-click menu and from the search box (Ctrl+K).

| Do this | With |
|---|---|
| Cut, copy, paste | Ctrl+X, Ctrl+C, Ctrl+V |
| Paste as a link, or paste a copied picture or text as a new file | Ctrl+Shift+V |
| Copy or move to a folder that you find by typing | **Copy to**, **Move to** in More |
| Copy the path as text | Ctrl+Shift+C |
| Copy only the name, or the path in quotation marks, as a relative, network or Linux path or as a web address | **Copy as** in the right-click menu |
| Rename one item or many | F2 |
| New folder | Ctrl+Shift+N |
| Several folders, each inside the one before | Type a name such as `2026\May\Trip` for the new folder |
| New file | **New** in the head, or the right-click menu |
| Put the selected items into a new folder | **New folder with these** in the right-click menu |
| Make a link | **Make a link** in the right-click menu |
| Delete to the Recycle Bin | Delete |
| Delete for good | Shift+Delete |
| Share with devices nearby | Ctrl+Shift+S |
| Properties | Alt+Enter |
| Terminal in this folder | Shift+F4 |
| Undo, redo | Ctrl+Z, Ctrl+Y |

### The right-click menu

The menu shows what most people use daily.

- **More** has the rest: copy and move to, checksums, older versions, the other ways to copy a path, tags and
  collections, your commands, add-ons and scripts.
- **Other apps** has what Windows and your other programs add, such as Edit and Print.
- A row with an arrow in one of the two opens its list below it. A letter goes to the next row that starts with it.
- **Change this menu** shows, hides, renames and moves rows, and keeps one at the top. "Put on the first level"
  brings a row up from More or Other apps, and "Put into More" or "Put into Other apps" takes it back. **Bring
  everything back** undoes all of it.
- Folders, the empty space and each type of file have a menu of their own.

### Cut, copy and paste

**Cut and copy** use the Windows clipboard, so files can be pasted into other programs and from them. Cut files look
paler until they are pasted.

**Copy to and Move to.** A box opens with the folders you use most. Type a few letters of a folder's name, or a whole
path, choose with the arrow keys and press Enter.

**Paste a picture or a text.** When you copied a picture or a text, not a file, Ctrl+Shift+V saves it in the open
folder as `New picture.png` or `New text.txt`.

**Drag and drop.** Hold files still over a folder, a tab or a part of the path to open it. If they leave the window
without being dropped, it goes back. Drag files onto a folder in the list, into the other side, or into another
program. Within one drive a drag moves, and to another drive it copies. Hold Ctrl to copy or Shift to move. A label at
the pointer says what will happen. Files dragged in from another program are copied unless you hold Shift. Drag with
the right button to get a menu when you let go. Hold Alt, or choose "Make a shortcut here" in that menu, to make a
shortcut to the items in place of a copy.

### Links

"Make a link" asks which kind and puts the link beside the item:

| Kind | What it is |
|---|---|
| Shortcut | A small file that opens the original. Always possible. |
| Symbolic link | Looks like the original to every app. Windows allows it only with developer mode or administrator rights. |
| Junction | Shows a folder of this PC in a second place. Only for folders. |
| Hard link | A second name for the same file, on the same drive. Only for files. |

A kind that is not possible here is grey and says why. A link never replaces anything: when the name is taken, it
gets a number. **Paste special** (Ctrl+Shift+V) makes the same links from files that you copied. Links are for drives,
not for archives or servers. Undo removes a link again.

### Rename one item or many

Press F2. The name becomes a text box with the name selected, without its ending. Enter saves and Esc gives up.
Tab saves and renames the next item, Shift+Tab the one before. A name that Windows does not allow is explained below
the box.

With several items selected, F2 opens a page that renames them all. Add steps at the left: replace text or a regular
expression, add text, numbers, dates or details of a photo, and change capitals. The new names show at the right while
you type. A name that is taken or not allowed is marked, and nothing starts until all names work. Files may also swap
names. **Saved steps** keeps a set of steps for the next time. **Edit as text** shows the names as lines of text to edit
freely. Nothing starts until there is one line for each item. One undo brings all old names back.

### Select and collect

**Select by name, type or date** with `Ctrl+Shift+L`: type a name, a pattern such as `*.jpg` or a regex such as
`/^IMG_\d+/`, choose a type and a date, and press Enter. What was selected before stays selected.

**The shelf** keeps files from many folders for a while. Put the selected files on it with `Ctrl+Shift+B`, or drop files
on its row, which appears below the Recycle Bin while you drag. `Ctrl+B` opens it. **Copy here** and **Move here** put
everything into the open folder, and you can also drag files out of it. A file that was moved or deleted meanwhile is
marked and skipped. The shelf is empty again after Undofold has ended.

### Tools for files

**Checksums.** "Checksums" in the right-click menu shows the SHA-256, BLAKE3 or MD5 of the selected files. Paste a
checksum from elsewhere to see at once whether a file matches. **Save the list** puts a file such as `photo.jpg.sha256`
beside them, which other programs can read too. Choose "Checksums" on such a list to check its files. A file that
changes while it is read gets no checksum, and the page says so.

**Checksums as a column.** "Checksum" under **Columns in the list** in the **View** menu, or "Show or hide
checksums" in the search box, adds a column with the start of the SHA-256 checksum of each file. It fills
in by itself, first for the files on screen. Hold the pointer over one to see all of it. Files that are only online
are not read.

**Change pictures.** "Change pictures" in the right-click menu makes the selected pictures smaller, turns them, saves
them as JPEG, PNG or TIFF, or removes the place, the camera and other details. The new pictures lie beside the old
ones. With **Replace the originals** the old ones go to the Recycle Bin, and on a drive without one nothing is
replaced. Another file type keeps only the date, camera, title, author, copyright and keywords. Animations and scans
with several pages are left as they are.

**Split and join.** "Split into parts" in the right-click menu writes parts of 10 MB, 100 MB, 1 GB or 4 GB beside a
large file, such as `film.mp4.001`, and a small file with its checksum. There can be 999 parts at most. Choose "Join
the parts" on the first part to get the whole file again. The checksum is compared, and a file that is not the same
as before is not kept.

**Rules for a folder.** "Rules for this folder" in the right-click menu of the empty space moves files to other folders.
Say which files a rule is for, such as `*.pdf`, and where they go. The folder can have the year, the month or the
ending of the file in its name. The first rule that fits decides. The list shows what would happen before anything
moves. "Sort new files as they arrive" works while Undofold runs, waits until a file is complete, and leaves the files
that are there already. Undo brings sorted files back.

**List of files.** The right-click menu saves the names, sizes and dates of the selected files, or of all that are
shown, as text, CSV or JSON in the open folder, or prints them.

**Your commands.** "Your commands" in the right-click menu starts programs of your choice, and Ctrl+K finds them too.
"Edit commands" opens the page to add them: a name, a program and its arguments. `{items}` stands for all selected
items, `{item}` starts the program once for each of them, and `{folder}` is the open folder. Put quotation marks around
an argument with spaces. File names are always handed over whole. Programs such as `cmd`, which would read a name as a
command, get none: write a script file and start that.

### Open, run and pin

**Open with.** The right-click menu of a file lists the apps that can open it, and **Another app** opens the chooser
of Windows. The menu also has what Windows offers for the file type: Edit, Print, Play, Set as desktop background,
and for a program Run as administrator and Run as another user.

**Terminal here.** Opens Windows Terminal in the folder, or Windows PowerShell when Windows Terminal is not installed.
Settings, page "Files and folders", can choose PowerShell, the command prompt or Linux instead.
"Terminal as administrator" in the menu asks Windows for administrator rights for the terminal only. Undofold itself
never runs as administrator.

**Open in File Explorer** in the right-click menu shows the folder or item there.

**Pin.** "Pin to sidebar" in the right-click menu of a folder adds it to **Pinned** in the sidebar. For a file, use
"Pin to Home" in the search box.

**Private window.** "New private window" in the search box opens a window that remembers nothing after it closes: no
history, nothing on Home, no pins, no changed settings. Undo works until it closes. What you do to files stays done.

### Check what is safe

**Check for viruses** lets Microsoft Defender look at the selected files and folders, and shows what it says. Nothing
is removed: a button leads to Windows Security for that. With another antivirus, use the one you have.

**Names that pretend.** A warning sign stands before a program whose name looks like another kind of file, such as
`photo.jpg.exe`, and before a name with hidden signs that turn its letters around. Such a name is always shown in
full and in its real order.

**Older versions.** Right-click a file or folder and choose "Older versions". The list shows the copies that Windows
kept with restore points, backups and File History. **Look** shows a file or opens a folder. **Restore** puts the
copy next to the current one, with its date in the name. When Windows keeps none, the list is empty.

### Properties

Alt+Enter, or **Properties** in the right-click menu, opens a window with everything about the selected items: kind,
folder, size, what is inside, dates, and where a link leads. With many items it shows what they share, and "Different
values" for the rest.

- **Read-only**, **Hidden**, **Keep it smaller** (Windows' compression) and **Only for this account** (Windows'
  encryption, not part of Windows Home) are switches. For a folder they can also go for everything inside.
- **Downloaded from** shows where a file from the internet came from. Turn off **Blocked by Windows** and save, and
  Windows opens the file without its warning.
- **Look** gives a folder a colour or an icon, for File Explorer and every other program too.
- The parts of a **shortcut** and the folders of a **library** are changed in the same window.
- **On the drive** says when a file is kept in a special way: smaller, with empty parts, under several names, with
  hidden data, or only in the cloud.
- **Details** has the title, artist, stars, tags and more of photos, music, videos and documents.
- **Safety** says who made a program and whether it is still as they made it, and who can do what with the item.
  **Change in Windows** opens the window of Windows for that.
- **Hidden parts** lists what else belongs to the item: data that programs hid behind a file, its other names, and
  where a link leads. It can also work out the checksum of a file.
- Nothing changes until you press **Save**. A saved change is one line in the undo history. **Cancel** or Esc leaves
  everything as it was.
- **Windows properties** opens the window of Windows, with the pages that other programs add to it.

For a drive (right-click it in the sidebar), the window shows its space, how much of its expected life is used, its
temperature and its **Health** in plain words. Undofold only repeats what the drive and Windows report. Many USB
drives report nothing, and then it says "Not reported". A drive that sleeps is not woken to ask.

New details are written into a copy of the file, which takes the place of the file only when it is complete.

### Burning a disc

With a disc in a burner, **Send to** in the right-click menu has **Burn to disc**. Undofold collects a copy of the
items in the folder where Windows keeps files for a disc, and then the window of Windows opens and writes them. When
files from earlier still wait there, Undofold asks before they go on the disc too. **Show them** opens that folder.

### Same name

When a copied or moved item finds its name taken, a question shows both items side by side, with size and date, and
marks the newer one:

- **Keep both** gives the new item a name such as `photo (2).jpg`.
- **Replace** moves the old item to the Recycle Bin and puts the new one in its place.
- **Keep newer** replaces only when the incoming file is newer.
- **Skip** leaves the old item as it is.

"Do the same for all others" answers the remaining questions too. It never lets a file replace a whole folder, or a
folder a file: that is always asked. Other files go on while a question waits. Two folders with the same name are
merged, and the questions are asked for the items inside. A file with the same content as the one already there is
skipped, and the end of the job says how many.

On a place without a Recycle Bin, such as most USB and network drives, the button says "Replace, old one is lost".

### Deleting

Delete moves items to the Recycle Bin without a question. The app asks first when:

- the items cannot come back: Shift+Delete, or a place without a Recycle Bin
- you turned on "Ask before deleting"

It asks a second time, and names the reason, before deleting a whole drive, a folder that Windows needs, a folder
with installed programs, one of your main folders, or more than 1,000 items. The safe button always has the focus.

### Progress

Short jobs finish without any panel. A job that takes longer shows a card in the sidebar. Click it for the panel:
what runs, how far it is, the speed, the time left, and **Cancel**.

- Jobs run side by side. A job waits only for another one that works on the same files or on the same slow drive.
  **Do this next** lets a waiting job go first. **Pause** and **Resume** hold a job and let it go on.
- Items that did not work are listed with the reason, and **Retry** tries only them again.
- When another app has a file open, the panel names the app. **Close it** asks that app to close, **End it** ends it
  after a question, and **Do it when it is free** waits until nobody uses the file.
- If the drive was removed, the job stops and says how much is done. **Try again** goes on after you connect it.
  If the drive is full, **Free up space** opens the page of Windows for that, and **Retry** goes on afterwards.
- Closing the window does not stop a job. Another window takes it over. Quitting the app while a job runs asks
  first.
- If the app was closed in the middle of a copy or a move, the job is in the panel at the next start, with **Go on**.
  A large file goes on where it stopped.
- The PC does not go to sleep while a job works. When a job of ten seconds or more ends and no window of Undofold is
  in front, Windows shows a message. "Tell me when long work is done" in Settings turns that off.

### Work as administrator

Undofold never runs as administrator. When Windows refuses a copy, a move, a rename, a delete or a new item, the
finished job has the button **As administrator**. Undofold asks first and says what cannot come back. Then Windows
asks for your permission. A small program then does this one job and ends.

- It works only on drives of this PC, not on servers or in archives.
- Deleting this way is for good, and undo does not know this work.
- Folders with links in them, and files that are only online, are not copied this way.

## Undo and the history

Ctrl+Z takes back the last change to files: a copy, move, rename, new item, link, restore, change in the properties
window, or delete to the Recycle Bin. It also takes back larger work in one step: renaming many files, a new folder
with the selected items, sorted files, changed pictures, split and joined files, a sync, and extracting, making or
changing an archive. Ctrl+Y does it again. Undo still works after the app or the PC was restarted.

"Undo history" (in Ctrl+K) lists the last 200 changes by day. Each line can be undone on its own. **Clear** empties
the history after a question. No file changes then, but what was done before can no longer be undone. The app keeps
the newest 1,000 changes and drops older ones when it starts.

Before it changes anything, undo looks at the disk:

- If an item was changed since, undo asks, because going on could remove newer work.
- If the old folder is gone, it offers to make it again.
- If the name is taken now, it asks as for any item with the same name.

What cannot be undone: deleting for good, replacing a file on a place without a Recycle Bin, emptying the Recycle
Bin, and work done as administrator. The app asks before each of these. Changes to tags and notes are not in the
history either.

If the app was closed in the middle of a job, the next start checks which steps were really done, and the history
says how many items were not finished.

## Search and commands

Ctrl+K opens the search box. Ctrl+E, F3 and the search field in the title bar do the same. One box finds:

- **Files and folders** by name, on every drive
- **Text inside files**, if you ask for it
- **Apps** that are installed
- **Windows settings** pages, such as Display or Bluetooth
- **Commands**: every action of Undofold, with its shortcut
- **Workspaces**, **tags**, **collections** and **saved searches**

A name matches when it contains every word you type, in any order. Capital letters do not matter. The best matches
come first: an exact name, then names that start with the words, then newer files. Folders of Windows and of
programs come last. When little is found, names with a small typing mistake are shown too, at the end. The box shows
the best 200 results, and says when there are more.

| Do this | With |
|---|---|
| Move in the list | Up, Down, Page Up, Page Down |
| Open the result, or run the command | Enter |
| Open the folder of a file | Ctrl+Enter |
| Copy the path of a file | Ctrl+Shift+C |
| Preview a file | Space, after moving in the list |
| Show the results as a folder | Alt+Enter |
| Save this search | Ctrl+S |
| Close | Esc |

The chips below the box show only one kind: All, Files, Folders, Apps or Settings. **Inside** looks into files. A
second chip says where files are looked for: **Everywhere**, **This drive**, **This folder** (with everything below
it) or **Only this folder, not below**. The part beside the list shows a look inside the selected file and what can
be done with it.

Before you type, the box shows your last two searches, two apps or folders you use often, and the commands for the
settings and the terminal. The searches are kept only until the window closes.

A command that cannot run now is grey and says why, for example "Select something first".

### Filters

**Filter** narrows the results by kind, date of the last change, size, tag, or what a file says about itself. It
writes words into the box, which you can also type:

| Type | To find |
|---|---|
| `type:photo`, `type:music`, `type:video`, `type:document`, `type:folder`, `type:pdf` | One kind, or one ending. `kind:` and `ext:` work too. |
| `size:>10mb`, `size:<1gb` | Files above or below a size |
| `date:week`, `date:2024`, `date:2024-05-31`, `date:>2024-05` | Changed within a day, week, month or year, in a year, on a day, or after a month. `changed:` is the same. |
| `path:work` | Items in a folder whose path has this in it |
| `tag:tax`, `tag:"my tag"` | Items with this tag |
| `title:`, `artist:`, `album:`, `genre:`, `author:`, `camera:`, `taken:2024-05-31` | Music, documents and photos by their details. Use quotation marks for several words. |
| `*.jpg`, `report?.pdf` | Names that fit a pattern |
| `regex:\d{4}` | Names that fit a regular expression |

Filters can be put together. A filter that the app does not know is named in a message.

### Text inside files

Choose **Inside**, or type `text:` and then the words. A file fits when all words are somewhere in it. Words in
quotation marks count as one. `pattern:` takes a regular expression.

- Plain text of any encoding is read, and documents such as PDF, Word, Excel, PowerPoint, OpenDocument and RTF,
  through the filters that Windows and Office install.
- Files above 100 MB, files without text and files that are only online are passed over. The box says how many.
- Without more, the files are read one by one, in the open folder and below. Choose **Everywhere** for more.
- "Find text inside files at once" in Settings, page "Search", keeps a list for the folders you add there, so that
  the answer comes at once. It is off at first. The list waits while the PC runs on battery or is busy. Each file is
  read again before it is shown, so a result is never out of date.

### Saved searches and results as a folder

**Show the results as a folder** (Alt+Enter) opens what was found like a folder: sort it, select in it and work with
the files. It shows up to 5,000 items.

**Save this search** (Ctrl+S) keeps the words and the folder under a name. A saved search is in the search box under
"Tags and collections". Opening it shows what the words find now. Right-click it to change or remove it.

### Windows Search

"Search box asks" in Settings, page "Search", can be set to **Windows Search first**. Then a plain search by name
asks the search of Windows. When that finds nothing or does not answer, Undofold looks itself and says so.

### What changed

"What changed" in the search box lists the files and folders that were added, renamed or deleted: today, in the last 7
or 30 days, or as far back as the app has watched. A click shows the item in its folder. What happened while Undofold
was closed is found at the next start and marked "While Undofold was closed", because its time is not known. The list
keeps the newest 10,000 changes of each drive.

### Where the space went

"Where the space went" in the search box, or in the menu of a drive, shows a map of the drive. Each folder and file is
a box, as large as the room it takes. A click looks into a folder, and beside the map are the largest files.

- Windows can show other numbers. Files that are compressed count with their full size here, files that are only online
  count as nothing, and a file with several names counts once.
- **Clean up** lists temporary files that nobody touched for 7 days, the caches of a few well-known programs, and
  downloads older than 90 days.
- **Empty folders** lists folders without any file, at any depth. A folder with only a hidden file is not empty. Folders
  of Windows and of programs are left out.

Nothing is deleted without a tick and a yes. Deleted files go to the Recycle Bin, so the room is free when it is
emptied.

### The list of file names

Search is fast on every drive because Undofold keeps a list of all file names in memory. It reads your drives in the
background after the start and then follows every change. While drives are still being read, the box says so, and
the results grow.

- The list holds names, sizes and dates. It does not read what is inside your files. The list for
  [text inside files](#text-inside-files) is another one, and is off until you turn it on.
- Changes that happened while the app was closed are taken from the list of changes that Windows keeps for a
  drive. Only when that does not reach back far enough is the drive read again.
- It covers internal drives and USB drives. Network drives are not in it.
- Settings, page "Search", shows how many files it holds and how much memory and disk space it uses. There you can
  leave out a drive, build the list again, or turn it off.
- Turned off, the list is removed from memory, and its file on the disk can be deleted on the same page. Search then
  reads the open folder and the folders below it, which is slower.

## Tags and collections

A **tag** is a mark with a name, a colour and a shape. A **collection** is a list of files and folders from any
place. A **note** is a text of your own about one item.

- Right-click one or more items and choose **Tags** or **Collections** in More. Tick a list, or make one with "New
  tag" or "New collection". **Note** is there for a single item.
- A tag has one of seven colours and five shapes, so it can be told apart without colour. An item shows the shapes
  of its tags beside its name, and a sign when it has a note.
- **Tags** and **Collections** are sections of the sidebar. A tag or a collection opens like a folder. "Take out of
  this list" in the menu removes an item from it. The file itself stays where it is.
- `tag:` in the search box finds tagged items.
- Tags, collections and notes are kept in the app's own database, not in your files. They follow an item that you
  move or rename, in Undofold and, on drives of this PC, also in other programs. A copy has none. A deleted item
  gets them back when it is restored.
- Removing a tag or a collection asks first and never touches a file.
- They are not for items in archives or on servers.

## Preview

Select a file and press Space. The preview opens over the window. Space or Esc closes it, and Left and Right go to
the file before and after.

| Kind | What the preview shows |
|---|---|
| Pictures | Every format Windows has a codec for on this PC. JPEG, PNG, GIF, BMP and TIFF always work. HEIC, AVIF and camera RAW files need the matching extension from the Microsoft Store. |
| SVG drawings | The drawing. What it links to is never loaded. |
| Text and code | Any file that is text, of any size. Only the part on screen is read. UTF-8, UTF-16 and Windows-1252 are recognised. |
| Markdown | The formatted text, up to 1 MB, with pictures that lie beside the file |
| CSV and TSV | A table |
| JSON | A tree of its values that folds |
| PDF | The pages. Select and copy text, search with Ctrl+F, and open files with a password |
| Fonts | Pages of their letters |
| Icons | All sizes of the icon |
| 3D models | STL, OBJ, PLY, glTF and 3MF. Drag the model to turn it. |
| Sound and video | A player, for what Windows can play on this PC |
| Office documents and more | What the preview of an installed program draws, such as Office |
| Archives | The list of what is inside, with sizes |
| Anything else | Its icon and "No preview". **Open** starts its app. |

PDF, fonts, icons, models, sound and video are opened by a program of their own, which has no rights on your PC. A
damaged file can only end that program, and the preview then says so.

| Do this | With |
|---|---|
| Previous or next file | Left, Right |
| Zoom in, zoom out | +, - |
| Show the whole picture, page or model | 0 |
| Turn the picture | R |
| Move a zoomed picture, or turn a model | Up, Down, Shift+Left, Shift+Right, or drag |
| Scroll text, pages, tables and lists | Up, Down, Page Up, Page Down, Home, End |
| Search in a PDF | Ctrl+F, then F3 and Shift+F3 |
| Select all text of a PDF, copy the selected text | Ctrl+A, Ctrl+C |
| Copy the cell of a table or the value of a tree | Ctrl+C |
| Fold or unfold a value of a tree | Enter |
| Play or pause | K |
| Sound off or on | M |
| Louder, quieter | Up, Down |
| 5 seconds back or on | Shift+Left, Shift+Right |
| To the start, to the end | Home, End |

Below a picture, a strip shows the other pictures of the folder. The buttons open the file, share it, turn a
picture, delete a picture to the Recycle Bin, or copy the whole text. Turning changes only the view, not the file.

A file that is only online is not downloaded for a preview. An animated picture shows its first frame. A picture
with more than 250 million pixels is not shown. A very large table or tree shows only its beginning and says so. A
video starts paused.

In the preview, three more ways to look at a file:

- **Details** (I): what a photo, a song or a document says about itself, with its size and dates.
- **Bytes** (B): any file as numbers and letters, at any size.
- **Copy the text in the picture**: Windows' own reader looks for text on this PC, in the languages you have set in
  Windows. When it cannot read one of them, the preview names it.

A folder shows how many files and folders are inside, their size, and the newest files.

Thumbnails in the folder views come from the same sources: Undofold makes them for pictures, and for videos and
other files it shows what Windows and your installed programs offer.

## Archives

An archive opens like a folder: double-click it, look around, preview files and copy them out.

| Kind | Open | Make and change | Password |
|---|---|---|---|
| zip | Yes | Yes | Yes |
| 7z | Yes | Yes | No |
| tar, also with gzip, bzip2, xz or zstd | Yes | Yes | The format has none |
| rar, cab, iso, lha | Yes | No | No |
| One packed file, such as `.gz`, `.xz` or `.zst` | Yes | No | No |
| Cut into parts (`.001`, `.part1.rar`, `.r00`) | Yes | Only made | As above |

Windows itself reads and writes these formats. An archive inside an archive opens too, up to eight deep.

**Extract** in the right-click menu:

- **Extract here** puts the content straight into the folder.
- **Extract to "name"** makes a folder with the name of the archive.
- **Extract smart** makes that folder only when the archive has more than one item at the top.
- **Extract to…** asks for the folder.
- Inside an open archive, the same menu extracts only the selected items. Dragging them out copies them.

**Make an archive** packs the selected items. Choose zip, 7z, or tar with zstd, one of three sizes from fast to
small, a password (zip only; the names stay readable), and whether to cut it into parts of 25 MB, 100 MB, 700 MB or
4 GB.

**Change an archive.** In a zip, 7z or tar file you can paste and drop files in, make a new file or folder, rename
and delete. Undofold writes a new archive, moves the old one to the Recycle Bin and gives the new one its name.
Archives of other kinds, in parts or inside another archive can only be read.

**Test the archive** reads everything, writes nothing, and names each damaged file.

Good to know:

- A password is asked for when it is needed. The app remembers it until it closes and never saves it.
- An archive that would become very large for its size asks before it is extracted. Such archives are sometimes
  made to fill a drive.
- Names that would lead out of the folder are left out, and links are never made. Extracted files keep the mark of
  a download, so Windows still warns before it runs one.
- A file opened from inside an archive is a copy that can only be read. Extract it to change it.
- Other programs cannot look into an archive. Cut, Open with, Properties, a terminal, tags, checksums and add-ons
  need the files extracted first, and the menu says so. A file above 1 GB is not previewed while it is inside.
- Extracting, making and changing can be undone.

## Duplicates, compare and sync

All three are in the search box (Ctrl+K) and in the right-click menu. They work on drives, not in archives
or on servers.

### Find duplicates

"Find duplicates" looks through the open folder and everything below it for files with the same content. The size
is compared first, then a checksum of the content. Empty files, links, files that are only online, and the folders
of Windows and of programs are left out.

Each group shows its files, and how much room the copies take. **Keep** marks the newest, the oldest or the one with
the shortest path to stay, and each row can be switched by hand. One file of a group always stays. **Delete
copies** compares each copy once more with the file that stays, byte for byte, and then moves it to the Recycle
Bin. Undo brings the copies back.

### Compare

Select two files or two folders and choose "Compare". Without a selection, the two sides of a split tab are
compared.

- **Two folders** are compared by name, size, date or content. The list shows what is the same, only on one side,
  newer on one side, or different. **Copy to left** and **Copy to right** bring the chosen rows over. Links, and
  folders that Windows does not let you read, are left out and counted.
- **Two files** are shown side by side: texts line by line, with buttons to the previous and the next difference,
  or two pictures. A text may have 8 MB at most.

### Sync folders

Select two folders, or open them on two sides, and choose "Sync folders".

- The direction is a choice. One names your two folders, such as **Design to Archive**, and makes the right folder
  like the left one. **Both ways** brings what is new or changed on one side to the other.
- The page first shows the plan: what will be copied, replaced and deleted. Every row can be changed. Nothing
  happens until you press **Sync now**, and nothing ever runs by itself.
- Files are compared by size and date. After a sync the app remembers how both sides were. That is how it tells a
  deleted file from a new one the next time. The first sync in both ways deletes nothing.
- When a file changed on both sides, or was deleted on one and changed on the other, the row waits for your choice.
- When a side is suddenly empty, nothing is changed, and the page asks whether the drive is the right one.
- Replaced and deleted files go to the Recycle Bin. On a drive without one, they go to a folder `Undofold kept
  files` inside the synced folder.
- When something would be deleted, **Sync now** asks first and says how many items. If files change while it asks,
  nothing is synced and the page shows the new list.
- One undo takes a whole sync back.

## Sharing with devices nearby

Ctrl+Shift+S, **Share** in the right-click menu, or the button at the bottom of the sidebar opens the Share panel
with the selected files. Nothing has to be installed on the other device. Both devices must be in the same Wi-Fi or
network. The internet is not used.

| Other device | How | Private on the way |
|---|---|---|
| Android phone or tablet | Quick Share. Open Quick Share on the phone and let everyone nearby see it. Click the device in the panel. | Yes |
| Any phone with a camera and a browser, such as an iPhone | **Use a QR code**. Scan it with the camera, and the files are on a page to save. | No. Use a Wi-Fi that you trust. |
| PC with Undofold | Open the Share panel there, or turn on **Always receive** there. Click the PC in the panel. | Yes |
| Windows PC without Undofold | Click the PC, and the sharing of Windows opens and does the rest. Nearby sharing must be on at the other PC. | As Windows does it |

- With Quick Share, and between two PCs with Undofold, both screens show the same code. Check it, and accept on
  the other device.
- A QR code works once, for one phone, and for ten minutes. The page also has "Save all as one zip file".
- Up to 1,000 items go at once. A folder goes as one zip file.
- With Bluetooth on, more phones notice the PC. It works without.
- If a phone cannot open the page, allow Undofold in the firewall of Windows. **Firewall** in the panel opens that
  page. Undofold never changes the firewall itself.

**Receiving.** Open the panel without files and use a QR code, and the phone's browser can send files to the PC.
An Android phone can send with Quick Share while the panel is open. With **Always receive** on, nearby devices see
the PC whenever a window of Undofold is open. It is off at first. Before anything is saved, the panel shows who
sends, what and how much, with **Accept** and **Decline**. Files are saved in Downloads, never over a file that is
there, and with the mark of a download. A file from a Windows PC without Undofold is received by Windows itself.

**Remembered devices.** After a transfer between two PCs that both have Undofold, a line below it says: "If both
PCs showed 1234, press Remember on both. Then no code is needed next time." Press **Remember** on both PCs, and
only if both showed the same code.

- From then on the PC is first in the list and marked "Remembered device". It proves who it is with a key, so there
  is no code to compare. You still accept what it sends.
- It works only when both PCs pressed Remember.
- Settings, page "Network", lists them under "Remembered devices". **Save its files without asking** saves what
  that PC sends in Downloads at once, without **Accept**. It is off at first. Whoever uses that PC can then put
  files into your Downloads. The bin beside it forgets the PC.
- Up to 24 PCs are remembered. With one more, the oldest goes. A PC with the same name takes the place of the old
  one.
- Phones cannot be remembered, because Quick Share gives no proof of who a phone is. A private window and a copy
  that runs from a folder remember nobody.
- The list belongs to this PC. Settings that your PCs share do not carry it.

**After a lost connection.** What happens depends on the other device:

| Between | After the connection is lost |
|---|---|
| Two PCs with Undofold | The panel says "The connection was lost. Send the files again, and they go on from there." Files that had arrived whole are not sent again, and the file that was cut off goes on where it stopped. A folder goes as a zip file and starts again. |
| A phone's browser sending to the PC | The page says "The connection was lost. Trying again…" and tries for about a minute. Keep the page open. The file goes on where it stopped. After that minute the unfinished file is removed. |
| A phone's browser taking files from the PC | The browser decides whether it goes on with a download. The PC lets it, except for a zip file. |
| An Android phone and the PC, with Quick Share | The files start again. The unfinished file is removed. |

Between two PCs, the unfinished file waits in Downloads under a name that ends with `.part`. Send the same files
again, from the same place and unchanged, to go on. A changed file starts again. When nobody goes on within 7 days,
the `.part` file is removed the next time the Share panel opens or receiving starts. It is also removed when the
next try is cancelled, or fails for another reason than a lost connection. A `.part` file that was changed in
between is left alone, and the file starts again. A private window and a copy that runs from a folder keep no
`.part` file.

## Home

Home shows what you may need next:

- **Continue**: files and folders you worked with lately, as cards with a look inside
- **New on a USB drive**: the newest files on each USB drive or card that is connected
- **Apps**: apps you used lately
- **Open together again**: files and apps that you used at the same time, with **Open all**
- **New downloads**: what came into your Downloads folder in the last 7 days, with the website it came from. **Move
  to Pictures** (or Videos, Music, Documents) files it away in one click, and Undo brings it back. A download that is
  still running is shown as running and is never moved.
- **Recent**: a list of recent files
- **Drives**: each drive with its free space. A line below it warns when Windows says that the disk is failing.
  **Eject** makes a USB drive, a card or a disc safe to take out.

Each item says why it is there, for example "Edited today", "Opened on 5 of the last 30 days" or "Often used around
this time". The website of a download is the one that the browser noted beside the file. Without such a note, only
the time is shown.

Right-click an item, or press Shift+F10, to open it, open it in a new tab, show it in its folder, pin it, or ask
"Why is this here?". The same menu hides things for good: never suggest this file, this folder and everything in it,
its parent folder, all files of this type, or this app. A message with **Undo** follows. The rules are listed in
Settings, page "Start and Home", under "Never on Home", where each can be removed.

Home is built on your PC from two sources: what Windows remembers about recently used files and apps, and what you
open in Undofold. [privacy.md](privacy.md) has the details.

## Tabs and two sides

| Do this | With |
|---|---|
| New tab | Ctrl+T |
| Close tab | Ctrl+W, or a click with the middle button |
| Reopen the tab closed last | Ctrl+Shift+T |
| Next, previous tab | Ctrl+Tab, Ctrl+Shift+Tab |
| Move the tab left, right | Ctrl+Shift+Page Up, Ctrl+Shift+Page Down |
| New window | Ctrl+N |
| Two sides | Ctrl+Shift+P |
| One below the other | Ctrl+Shift+D |
| Go to the next side | F6 |
| Swap with the other side | Ctrl+U |
| Copy the selection to the other side | Shift+F5 |
| Move the selection to the other side | Shift+F6 |

Right-click a tab to duplicate it, pin it, move it to a new window or close it. A pinned tab is not closed by a
middle click or a double-click. Drag a tab to change its position, onto another window to move it there, or out of
the title bar to give it its own window.

Each side of a split tab has its own folder and its own history. Ctrl+Shift+P again keeps only the active side. Both
sides can be divided once more with Ctrl+Shift+D, so a tab shows up to four folders. With three or four, copying and
moving go to the one you were in before. It has a small sign in its title.

The next start brings back your windows and tabs, with both sides, the way back, scroll position and selection. A tab
whose folder is gone opens at the nearest folder that still exists. Settings, page "Start and Home", can start with
Home or Downloads instead. "Bring back the tabs of last time" in the search box then still opens them.

If the app closes unexpectedly while it brings tabs back, the next start opens Home and offers them with a button.
Ctrl+Shift+T opens up to 25 closed tabs again, the newest first.

## Workspaces

A workspace is a set of tabs with a name, such as "Taxes" or "Photos". Open what belongs together, press Ctrl+K and
choose "Save these tabs as a workspace". The name then stands beside the tabs.

Ctrl+K lists all workspaces. Choosing one shows its tabs in this window, with both sides of split tabs and the
folders you were in. The workspace you leave remembers how you left it. If you leave tabs that belong to no
workspace, Ctrl+Shift+T brings them back.

Click the name beside the tabs to rename or remove the workspace. Removing it keeps the tabs open, and no file is
touched. A workspace is open in one window at a time.

## Terminal

Ctrl+J shows a terminal below the files. It runs PowerShell 7 when that is installed, and else Windows PowerShell.
When you go to another folder, the terminal goes there too. It never does so while a program runs in it or while a
command is half typed. Then it follows as soon as the next command can be typed.

| Do this | With |
|---|---|
| Show the terminal, or put the keyboard in it | Ctrl+J |
| Hide it. What runs in it goes on. | Ctrl+J in the terminal |
| Copy what is selected, or stop what runs | Ctrl+C |
| Paste | Ctrl+V |
| Scroll | The mouse wheel, Shift+Page Up, Shift+Page Down |

A double-click selects a word and a triple click a line. All other keys go to PowerShell, apart from those with
Ctrl+Shift and Ctrl+Tab. The cross in the corner ends the terminal and everything that runs in it, and so does closing
the window. Settings, page "Look", has the height.

There is one terminal for each window. Text can be selected with the mouse, but clicks do not reach the programs
that run in it.

Shift+F4 still opens a terminal in a window of its own. In an archive and on a server, where no other program can work,
the terminal stays in the folder where it was.

## The command undofold

`undofold` opens and controls Undofold from a terminal. The installer asks whether terminals should find it from every
folder. With the zip version, see [Install](#install). In Git Bash, type `undofold.com`.

```text
undofold .                                     opens this folder
undofold --tab D:\Photos                       in a new tab (--window, --pane: a new window, beside what is shown)
undofold --select notes.txt                    shows the file selected in its folder
undofold --select notes.txt --run copy_path    runs an action on that item
undofold --actions                             lists all actions
undofold --help                                everything else
```

The words of File Explorer work too, such as `/select,C:\a.txt`. An action runs in the window used last and asks
the same questions as a click. `undofold` ends with 0 when it worked, 1 when Undofold did not start or answer, 2 for a
wrong option or action, 3 when nothing is at the path, and 4 when the action is not possible now.

## Servers and Linux

Folders on other computers open beside your own, in the same list. **Connect to a server** is in the section
**Elsewhere** of the sidebar and in the search box (Ctrl+K).

| Kind | Used for | Private on the way |
|---|---|---|
| SFTP | Linux and other servers that allow SSH | Always |
| FTP | Old servers and some devices | Never |
| WebDAV | Nextcloud, many network drives | Yes, unless "Without encryption" is on |
| S3 | Storage of Amazon and of others with the same protocol | Yes, unless "Without encryption" is on |

Give the server a name and an address. A whole address such as `https://me@files.example.com:8443/shared` can be
pasted: its parts go to the right boxes. A connection that is not private says so in the form and in the sidebar.
SFTP can use a key file, and needs "OpenSSH Client", an optional part of Windows that is usually there.

**Password.** Windows keeps it in its Credential Manager, never the app. Without "Remember the password" it is
forgotten when you sign out of Windows. When a server wants a password that is not there, the app asks.

**The right server.** The first time, SFTP shows the key of the server and asks whether it is the right one. If a
known server has another key later, nothing is sent, and the app warns you. Servers with encryption on the web must
prove who they are with a valid certificate. There is no way to go on without one.

**Change or remove.** Right-click the server in the sidebar, or press F2 or Delete on it. Removing it changes nothing
on the server.

What works there: open, copy and move in both directions, rename, delete, new folder and new file, two sides, tabs,
undo and preview. A few things are different:

- A lost connection is made again by itself, and a copy goes on where it stopped. Over WebDAV, a file that is sent to
  the server starts again from its beginning.
- Servers have no Recycle Bin. Deleting and replacing are for good, and the app asks first.
- A file opens as a copy that can only be read. To change it, copy it to this PC and back.
- The app cannot see changes that others make. F5 shows them.
- Tabs of last time that lead to a server connect when you go to them, and not before.
- Search does not look on servers. The filter (Ctrl+F) works.
- Other programs cannot use these folders, so a terminal, File Explorer, Properties, and pasting or dragging into
  other programs do not work there. Copy the files to this PC first.
- Links to folders inside a copied folder are left out, and the end of the copy says so.

**Linux.** Systems of the Windows Subsystem for Linux are in the same section. Opening one starts it. The details
panel shows the rights and the owner of a file there, and a terminal opens inside the system.

## Recycle Bin

The Recycle Bin in the sidebar lists your deleted items, with the folder each one came from.

- **Restore** puts the selected items back. An item has to be restored before it can be opened.
- **Delete forever** removes the selected items for good, after a question.
- **Empty Recycle Bin** removes everything in it, after a question. With deleted items of more than one drive, the
  right-click menu can also empty the bin of only one of them.

## Photos

"Photos" in the sidebar shows the photos and videos of your folders together, the newest first, by month. At first
these are the photos of your Pictures folder. Choose others in Settings, page "Files and folders", with "Folders with
photos". The date is the one the camera wrote into the photo. Without one, a date in the file name counts. Photos
without either are together at the end.

A photo here is the file itself: opening, copying, renaming and deleting work as in its folder.

### Importing from a camera or phone

**Import photos** is in Photos and in the search box (Ctrl+K). Connect a camera, a phone or a memory card, and unlock
the phone. The page says how many photos are new.

- **Import** copies the new ones into a folder for each day, such as `2024\2024-01-02`. Photos without a date go into
  the folder "No date". Nothing on the camera is changed or deleted.
- A photo that is already in the folder you import to, with the same name, size and date, is skipped. When only the
  name and one of the others are the same, the content is compared.
- When the phone locks or is unplugged, the import waits. **Try again** goes on where it stopped.
- **Show files** opens a memory card as a folder, or lists what is on a phone. Choose files and folders there and
  press **Copy to a folder**.
- Undo takes the imported photos away again. The folders made for the days stay.

"Offer import when a camera is plugged in" in Settings, page "Windows", adds Undofold to the choices of Windows'
AutoPlay. Windows still decides, or asks, what happens.

## Ejecting a drive

**Eject** is on Home and in the right-click menu of a drive in the sidebar. Undofold closes what it has open there
itself. When a copy to or from the drive is running, it waits and says so. When another program has a file open on the
drive, the message names that program.

## In place of File Explorer

Undofold can open folders in place of File Explorer. This is off until you turn it on in Settings, page "Windows",
with "Open folders with this app".

When it is on:

- Folders and drives that other programs open, and Win+E, open in Undofold. "From other apps" in Settings decides
  whether they open in a new tab or a new window.
- When another program opens the Control Panel, a phone, a library, a zip file or a network place, that still opens in
  File Explorer.
- The desktop and the taskbar stay with Windows. File Explorer is not changed or removed, and still opens with
  Win+R and `explorer`.

The switch changes only settings of your own Windows account and needs no administrator rights. What was there
before is kept and put back exactly.

Ways back:

1. The same switch in Settings.
2. `Undofold.exe --give-back` in a terminal.
3. `Give folders back to File Explorer.cmd` beside the program. It works when the app does not start.
4. Removing the app. The uninstaller gives folders back first.

If the page says "Needs a repair", only a part of the change is in place. **Repair** completes it, and **Back to File
Explorer** takes it back. The app looks for this when it starts, and asks you then.

## Settings

Ctrl+, opens Settings in a tab. "Find a setting" searches all pages. Every change counts at once.

### Look

| Setting | Choices | Default |
|---|---|---|
| Language | Automatic (as Windows), English, Deutsch. The command `undofold` follows it too | Automatic |
| Theme | Automatic (as Windows), Light, Dark | Automatic |
| Own theme | None, your theme files, New theme | None |
| Accent | Blue, Teal, Green, Orange, Red, Purple | Blue |
| Folders | Yellow, or in the accent colour | Yellow |
| Blur | Off, Low, Medium, High | High |
| See-through | 0 to 60% | 20% |
| Shadow | 0 to 100% | 50% |
| Animations | On (as Windows), Off | On |
| Speed | 0.5x to 2x | 1x |
| Movement | 0 to 100% | 50% |
| Text size | 12 to 20 px | 14 px |
| Row height | 28 to 60 px | 40 px |
| Large targets for fingers | Automatic, On, Off | Automatic |
| Corners | 0 to 28 px | 20 px |
| Sidebar width | 180 to 360 px | 220 px |
| Terminal height | 120 to 600 px | 260 px |

A small sample on the page follows every slider. Blur and See-through need Windows 11 version 22H2 or newer with
transparency effects turned on, and they show only when the theme is the same as the theme of Windows. With
Animations on, the app follows the animation setting of Windows.

What you set in Windows under "Accessibility" is followed at once, also while Undofold runs: a contrast theme with its
colours, the text size, and "Animation effects" turned off. A contrast theme comes before your own colours, makes
everything solid and draws lines in place of shadows.

### Files and folders

| Setting | Choices | Default |
|---|---|---|
| Hidden files | On, Off | Off |
| File name endings | On, Off | On |
| Protected Windows files | On, Off | Off |
| Git branch and changes | On, Off | On |
| Sort by | Name, Changed, Type or Size, in either direction | Name, A to Z |
| Group by | Nothing, Last change, Type, Size, First letter | Nothing |
| Folders first | On, Off | On |
| New folders open as | List, Only names, Icons, Tiles, Columns | List |
| Remember the view of each folder | On, Off | On |
| Dates in full | On, Off | Off |
| Mark what changed today, Mark files over 1 GB, Mark each type of file | On, Off for each | Off |
| Checksums | On, Off. Shows the column. | Off |
| Entries of other programs | On, Off. What other programs add to the right-click menu. | On |
| Other programs with trouble | Programs that were too slow or stopped working in the menu, each with a switch to use it again | Empty |
| Terminal here opens | Windows Terminal, PowerShell, Command prompt, Linux | Windows Terminal |
| Icon size | 64 to 192 px | 96 px |
| Details panel | On, Off | On |
| Free space in the sidebar | On, Off | On |
| Buttons | The buttons above the files. Move them up and down, remove them, and **Add** others or a space. **Usual buttons** brings the first set back. | |
| Folders with photos | The folders shown in Photos | Your Pictures folder |
| Import to | Where imported photos go | The first of the folders with photos |
| Open in editor | The code editors found on this PC | The first one found |

An editor is used by "Open in editor" in the right-click menu and by Ctrl+Shift+O. Without a selection the open folder
opens in it.

### Start and Home

| Setting | Choices | Default |
|---|---|---|
| Open with | Last tabs, Home, Downloads | Last tabs |
| Start with Windows | On, Off. Starts the app without a window when you sign in. | Off |
| Keep ready in the background | On, Off. After the last window closes, the app stays in memory so that the next window opens at once. | On |
| Show Home | On, Off. When off, Downloads takes its place. | On |
| Continue, New on USB drives, Apps, Open together again, New downloads, Recent files, Drives | On, Off for each part of Home. The arrows change their order. | On |
| Files shown | 4 to 20 | 8 |
| New tab opens | Home, The same folder | Home |
| From other apps | New tab, New window | New tab |
| Double-click a tab to close it | On, Off | Off |
| Never on Home | The list of your "never suggest" rules. **Add a folder** adds one. | Empty |

### Search

| Setting | Choices | Default |
|---|---|---|
| Look in | One switch for each drive | All on |
| Apps | Show apps among the results | On |
| Windows settings | Show pages of Windows Settings among the results | On |
| Files that Git ignores | Show them among the results | On |
| Starts in | Everywhere, The open folder | Everywhere |
| Find files by name at once | The list of all file names: On, Off | On |
| Search box asks | This app, Windows Search first | This app |
| Find text inside files at once | On, Off, with the folders you add. See [Text inside files](#text-inside-files). | Off |

Below the switch the page shows the state of the list, its size in memory and on the disk, **Build again**, and
**Delete** while it is off. **Explore** shows what the list knows about your drives: which kinds of files take the
most room, the largest files and the newest.

The list for text inside files is saved on this PC only. It holds the names of the files in your folders, the letters
each file holds, and the whole text of documents. **Turn off and delete** removes it.

### Keys and mouse

| Setting | Choices | Default |
|---|---|---|
| Open with | One click, Two clicks | Two clicks |
| Middle click a folder | New tab, New window | New tab |
| Back and forward buttons | On, Off | On |
| Double-click empty space to go up | On, Off | Off |
| Scrolling on the stack opens it | On, Off | On |
| Two fingers sideways go back | On, Off | On |
| Swipe distance | Shortest to Longest | Short |
| Backspace | Goes back, Goes up | Goes back |
| Typing letters | Jumps to a file, Filters | Jumps to a file |
| Show or hide this app, from every app | Off, Ctrl+Shift+Space, Alt+Shift+Space, Windows+Shift+E, Ctrl+Shift+F12 | Off |

With such keys, Undofold comes to the front from any app, and goes away again when it is in front. When another app
has the keys already, the page says so.

The page also lists the most important shortcuts.

### Own themes

**New theme** makes a file with all the colours you see now, each with its name, and opens it in a text editor. Every
time you save it, the colours change in Undofold. Colours are written like `#1A2B3C`, and one you remove is ours
again. When there is a mistake in the file, the last colours stay and Undofold says what is wrong. The files are in
`%LOCALAPPDATA%\Undofold\themes`.

### Shortcuts

Every action has a row with its keys. Click the keys and press the new ones: one press such as Ctrl+J, or two after
each other such as Ctrl+K Ctrl+S. When the keys belong to another action already, its name shows, and **Use here**
takes them over. **Start with the keys of** gives all actions the keys of File Explorer, Total Commander, Finder (with
Ctrl in place of Command) or Vim. Your own keys stay on top. **No keys** leaves an action without a shortcut, **Usual
keys** brings back what it had at first, and Esc changes nothing. Menus, buttons and the search box show the new keys
at once.

In a text box, letters and the keys for editing text always write and edit.

### Preview

| Setting | Choices | Default |
|---|---|---|
| Thumbnails | On, Off | On |
| Code text size | 10 to 24 px | 14 px |

### Copy and delete

| Setting | Choices | Default |
|---|---|---|
| Same name | Ask me, Keep both, Skip, Keep newer, Replace | Ask me |
| Tell me when long work is done | On, Off | On |
| Check every copy against the original | On, Off | Off |
| Keep creation dates and permissions | On, Off | Off |
| Let other apps go first while copying | On, Off | Off |
| Ask before deleting | On, Off | Off |
| Use the Recycle Bin | On, Off | On |

With "Use the Recycle Bin" off, Delete removes items for good, and the app asks each time.

The three switches about copies count on drives, not on servers or in archives. With "Check every copy against the
original", each copy is read back from the drive and compared before it gets its name. A copy that differs is
removed, and the original stays.

### Network

**Connections** lists every connection that the app or one of its plugins made: with which computer, what for, when,
and how much was sent and received. The list stays on this PC. **Clear list** removes it.

**Remembered devices** lists the PCs that you remembered for sharing, the newest first. Each has the switch "Save
its files without asking", which is off at first, and a bin that forgets the PC.
[Sharing with devices nearby](#sharing-with-devices-nearby) has more.

### Add-ons

An add-on is a small program of somebody else that adds rows to the right-click menu, columns to lists, or previews.
"Choose…" installs one from a zip file, after it says what the add-on may do. Each runs shut in: it reaches no network,
no other program, and no files but those it is asked about. New files that it makes are saved only after a question.

A switch turns each add-on off, and "Remove" deletes it. One that is too slow or stops working three times in a row is
switched off, and a message names it. Its columns are in lists with enough room, for the files they are made for, and
not with two sides. In archives and on servers there are no add-ons and scripts. [add-ons.md](add-ons.md) explains how
to write one.

**Scripts** are your own PowerShell files. "Open the folder" shows where they go. A file such as `Zip it.ps1` is then
under Scripts, in More of the right-click menu, for files and folders, and gets their full paths as its arguments
(`$args`). It runs without a window, and the menu shows "Stop" for it meanwhile. After an hour it is ended. A script may
do everything you may do, so only put in what you trust. A script from the internet needs a signature, or has to be
unblocked in its properties.

### Windows

| Setting | What it does |
|---|---|
| Open folders with this app | See [In place of File Explorer](#in-place-of-file-explorer). Off by default. |
| Pins and options of File Explorer | **Bring over** adds the pins of File Explorer and takes over how it shows folders. What you have changed in Undofold stays, and nothing comes twice. File Explorer itself is not changed. |
| Offer import when a camera is plugged in | Adds Undofold to the choices of AutoPlay. See [Photos](#photos). Off by default. |
| Receive from nearby devices while a window is open | See [Sharing](#sharing-with-devices-nearby). Off by default. |
| Recent folders in Open and Save windows | Puts a button below such windows of other apps, while Undofold runs. It opens a list of the folders you used last, and Ctrl+G does the same. Off by default. |
| Quit completely | Ends the app, also the part without a window. |
| Version | The version of the app, and a button that looks for a newer one. See [Updates](#updates). |
| Look for a newer version once a day | Asks GitHub once a day and tells you in a short message. It never downloads anything by itself. Off by default. |
| Settings file | Opens `settings.json` in a text editor. |
| Take settings along | **Export** writes the settings to a file, **Import** takes them over from one. The place of the window, the index, starting with Windows and pins stay as they are on this PC. |
| Same settings on all PCs | Choose a folder that a cloud drive or another program keeps in step. Every PC that uses the same folder has the same settings. When two PCs change them at the same time, the newest win and the others are kept there as a copy. |
| Logs and crash reports | **Look** shows every line that a report has: crashes and the newest logs, all without names of files. **Save** writes exactly that to a file. Nothing is sent. |
| Show frame times | Shows in a corner how long the window took to draw the last time, and the slowest of the last 120 times. |
| All settings: Reset | Sets everything back to the defaults, after a question. What you made yourself stays: servers, rules for folders, saved rename steps, your own commands and add-ons. |

The settings file can be edited by hand. The app takes over a saved edit at once. If the file has a mistake, the last
good settings stay in use and a message says so.

### Updates

Undofold never looks for a new version by itself, unless you turn on "Look for a newer version once a day". The
button beside **Version** looks when you press it.

- The app reads a small file from the releases page of the project on GitHub. It does not say which version you
  have. [privacy.md](privacy.md) has the details.
- When a newer version is out, **What is new** opens its page. **Download** fetches the setup, and **Install and
  open again** replaces the app. That waits until no files are being copied, moved or deleted.
- Each update is signed by the owner of the project. The app checks this after the download and again right before
  the setup starts, and installs nothing else.
- If the setup does not work, the old version runs on and says so at the next start.
- The zip version does not replace itself. **What is new** shows where to download the new one.
- The app does not find the beta 0.1.3 or offer it. Download it from the releases page and install it over the
  old version. Your settings stay.
- A private window does not look once a day.

## Keyboard shortcuts

F1 shows the most important shortcuts. Every action shows its shortcut in the search box (Ctrl+K). The tables
below show the usual keys. All of them can be changed in Settings, page "Shortcuts".

Everything can be reached with the keyboard: an action has a shortcut, or it is in the search box. Controls have a
visible focus and a name for screen readers, and a screen reader says how a copy, a move or a delete ended. Few
screen readers were tried so far. See [New and little tried](#new-and-little-tried).

### Ten to learn first

| Shortcut | Action |
|---|---|
| Ctrl+K | Search and commands: files, apps, settings and every action |
| Space | Preview the selected file |
| Ctrl+Z, Ctrl+Y | Undo, redo |
| F2 | Rename one item or many |
| Ctrl+F | Filter this folder |
| Alt+D | Type a folder path |
| Ctrl+T, Ctrl+W | New tab, close tab |
| Ctrl+Shift+P | Two sides |
| Ctrl+J | Show or hide the terminal |
| Ctrl+, | Settings |

### Window

| Shortcut | Action |
|---|---|
| F1 | Keyboard shortcuts |
| Ctrl+K, Ctrl+E, F3 | Search and commands |
| Ctrl+, | Settings |
| Ctrl+N | New window |
| Ctrl+T | New tab |
| Ctrl+W | Close tab |
| Ctrl+Shift+T | Reopen the tab closed last |
| Ctrl+Tab, Ctrl+Shift+Tab | Next, previous tab |
| Ctrl+Shift+Page Up, Ctrl+Shift+Page Down | Move tab left, right |
| Ctrl+J | Show or hide the terminal |
| Ctrl+Shift+S | Share with nearby devices |
| Ctrl+B | Show the shelf |
| Ctrl+Shift+P | Two sides |
| Ctrl+Shift+D | One below the other |
| F6 | Go to the next side |
| Ctrl+U | Swap with the other side |
| Alt+Left, Alt+Right | Back, forward |
| Backspace | Back, or up if set so |
| Alt+Up | Up one folder |
| Alt+Down | Show the folders above |
| Alt+Home | Home |
| Alt+D, Ctrl+L, F4 | Type a folder path |
| Ctrl+G | Go to a visited folder |
| Alt+1 to Alt+9 | Open the first nine pins |
| F5 | Refresh |
| Ctrl+1, Ctrl+2, Ctrl+3, Ctrl+4, Ctrl+5 | Show as list, as icons, only names, as tiles, in columns |
| Right, Left | Open or close a folder in place in the list, or go to the next or last column |
| Ctrl+F | Filter this folder |
| Ctrl+Shift+G | Group by last change |
| Alt+P | Show or hide details |
| Ctrl+H | Show or hide hidden files |
| Ctrl+Shift+H | Show or hide protected Windows files |
| Ctrl+Shift+E | Show or hide file name endings |

### File list

These work while the file list has the keyboard.

| Shortcut | Action |
|---|---|
| Enter | Open |
| Ctrl+Enter | Open in new tab |
| Space | Preview |
| F2 | Rename |
| Ctrl+X, Ctrl+C, Ctrl+V | Cut, copy, paste |
| Ctrl+Shift+V | Paste as a link or a new file |
| Ctrl+Shift+C | Copy path |
| Ctrl+Shift+L | Select by name, type or date |
| Ctrl+Shift+B | Put on the shelf |
| Delete | Delete to the Recycle Bin |
| Shift+Delete | Delete for good |
| Ctrl+Z, Ctrl+Y | Undo, redo |
| Ctrl+Shift+N | New folder |
| Alt+Enter | Properties |
| Shift+F4 | Open terminal here |
| Ctrl+Shift+O | Open in editor |
| Shift+F5, Shift+F6 | Copy, move to the other side |
| Ctrl+A | Select all |
| Ctrl+Shift+A | Invert selection |
| Esc | Clear selection |
| Shift+F10, Menu key | Right-click menu |

Backspace, Ctrl+L, F4, Ctrl+E and F3 are second shortcuts for people who come from other programs. They are off
while you type in a text box.

### Without a shortcut

Many actions have no keys at first. They are in menus and in the search box, and `undofold --actions` lists them all.
Among them: New private window, the workspaces, Recycle Bin, Photos, Import photos, This PC, Network, Connect a
network drive, Libraries, Control Panel, What changed, Where the space went, Connect to a server, Copy to and Move to
a folder, the views and groups, Open with, Open terminal here as administrator, Open in File Explorer, Pin to Home,
Make a link, New file, New folder with the selected items, Checksums, Change pictures, Split and Join, Rules for
this folder, the list of files, Keep on this PC, Free up space, Check for viruses, Older versions, Find duplicates,
Compare, Sync folders, the actions for archives, Restore, Empty Recycle Bin and Undo history.

## New and little tried

Version 0.1.3 is the fourth beta. It can do the same as the three before it. New in it: two PCs with Undofold can
remember each other for sharing, and a transfer between them that was cut off goes on from where it stopped.
[Sharing with devices nearby](#sharing-with-devices-nearby) says how.

The code has automatic tests, but some parts depend on devices and on Windows itself, and were tried on few PCs so
far. Expect rough edges there, and please tell us what you find.

- Tried since 0.1.0: sending files to one Android phone with Quick Share. It works.
- Not tried yet: receiving from a phone, sharing with many phones, and work as administrator on many PCs.
- Not tried yet on two real PCs: remembering a PC, and going on after a lost connection.
- The speed beside File Explorer was measured on one PC, with version 0.1.0.
  [tools/bench](../tools/bench/README.md#what-we-measured) has the numbers and measures yours.

Each line is an open issue with what still has to be tried:

- [Sharing with real phones and PCs](https://github.com/GtechGovind/undofold/issues/8)
- [Work with administrator rights](https://github.com/GtechGovind/undofold/issues/9)
- [Touch screen, touchpad and pen](https://github.com/GtechGovind/undofold/issues/10)
- [Drives, discs and disc images](https://github.com/GtechGovind/undofold/issues/11): ejecting, burning, BitLocker,
  ISO and VHD files, and the tools of Windows for a drive
- [Cloud folders, network places and servers](https://github.com/GtechGovind/undofold/issues/12)
- [Screen readers, contrast themes and German](https://github.com/GtechGovind/undofold/issues/13)
- [Two screens, sleep, and work together with other programs](https://github.com/GtechGovind/undofold/issues/14)

## Coming soon

None of this exists yet. Each line is an open issue, where you can follow it or help. There are no dates.

- [Send to iPhone, iPad and Mac with nothing to install there](https://github.com/GtechGovind/undofold/issues/17).
  This is still research.
- [Browse phones and cameras inside the app](https://github.com/GtechGovind/undofold/issues/18)
- [More languages, also from right to left](https://github.com/GtechGovind/undofold/issues/19)
- [A build for Windows on ARM](https://github.com/GtechGovind/undofold/issues/20)
- [Install with winget and Scoop](https://github.com/GtechGovind/undofold/issues/21)
- [The zip version updates itself](https://github.com/GtechGovind/undofold/issues/22)
- [Search with the index of "Everything"](https://github.com/GtechGovind/undofold/issues/23)
- [Add-ons can do more: places in the sidebar, columns in every view](https://github.com/GtechGovind/undofold/issues/24)
- [Several terminals at once, and the mouse in the terminal](https://github.com/GtechGovind/undofold/issues/25)
- [More than 5,000 search results as a folder](https://github.com/GtechGovind/undofold/issues/26)
- [More with your fingers: move tabs, pins and columns, and select text](https://github.com/GtechGovind/undofold/issues/27)
- [Take ownership of a file or folder from the menu](https://github.com/GtechGovind/undofold/issues/28)
- [The templates of other programs under New](https://github.com/GtechGovind/undofold/issues/29)
- [Smaller things](https://github.com/GtechGovind/undofold/issues/31), such as names on network drives in the search
  and a check for viruses with another antivirus

## Known limits

- Windows 10 and 11 only, for PCs with an Intel or AMD processor. The app is in English and German.
- Languages written from right to left are not there yet. Names in them show and can be typed.
- On phones and cameras, files can be looked through and copied from, but not changed, and they do not open like a
  folder. The parts of the Control Panel are shown by File Explorer.
- Search does not look on servers. On a network drive it finds only what is in the open folder and below it.
- The check for viruses works only with Microsoft Defender.
- Search results that are opened as a folder show at most 5,000 items.
- Apple devices get files only through the QR code and their browser.
- Fingers cannot move tabs, pins and columns or select text yet.
- There is one terminal for each window, and clicks do not reach programs in it.
- Add-ons cannot add places to the sidebar, and their columns show only in the list.
- The zip version finds a new version but does not replace itself. It opens the page to download it from.
- The release files have no Windows certificate yet, so Windows may warn before the first start.

Known mistakes that are not corrected yet:

- [A second name of a file counts twice in folder sizes](https://github.com/GtechGovind/undofold/issues/16) when it
  was made while the app runs, until the drive is read again.
