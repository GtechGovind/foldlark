# Contributing to Undofold

Thank you for helping. A clear bug report is worth as much as code. Please read the
[code of conduct](CODE_OF_CONDUCT.md) first.

On this page: [Ways to help](#ways-to-help) · [Build and run](#build-and-run) · [Find your way](#find-your-way) ·
[The rules in short](#the-rules-in-short) · [Before a pull request](#before-a-pull-request) ·
[What a pull request needs](#what-a-pull-request-needs) · [Texts and translations](#texts-and-translations) ·
[Good first tasks](#good-first-tasks)

## Ways to help

| You want to | Do this |
|---|---|
| Report a bug | Use the [bug form](https://github.com/GtechGovind/undofold/issues/new/choose). Say what you did, what you expected and what happened, with the version of the app and of Windows. |
| Propose an idea | Use the idea form. For anything larger than a small fix, open an issue before you write code, so that no work is lost. |
| Ask a question | Use the [discussions](https://github.com/GtechGovind/undofold/discussions). |
| Report a security problem | Do it privately, as [SECURITY.md](SECURITY.md) says. Do not open an issue for it. |
| Try the app on your devices | See [Good first tasks](#good-first-tasks). This needs no code. |
| Send a pull request | The rest of this page says how. |

## Build and run

You need Windows 10 or 11, Git, and:

1. [Rust](https://rustup.rs) with the MSVC toolchain, which is the default on Windows. `rust-toolchain.toml` selects
   the exact version by itself.
2. The [Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the workload
   "Desktop development with C++".

```text
git clone https://github.com/GtechGovind/undofold
cd undofold
cargo run -p frontend
```

The first build takes some minutes. A release build is `cargo build --release -p frontend` and makes
`target\release\undofold.exe`.

`-p frontend` builds the app alone. Archives, servers, sharing, Git marks and the previews of PDF and video are
plugins, each a program of its own beside the app. `cargo build --workspace --bins` builds them all. Without them
the app runs, and says what is not available. The command for terminals is built as `undofold-command.exe`. A
release gives it to people as `undofold.com`.

> [!TIP]
> A copy that you start this way uses the same data folder as an installed one, and hands over to a copy that is
> already running. To keep your own settings and your running copy out of it, give the test copy its own folder:
>
> ```text
> $env:UNDOFOLD_DATA = "$env:TEMP\undofold-data"
> cargo run -p frontend
> ```

The installer is only needed for a release. It is described in [installer/README.md](installer/README.md).

## Find your way

| Read | For |
|---|---|
| [docs/architecture.md](docs/architecture.md) | The parts, which part may use which, and how the main jobs work |
| [docs/code-guide.md](docs/code-guide.md) | How code is written here, and the limits for speed |
| [docs/plugins.md](docs/plugins.md) | Writing a plugin |
| [docs/add-ons.md](docs/add-ons.md) | Writing an add-on, a program of somebody else |
| [docs/user-guide.md](docs/user-guide.md) | What the app does, screen by screen |
| [docs/privacy.md](docs/privacy.md) | What the app stores |
| [vendor/README.md](vendor/README.md) | The changed copy of a part of the window library, and why |

Every folder has a `README.md` or a comment at the top of its `mod.rs` that says what it does.

## The rules in short

- **Never lose a file.** Every change to files can be undone, or asks first. All changes go through
  `backend/engine/src/operations`.
- **Never freeze the window.** The frontend asks `backend/engine` and gets the answer later. It never touches the
  disk.
- **Simple and small.** One file, one job. Plain names. Nothing for later. A new library needs a very good reason.
- **Nothing runs when nothing happens.** No timer and no drawing while the app is idle.
- **Private stays private.** No names, paths or search words in the logs. Nothing is sent anywhere.
- **For everybody.** Each control has a name for screen readers, a visible focus and a key.
- **Tests are in `tests/unit`,** in the same folders as the code, never between the code.
- **Text for the user is in `assets/languages`,** never in the code.
[docs/code-guide.md](docs/code-guide.md) has the full text and the reasons.

> [!IMPORTANT]
> No code under GPL, LGPL or AGPL. Do not copy from it, and do not read it to write a part of this project.

## Before a pull request

```text
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Some tests start our plugin programs, so build them before the tests: `cargo build --workspace --bins`.

GitHub runs the same checks with `--locked`, and `cargo deny` checks the licences and the sources of all libraries.
All must pass. A pull request that changes only documents runs none of them.

The tests work in temporary folders and under registry keys of their own. They do not touch your files or settings.
Speed limits are checked only in a release build. If you changed sorting, filtering, drawing of the file list or
search, also run the commands in [docs/code-guide.md](docs/code-guide.md#budgets).

## What a pull request needs

- **One thing.** A fix, or one feature. Unrelated clean-ups go in their own pull request.
- **A test.** For a bug, a test that failed before the fix. For a feature, tests of what it promises.
- **The template filled in:** what changed, which checks passed, the speed before and after if you touched a part
  with a limit, the size of the release program before and after, and screenshots in light and dark if it can be
  seen.
- **What you did not check.** Say so plainly. It saves the reviewer time and is never held against you.
- **Updated documents.** A new setting, shortcut or stored file belongs in the user guide or the privacy page, and a
  change that users notice belongs in [CHANGELOG.md](CHANGELOG.md).

A maintainer reviews and merges. A pull request from somebody else needs green checks and one approval before it is
merged. Commit messages say in one plain line what changed.

## Texts and translations

All text the user reads is in `assets/languages`, one file for each part of the screen, such as
`en-settings.json`. Write short, plain sentences without technical words, and say what the user can do next. The
app is in English and German. A test fails when the code uses a key that has no text, or when a language misses a
text that English has. [assets/languages/README.md](assets/languages/README.md) says how to add a language.

## Good first tasks

- Try a part that few people could try so far: receiving files from your phone, a touch screen, a USB drive or a
  disc. The issues with the label ["needs testing"](https://github.com/GtechGovind/undofold/labels/needs%20testing)
  say what to try. This needs no code.
- Try the app with a screen reader, in high contrast, on Windows 10 or on a small screen, and write down what is
  wrong.
- Run [the speed comparison](tools/bench/README.md) on your PC and share the whole report.
- Add a test with file names in your language, or with names that broke another program.
- Find a text in `assets/languages` that is hard to understand, and make it simpler.
- Pick an issue with the label "good first issue".

## Licence

You keep the rights to what you write. By sending it, you agree that it is under the
[Apache 2.0 licence](LICENSE), like the rest of the project.
