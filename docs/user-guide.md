# User guide

Foldlark is a file manager for Windows 10 and 11. This guide describes every screen, shortcut and setting of
version 0.1.0.

Contents: [Install](#install) · [The window](#the-window) · [Folders](#folders) · [Working with files](#working-with-files) ·
[Undo](#undo-and-the-history) · [Search](#search-and-commands) · [Preview](#preview) · [Home](#home) ·
[Tabs and two sides](#tabs-and-two-sides) · [Workspaces](#workspaces) · [Terminal](#terminal) ·
[Recycle Bin](#recycle-bin) · [In place of File Explorer](#in-place-of-file-explorer) ·
[Settings](#settings) · [Shortcuts](#shortcuts) · [Known limits](#known-limits)

## Install

Each release has two files:

- **`Foldlark-<version>-x64-setup.exe`** installs the app for the signed-in user. It needs no administrator rights
  and installs to `%LOCALAPPDATA%\Programs\Foldlark`. Windows 10 version 1809 or newer is required.
- **`Foldlark-<version>-x64.zip`** needs no installation. Unpack it and start `Foldlark.exe`.

Both normally keep their data in `%LOCALAPPDATA%\Foldlark`. [privacy.md](privacy.md) lists what is stored there.

The files are not signed yet, so Windows may warn before the first start. [SECURITY.md](../SECURITY.md) shows how to
check a download.

To remove the app, use "Installed apps" in Windows Settings. The uninstaller first lets folders open in File
Explorer again, then removes the program, and then asks whether your settings, the undo history and the list of file
names go too. Your own files are never touched.

### Run it from a folder

Foldlark can run from a USB stick, or from any folder, without leaving anything on the PC. Unpack the zip version and
make a folder named `Foldlark data` beside `Foldlark.exe`. From the next start everything is kept in there: settings,
workspaces, tabs, pins, the undo history, the list of file names and the logs.

Such a copy writes nothing to Windows' registry. It cannot open folders in place of File Explorer or start with
Windows, so Settings does not offer that, and it always ends with its last window. When its folder is read-only, it
says so and runs without saving anything.

## The window

- **Title bar.** The tabs, a button for a new tab, the search field, and the buttons of the window. Drag an empty
  part to move the window.
- **Sidebar.** Home, Downloads, Recycle Bin, and four sections: **Pinned** (your pins), **Drives**,
  **Elsewhere** (network drives) and **Folders** (the folder tree). Settings and the list of shortcuts are at the bottom. While files are copied, moved
  or deleted, a card with the progress appears above them.
- **Sheets.** The open folder is a sheet. The folders above it lie behind it as narrower sheets, so the way back
  stays in sight. Click a sheet behind to go there.
- **Head.** At the top of the open sheet: the name of the folder, how many items it has, and the tools used most.
- **Details.** A panel beside the files shows a first look at the selected item and facts about it: type, size,
  date, and for pictures the size in pixels and when they were taken. Alt+P shows or hides it.

In a window narrower than 900 pixels the sidebar shrinks to icons, only one sheet lies behind, and only the active
tab is shown. Pins and drives then open as a list beside their icon. In a narrow head, tools move into the menu with
the three dots.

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
- `cmd`, `powershell` and `wt`, which open that terminal in the open folder. A file with the same name is offered
  below it.

Press Ctrl+G to find a folder you visited by pieces of its name: `wor pho` finds `D:\Work\Photos`. The most used
folders come first. Folders hidden from Home are left out here too.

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

Drag the icon beside the name of the folder to take the folder itself to the other side or to another app.

Backspace goes back. A setting changes it to go up. Another setting goes up when you double-click the empty part of a
folder. A folder remembers its scroll position and selection when you
come back to it.

A folder updates by itself when its content changes. If Windows cannot watch a place, a note says "Press F5 to see
new changes".

A slow place, such as a sleeping drive or a network folder, shows placeholders and then a count of the seconds, with
**Stop** and **Keep waiting**. A folder that cannot be opened says why and offers **Try again**. If the folder is
gone, the nearest folder above it that still exists is offered.

### List and icons

- **List** (Ctrl+1) has the columns Name, Changed, Type and Size. Click a column name to sort by it, and click again
  to turn the order around. Drag the edge of a column name to change its width. With the keyboard, move to a column
  name and press Shift+Left or Shift+Right.
- **Icons** (Ctrl+2) shows tiles. Pictures show a small copy of themselves. Ctrl with the mouse wheel, or pinching on a touchpad, changes the
  size.
- **Sort and group** in the head sorts by name, date, type or size, and can divide the folder by the date of the last
  change: Today, Yesterday, Earlier this week, Last week, Earlier this month, then by month. Ctrl+Shift+G turns the
  groups on and off.
- Ctrl+H shows or hides hidden files, Ctrl+Shift+H protected Windows files, and Ctrl+Shift+E the endings of file
  names.

The order, the groups and the view are the same for every folder. They are not remembered for each folder
separately.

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

## Working with files

Everything here can also be reached from the right-click menu and from the search box (Ctrl+K).

| Do this | With |
|---|---|
| Cut, copy, paste | Ctrl+X, Ctrl+C, Ctrl+V |
| Copy the path as text | Ctrl+Shift+C |
| Rename | F2 |
| New folder | Ctrl+Shift+N |
| Several folders, each inside the one before | Type a name such as `2026\May\Trip` for the new folder |
| New file | **New** in the head, or the right-click menu |
| Delete to the Recycle Bin | Delete |
| Delete for good | Shift+Delete |
| Properties | Alt+Enter |
| Terminal in this folder | Shift+F4 |
| Undo, redo | Ctrl+Z, Ctrl+Y |

**Rename.** The name becomes a text box with the name selected, without its ending. Enter saves and Esc gives up. Tab
saves and renames the next item, Shift+Tab the one before. A name that Windows does not allow is explained below the
box.

**Cut and copy** use the Windows clipboard, so files can be pasted into other programs and from them. Cut files look
paler until they are pasted.

**Drag and drop.** Drag files onto a folder in the list, into the other side, or into another program. Within one
drive a drag moves, and to another drive it copies. Hold Ctrl to copy or Shift to move. A label at the pointer says
what will happen. Files dragged in from another program are copied unless you hold Shift. Drag with the right button
to get a menu when you let go.

**Open with.** The right-click menu of a file lists the apps that can open it, and **Another app** opens the chooser
of Windows. The menu also has what Windows offers for the file type: Edit, Print, Play, Set as desktop background.

**Terminal.** Opens Windows Terminal in the folder, or Windows PowerShell when Windows Terminal is not installed.
"Terminal as administrator" in the menu asks Windows for administrator rights for the terminal only. Foldlark itself
never runs as administrator.

**Pin.** "Pin" in the right-click menu adds a file or folder to **Pinned** in the sidebar.

**Open in File Explorer** in the right-click menu shows the folder or item there.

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
what runs, how far it is, the speed, the time left, and **Stop**. Jobs run one after the other, in the order you
started them.

- Items that did not work are listed with the reason, and **Retry** tries them again.
- If the drive was removed or is full, the job stops and says how much is done. **Try again** goes on after you
  connect the drive or make room.
- Closing the window does not stop a job. Another window takes it over. Quitting the app while a job runs asks
  first.

## Undo and the history

Ctrl+Z takes back the last change to files: a copy, move, rename, new item, restore, or delete to the Recycle Bin.
Ctrl+Y does it again. Undo still works after the app or the PC was restarted.

"Undo history" (in Ctrl+K) lists the last 200 changes by day. Each line can be undone on its own.

Before it changes anything, undo looks at the disk:

- If an item was changed since, undo asks, because going on could remove newer work.
- If the old folder is gone, it offers to make it again.
- If the name is taken now, it asks as for any item with the same name.

What cannot be undone: deleting for good, replacing a file on a place without a Recycle Bin, and emptying the
Recycle Bin. The app asks before each of these.

If the app was closed in the middle of a job, the next start checks which steps were really done, and the history
says how many items were not finished.

## Search and commands

Ctrl+K opens the search box. Ctrl+E, F3 and the search field in the title bar do the same. One box finds:

- **Files and folders** by name, on every drive
- **Apps** that are installed
- **Windows settings** pages, such as Display or Bluetooth
- **Commands**: every action of Foldlark, with its shortcut

A name matches when it contains every word you type, in any order. Capital letters do not matter. The best matches
come first: an exact name, then names that start with the words, then newer files.

| Do this | With |
|---|---|
| Move in the list | Up, Down, Page Up, Page Down |
| Open the result, or run the command | Enter |
| Open the folder of a file | Ctrl+Enter |
| Copy the path of a file | Ctrl+Shift+C |
| Preview a file | Space, after moving in the list |
| Close | Esc |

The chips below the box show only one kind: Files, Folders, Apps or Settings. A second chip says where files are
looked for: **Everywhere**, **This drive**, **This folder** (with everything below it) or **Only this folder, not
below**. The part beside the list shows a look inside the selected file and what can be done with it.

Before you type, the box shows your last three searches and a few apps and folders you use often. The searches are
kept only until the window closes.

A command that cannot run now is grey and says why, for example "Select something first".

### The list of file names

Search is fast on every drive because Foldlark keeps a list of all file names in memory. It reads your drives in the
background after the start and then follows every change. While drives are still being read, the box says so, and
the results grow.

- The list holds names, sizes and dates. It does not read what is inside your files.
- It covers internal drives and USB drives. Network drives are not in it.
- Settings, page "Search", shows how many files it holds and how much memory and disk space it uses. There you can
  leave out a drive, build the list again, or turn it off.
- Turned off, the list is removed from memory, and its file on the disk can be deleted on the same page. Search then
  reads the open folder and the folders below it, which is slower.

## Preview

Select a file and press Space. The preview opens over the window. Space or Esc closes it.

- **Pictures**: every format Windows has a codec for on this PC. JPEG, PNG, GIF, BMP and TIFF always work. HEIC,
  AVIF and camera RAW files need the matching extension from the Microsoft Store. SVG drawings are shown too.
- **Text and code**: any file that is text, of any size. Only the part on screen is read. UTF-8, UTF-16 and
  Windows-1252 are recognised.
- Any other file shows its icon and "No preview". **Open** starts its app.

| Do this | With |
|---|---|
| Previous or next file | Left, Right |
| Zoom in, zoom out | +, - |
| Show the whole picture | 0 |
| Turn the picture | R |
| Move a zoomed picture | Up, Down, Shift+Left, Shift+Right, or drag |
| Scroll text | Up, Down, Page Up, Page Down, Home, End |

Below a picture, a strip shows the other pictures of the folder. The buttons turn a picture, delete it, or copy the
whole text. Turning changes only the view, not the file.

A file that is only online is not downloaded for a preview. An animated picture shows its first frame. A picture
with more than 250 million pixels is not shown.

## Home

Home shows what you may need next:

- **Continue**: files and folders you worked with lately, as cards with a look inside
- **Apps**: apps you used lately
- **Recent**: a list of recent files

Each item says why it is there, for example "Edited today" or "Opened on 5 of the last 30 days". On the first day,
before there is anything to suggest, Home shows your drives.

Right-click an item, or press Shift+F10, to open it, open it in a new tab, show it in its folder, pin it, or ask
"Why is this here?". The same menu hides things for good: never suggest this file, this folder and everything in it,
its parent folder, all files of this type, or this app. A message with **Undo** follows. The rules are listed in
Settings, page "Start and Home", under "Never on Home", where each can be removed.

Home is built on your PC from two sources: what Windows remembers about recently used files and apps, and what you
open in Foldlark. [privacy.md](privacy.md) has the details.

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

Shift+F4 still opens a terminal in a window of its own.

## Recycle Bin

The Recycle Bin in the sidebar lists your deleted items, with the folder each one came from.

- **Restore** puts the selected items back. An item has to be restored before it can be opened.
- **Delete forever** removes the selected items for good, after a question.
- **Empty Recycle Bin** removes everything in it, after a question.

## In place of File Explorer

Foldlark can open folders in place of File Explorer. This is off until you turn it on in Settings, page "Windows",
with "Open folders with this app".

When it is on:

- Folders and drives that other programs open, and Win+E, open in Foldlark. "From other apps" in Settings decides
  whether they open in a new tab or a new window.
- The Control Panel, phones, libraries, zip files and network places still open in File Explorer.
- The desktop and the taskbar stay with Windows. File Explorer is not changed or removed, and still opens with
  Win+R and `explorer`.

The switch changes only settings of your own Windows account and needs no administrator rights. What was there
before is kept and put back exactly.

Ways back:

1. The same switch in Settings.
2. `Foldlark.exe --give-back` in a terminal.
3. `Give folders back to File Explorer.cmd` beside the program. It works when the app does not start.
4. Removing the app. The uninstaller gives folders back first.

If the page says "Needs a repair", only a part of the change is in place. **Repair** completes it, and **Back to File
Explorer** takes it back.

## Settings

Ctrl+, opens Settings in a tab. "Find a setting" searches all pages. Every change counts at once.

### Look

| Setting | Choices | Default |
|---|---|---|
| Theme | Automatic (as Windows), Light, Dark | Automatic |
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
| Corners | 0 to 28 px | 20 px |
| Sidebar width | 180 to 360 px | 220 px |

A small sample on the page follows every slider. Blur and See-through need Windows 11 version 22H2 or newer with
transparency effects turned on, and they show only when the theme is the same as the theme of Windows. With
Animations on, the app follows the animation setting of Windows.

### Files and folders

| Setting | Choices | Default |
|---|---|---|
| Hidden files | On, Off | Off |
| File name endings | On, Off | On |
| Protected Windows files | On, Off | Off |
| Sort by | Name, Changed, Type or Size, in either direction | Name, A to Z |
| Group by | Nothing, Last change | Nothing |
| Folders first | On, Off | On |
| New folders open as | List, Icons | List |
| Icon size | 64 to 192 px | 96 px |
| Details panel | On, Off | On |
| Free space in the sidebar | On, Off | On |

### Start and Home

| Setting | Choices | Default |
|---|---|---|
| Open with | Last tabs, Home, Downloads | Last tabs |
| Start with Windows | On, Off | Off |
| Keep ready in the background | On, Off | On |
| Continue, Apps, Recent files | On, Off for each part of Home | On |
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
| Starts in | Everywhere, The open folder | Everywhere |
| Find files by name at once | The list of all file names: On, Off | On |

Below the switch the page shows the state of the list, its size in memory and on the disk, **Build again**, and
**Delete** while it is off. **Explore** shows what the list knows about your drives: which kinds of files take the
most room, the largest files and the newest.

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

The page also lists the most important shortcuts.

### Preview

| Setting | Choices | Default |
|---|---|---|
| Thumbnails | On, Off | On |
| Code text size | 10 to 24 px | 14 px |

### Copy and delete

| Setting | Choices | Default |
|---|---|---|
| Same name | Ask me, Keep both, Skip, Keep newer, Replace | Ask me |
| Ask before deleting | On, Off | Off |
| Use the Recycle Bin | On, Off | On |

With "Use the Recycle Bin" off, Delete removes items for good, and the app asks each time.

### Network

**Connections** lists every connection that the app or one of its plugins made: with which computer, what for, when, and
how much was sent and received. The list stays on this PC. **Clear list** removes it.

### Windows

| Setting | What it does |
|---|---|
| Open folders with this app | See [In place of File Explorer](#in-place-of-file-explorer). Off by default. |
| Keep ready in the background | After the last window closes, the app stays in memory so that the next window opens at once. On by default. |
| Start with Windows | Starts the app without a window when you sign in. Off by default. |
| Quit completely | Ends the app, also the part without a window. |
| Version | The version of the app. |
| Settings file | Opens `settings.json` in a text editor. |
| All settings: Reset | Sets everything back to the defaults, after a question. |

The settings file can be edited by hand. The app takes over a saved edit at once. If the file has a mistake, the last
good settings stay in use and a message says so.

## Shortcuts

F1 shows the most important shortcuts. Every action shows its shortcut in the search box (Ctrl+K). Shortcuts cannot
be changed in this version.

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
| Ctrl+Shift+P | Two sides |
| Ctrl+Shift+D | One below the other |
| F6 | Go to the next side |
| Ctrl+U | Swap with the other side |
| Alt+Left, Alt+Right | Back, forward |
| Backspace | Back, or up if set so |
| Alt+Up | Up one folder |
| Alt+Home | Home |
| Alt+D, Ctrl+L, F4 | Type a folder path |
| Ctrl+G | Go to a visited folder |
| Alt+1 to Alt+9 | Open the first nine pins |
| F5 | Refresh |
| Ctrl+1, Ctrl+2 | Show as list, as icons |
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
| Ctrl+Shift+C | Copy path |
| Delete | Delete to the Recycle Bin |
| Shift+Delete | Delete for good |
| Ctrl+Z, Ctrl+Y | Undo, redo |
| Ctrl+Shift+N | New folder |
| Alt+Enter | Properties |
| Shift+F4 | Open terminal here |
| Shift+F5, Shift+F6 | Copy, move to the other side |
| Ctrl+A | Select all |
| Ctrl+Shift+A | Invert selection |
| Esc | Clear selection |
| Shift+F10, Menu key | Right-click menu |

Backspace, Ctrl+L, F4, Ctrl+E and F3 are second shortcuts for people who come from other programs. They are off
while you type in a text box.

### Without a shortcut

These actions are in menus and in the search box: Bring back the tabs of last time, Duplicate tab, Pin or unpin tab, Move tab to a new window, Recycle
Bin, Larger icons, Smaller icons, Sort by name, date, type or size, Open with, Open terminal here as administrator,
Open in File Explorer, Pin, New file, Restore, Empty Recycle Bin, Undo history.

## Known limits

- Windows only, for PCs with an Intel or AMD processor. The app is in English.
- Zip files and other archives open in File Explorer or in their own app. Foldlark does not look into them.
- Phones, cameras, the Control Panel and libraries are shown by File Explorer.
- Items that other programs add to the right-click menu of File Explorer are not shown.
- A shortcut to a file cannot be made yet. Holding Alt while dragging, and "Make a shortcut here", only show a
  message.
- Search finds names, not text inside files.
- The preview shows pictures and text. PDF, video, sound and office documents show their icon.
- The app does not look for new versions. New versions are on the releases page of the project.
- The undo history keeps every change and has no way to clear it in the app. Removing the app with its data, or
  deleting `%LOCALAPPDATA%\Foldlark\app.db` while the app is closed, clears it.
