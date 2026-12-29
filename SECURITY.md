# Security

How to report a problem, what counts as one, what the app promises, and how to check a download.

On this page: [Report a problem](#report-a-problem) · [What counts](#what-counts) ·
[How the app is built to be safe](#how-the-app-is-built-to-be-safe) ·
[Check what you downloaded](#check-what-you-downloaded)

## Report a problem

Please do not open a public issue. Use
[Report a vulnerability](https://github.com/GtechGovind/undofold/security/advisories/new) on GitHub. Only you and the
maintainers can read the report.

Tell us:

- the version of the app and of Windows
- what somebody could do with the problem
- how to see it. A small example helps most.

We answer as soon as we can, tell you what we found, and agree with you when the problem is made public. If you
like, the notes of the fix name you. Please give us the time to release a fix before you publish details.

## Which versions get fixes

Only the newest release.

## What counts

We want to hear about:

- A file, folder, file name, picture, shortcut or network place that makes the app run something, or read, change
  or show files it should not.
- A way to lose or change files without a question, or to make undo remove something it should not.
- A way for another user of the PC, or for a program with fewer rights, to reach your files or to give commands
  through the app or one of its plugins.
- A way to make the app gain administrator rights.
- Private data in the logs. They must never hold names, paths or search words.
- The app sending anything over the network by itself.
- A way for an add-on to reach a file, the network or a program that it was not given.
- A way for a device nearby to save, replace or run something on the PC without a yes.
- An archive that writes outside the folder it is extracted to.
- A problem in the installer, the uninstaller or the release files.

Not a security problem, but welcome as a normal issue:

- A crash that needs a file you made yourself and that only stops the app.
- Something a program can do anyway when it already runs as you. Such a program can read your files without
  Undofold.
- Problems in Windows, in another program that the app starts, or in a codec that Windows uses for pictures. Tell
  us all the same if the app could avoid the problem.

## How the app is built to be safe

These are the properties we defend. A way around one of them is a vulnerability.

### Rights

| Property | How it is kept |
|---|---|
| **No administrator rights** | The app never runs as administrator. When Windows refuses a job, the user can let a small program do this one job as administrator, after our question and the one of Windows. It does only jobs from a fixed list, and it ends with the job. [Its README](plugins/admin-helper/README.md) says who could attack it. |
| **Only your own account** | Changes to the registry are under `HKEY_CURRENT_USER`. The program and its data are in your profile. Only the small program for administrator work can write outside it, in the one job you allowed. |
| **One user** | A second start of the app talks to the running copy through a named pipe that only the same user can open. |
| **Names cannot become commands** | A terminal starts in a folder as its working folder. Where the folder name must be part of a command line, for the terminal as administrator, it is quoted so that no sign in it can start a command. The terminal is started from its full path, so that no other program with the same name runs. |

### The network

| Property | How it is kept |
|---|---|
| **Nothing is sent** | No account and no telemetry. The app looks for updates only when the user wants it. See [docs/privacy.md](docs/privacy.md). |
| **Sharing stays near and asks first** | It uses only the local network, and listens only while the Share panel is open or "Always receive" is on. Nothing is saved before you accept, nothing is replaced, and a received file keeps the mark of a download. The page behind a QR code has a long secret in its address, works for one phone and closes after ten minutes. It is not encrypted, and the panel says so. |
| **Updates are signed** | The app starts the setup of an update only when the owner of the project signed exactly this file. The private key for that is not on GitHub. Its public half is built into the app, from `installer/update-key.txt`. See [installer/README.md](installer/README.md). |
| **Servers must prove who they are** | Certificates are always checked. A server with a new SSH key gets nothing until you have said yes, and one whose key has changed stops with a warning. Plain FTP says that it is not private. |
| **Passwords stay with Windows** | They are only in its Credential Manager, never in a file, a log or a command line. |
| **No downloads by accident** | Files that are only online are not read for previews or thumbnails. An SVG drawing cannot make the app load another file. |

### Files and code from outside

| Property | How it is kept |
|---|---|
| **Untrusted input** | File names, file contents, answers of network drives and plugin replies are checked before they are used. Sizes are checked before memory is reserved. |
| **Plugins are separate programs** | A plugin is asked through its own standard input and output, which no other program can open. A plugin that crashes or hangs is ended, and Windows ends all plugins with the app. |
| **Code of other programs stays outside** | The app does not load the menu entries, icons and previews of other programs. A program of its own, `undofold-shell-host.exe`, loads them. When one of them crashes or hangs, only that program ends. |
| **Risky files are opened without rights** | PDF, fonts, icons, 3D models, sound and video are read by a program in a Windows app container. It cannot open your files, reach the network or start a program. It gets one open file. |
| **Add-ons are shut in** | An add-on of somebody else runs in the same kind of container, and gets only what you agreed to. [docs/add-ons.md](docs/add-ons.md) says what it can still learn. Your own scripts are different: they have all your rights. |
| **Archives cannot leave their folder** | Names that lead out of it are refused, links are never made, nothing is written over a file, and an archive that grows suspiciously large needs a yes. |
| **A repository starts nothing** | The Git marks are read from Git's files. No program, hook or filter that a repository names is ever run. |
| **Libraries are pinned** | `Cargo.lock` fixes every version, releases are built with `--locked`, and `cargo deny` refuses libraries from unknown sources. |

## Check what you downloaded

Download the app only from the releases page of this project on GitHub, `github.com/GtechGovind/undofold/releases`.
There is no other official place.

Each release has the file `SHA256SUMS.txt`. In PowerShell:

```text
Get-FileHash Undofold-0.1.3-x64.zip -Algorithm SHA256
```

The result must be the same as the line for that file in `SHA256SUMS.txt`.

GitHub builds the release files from the tag of the version. The [GitHub command line](https://cli.github.com) can
prove that GitHub built a file from this code, for the setup and for the zip:

```text
gh attestation verify Undofold-0.1.3-x64-setup.exe --repo GtechGovind/undofold
```

> [!WARNING]
> Version 0.1.3 is a beta. Its files are not signed with a Windows certificate yet, so Windows may warn before the
> first start. Do one of the two checks above before you run a file.

Version 0.1.0 was published under the old name of the app. Its files are `Foldlark-0.1.0-x64-setup.exe` and
`Foldlark-0.1.0-x64.zip`.
