# frontend/src/transfers

Copies, moves, deletes and undo: their questions, progress and history.

- `mod.rs`: starts work and hears from it. `work.rs`: one job, and how it ended.
- `keep.rs`: work goes on when its window closes. Another window takes it over, now or once one opens.
- `panel.rs`: the small card for the sidebar, and the panel it opens.
- `confirm.rs`, `conflict.rs`, `stopped.rs`, `links.rs`, `password.rs`: the questions.
- `holders.rs`: which app keeps a file busy. `errors.rs`: the error codes of the engine in plain words.
- `queue.rs`: work that waits. `picker.rs`: Copy to and Move to.
- `notice.rs`, `taskbar.rs`: news and progress while the user is in another app.
- `history.rs`: what can be undone, by days.
- `parts.rs`, `words.rs`: what they share.

Nothing stops by itself: without a window, questions and bad news wait for the next one.
