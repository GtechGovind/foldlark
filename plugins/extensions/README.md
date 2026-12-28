# plugins/extensions

An example of an add-on, and the tests of everything the app does with add-ons. Nothing here is packed with the app.

[docs/add-ons.md](../../docs/add-ons.md) is the page for authors.

## The example

`src/main.rs` is all of it: an action that counts lines, one that saves a list, a column, and a preview for `.ini`
files. It uses only the standard library and `serde_json`, and none of the app's own code, so it can be copied.

```text
cargo build --release -p plugin-extensions --example line-count
```

Put `target\release\examples\line-count.exe` and `addon.json` in a zip file, and choose it under Settings, Add-ons.

## Where the parts are

| Part | Place |
|---|---|
| `addon.json`, and what the user agreed to | `backend/core/src/settings/extensions.rs` |
| Questions and answers | `plugins/api/src/extensions.rs` |
| The sandbox | `plugins/api/src/locked.rs` |
| Asking, checking answers, limits, installing | `backend/engine/src/extensions` |
| Menu, column, settings | `frontend/src/menus/add_ons.rs`, `files/draw/added.rs`, `settings/extensions.rs` |

## Decisions

- **No script engine.** An engine for a language would be a new library to follow for good, and those in Windows are
  frozen. An add-on is a program, in the language of its author.
- **The yes of the user is in the settings,** with all of `addon.json`. What is later changed in the folder of the
  add-on gives it nothing.
- **No places in version 1.** An add-on reaches nothing that a place could show. `places` in `addon.json` is refused, so
  a later version can add them.
- **No want to delete, move or replace,** for the same reason: a later version can add it with its own questions.

## The user's own scripts

They are something else: PowerShell files in `<data>\scripts`, started by a click in the menu, with all rights of the
user. See `backend/system/src/shell/script.rs`. `undofold --run <action>` and `undofold --select` control the app from
outside.

May use: nothing of the app. Its tests may use the engine.
