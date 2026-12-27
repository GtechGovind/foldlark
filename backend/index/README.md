# backend/index

Instant search: scan, names in memory, snapshot, changes.

May use: core, system.
Must never use: everything else.

- `lib.rs`: the `Index` that the engine uses. One thread for each drive, and one that waits for its changes.
- `drive/list.rs`: reads one folder from the disk.
- `drive/refresh.rs`: makes the index equal to the disk, on half of the processors. The first scan is the same work.
- `names/block.rs`: all names in one block, in small letters, with one bit per byte for capitals.
- `names/mod.rs`: size, date and parent of each entry in lists side by side. Add, remove, rename.
- `drive/watch.rs` and `drive/follow.rs`: hear about changes, collect them for half a second, then look at those folders again.
- `names/snapshot.rs`: the saved copy for the next start, with a version and a checksum.
- `names/search.rs`: the best results from memory. `live.rs`: the same search on the disk, when the index is off.

Reports of changes only say where to look. What is on the disk decides, so mixed or missing reports cannot leave
the index wrong.

It does not notice that a drive was plugged in: the engine calls `add_drive` again. Call `remove_drive` before
ejecting a drive, because following a drive keeps it open.

Speed test: `cargo test --release -p backend-index -- --ignored --nocapture --test-threads 1 speed_of`
