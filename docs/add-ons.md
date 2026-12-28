# Writing an add-on

An add-on is a small Windows program that adds something to Foldlark: rows in the right-click menu, columns in the
file list, or previews. Foldlark asks it questions and draws the answers. This page is the whole interface, version 1.

[plugins/extensions](../plugins/extensions/README.md) is a complete example in one file, ready to copy.

| To learn | Read |
|---|---|
| What the sandbox gives and what it keeps away | [What an add-on can and cannot do](#what-an-add-on-can-and-cannot-do) |
| What goes into the zip file | [The zip file](#the-zip-file) |
| How the two programs talk | [Messages](#messages) |
| What is asked, and how much time you have | [Questions and answers](#questions-and-answers) |
| What ends or switches off an add-on | [Limits](#limits) |

## What an add-on can and cannot do

An add-on runs in a Windows app container without any rights. It cannot open files by their path, reach the network,
start programs, show windows or see other add-ons. It gets what the user agreed to, for the items it is asked about:

| Want | What it gets |
|---|---|
| `names` | Name, size and date of each item. Never the folder |
| `read` | Each file, already open, only for reading |
| `write` | New files that it makes are saved beside the items, after a question to the user |

### What an add-on can still learn

The sandbox does not hide everything. An add-on can find out three things that it was not given:

- **The path behind a file.** With the want `read` it gets an open file, and Windows tells the path of an open
  file to whoever holds it. So it can learn the folder, although `names` never gives one.
- **The path of its own program.** It is installed in the user's profile, so this path has the name of the Windows
  user in it.
- **What Windows lets every app container read,** such as the system files of Windows, its fonts and codecs.

Without a network it can send none of that away. But an answer to the app can hold it: a message, a column text or
a new file that the user then saves or shares. The user sees each of these. An honest add-on uses none of it, and
users should install only add-ons from people they trust.

It cannot change, move or delete what is there. It cannot add places to the sidebar, because it has nothing of its own
to show there.

## The zip file

The user installs a zip file under Settings, Add-ons. It holds the program and `addon.json` at the top, not in a folder:

```json
{
  "interface": 1,
  "id": "example.line-count",
  "name": "Line count",
  "version": "1.0.0",
  "program": "line-count.exe",
  "wants": ["names", "read"],
  "actions": [{ "id": "count", "name": "Count lines", "endings": ["txt", "md"], "folders": false }],
  "columns": [{ "id": "lines", "name": "Lines", "endings": ["txt", "md"] }],
  "viewers": [{ "id": "ini", "endings": ["ini"] }]
}
```

| Field | Rules |
|---|---|
| `interface` | `1`. A higher number needs a newer Foldlark |
| `id` | Small letters, digits and `-`, in parts with a dot between them, such as `your-name.tool`. At most 40. Never change it: an update has the same one |
| `name` | What the user sees. At most 50 letters |
| `version` | Any text for a folder name, at most 20 letters |
| `program` | An `.exe` beside `addon.json` |
| `wants` | Any of the three above, or `[]` |
| `actions` | At most 10. Without `endings` it is for all files, and with `"folders": true` for folders too |
| `columns` | At most 3. Needs `names` or `read` |
| `viewers` | At most 10. Needs `read`. Asked only for files that Foldlark itself would show as plain text or not at all |

`endings` are in small letters, without a dot: at most 50, with 16 letters each. At least one action, column or
viewer is needed. A field that is not listed here is refused. The zip may hold 100 files in 20 folders and 64 MB,
unpacked, and `addon.json` 64 KB.

An update that wants nothing new is installed at once. One that wants more is a question to the user again, and until
the yes the old version stays.

## Messages

Foldlark starts the program with the first question. They talk through its standard input and output. A message is its
length in four bytes, lowest byte first, and then that many bytes of JSON in UTF-8. At most 16 MB. Never print anything
else.

```mermaid
sequenceDiagram
    participant F as Foldlark
    participant A as Add-on
    F->>A: starts the program with the first question
    A->>F: Hello, within 5 seconds
    F->>A: Ask, with an id
    A->>F: Done or Failed, with the same id
    F-->>A: Cancel, when nobody wants the answer any more
    Note over F,A: one minute after the last answer, Foldlark ends the program
```

1. Within 5 seconds of its start the add-on sends `{"Hello":{"version":1}}`.
2. Foldlark asks: `{"Ask":{"id":7,"body":QUESTION}}`.
3. The add-on answers once, with the same `id`: `{"Done":{"id":7,"body":ANSWER}}`, or
   `{"Failed":{"id":7,"code":"a-short-word"}}` when it cannot. The user sees that it failed, but not the word.
4. `{"Cancel":{"id":7}}` means that nobody wants the answer any more. End that question within 2 seconds with any
   answer.

Several questions can be open at once. Answer them in any order. When the input ends, end the program. One minute after
the last answer Foldlark ends it, and starts it again when it is needed.

Answer a question that you do not know with `Failed`. A later Foldlark may add fields to an item: ignore those that you
do not know.

## Questions and answers

| Question | When it comes | Time you have |
|---|---|---|
| `Action` | The user chose a row of the menu | 60 seconds |
| `Column` | Rows with your column are on the screen | 200 ms for all of them |
| `View` | One file is previewed | 5 seconds |

An item:

```json
{ "name": "notes.txt", "size": 120, "changed": 1767000000, "is_folder": false, "file": 412 }
```

`changed` is in seconds since 1970. What you do not want is `null`. `file` is the number of an open Windows handle in
your process, at the start of the file. Read it with `ReadFile`, and close it with `CloseHandle`, also when you do not
need it.

**Action**: the user chose a row of the menu, for up to 1000 items. You have 60 seconds.

```json
{ "Action": { "id": "count", "items": [ITEM, ITEM] } }
{ "tell": "318 lines in 2 files.", "files": [{ "name": "Lines.csv", "content": { "Text": "a;b" } }] }
```

Both fields can be left out. `tell` is shown to the user under your name, at most 2000 letters. `files` needs the want
`write`, at most 100. Binary content is `{ "Base64": "..." }`.

**Column**: one text for each item, in the same order, or `null`. You have 200 ms for all rows on the screen, at most
100 letters each.

```json
{ "Column": { "id": "lines", "items": [ITEM, ITEM] } }
["318", null]
```

**View**: the preview of one file. You have 5 seconds. A picture should fit into `width` and `height`.

```json
{ "View": { "id": "ini", "item": ITEM, "width": 1200, "height": 1200 } }
{ "Text": "..." }
{ "Table": [["Name", "Value"], ["a", "1"]] }
{ "Picture": { "width": 2, "height": 1, "base64": "/wAA/wAA//8=" } }
```

A table begins with the names of its columns, and has at most 50,000 rows. A picture has four bytes for each pixel,
line by line from the top: red, green, blue, alpha. No side is longer than 4096.

## Limits

- One process, 256 MB of memory, no program of its own started.
- No windows: Windows refuses every call of `user32.dll` and `gdi32.dll`. A program that needs one of them does not even
  start. That rules out most frameworks. Rust, Go and C work well when they are linked into one file.
- Three failures in a row, each too slow, crashed or senseless, and Foldlark switches the add-on off and tells the user
  its name. `Failed` does not count. A program that aborts counts as too slow, because Windows holds it for a report.
- Files that are only online are not given with the want `read`. Items in an archive or on a server are never given:
  the app says why.

## Before you give it to others

Try your zip file: install it, use each action with one and with many files, scroll through a full folder with each
column, and open a broken file in each viewer. Sign the program if you can. Windows may block one that is not signed.
