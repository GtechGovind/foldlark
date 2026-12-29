<div align="center">

<img src="assets/icons/app.svg" width="88" alt="">

# Undofold

**A file manager for Windows that lets you take things back.**

File work is written down before it is done,<br>
so undo still works after you close the app or restart the PC.

[Download](#get-it) · [Website](https://gtechgovind.github.io/undofold/) · [User guide](docs/user-guide.md) ·
[Privacy](docs/privacy.md) · [How it is built](docs/architecture.md) · [Contributing](CONTRIBUTING.md) ·
[Changelog](CHANGELOG.md)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/window-dark.png">
  <img src="docs/window-light.png" alt="A folder open in Undofold, with the folders above it behind and a picture shown beside the list">
</picture>

Free and open source, under Apache 2.0. No account, no telemetry, and nothing leaves your PC unless you ask.
Written in Rust and drawn with [GPUI](https://www.gpui.rs).

## Speed

**Faster than File Explorer in every speed test we ran.** The time until the picture stands still:

| | Undofold | File Explorer |
|---|---|---|
| Open a folder with 20 files | **0.37 s** | 0.73 s |
| Open a folder with 10,000 files | **0.37 s** | 0.73 s |
| Open a folder with 100,000 files | **0.39 s** | 0.95 s |
| Find one name among 10,000 files | **0.14 s** | 1.42 s |

Medians of 11 runs on one PC, ours, with version 0.1.0 and both programs already running. The search is not the same
work: Undofold looks in its own list of names, which it made before, and File Explorer looks in the folder.

Since 0.1.2, on the same PC:

- **Many small files are copied in 2.5 s.** 10,000 files of 0 to 10 KB in 100 folders took 5.7 s before. The copy
  engine of Windows needs 31 s for them, about 12 times as long. Medians of 3 runs, inside the program, without a
  window. Files that all lie in one folder are not faster yet.
- **A new window shows its folder in about half the time.** With the app already running, the content of a new
  window with 10,000 files stands still after 87 ms. It was 215 ms. This is another test than the table above, so
  do not compare the two.

[tools/bench](tools/bench/README.md#what-we-measured) has all numbers and measures your PC.

<sub>Memory: with one window Undofold reserves 340 MB in all and File Explorer 125 MB, because the list of all file
names stays in memory.</sub>

## Get it

| | |
|---|---|
| **Download** | From the [release page of version 0.1.3](https://github.com/GtechGovind/undofold/releases/tag/v0.1.3), one of the two files below |
| **Installer** | `Undofold-0.1.3-x64-setup.exe` installs the app for the signed-in user. It needs no administrator rights. |
| **Zip** | `Undofold-0.1.3-x64.zip` needs no installation. Unpack the whole folder to any place, also a USB stick, and start `Undofold.exe`. |
| **Needs** | Windows 10 (version 1809 or newer) or Windows 11, on a PC with an Intel or AMD processor |

> [!WARNING]
> Version 0.1.3 is a beta. Expect mistakes, and keep a backup of important files. The files are not signed with a
> Windows certificate yet, so Windows may warn before the first start:
> [check the download](SECURITY.md#check-what-you-downloaded) first. Download only from the releases page of this
> repository.

**Coming from Foldlark 0.1.0?** It is the same program with a new name, and Windows sees it as a new app. The
[changelog](CHANGELOG.md#011-beta-2026-12-29) says how to move over.

The app can look for a newer version, when you press the button or once a day if you turn that on. It does not find
this beta or offer it: download 0.1.3 and install it over 0.1.2, and your settings stay. The zip version does not
replace itself: it shows where to download the new one.

## A short tour

Open a folder. It lies on top as a sheet, and the folders above it stay in sight behind it, so the way back is one
click. Press <kbd>Space</kbd> to look into a file. Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and type a few letters to
find a file on any drive, an app, a setting of Windows or a command. Copy something to the wrong place, and
<kbd>Ctrl</kbd>+<kbd>Z</kbd> takes it back, also after a restart.

## Why it is different

| | |
|---|---|
| **Undo that lasts** | Each step of a copy, move, rename or delete is saved before it is done. So undo and redo work after a restart, and the app knows after a crash what happened. |
| **It asks before it replaces** | Nothing is replaced without a question, unless you choose so in Settings. A replaced file goes to the Recycle Bin, where the drive has one. Where it has none, the question says that the old file is lost. |
| **Private by design** | It connects only for what you ask: a server you added, a device you share with, or a look for a new version. Settings lists every connection that its programs made, and its logs cannot hold a file name. |
| **Risky work runs outside** | Archives, previews of PDF and video, code of other programs, servers and sharing each run in a program of their own. One that crashes is ended, and the app goes on. |
| **It rests when you do** | A window that nobody touches uses 0.1 % of one processor core. Started from nothing, the app shows the first picture of its window after 144 ms (median of 46 starts). These are numbers from one PC, ours. [tools/bench](tools/bench/README.md) measures yours. |

## What you can do

| | |
|---|---|
| **Keep your files safe** | A history where each line can be taken back on its own. A copy that was cut off, by a crash or a pulled drive, goes on where it stopped. A copy can be checked against its original. |
| **Find things** | Search by name on every drive, with a list of names that is made and kept on your PC. Search inside files, also PDF and Office documents, and filter by kind, size, date and tag. Home shows the files, folders and apps you may need next, and says why. Tags, collections and notes follow a file when it moves. |
| **Look before you open** | Preview pictures, text, Markdown, tables, PDF, fonts, 3D models, sound and video. Archives open like folders: zip, 7z, tar, rar and more. |
| **Work with many files** | Tabs, up to four folders side by side in one tab, and workspaces that remember a set of tabs. Rename many files with steps, and see the new names while you type. Find duplicates, compare two folders, and sync them after you have seen the plan. A shelf collects files from many folders. |
| **Reach other places** | Servers beside your own folders: SFTP, FTP, WebDAV and S3. Cloud folders, network PCs and the Linux systems on your PC. Send files to a phone or a PC nearby, with nothing to install there. Two PCs with Undofold can remember each other. |
| **Make it yours** | Light and dark, accent colours, and a right-click menu that you can change. A terminal below the files, the command `undofold`, your own commands and scripts. Add-ons from other people run shut in, without the network and without your other files. |
| **In place of File Explorer** | For folders and <kbd>Win</kbd>+<kbd>E</kbd>, if you want. One switch gives them back. |

| Preview with the space bar | Two folders side by side |
|---|---|
| ![The preview of a PDF, opened with the space bar](docs/preview.png) | ![Two folders side by side, a list and pictures](docs/two-folders.png) |

The [user guide](docs/user-guide.md) has every screen, shortcut and setting, and the [changelog](CHANGELOG.md) lists
everything that is in this version.

## Honest about this beta

Version 0.1.3 can do the same as the three betas before it. Two things are new in it, both between two PCs with
Undofold. They can remember each other for sharing, so no code is needed the next time. And a transfer that was cut
off goes on from where it stopped, when the same files are sent again.

Sharing, touch screens, work as administrator, and drives and discs are new. They were tried on few devices so far.

- **Tried since 0.1.0:** sending files to one Android phone with Quick Share. It works.
- **Not tried yet:** receiving from a phone, sharing with many phones, and work as administrator on many PCs.
- **Not tried yet on two real PCs:** remembering a PC, and going on after a lost connection.
- **The speed** was measured on one PC only. Yours may give other numbers. The table beside File Explorer is of
  version 0.1.0 and was not measured again.

The issues with the label ["needs testing"](https://github.com/GtechGovind/undofold/labels/needs%20testing) say
what is still open, and the user guide lists the [known limits](docs/user-guide.md#known-limits).

## How it is built

```mermaid
flowchart LR
    frontend["frontend<br>draws the window"] --> engine["backend/engine<br>the one door"]
    engine --> core["backend/core<br>rules only"]
    engine --> system["backend/system<br>calls Windows"]
    engine --> index["backend/index<br>all file names"]
    engine --> plugins["plugins<br>separate programs"]
```

- **The window never waits.** The part that draws cannot touch a disk or the network. It asks, and the answer comes
  later as events.
- **File work is written down first.** That is what undo after a restart stands on.
- **Nothing is drawn when nothing happens.** A still window rests. The little work that is left is mostly the list
  of file names following what other programs change on your drives.

[docs/architecture.md](docs/architecture.md) explains the parts and the rules between them, and
[docs/privacy.md](docs/privacy.md) names every file the app stores and how to remove it.

## Build from source

You need Windows 10 or 11, Git, [Rust](https://rustup.rs) and the
[Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with "Desktop
development with C++".

```text
git clone https://github.com/GtechGovind/undofold
cd undofold
cargo run -p frontend
```

This builds and starts the app alone. Archives, servers, sharing and the previews of PDF and video are programs of
their own: `cargo build --workspace --bins` builds them too, and the app finds them beside its own program.
`cargo build --release -p frontend` makes `target\release\undofold.exe`.

## Contributing

Bug reports, ideas and code are welcome, and so is trying the app on your devices. Start with
[CONTRIBUTING.md](CONTRIBUTING.md). Questions go to the
[discussions](https://github.com/GtechGovind/undofold/discussions). Please report security problems privately, as
[SECURITY.md](SECURITY.md) says.

## Coming soon

None of this exists yet. Each line is an open issue, where you can follow it or help. There are no dates.

<details>
<summary>The list of what is planned</summary>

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

</details>

## Licence

[Apache 2.0](LICENSE). Undofold is drawn with [GPUI](https://www.gpui.rs), the window library of the Zed editor.
[vendor](vendor/README.md) holds a changed copy of one part of it, and says what was changed and why. The licences
of all libraries come with each release.
