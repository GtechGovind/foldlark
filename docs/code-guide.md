# Code guide

How code is written in this project, and why. Read [architecture.md](architecture.md) first: it says which part does
what.

The aim is code that a new person understands at the first read. Simple comes first. Fast comes where a measurement
says it matters.

On this page: [The rules](#the-rules) · [Frontend](#frontend) · [Backend](#backend) · [Plugins](#plugins) ·
[Speed](#speed) and its [budgets](#budgets) · [Small code, small program](#small-code-small-program) ·
[Tests](#tests) · [Logs](#logs) · [Comments and documents](#comments-and-documents) · [Licences](#licences) ·
[Before every commit](#before-every-commit)

## The rules

1. **Plain names.** `copy_queue`, not `op_mgr`. No abbreviations except very common ones such as `id`, `url` and
   `ms`.
2. **One file, one job.** Aim for fewer than 300 lines. Split a file before it reaches 500.
3. **One function, one step.** If you need the word "and" to say what it does, split it.
4. **Nothing for later.** No trait, generic parameter, setting or layer until two real uses exist today.
5. **No repeated code.** The third copy becomes a function.
6. **The window never waits.** The frontend does not wait for a disk, the network, a shell call of Windows or a
   plugin. It asks the engine and gets the answer as an event.
7. **No hidden errors.** Handle an error, or return it with what was being done. `unwrap`, `expect` and `panic!` are
   denied by Clippy outside tests.
8. **Every change to files can be undone, or asks first.** All changes go through the operations of the engine,
   which records each step before doing it.
9. **`unsafe` only where Windows is called:** in `backend/system`, `backend/index` and plugins. Keep the block as
   small as possible and give it a `SAFETY:` comment that says why it is correct.
10. **A new library needs a reason:** what it saves, how much it adds to the program, and its licence.

Why these rules: a file manager holds people's files. A bug here can lose data, and a pause here is felt hundreds of
times a day. Small, plain code is the cheapest way to keep both under control.

## Frontend

- A view holds what is on the screen and nothing else. Decisions belong in `backend/core`.
- `render` does no work. It does not sort, format whole lists or read files. It puts stored data on the screen.
- Draw only the rows that can be seen. A folder of 100,000 items costs the same per frame as one of 100.
- Screens do not call each other. A screen sends a `Command` to the window (`frontend/src/app/commands.rs`).
- Text boxes, dialogs, notifications and scroll bars come from `gpui-component`. The file list and the right-click
  menu of files are our own, because they have to stay fast with very many items.
- Colours, sizes and spacing come from `frontend/src/ui/theme.rs`. Never write a colour in a view.
- Every control has a name for screen readers, a visible focus and a way to reach it with the keyboard.
- Text the user reads comes from `assets/languages`, through `t("key")`. A missing key fails a test, and so
  does a text that is missing in one of the languages. Fixed text sizes go through `letters(size, cx)`, so that they
  follow the text size of Windows.
- Nothing draws and no timer runs while nothing happens. An animation asks for frames only while it moves.

```rust
// The view asks, and the answer arrives later as events.
let (events, folder) = Backend::engine(cx).files.open(&self.place, self.look.clone())?;
self.folder = Some(folder);
self.reader = cx.spawn_in(window, async move |this, cx| {
    while let Some(event) = events.next().await {
        if this.update_in(cx, |this, window, cx| this.folder_event(event, window, cx)).is_err() {
            break;
        }
    }
});
```

## Backend

- `backend/core` has no Windows and no GPUI code, so its tests run in seconds on any thread.
- A method of the engine returns at once. Long work runs on its own thread and reports through a `Running<T>`.
- Send results in batches as they arrive. Never wait for the whole folder.
- Every long job can be cancelled. Dropping the `Running` cancels it, and the worker checks between small steps.
- A worker that has nothing to do sleeps until Windows or the engine wakes it. It does not look again and again.
- Before reading a file, check that it is on this PC. Reading a file that is only in the cloud would download it.
- Treat file names, file contents, network answers and plugin replies as untrusted. Check sizes before reserving
  memory, and check every offset against the end of the buffer.
- Pass plain data between the parts. The frontend and the backend share no locks.
- The backend returns short fixed codes, such as `access_denied`. The frontend turns them into sentences.

```rust
/// Lists a folder or the Recycle Bin and keeps sending rows until one of the two is dropped.
pub fn open(&self, place: &Place, look: Look) -> io::Result<(Running<FolderEvent>, OpenFolder)> {
```

## Plugins

- Each plugin is its own program with a `README.md`: what it does, when it starts and what it may touch.
- A plugin talks to the app only through `plugins/api`. It never uses the frontend, the engine or another plugin.
- Every question has a time limit. When a plugin is slow, missing or crashes, the app goes on and says what is not
  available.
- A plugin closes itself when nobody asks.

[plugins.md](plugins.md) has the details.

## Speed

Measure first. `tools/bench` compares a release build with File Explorer and other file managers on the screen, and
anybody can run it. Write the number into the pull request.

- Choose simple data that lies together in memory: a `Vec` before a map, a map before a tree of pointers.
- No memory allocation for each row while scrolling.
- Clever code needs a comment with the measured gain. Without a gain there is no clever code.
- A result more than 10% slower than the last one must be explained or fixed before the change is merged.

### Budgets

These are limits that the work is held to, not results. Measured numbers for one PC come from `tools/bench`.

| What | Limit | Why this number |
|---|---|---|
| Window on screen, from a cold start | 150 ms | Below about a fifth of a second a start feels immediate. A file manager is opened many times a day. |
| First rows of a normal folder | 30 ms | Two frames at 60 Hz. The folder seems to be there when the click ends. |
| Search results after a key | 30 ms | Results must keep up with typing, or the list lags behind the text. |
| Right-click menu with our own rows | 50 ms | A menu that opens later than this feels detached from the click. |
| Preview of a picture or text with Space | 80 ms | The preview replaces opening a program, so it has to be clearly faster than that. |
| One frame while scrolling | 17 ms | One frame at 60 Hz. |
| Processor use when nothing happens | 0% | A program that is open all day must not use the battery. |

Some limits are checked by tests. They count only in a release build, because a debug build is many times slower:

| Test | Limit | Command |
|---|---|---|
| Sort 100,000 items by any column | 100 ms | `cargo test --release -p backend-core speed -- --nocapture --test-threads=1` |
| Filter 100,000 items, also with a wildcard or a regex | 16 ms | the same |
| Select all, a range, a box or the inverse of 1,000,000 rows | 50 ms | the same |
| Draw one frame of a folder with 100,000 items, as rows and as icons | 16 ms | `cargo test --release -p frontend --lib frame -- --nocapture` |
| Search 5,000,000 made-up names, slowest of many searches | 30 ms | `cargo test --release -p backend-index -- --ignored --nocapture --test-threads 1 speed_of` |
| Load the saved names of 5,000,000 entries | 500 ms | the same |
| Build the right-click menu for 100,000 selected files | 50 ms | `cargo test -p frontend` |

The app also writes how long each action took into its log, for example `folder.open.first_rows` with `ms`. See
[Logs](#logs).

## Small code, small program

- Build only what is needed now. Delete code that nothing uses in the same pull request.
- Use what Windows, the standard library or a library we already have offers before adding anything.
- Turn off a library's default features and name only the ones in use. No two libraries for one job.
- No commented-out code, no empty wrappers, no examples left behind.
- Release builds use one code unit, link-time optimisation, stripped symbols and `panic = "abort"`. The optimisation
  level stays at 3, because search and scrolling need it.
- A pull request states the size of the release program before and after. Growth of more than 200 KB needs a reason.
- Plugins are separate files, so nobody pays for a service they do not use.

## Tests

- No test lies between the code. `tests/structure.rs` fails when one does.
- `tests/unit` in each package has the same folders as `src`. The tests of `src/items/sort.rs` are in
  `tests/unit/items/sort.rs`. The source file names its test file in its last lines, so the tests can reach private
  items:

  ```rust
  #[cfg(test)]
  #[path = "../../tests/unit/items/sort.rs"]
  mod tests;
  ```

- A file directly in `tests`, such as `backend/core/tests/logging.rs`, uses the package from outside, as the rest of
  the app does.
- Tests work in temporary folders and under registry keys of their own. They do not touch the files or settings of
  the person who runs them.
- A fix for a bug comes with a test that failed before the fix.

## Logs

The app writes one line of JSON per event to a local file:

```json
{"time":"2026-12-27T14:02:11.052Z","level":"info","event":"folder.open.done","job":38482906972161,"ms":27,"count":318}
```

- Event names are constants in `backend/core/src/logs/events.rs`. Add a new one there.
- `job` is the same number on every line of one action. Its upper bits come from the process, so lines of the app
  and of a plugin never share a number.
- An action is a `Job`. It writes `<event>.start` and then exactly one of `.done`, `.failed` or `.cancelled`.
  Dropping a job without ending it writes `.cancelled`.
- **A line holds only numbers and text from the source code.** The fields are `&'static str` and integers, so a file
  name, a path or a search word cannot be logged by mistake. Do not add a field that takes a `String`.
- `error` means the user lost something or could not finish. A failure carries a short fixed `code`.
- Writing a log never makes the caller wait. When the writer falls behind, new lines are dropped.

## Comments and documents

- Every folder has a `README.md` or a comment at the top of `mod.rs` that says what it does and what it does not do.
- Every public function has a comment on what it promises.
- Comments explain why. The code already says what.
- Finished work leaves no `TODO`. Open work is an issue.

## Licences

Foldlark is under the Apache 2.0 licence. Libraries may be under MIT, Apache 2.0, BSD, ISC, zlib and similar
licences. `deny.toml` holds the exact list, and `cargo deny` checks it on every pull request.

> [!IMPORTANT]
> Do not copy from code under GPL, LGPL or AGPL, and do not read such code to write a part of this project. That
> would put the licence of the whole app in question.

A file taken from elsewhere says where it came from.

A library that had to be changed lies in `vendor`, with its licence. [Its README](../vendor/README.md) names each
change and the reason, and each changed place says "Foldlark" in a comment.

## Before every commit

```text
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Formatting uses lines of up to 120 characters (`rustfmt.toml`). The Rust version is fixed in `rust-toolchain.toml`.
