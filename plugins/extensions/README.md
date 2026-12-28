# plugins/extensions

Will run people's own add-ons, shut in. **Nothing of it is built yet.** This page holds the design, and what has to be
there first.

What works today without it: `lark --run <action>` and `lark --select` run every action of the app from any script,
such as PowerShell, for the same user only. See [plugins/command-line](../command-line/README.md).

## No script engine

Scripts inside the app need an engine for a language. None is good enough:

| Engine | Why not |
|---|---|
| Chakra (`chakra.dll`) in Windows | It belonged to the old Edge. Its documentation is in Microsoft's archive, and support for its open version ended in March 2021. We found no promise of Microsoft that programs may still build on it safely |
| JScript (`jscript9.dll`) in Windows | An old language, frozen for old pages |
| An engine of our own choice | A new library, with new versions to follow for good |

So an add-on is a program of its own. Its author chooses the language, and the app reads no code of others.

## The design

**One add-on is one folder** with a program and `addon.json`: an id, a name, a version, the version of this interface,
what it brings, and what it wants. An unknown want or field that matters means no.

**What it can want.** Each is one line in the question before installing, in plain words:

| Want | What it gets |
|---|---|
| `names` | Names, sizes and dates of the items it is asked about |
| `read` | The open file it is asked about, to read. Never a path it could open itself |
| `write` | Bytes that the app saves as a new file, with the usual questions and undo |

There is no want for the network, other programs, the clipboard or a whole folder. A delete, a move or a replace can
only be proposed. The app then asks as for a click of the user.

**What it brings:** columns, actions in the menu, viewers and places. It only sends data: texts, numbers, pixels of a
picture. The app draws everything, so an add-on cannot copy one of our windows.

**How it runs:** as a plugin that talks JSON over `plugins/api`, in the sandbox made for risky files (`Plugin::locked`
in `plugins/api`): an AppContainer without rights, one process, a limit for memory, no clipboard, no network. Each
add-on gets a container name of its own, so that two cannot meet. It starts with the first question and ends a minute
after the last one.

**When it is slow:** a column has 200 ms for each screen of rows and shows nothing until then. After three limits in a
row the add-on is stopped and named, with one button to switch it on again. A folder never waits for it.

**Installing:** the user chooses a zip file. The app checks names, sizes and count before unpacking, shows the wants, and
only then copies it into `<data>\addons\<id>\<version>`, where nothing else writes. An update with one want more asks
again and stays off until the answer. One click switches it off or removes the folder.

**Logs:** `extension.run.start`, `.done` and `.failed`, with a number and never with a name.

## Why it is not built yet

1. **The sandbox comes from another piece of work**, together with `plugins/viewer-host`. A second one of our own would
   mean two places to get security wrong.
2. **The sandbox was made for our own program that reads bad files.** A program that is bad from the start tries more.
   It can attack Windows through the calls for windows and drawing, which a program without a window should not have at
   all. Windows can forbid them (`ProcessSystemCallDisablePolicy`). That must be on, and tried with a hostile add-on,
   before anybody is told that add-ons are safe.
3. **It touches four places at once:** columns, menus, the preview and the sidebar. With only one of them the promise
   "add-ons bring viewers, columns, actions and places" would be wrong.
4. **An interface for other people stays.** Whatever the first release has, later ones must keep.

## In this order

1. The sandbox with a name for each add-on and without calls for windows. A hostile add-on as a test: files, network,
   other programs, memory, an endless loop, rubbish instead of JSON.
2. `addon.json`, installing, switching off and removing, with the questions.
3. Actions, then columns, viewers and places.
4. A page for authors, and one small add-on as an example.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
