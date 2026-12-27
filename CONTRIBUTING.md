# Help to build it

Thank you. A clear bug report helps as much as code. Please read [how we treat each other](CODE_OF_CONDUCT.md) first.

## Build and start it

You need Windows 10 or 11, Git, and:

1. [Rust](https://rustup.rs) in the MSVC version, which is the usual one on Windows. The right version comes by itself.
2. The [Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with
   "Desktop development with C++".

```text
git clone https://github.com/GtechGovind/explorer
cd explorer
cargo run -p frontend
```

The first build takes some minutes. To keep your own settings and your running copy out of it, give the test copy
another folder for its data:

```text
$env:RUST_EXPLORER_DATA = "$env:TEMP\explorer-data"
cargo run -p frontend
```

## Before a pull request

```text
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

GitHub runs the same and also checks the licences of all libraries. The tests work in their own folders and do not
touch your files.

For a bug, send a fix with a test that failed before. For anything larger, open an issue first, so that no work is
lost. Keep a pull request to one thing, and say in it what you did not check. The owner merges.

## The rules in short

The whole text is in [.context](.context/README.md), about 20 minutes to read. The most important ones:

- **Never lose a file.** Every change to files can be undone, or asks first.
- **Never freeze the window.** The frontend asks `backend/engine` and gets the answer later. It never touches the disk.
- **Simple and small.** One file, one job. Plain names. Nothing for later. A new library needs a very good reason.
- **Nothing runs when nothing happens.** No timer and no drawing while the app is idle.
- **Private stays private.** No names, paths or search words in the logs.
- **For everybody.** Each control has a name for screen readers, a visible focus and a key.
- **Tests are in `tests/unit`**, in the same folders as the code.
- Do not copy from, or open, code under GPL or AGPL.

[structure.md](.context/structure.md) says where everything goes, and [design.md](.context/design.md) how it looks and
speaks.

## Good first tasks

- Try the app with a screen reader, in high contrast, on Windows 10 or on a small screen, and write down what is wrong.
- Run [the speed comparison](tools/bench/README.md) on your PC and share the result.
- Add a test with file names in your language, or with names that broke another program.
- Find a text that is hard to understand in [assets/languages](assets/languages) and make it simpler.
- Pick an issue with the label "good first issue".

## Your work stays yours

You keep the rights to what you write. By sending it, you agree that it is under the [Apache 2.0 licence](LICENSE),
like the rest.
