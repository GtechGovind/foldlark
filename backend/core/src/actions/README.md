# backend/core/src/actions

The list of everything the app can do, and its shortcuts.

| File | Does |
|---|---|
| `list.rs` | the one list: name, area, shortcut and needs |
| `needs.rs` | when an action may run, and the reason when it may not |
| `keys.rs` | finds the action for a pressed key, with the keys the user chose instead |
| `key_sets.rs` | ready key sets for people who know another file manager |
| `own.rs` | commands that people add themselves, for the menu and Ctrl K |
| `mod.rs` | what an action is, and finds one by its name |

It does not run actions. `backend/engine` does.
