# plugins/git

Says how files and folders differ from the last commit of the Git repository around them, which branch is checked
out, and which files Git ignores. The program is `undofold-git.exe`.

It starts when a folder inside a repository is opened, or when a search leaves out ignored files, and ends by itself
after a minute without work. The app asks it through `backend/engine/src/git.rs`. The questions and answers are in
`plugins/api/src/git.rs`.

## Why it does not run `git`

A repository can come from anybody, and its own settings can name programs that `git status` starts: `core.fsmonitor`,
`filter.<name>.clean`, helpers for missing objects, and more with each version. Not all of them can be switched off
from outside. So this program reads Git's files itself. It has no code that starts a program, and it also tells
Windows to refuse that. It works without Git, too.

## What it may touch

It only reads: the `.git` folder, the files of the project, `.gitignore`, and the user's own `.gitconfig` and list of
ignored files. It writes nothing except its log, and uses no network. Files named by a repository on another drive or
server are not opened.

## How it looks

1. `store` reads the branch (`place.rs`), the list of known files (`index.rs`) and the last commit (`objects.rs`,
   `pack.rs`).
2. `rules` knows what is ignored.
3. `state` compares. Size and date answer for nearly every file. Only one that differs there, or was changed at the
   same moment as the list, is read.
4. `status.rs` sends the files of the folder first. Folders follow one by one, because each needs a look at all that
   is inside. The look into a folder stops at the first change.

Limits: a repository in the `reftable` format or with a split list of files says that it cannot be read. A file whose
line ends alone are different counts as unchanged. After 2 GB of files that had to be read, the others get no mark.

## Tests

`tests/git` makes repositories and compares every answer with that of `git status`. Without Git on the PC these tests
have nothing to compare with and pass. The speed with 500,000 files is measured by
`cargo test --release -p plugin-git -- --ignored --nocapture`.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
