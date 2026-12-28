# plugins/viewer-host

Opens risky files in a locked-down process: PDF, fonts, icons, 3D models, sound and video. Its program is
`foldlark-viewer-host`.

- It starts when such a file is previewed, and closes itself after a minute without a question.
- It runs in an app container without rights, one process, 2 GB of memory at most (`Plugin::locked` in
  `plugins/api`). It cannot open the user's files, reach the network or start a program. What it can still read is
  what Windows shows to every app, such as its own fonts and codecs.
- The app opens the file and hands over only that handle, for reading. Pixels and sound go back through shared memory.
- A bad file can only end this program. The app then shows a short message, and the next file starts it anew.
- Everything is drawn and unpacked by the processor. The driver of the graphics card is not touched.
- Sound and video are unpacked piece by piece, when the app asks. Paused or hidden, nothing runs.

| Part | What it does |
|---|---|
| `src/files.rs` | Which files are open, and who answers a question |
| `src/pdf` | PDF. Windows draws the pages. It gives no text, so finding letters and their places is ours |
| `src/font.rs`, `src/icon.rs` | Fonts as pages of letters, and all sizes of an icon |
| `src/model` | STL, OBJ, PLY, glTF and 3MF, and drawing them |
| `src/media.rs` | Sound and video through Windows' own readers |

`tests/viewer.rs` asks the real program, locked down as in the app, about good, cut and random files.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
