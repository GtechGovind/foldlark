# installer

Setup and clean uninstall.

## Opening folders instead of File Explorer

The switch in Settings copies the program to `%LOCALAPPDATA%\Programs\RustExplorer` and registers that copy for
the signed-in user, without admin rights. What was registered before is kept in
`HKCU\Software\RustExplorer\Before`.

Ways back:

1. The same switch in Settings.
2. `RustExplorer.exe --give-back`. It opens no window. An uninstaller calls this too.
3. `give-back.cmd`, when the app does not start or is gone. Double-click it. The app also puts it beside its
   program, as `Give folders back to File Explorer.cmd`.

File Explorer itself is never changed or removed. It always opens with Win+R and `explorer`, or from its button on
the taskbar.
