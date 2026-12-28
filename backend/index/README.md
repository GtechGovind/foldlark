# backend/index

Instant search: scan, names in memory, snapshot, changes.

May use: core, system.
Must never use: everything else.

- `lib.rs`: the `Index` that the engine uses. One thread for each drive, and one that waits for its changes.
- `drive/list.rs`: reads one folder from the disk.
- `drive/refresh.rs`: makes the index equal to the disk. The first scan is the same work.
- `background.rs`: the few threads that read whole drives. They and the thread of each drive run in Windows'
  background mode, so everything else goes first, and they end with the scan. Only loading, catching up and the last
  save run at normal speed, because they are short and someone waits for them.
- `names/block.rs`: all names in one block, in small letters, with one bit per byte for capitals.
- `names/mod.rs`: size, date and parent of each entry in lists side by side. Add, remove, rename.
- `drive/watch.rs`, `drive/follow.rs` and `drive/changes.rs`: hear about changes, collect them for half a second (ten
  or more while nobody searches), then look again: at the file alone when it was only written to, else at its folder.
  After too many changes the drive is read again, but for at most a tenth of the time.
- `drive/journal.rs`: what changed while the app was closed, from the list of changes that Windows keeps for each fixed
  NTFS or ReFS drive. Every user may read it. When it does not reach back far enough, was begun again, or the last full
  scan is a week old, the whole drive is read.
- `names/snapshot.rs`: the saved copy for the next start, with a version and a checksum. Written after the first scan,
  every six hours while there are changes, and at the end.
- `names/search.rs`: the best results from memory. `live.rs`: the same search on the disk, when the index is off.
- `names/paths.rs`: which folders have in their path what was typed after `path:`.
- `names/explore.rs`: kinds of files, the largest and the newest.
- `names/space.rs`, `names/totals.rs` and `folders.rs`: what fills a folder, and what it holds in all.
- `names/journal.rs`: what was added, renamed and deleted on a drive, for "What changed".
- `news.rs`: wakes those who wait for something new in the index.

Reports of changes only say where to look. What is on the disk decides, so mixed or missing reports cannot leave
the index wrong.

Windows does not report every new date of a folder. When a program that opened the folder by its number closes it, the
date is written into the list above without a message. So whenever a folder is looked at, its own date is read too.

Nothing here looks again and again: every thread sleeps until Windows or the engine wakes it. `close` ends them all.

It does not notice that a drive was plugged in: the engine calls `add_drive` again. Call `remove_drive` before
ejecting a drive, because following a drive keeps it open.

Speed test: `cargo test --release -p backend-index -- --ignored --nocapture --test-threads 1 speed_of`
