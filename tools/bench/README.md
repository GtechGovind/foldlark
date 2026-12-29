# tools/bench

Compares our release build with File Explorer and with other file managers that are installed. Anyone can run it.

```text
cargo build --release --locked -p frontend
Set-ExecutionPolicy -Scope Process Bypass
tools\bench\bench.ps1
```

This takes about an hour. With `-Keyboard` it also copies files and searches, which needs the keyboard and the
clipboard for some minutes. A quick look: `tools\bench\bench.ps1 -Runs 3 -Folders 1000 -IdleSeconds 10`. `-Parts`
runs only some of Open, Idle, Scroll, Copy and Find, such as `-Parts Open,Idle`.

> [!IMPORTANT]
> Before you start: restart the PC, wait some minutes, plug it in, and close everything else. Start it in a
> PowerShell window, not in the background, and then leave mouse, keyboard and screen alone. Windows flash in front
> while it runs.

On this page: [What we measured](#what-we-measured) · [What it touches](#what-it-touches) ·
[How it measures](#how-it-measures) · [Our limits](#our-limits) ·
[What it cannot compare fairly](#what-it-cannot-compare-fairly)

## What we measured

One PC, ours: Intel Core Ultra 9 285H, 31 GB of memory, NVMe drive, Windows 11 26H2.

**Beside File Explorer, with version 0.1.0.** Medians of 11 runs, both programs already running, until the picture on
the screen stands still. This test was not repeated for 0.1.1 or 0.1.2.

| | Undofold | File Explorer |
|---|---|---|
| Folder with 20 files | 0.37 s | 0.73 s |
| Folder with 10,000 files | 0.37 s | 0.73 s |
| Folder with 100,000 files | 0.39 s | 0.95 s |
| Find one name among 10,000 files | 0.14 s | 1.42 s |
| Memory with one window, reserved in all | 340 MB | 125 MB |

- Find is not the same work: ours looks in its own list of names, made before, and File Explorer looks in the folder.
- Our app needs more memory, because the list of all file names stays in memory.
- Started from nothing, our app shows the first picture of its window after 144 ms (median of 46 starts).
- An open window at rest uses 0.1 % of one processor core.
- Inside the program, without a window: "report" is found among 5,000,000 made-up names in 8 ms, and 100,000 files
  are sorted by name in 24 ms.

**Copy of many small files, with version 0.1.2.** 10,000 files of 0 to 10 KB in 100 folders, medians of 3 runs, the
PC on battery at least for a part of it:

| | Time |
|---|---|
| Undofold 0.1.1 | 5.7 s |
| Undofold 0.1.2 | 2.5 s |
| The copy engine of Windows | 31 s |

- `FILES=10000 cargo test --release -p backend-system --lib -- many_small --ignored --nocapture` measures it, inside
  the program and without a window. In PowerShell, set `$env:FILES = 10000` first.
- Our copy is about 12 times as fast as the one of Windows here (12.4 to 13.4 in the three runs). It was about 5
  times before.
- The new version takes files from many folders at once. Files that all lie in one folder are not faster yet.

**A new window, with version 0.1.2.** The app already runs, and a new window opens with a folder. The time until the
content of the new window stands still, medians of 7 runs, the PC on battery at least for a
part of it:

| | 0.1.1 | 0.1.2 |
|---|---|---|
| Folder with 20 files | 198 ms | 90 ms |
| Folder with 10,000 files | 215 ms | 87 ms |
| Folder with 100,000 files | 205 ms | 135 ms |

- The list of all names was off. The old and the new version ran one after the other.
- The window was asked for its picture about every 50 ms, so a difference smaller than that means nothing.
- This does not look at the screen, so it does not count the opening animation of Windows itself. Do not compare
  these times with the table beside File Explorer above, which is another test.

These numbers are about this PC. [What it cannot compare fairly](#what-it-cannot-compare-fairly) says what to keep in
mind.

## What it touches

- It writes only in a new folder `undofold-bench-…` in your temporary folder, and removes everything but `results`.
- It closes only windows that it opened. It never ends File Explorer. Other programs are ended after each run, so one
  that you have open is left out.
- Our app gets a folder of its own for its data. Your settings and your running copy are not touched.
- Keys are sent only while its own window has the keyboard. With `-Keyboard`, what is in the clipboard is lost.

## How it measures

**One end point for all: the screen.** The script starts a program with a folder and looks at its window on the screen
again and again. The result is the time of the last visible change. It counts once the window stays the same for a
second and the program has nothing left to do, or after ten seconds without a change. No program can report its own
time here, and none is asked to help.

- *Window shows* is the first moment a window is on screen, even an empty one. *Ready* is the last visible change.
  Compare *ready*.
- The window is kept in front of all others. If something covers it for five seconds, there is no result.
- A change of less than 1 point in 5,000 is ignored, or a blinking text cursor would never end.
- The table also shows the longest time between two looks at the screen. A difference smaller than that means nothing.

**Runs.** One start of each program is not counted. Then each has its turn in every round, each round begins with
another one, and the table shows the median, the middle half and the lowest and highest of 15 runs.

| Test | What happens |
|---|---|
| Start | The program is started with a folder of 20 files |
| Many files | The same with 10,000 and with 100,000 files, all empty and with the same ending |
| Idle | A window with 20 files is open and at rest: in front, behind another window and minimised. Processor time and private memory over one minute. For our app also without a window, and once more with its index off |
| Scroll | Only for our app: the wheel turns for ten seconds over 10,000 pictures. The longest time without a new picture on the screen counts |
| Copy | 5,000 files of 4 KB are in the clipboard, and Ctrl+V is pressed in an empty folder. Ends when every file is there in full. `robocopy` runs as a reference |
| Copy of 20,000 | `cargo test --release -p backend-system --lib -- many_small --ignored --nocapture` copies 20,000 small files with our own way and with the one of Windows, three times each, without any window |
| Find | The name of one file among 10,000 is typed in the search box. Ends with the last visible change |

`results` holds the table, every number, and a picture of each program after its first run. Look at the pictures: they
show whether every program really showed the same folder.

> [!WARNING]
> The pictures also show your name and your sidebar, so check them before you share them.

## Our limits

At the end the report compares our app with its own limits, which are in `limits.ps1`. The script ends with 1 when one
is broken. Some moments, such as the first rows of a folder, cannot be told apart from outside, so for these the script
reads the log of our app. They are never compared with other programs. A limit says "not measured" when its part did not
run: search needs `-Keyboard`, and menus and previews are only in the log when somebody opened them.

Scroll can only say how many pictures of the screen were left out. On a screen with 60 Hz the best is 16.7 ms.

## What it cannot compare fairly

- **File Explorer already runs.** It is a part of the Windows shell, so it never starts from nothing. Compare it with
  "Undofold, already running", and compare programs that start from nothing with each other.
- **Memory and processor of File Explorer.** On some versions of Windows a window has its own process, on others it is
  in the one that also has the desktop and the taskbar. Then the table says "not comparable". A part of the work is
  always done by the shell, so the table also shows what the window added there. That number moves by itself too.
- **Search is not the same work.** Our app looks in a list of all names on all drives, which it made before. File
  Explorer looks in one folder and may read it from the disk. The time to make our list is not in the result.
- **After a restart of the PC** everything is slower, because nothing is in memory yet. The script cannot measure that.
- **Windows differ in size and content.** A preview, a sidebar or an effect that one program shows costs it time.
- **Movements count.** A program that lets its window or its files glide in is ready when they stand still.
- **Memory has two numbers.** The first is what is in memory now, as in the Task Manager. The second also counts what
  Windows moved out because nobody used it. Our app asks for that when its last window closes, so without a window the
  first number is very small. Always give both.
- **Memory of the graphics card** is not counted for any program.
- **Virus protection** reads every program and file. It costs an unknown program more than a known one. The report says
  whether it was on.
- **Other file managers.** The script knows how to open a folder in Total Commander, Double Commander, FreeCommander,
  XYplorer and OneCommander, from their manuals. Any other that takes a folder as its only argument works with
  `-Also 'C:\path\program.exe'`. Copy works in them only if Ctrl+V pastes, and Find is only for ours and File
  Explorer. Apps from the Store, such as Files, are not started by a program file, so the script cannot follow them
  yet.

A number from one PC is about that PC. Share the whole report, not only the best line.
