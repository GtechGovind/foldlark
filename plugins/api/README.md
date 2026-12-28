# plugins/api

Messages, the pipe they travel through, starting and stopping plugins.

- The app holds a `Plugin` for each one. The program starts with the first question and closes itself after a minute
  without one.
- A plugin's `main` calls `serve` with one function that answers questions.
- They talk through the plugin's own input and output. No other program can open these, so nobody else can ask.
- Each message is its length in four bytes and then JSON, 16 MB at most. The first one carries the version.
- A plugin that is silent for too long, crashes or sends rubbish is ended. After three new starts in a row
  that failed too, it stays off until the app starts again.
- When the app ends or crashes, Windows ends its plugins.
- `Plugin::locked` is for plugins that open risky files. Such a program runs in a Windows app container without any
  rights: it cannot open the user's files, the network or another program, and Windows ends it when it wants more
  memory than it may have. It gets open files and shared memory through `Plugin::call_with`, and nothing by name.
  A crash is expected there, so only failed starts count. Each `Lock` has a name, and programs with different names
  cannot meet. With `draws: false` Windows refuses all calls for windows and drawing.
- `src/extensions.rs` holds the interface for add-ons of other people. It only grows. See
  [add-ons.md](../../docs/add-ons.md).
- `src/viewer.rs` holds the messages of `plugins/viewer-host`, because the app must not depend on a plugin.

`AdminHelper` and `do_one_job` are the same for the one plugin with admin rights. It cannot inherit our input and
output, so it comes back through a named pipe. See [admin-helper](../admin-helper/README.md).

Never call `Plugin::call` or `AdminHelper::run` from the window: they wait for the answer.

May use: core, system.
Must never use: everything else.
