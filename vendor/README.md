# Changed copies of libraries

Cargo uses these instead of the published ones. See `[patch.crates-io]` in [Cargo.toml](../Cargo.toml).

## gpui_platform_windows 0.3.0

The part of [GPUI](https://github.com/zed-industries/gpui) that talks to Windows, by Zed Industries, under the
[Apache License 2.0](gpui_platform_windows/LICENSE-APACHE).

Two things were changed:

| Change | Why | Where |
|---|---|---|
| A window at rest asks for no frames | The original wakes every window at each refresh of the screen, also one that is minimised or shows nothing new. That costs processor time without an end. In this copy a window asks when it needs a frame, and otherwise the thread that follows the screen rests. GPUI has a hook for this (`PlatformWindow::frame_waker`), which the original does not use on Windows. | `src/beat.rs` is new: it knows whether frames are needed. `src/platform.rs`, `src/window.rs`, `src/events.rs` and `src/direct_manipulation.rs` ask it. |
| The list of fonts is read once | The original reads all fonts of Windows again for each font that it cannot find. The app starts with three such questions, which took a third of the time until the first picture. | In `src/direct_write.rs` a list that was read a moment ago is not read again. |

Each changed place says "Undofold" in a comment.

For a newer version, copy it here and make the same changes, or remove this folder when GPUI rests by itself.
