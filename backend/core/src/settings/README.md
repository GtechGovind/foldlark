# backend/core/src/settings

The settings: one readable JSON file that may be edited by hand.

- A missing file or setting means the default.
- Fields we do not know are kept, so an older version of the app does not lose what a newer one saved.
- Saving writes `<name>.new` and then replaces the file, so a kill leaves the old or the new one, never half.
- Watching the file is not done here. The engine calls `reload` when it changes.
