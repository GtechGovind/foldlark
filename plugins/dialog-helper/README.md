# plugins/dialog-helper

Recent folders for the Open and Save windows of other programs. The program is `foldlark-dialog-helper`.

**When it starts:** when "Recent folders in Open and Save windows" is on in Settings, page "Windows". It is off at
first. It runs as long as the app does, also when no window of the app is open, and ends with it.

**What it does:** when such a window comes to the front, a button shows below it. The button, or Ctrl+G, opens a list
of the folders used last. Choosing one shows it in that window, and the name of the file stays as it was.

**How, without code in other programs:** Windows tells us in our own program which window is in front
(`WINEVENT_OUTOFCONTEXT`). To go to a folder, we do what a person does: click beside the path at the top, write the
folder there and press Enter in that field. Windows itself carries these messages over. Two other ways were left out
on purpose:

- A hook or an add-on for the shell would load our code into every program, and one mistake would crash them all.
- Writing the folder into the field for the file name and pressing the main button is the usual trick. In our tests a
  Save window then saved the file at once, in the old folder.

**What it may touch:** the path at the top of such a window, and nothing else in it: not the name of the file, and
not a button. It reads no keys and no files.

**What it leaves alone:**

- Windows without a path at the top, such as a Save window that was made small, and the old kind.
- Programs with admin rights. Windows does not let us reach them.
- Programs with Open and Save windows of their own making.

**Tests:** `tests/windows.rs` works with real windows of Windows, on a desktop that nobody sees and with a registry
of their own.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
