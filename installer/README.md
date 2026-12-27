# installer

Setup and clean uninstall.

| File | What it does |
|---|---|
| `setup.iss` | The installer, for [Inno Setup 6](https://jrsoftware.org/isinfo.php): for the signed-in user, without admin rights |
| `package.ps1` | Makes the files of a release: the installer and a zip, both with all licences |
| `test.ps1` | Installs, replaces and removes the app. Only on GitHub, because it changes the registry |
| `give-back.cmd` | Gives folders back to File Explorer without the app |

A tag such as `v0.1.0` starts `.github/workflows/release.yml`, which does all of this and makes a draft release. Its
"Run workflow" button makes and tries the same files without a release.

## What the uninstaller does, in this order

1. It gives folders back to File Explorer, with the app and, if that fails, with the script. When both fail it stops
   and removes nothing, because folders would not open any more.
2. It removes the start with Windows and ends the copies that run from the program folder, also one without a window.
3. It removes the program.
4. It asks whether settings, undo history and the list of names go too. Without an answer, as in a silent uninstall,
   they stay.

The zip needs no installation. It keeps settings in the same place, `%LOCALAPPDATA%\RustExplorer`, and not beside the
program. When it opens folders or starts with Windows, it uses its copy described below.

## Opening folders instead of File Explorer

The switch in Settings copies the program to `%LOCALAPPDATA%\Programs\RustExplorer` and registers that copy for
the signed-in user, without admin rights. What was registered before is kept in
`HKCU\Software\RustExplorer\Before`.

Ways back:

1. The same switch in Settings.
2. `RustExplorer.exe --give-back`. It opens no window. The uninstaller calls this too.
3. `give-back.cmd`, when the app does not start or is gone. Double-click it. The app also puts it beside its
   program, as `Give folders back to File Explorer.cmd`.

File Explorer itself is never changed or removed. It always opens with Win+R and `explorer`, or from its button on
the taskbar.
