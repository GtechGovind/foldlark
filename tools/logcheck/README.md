# tools/logcheck

Compares a log with what the stories promised.

```text
cargo run -p logcheck -- <folder of stories> <log file>
cargo run -p logcheck -- <folder of stories> <log file> M1-05 M1-06
```

It checks the latest run of each story in the log, and prints pass or the first line that does not match. How a story
names its lines is at the top of `src/lib.rs`. So that one log can hold every proof, do in the app what each story is
about, then quit it.
