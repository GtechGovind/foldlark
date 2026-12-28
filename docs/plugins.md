# Writing a plugin

A plugin is a small program of its own that does one extra job for the app. The app starts it when the job is first
needed, asks it questions, and ends it when it misbehaves. This page shows how to write one with `plugins/api`.

[architecture.md](architecture.md#plugins) explains why plugins are separate programs.

> [!NOTE]
> Plugins are part of this repository and are built with the app. Programs of other people are add-ons. They run
> shut in, and [add-ons.md](add-ons.md) is their interface.

| Step | Where |
|---|---|
| 1. Make the folder and the package | [The folder](#the-folder) |
| 2. Answer questions with `serve` | [The plugin's side](#the-plugins-side) |
| 3. Ask from the engine with `Plugin::call` | [The app's side](#the-apps-side) |
| 4. Know when the program starts and ends | [The life of a plugin program](#the-life-of-a-plugin-program) |
| 5. Test with real processes, and go through the list | [Tests](#tests), [Checklist](#checklist) |

## State of this version

`plugins/api` (package `plugin-api`) is complete and has tests with real processes. Each folder under `plugins` has a
`README.md` with its job. A folder without a `Cargo.toml` holds no program. `plugins/git` is a small complete example.
This page describes the interface as it is in the code.

## What a plugin may use

| May use | Must never use |
|---|---|
| `plugin-api`, `backend-core`, `backend-system`, `backend-index` | `frontend`, `backend-engine`, another plugin |

`tests/structure.rs` checks this for every package whose name starts with `plugin-`.

## The folder

```text
plugins/<name>/
├─ Cargo.toml     package plugin-<name>, program undofold-<name>
├─ README.md      what it does, when it starts, what it may touch
├─ src/main.rs
└─ tests/         tests/unit has the same folders as src
```

`Cargo.toml`:

```toml
[package]
name = "plugin-lines"
version.workspace = true
edition.workspace = true
license.workspace = true
publish.workspace = true

# The app looks for undofold-<name>.exe beside its own program file.
[[bin]]
name = "undofold-lines"
path = "src/main.rs"

[dependencies]
plugin-api = { path = "../api" }
serde.workspace = true

[lints]
workspace = true
```

Add the folder to `members` in the `Cargo.toml` at the top. The workspace lints deny `unwrap`, `expect` and `panic!`
in a plugin as everywhere else.

## The plugin's side

The `main` of a plugin calls `serve` and nothing else:

```rust
pub fn serve<Q, A>(
    program: &str,
    answer: impl Fn(Q, &Reply) -> Result<A, &'static str> + Send + Sync + 'static,
) -> io::Result<()>
where
    Q: DeserializeOwned,
    A: Serialize,
```

- `program` names the log file, such as `lines.log`.
- `Q` is the question and `A` the last part of the answer. Both are your own types with `serde`.
- `answer` returns the answer, or a short fixed code of what went wrong, such as `"not_found"`.
- `serve` returns when the app is gone, or when nobody asked for one minute.

A complete plugin:

```rust
use std::path::PathBuf;

use plugin_api::{Reply, serve};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
enum Question {
    /// How many lines a text file has.
    CountLines { file: PathBuf },
}

#[derive(Serialize)]
struct Answer {
    lines: u64,
}

fn answer(question: Question, reply: &Reply) -> Result<Answer, &'static str> {
    match question {
        Question::CountLines { file } => {
            let text = std::fs::read(&file).map_err(|_| "not_found")?;
            let mut lines = 0;
            for block in text.chunks(1 << 20) {
                lines += block.iter().filter(|byte| **byte == b'\n').count() as u64;
                // Tells the app how far it is. False when nobody wants the rest.
                if !reply.part(&lines) {
                    return Err("stopped");
                }
            }
            Ok(Answer { lines })
        }
    }
}

fn main() -> std::io::Result<()> {
    serve("lines", answer)
}
```

Rules for the plugin's side:

- **Each question runs on its own thread.** Several can run at the same time, so `answer` must be safe to call from
  many threads. Keep shared state behind a lock, or keep none.
- **Send parts for long work.** `reply.part(&value)` sends some of the answer before the end. Each part also tells
  the app that the plugin is alive. It returns `false` when the app has cancelled the question.
- **Long work can be paused.** Ask `reply.wish()` between small steps, or call `reply.may_go_on()`, which waits
  while the app wants the work to stand still and returns `false` when nobody wants the rest.
- **Check for a cancel between small steps** with `reply.is_cancelled()`, also when you send no parts. After a
  cancel the app waits two seconds for the question to end and then ends the plugin.
- **Never print to the standard output.** It carries the messages. One stray line makes the app end the plugin as
  broken. The standard error goes nowhere.
- **Keep one message under 16 MB.** A larger answer is replaced by the failure `too_big`. Send large results in
  parts.
- **Do not hold on to work.** A plugin with no open question closes itself after one minute. The app starts it again
  with the next question, so do not keep state in memory that cannot be made again.
- **Treat what a question points to as untrusted.** The question comes from the app. The files, archives and
  network answers it names do not. Check sizes before reserving memory.

Codes that `serve` sends by itself:

| Code | When |
|---|---|
| `unknown_request` | The question does not fit `Q`, for example after a change to the type on one side only |
| `bad_answer` | The answer could not be written as JSON |
| `too_big` | The answer is larger than 16 MB |

### Logs

The app passes its data folder as the first argument. `serve` then starts the log in
`<data>\logs\<program>.log`. Use `backend_core::logs::Job` as the app does. A log line can hold only numbers and text
from the source code, so a plugin cannot log a file name by mistake either. Without the argument the plugin works
without logs.

### Connections

Whoever uses the app can see every connection in Settings, page "Network". Call
`backend_core::logs::ledger::connect` with the name of the other computer right before connecting, keep what it gives
as long as the connection, and tell it how many bytes went each way. `tests/structure.rs` knows the usual calls that
connect or listen, and fails for a file that has more of them than calls to `ledger::connect`.

## The app's side

The app holds one `Plugin` for each plugin. Making it starts nothing:

```rust
/// The plugin `undofold-<name>.exe` beside our own program. It writes its logs below `data`.
pub fn new(name: &str, data: &Path) -> Plugin

/// Asks one question and waits for the whole answer. `on_part` gets what arrives before the end.
pub fn call<P: DeserializeOwned, A: DeserializeOwned>(
    &self,
    question: &impl Serialize,
    silence: Duration,
    is_stopped: &dyn Fn() -> bool,
    on_part: &mut dyn FnMut(P),
) -> Result<A, PluginError>
```

```rust
let plugin = Plugin::new("lines", data);
let question = Question::CountLines { file };
let answer: Answer = plugin.call(&question, Duration::from_secs(10), &|| cancel.is_stopped(), &mut |so_far: u64| {
    events.send(Progress(so_far));
})?;
```

- **`call` waits.** Never call it from the window's thread. In the engine it belongs inside the worker of a
  `Running` job.
- **`silence`** is the longest time without any message for this question. A part resets it. Choose it for the
  slowest single step, not for the whole job.
- **`is_stopped`** is asked about every 50 ms. When it says yes, the plugin gets a cancel and `call` returns
  `Stopped`.
- **Many threads may call at once.** They share one running program.
- `call_resting` is `call` for long work that the user can pause. `call_with` also hands over open files: the
  question gets their numbers in the plugin, which must take and close each of them.
- The question type must be the same on both sides. Put it where both can use it. A plugin cannot use
  `backend-engine`, so shared types belong in `backend-core`.

What `call` returns when there is no answer:

| `PluginError` | Meaning | What the app does next |
|---|---|---|
| `Missing` | The program is not there, or Windows did not start it | Tries again with the next question |
| `OtherVersion` | The plugin speaks another version of the protocol | The same |
| `TooSlow` | No message for longer than `silence`, or no greeting within 5 seconds | Ends the program and counts a failure |
| `Broken` | It crashed or sent something that is not a message | Ends the program and counts a failure |
| `GaveUp` | It failed again after three new starts in a row | It stays off until the app starts again |
| `Stopped` | The caller cancelled the question | Nothing |
| `Failed(code)` | The plugin works, but could not do this. The code is the plugin's own | Nothing |

One good answer sets the count of failures back to zero. Every error has a `code()` for the log, such as
`plugin_too_slow`. The feature that uses the plugin must go on without it and tell the user what is not available.

## The life of a plugin program

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Resting
    Resting --> Starting: the first call
    Starting --> Running: greeting within 5 seconds
    Starting --> Resting: no greeting, or another version
    Running --> Resting: goodbye after one minute without a question
    Running --> Resting: ended, because it was too slow or broken
    Resting --> Off: three new starts in a row failed
    Off --> [*]: the app ends
```

1. The first `call` starts the program without a window. Its standard input and output are pipes that only the app
   holds.
2. The plugin sends a greeting with the protocol version. The app waits five seconds for it.
3. Questions and answers travel in both directions. Each question has a number, so answers can arrive in any order.
4. After one minute without an open question the plugin says goodbye and ends. A question that was sent at the same
   moment is asked again to a new program, once.
5. The program is in a Windows job object that belongs to the app. When the app ends or crashes, Windows ends the
   plugin.

A plugin runs as the signed-in user, like the app. One that handles risky files must restrict itself, or is started with
`Plugin::locked(Lock { name, memory, draws })`: then it is in a Windows app container without rights, with a limit for
its memory, and gets only files that are open already (`call_with`). With `draws: false` Windows also refuses it all
calls for windows and drawing. A locked plugin writes no log, and the app ends it a minute after its last answer.

Not every program under `plugins` lives this way. `dialog-helper` runs as long as the app. `sharing` can start with
the first window. `command-line` is started by the user and asks the app, not the other way round. `admin-helper`
is started by Windows with administrator rights and talks through a named pipe. Their READMEs say why.

## The messages

A message is its length as four bytes, lowest byte first, and then that many bytes of JSON. The length may be at most
16 MB (16 × 1024 × 1024 bytes). The app treats a plugin that announces a longer one as broken.

From the app to the plugin:

```json
{"Ask":{"id":0,"body":{"CountLines":{"file":"C:\\notes.txt"}}}}
{"Rest":{"id":0,"rests":true}}
{"Cancel":{"id":0}}
```

From the plugin to the app:

```json
{"Hello":{"version":2}}
{"Part":{"id":0,"body":120}}
{"Done":{"id":0,"body":{"lines":318}}}
{"Failed":{"id":0,"code":"not_found"}}
"Bye"
```

`body` is the JSON of your own types. `Rest` asks a question to stand still, or to go on. The version is `VERSION`
in `plugins/api/src/lib.rs`. Add-ons keep their own version, 1, through `serve_as` and `Plugin::speaks`. `VERSION`
changes when an older plugin would no longer understand the app, or the other way round. The app and its plugins are
installed together, so a different version means a broken installation.

## Tests

`plugins/api/tests/calls.rs` shows the pattern for a test with real processes: the test program starts itself again
with an argument and is then the plugin. `Plugin::at(program, arguments)` starts any program in place of
`undofold-<name>.exe`.

Test at least: a good answer, an answer in parts, a cancel in the middle, and a question that the plugin refuses.
Keep the rules of the job in functions that a unit test can call without a process.

## Checklist

- [ ] The folder has `Cargo.toml`, `README.md`, `src` and `tests`, and is in the workspace.
- [ ] The program is named `undofold-<name>`.
- [ ] `main` only calls `serve`.
- [ ] Nothing prints to the standard output.
- [ ] Long work sends parts and checks for a cancel.
- [ ] Every failure is a short fixed code, and the frontend has a text for it in `assets/languages`.
- [ ] The app works when the plugin is missing.
- [ ] `tests/structure.rs` passes.
