# Foldlark

<img src="assets/icons/app.svg" width="72" alt="">

**A file manager for Windows that lets you take things back.** File work is written down before it is done,
so undo still works after you close the app or restart the PC.

Free and open source. No account, no telemetry, and nothing leaves your PC unless you ask. Written in Rust, drawn
with [GPUI](https://www.gpui.rs). Version 0.1.0 is out as a
[beta](https://github.com/GtechGovind/foldlark/releases/tag/v0.1.0).

[User guide](docs/user-guide.md) · [Privacy](docs/privacy.md) · [How it is built](docs/architecture.md) ·
[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/window-dark.png">
  <img src="docs/window-light.png" alt="A folder open in Foldlark, with the folders above it behind and a picture shown beside the list">
</picture>

It starts quickly and rests when you do. A release build on our PC shows the first picture of its window 131 ms
after the start (median of 15 starts). An open window that nobody touches uses 0.1 to 0.2 % of one processor core.
These are numbers from one PC. [tools/bench](tools/bench/README.md) measures yours.

## A short tour

Open a folder. It lies on top as a sheet, and the folders above it stay in sight behind it, so the way back is one
click. Press **Space** to look into a file. Press **Ctrl+K** and type a few letters to find a file on any drive, an
app, a setting of Windows or a command. Copy something to the wrong place, and **Ctrl+Z** takes it back, also after
a restart.

## What you can do

**Keep your files safe**

- Undo and redo for file work, with a history where each line can be taken back on its own.
- Nothing is replaced without a question, unless you choose so in Settings. A replaced file goes to the Recycle Bin,
  where the drive has one. Where it has none, the question says that the old file is lost.
- A copy that was cut off, by a crash or a pulled drive, can go on where it stopped.
- A copy can be checked against its original.

**Find things**

- Search by name on every drive, with a list of names that is made and kept on your PC.
- Search inside files, also PDF and Office documents, and filter by kind, size, date and tag.
- Home shows the files, folders and apps you may need next, and says why each one is there.
- Tags, collections and notes that follow a file when it moves.

**Look before you open**

- Preview pictures, text, Markdown, tables, PDF, fonts, 3D models, sound and video.
- Archives open like folders: zip, 7z, tar, rar and more.

![The preview of a PDF, opened with the space bar](docs/preview.png)

**Work with many files and folders**

- Tabs, up to four folders side by side in one tab, and workspaces that remember a set of tabs.
- Rename many files with steps, and see the new names while you type.
- Find duplicates, compare two folders, and sync them after you have seen the plan.
- A shelf that collects files from many folders.

![Two folders side by side, a list and pictures](docs/two-folders.png)

**Reach other places**

- Servers beside your own folders: SFTP, FTP, WebDAV and S3.
- Cloud folders, network PCs and the Linux systems on your PC.
- Send files to a phone or a PC nearby, with nothing to install there.

**Make it yours**

- Light and dark, accent colours, and a right-click menu that you can change.
- A terminal below the files, the command `foldlark`, your own commands and scripts.
- Add-ons from other people, which run shut in, without the network and without your other files.
- In place of File Explorer for folders and Win+E, if you want. One switch gives them back.

The [user guide](docs/user-guide.md) has every screen, shortcut and setting.

## Honest about the first version

Version 0.1.0 is a beta. Sharing, touch screens, work as administrator, and drives and discs are new. They were
tried on few devices so far. Not tried yet: sharing with many phones, work as administrator on many PCs, and the
speed beside File Explorer.
The issues with the label ["needs testing"](https://github.com/GtechGovind/foldlark/labels/needs%20testing) say
what is still open, and the user guide lists the [known limits](docs/user-guide.md#known-limits).

## Install

Version 0.1.0 is a beta for trying it out. Everything in the [changelog](CHANGELOG.md) is in it, but expect
mistakes, and keep a backup of important files.

Its [release page](https://github.com/GtechGovind/foldlark/releases/tag/v0.1.0) has two files:
`Foldlark-0.1.0-x64.zip` and `SHA256SUMS.txt`. The zip needs no installation. Unpack the whole folder, to any
place, also a USB stick, and start `Foldlark.exe`. It is for Windows 10 (version 1809 or newer) and Windows 11, on
PCs with an Intel or AMD processor.

This beta has no installer. An installer for one user, which needs no administrator rights, comes with a later
version.

The files are not signed with a Windows certificate yet, so Windows may warn before the first start.
[SECURITY.md](SECURITY.md) shows how to check a download. The only official place for downloads is the releases
page of this repository.

The app can look for a newer version, when you press the button or once a day if you turn that on. It does not
find this beta or offer it. Later versions will have a higher number. The zip version does not replace itself: it
shows where to download the new one. An installed app installs only an update that the owner of the project
signed.

## Build from source

You need Windows 10 or 11, Git, [Rust](https://rustup.rs) and the
[Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with "Desktop
development with C++".

```text
git clone https://github.com/GtechGovind/foldlark
cd foldlark
cargo run -p frontend
```

This builds and starts the app alone. Archives, servers, sharing and the previews of PDF and video are programs of
their own: `cargo build --workspace --bins` builds them too, and the app finds them beside its own program.

`cargo build --release -p frontend` makes `target\release\foldlark.exe`. [CONTRIBUTING.md](CONTRIBUTING.md) has the
rest.

## How it is built

- **The window never waits.** The part that draws cannot touch a disk or the network. It asks, and the answer comes
  later as events.
- **File work is written down first.** Each step is saved before it is done, so the app knows after a crash what
  happened.
- **Risky work runs outside.** Archives, previews of PDF and video, code of other programs, servers and sharing
  each run in a program of their own. One that crashes is ended, and the app goes on.
- **Nothing is drawn when nothing happens.** A still window rests. The little work that is left is mostly the list
  of file names following what other programs change on your drives.

[docs/architecture.md](docs/architecture.md) explains the parts and the rules between them.

## Privacy

Foldlark has no account and no telemetry. It connects only for what you ask: a server you added, a device you
share with, or a look for a new version. Settings lists every connection that its programs made. Its logs cannot
hold a file name. [docs/privacy.md](docs/privacy.md) names every file it stores and how to remove it.

## Contributing

Bug reports, ideas and code are welcome, and so is trying the app on your devices. Start with
[CONTRIBUTING.md](CONTRIBUTING.md). Please report security problems privately, as [SECURITY.md](SECURITY.md) says.

## Coming soon

None of this exists yet. Each line is an open issue, where you can follow it or help. There are no dates.

- [Send to iPhone, iPad and Mac with nothing to install there](https://github.com/GtechGovind/foldlark/issues/17).
  This is still research.
- [Browse phones and cameras inside the app](https://github.com/GtechGovind/foldlark/issues/18)
- [More languages, also from right to left](https://github.com/GtechGovind/foldlark/issues/19)
- [A build for Windows on ARM](https://github.com/GtechGovind/foldlark/issues/20)
- [Install with winget and Scoop](https://github.com/GtechGovind/foldlark/issues/21)
- [The zip version updates itself](https://github.com/GtechGovind/foldlark/issues/22)
- [Search with the index of "Everything"](https://github.com/GtechGovind/foldlark/issues/23)
- [Add-ons can do more: places in the sidebar, columns in every view](https://github.com/GtechGovind/foldlark/issues/24)
- [Several terminals at once, and the mouse in the terminal](https://github.com/GtechGovind/foldlark/issues/25)
- [More than 5,000 search results as a folder](https://github.com/GtechGovind/foldlark/issues/26)
- [More with your fingers: move tabs, pins and columns, and select text](https://github.com/GtechGovind/foldlark/issues/27)
- [Take ownership of a file or folder from the menu](https://github.com/GtechGovind/foldlark/issues/28)
- [The templates of other programs under New](https://github.com/GtechGovind/foldlark/issues/29)
- [Smaller things](https://github.com/GtechGovind/foldlark/issues/31), such as names on network drives in the search

## Licence

[Apache 2.0](LICENSE). Foldlark is drawn with [GPUI](https://www.gpui.rs), the window library of the Zed editor.
[vendor](vendor/README.md) holds a changed copy of one part of it, and says what was changed and why. The licences
of all libraries come with each release.
