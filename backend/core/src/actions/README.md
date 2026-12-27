# backend/core/src/actions

The list of everything the app can do, and its shortcuts.

| File | Does |
|---|---|
| `list.rs` | the one list: name, area, shortcut and needs |
| `needs.rs` | when an action may run, and the reason when it may not |
| `mod.rs` | finds the action for a pressed key |

It does not run actions. `backend/engine` does.
