# installer

Setup and clean uninstall, the files of a release, and the key that signs updates.

On this page: [Updates and their key](#updates-and-their-key) ·
[Which programs are in it](#which-programs-are-in-it) · [The command in a terminal](#the-command-in-a-terminal) ·
[What the uninstaller does](#what-the-uninstaller-does-in-this-order) ·
[Opening folders instead of File Explorer](#opening-folders-instead-of-file-explorer)

| File | What it does |
|---|---|
| `setup.iss` | The installer, for [Inno Setup 6](https://jrsoftware.org/isinfo.php): for the signed-in user, without admin rights |
| `package.ps1` | Makes the files of a release: the installer and a zip, both with all programs and licences |
| `sign.ps1` | Makes the key for updates and signs a setup program with it. Only for the owner |
| `update-key.txt` | The public half of that key. It is built into the app |
| `test.ps1` | Installs, replaces and removes the app. Only on GitHub, because it changes the registry |
| `give-back.cmd` | Gives folders back to File Explorer without the app |

A tag such as `v0.1.2` starts `.github/workflows/release.yml`, which does all of this and makes a draft release. Its
"Run workflow" button makes and tries the same files without a release.

```mermaid
flowchart LR
    tag["A tag, such as v0.2.0"] --> build["GitHub builds, packs and tries the files"]
    build --> draft["A draft release"]
    draft --> sign["The owner tries the setup and signs it"]
    sign --> note["update-x64.txt is added"]
    note --> publish["The release is published"]
```

## Updates and their key

The app installs an update only when it was signed with the private key of the owner. Whoever has that key can give
programs to everybody who uses the app. So it stays with the owner, and never on GitHub, also not as a secret there:
then somebody who gets into the GitHub account still cannot reach a single installed copy.

**The key was made once,** before the first release. Its public half is in `update-key.txt`, so the app offers to
look for updates. With a file that holds no key, the app shows nothing about updates. This is how it was made:

1. Plug in a USB stick. Close programs that share or record the screen.
2. `installer\sign.ps1 -NewKey -Backup E:\undofold-key.txt`
3. Copy the backup to a second place that is not this PC, such as a password manager. Keep both offline.
4. Commit `installer/update-key.txt`.

The script refuses to make a second key while `update-key.txt` holds one.

Version 0.1.0 was published as Foldlark. Windows sees Undofold as a new app, so the setup of Undofold does not
replace Foldlark: it is uninstalled by hand.

A copy for daily use is in `%APPDATA%\Undofold signing key.txt`. Windows locks it, so only this user on this PC can
read it. On a new PC: `installer\sign.ps1 -Restore E:\undofold-key.txt`.

**For every release,** between the draft and its publication:

```text
gh release download v0.2.0 --pattern "*-setup.exe" --pattern SHA256SUMS.txt
Get-FileHash Undofold-0.2.0-x64-setup.exe          # the same as in SHA256SUMS.txt
installer\sign.ps1 -Setup Undofold-0.2.0-x64-setup.exe
gh release upload v0.2.0 update-x64.txt
```

Try that setup before you sign it. Without `update-x64.txt` the release works, but no app finds it.

> [!WARNING]
> **If the key is lost,** nobody can sign for the installed copies any more. Take the old line out of
> `update-key.txt`, make a new key as above, and ask people to install the next version by hand. **If somebody else
> has it,** do the same at once, and say so in [SECURITY.md](../SECURITY.md): the old copies still trust the old key.

An update runs the normal setup without questions, and only after the user pressed the button. The app itself is
replaced last. When the setup stops halfway, the old one still runs, says so and offers the update again.

## Which programs are in it

The app and every plugin with a program. `tools/programs.ps1` reads them from the workspace, so a new plugin is
built, packed, installed and removed without a change here. The app finds a plugin because it lies beside it. An
update removes plugins that the new version does not have any more.

## The command in a terminal

The command is the program `undofold.com`, beside `Undofold.exe`. PowerShell and the Command Prompt take `.com`
before `.exe`, so `undofold` starts it. In Git Bash, type `undofold.com`.

The installer asks whether to open folders from a terminal with `undofold`. Yes is chosen at first, and an update
keeps the answer. It then runs `undofold --add-to-path`, which adds the program folder at the end of the user's own
list of folders (`Path` in `HKCU\Environment`). Nothing else in the list changes, and no admin rights are needed.
Terminals that are already open must be opened again. The uninstaller takes the folder out with
`undofold --remove-from-path`. For a silent installation without it, use `/TASKS=""`.

With the zip, type `.\undofold --add-to-path` once in the unpacked folder, and `undofold --remove-from-path` before
deleting that folder.

## What the uninstaller does, in this order

1. It gives folders back to File Explorer, with the app and, if that fails, with the script. When both fail it stops
   and removes nothing, because folders would not open any more.
2. It removes the start with Windows and the command in terminals, and ends the copies that run from the program
   folder, also one without a window, and plugins.
3. It removes the programs.
4. It asks whether settings, undo history, the list of names, tags, notes, collections, workspaces, scripts and
   add-ons go too. Without an answer, as in a silent uninstall, they stay.

The zip needs no installation. It keeps settings in the same place, `%LOCALAPPDATA%\Undofold`, and not beside the
program. When it opens folders or starts with Windows, it uses its copy described below.

## Opening folders instead of File Explorer

The switch in Settings copies the program and its plugins to `%LOCALAPPDATA%\Programs\Undofold` and registers
that copy for the signed-in user, without admin rights. What was registered before is kept in
`HKCU\Software\Undofold\Before`.

Ways back:

1. The same switch in Settings.
2. `Undofold.exe --give-back`. It opens no window. The uninstaller calls this too.
3. `give-back.cmd`, when the app does not start or is gone. Double-click it. The app also puts it beside its
   program, as `Give folders back to File Explorer.cmd`.

File Explorer itself is never changed or removed. It always opens with Win+R and `explorer`, or from its button on
the taskbar.
