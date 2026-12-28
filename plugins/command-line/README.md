# plugins/command-line

Opens and controls the app from a terminal. The command is `undofold`:

```text
undofold .                                      this folder
undofold --pane "D:\My Photos"                  beside what the window shows now
undofold --select notes.txt --run copy_path     one item, and an action on it
undofold --actions                              the names of all actions
undofold --help                                 everything else
```

The program is `undofold.com`, beside `Undofold.exe`. It is built as `undofold-command.exe` and gets its name when
it is packed. PowerShell and the Command Prompt take `.com` first. In Git Bash, type `undofold.com`. The installer
asks whether it should be found from every folder. With the zip, type `.\undofold --add-to-path` once in its folder.
`undofold --remove-from-path` undoes both.

**When it starts:** when somebody types it or a script runs it. It ends at once. It is the only plugin that the app
does not start, so it does not use `plugins/api`.

**How it works:** it asks the running app through the pipe that also joins later starts of the app
(`backend/system/src/shell/instance.rs`). Only the same user can open that pipe. When no app runs, it starts the
`undofold.exe` beside it, or the installed one.

**What it may touch:** its own log and, only with `--add-to-path` and `--remove-from-path`, its own folder in the
user's list of folders for commands. The app does all the work, with the same rules and the same questions as
for a click. An action never runs twice, and with `--select` never on another item.

| Exit code | Meaning |
|---|---|
| 0 | Done. For an action: it has begun, and the app shows the rest. |
| 1 | The app could not be started or did not answer |
| 2 | An option or action does not exist |
| 3 | There is nothing at this path |
| 4 | The action is not possible now. The reason is in the error output. |

`tests/command.rs` runs the real command against a program that plays the app.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
