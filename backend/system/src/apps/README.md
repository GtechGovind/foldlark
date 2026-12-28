# backend/system/src/apps

- `mod.rs`: installed apps, as the Start menu knows them, and their icons.
- `settings_pages.rs`: the Windows Settings pages the search box can open.
- `windows_search.rs`: asks the index of Windows Search, when the user wants that one.
- `recent.rs`: what Windows remembers about recent use.
- `editors.rs`: the code editors on this PC, for "Open in editor".

It lists only. Starting an app or a page belongs to `shell`.
