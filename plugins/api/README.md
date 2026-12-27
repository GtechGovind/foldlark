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

`AdminHelper` and `do_one_job` are the same for the one plugin with admin rights. It cannot inherit our input and output,
so it comes back through a named pipe. See [admin-helper](../admin-helper/README.md).

Never call `Plugin::call` or `AdminHelper::run` from the window: they wait for the answer.

May use: core, system.
Must never use: everything else.
