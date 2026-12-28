# plugins/admin-helper

Does one job with admin rights, then closes. The app itself never has these rights.

## What it can do

Copy, move, rename, delete for good, make an empty file or folder, take ownership, and give ownership back. The list is
fixed in `backend/core/src/operations/admin.rs`. There is no job that runs a command or a program.

It starts only when Windows refused something and the user chose "As administrator", or for ownership. The app asks
first and says what cannot be undone. Then Windows asks. No to either one means that nothing was touched.

| File | Job |
|---|---|
| `main.rs` | Starts, gets the job, ends |
| `lib.rs` | The list of jobs, and telling the app how far it is |
| `check.rs` | Looks again whether everything is as the user saw it |
| `carry.rs`, `files.rs` | Copy, move, rename, delete, new |
| `owner.rs`, `notes.rs` | Take ownership and give it back, and the notes about how it was |

`build.rs` lets Windows look for libraries only in its own folder.

## What it may touch

Only what the job names, on drives of this PC, and its notes in `Program Files\Foldlark\rights`. It writes no log. The
app logs `admin.run`, without names.

- Every item is opened and checked before the first one is changed. One difference stops the whole job.
- Undo does not know this work, because undoing would need admin rights again. The question says so.
- A move between folders is a copy and then a delete. An item that is only moved keeps the rights of its old folder.
- Folders with links, and files that are only online, are not copied.
- Ownership is refused for drives, everything in the folders of Windows, Program Files, ProgramData and the user folders
  themselves, for files that belong to Windows' installer, for files with a second name in another folder, and above
  20,000 items. The old rights are on the disk before anything changes. When one item cannot be changed, all get back
  what they had.

## Who can attack it, and what stops that

The attacker is a program that runs as the same user, without admin rights, and wants them.

| Attack | What stops it |
|---|---|
| Give the helper a job | It takes a job only from a pipe whose other end is `Foldlark.exe` beside it. It asks Windows for the program of that process |
| Answer in place of the helper | Only administrators may open the pipe. The app also checks that the process is the one that it started |
| Make a pipe with that name first | The name has 128 random bits, and making it fails when there is one already |
| Come from another PC | The pipe refuses it. So do paths on a network |
| Swap a file or folder while the user reads the question | The job has the numbers of drive and file, size, date and a sum of everything inside. The helper compares them on the open item, and nobody can move that item, or the folders above it, while it is open |
| Put a link in the way | Windows is told to refuse every link while opening. Everything below is opened from the folder above it and never through a path again |
| Get at Windows through short names or `..` | The place is read from the open item |
| Swap the helper while Windows asks | The app holds the file open until Windows has started it, so nobody can write to it, rename or delete it |
| Put a library beside the helper | It loads libraries only from Windows' own folder |
| Change a note, so that giving back sets other rights | Only administrators can write there. The user can read only their own notes. The helper also compares the user and the number of each file |
| Send rubbish or fall silent | Messages have a limit and a fixed form. Both sides give up after a time |

### What is left

- The app is installed for one user, in a folder that this user can write to. A program can replace the app or the
  helper there **before** the user starts a job. A copy in Program Files would not help: the same program could also
  just show Windows' question for a file of its own. So the question of Windows is the only border, and nothing here
  gets around it or remembers a yes. No service and no task stays behind with admin rights. A signature would let the
  user see in that question who made the program. That is still open.
- A program that takes over the running app can change what the app asks for. The user still has to say yes to Windows,
  but Windows does not show what the job is.
- Files that others can write to can change between our check and the end of the job. A copied file is locked while it
  is copied, and a folder is compared again afterwards.
- After an uninstall, notes about ownership stay in `Program Files\Foldlark`. Removing them needs admin rights.

## Tests

`tests/whole_job.rs` does every job through a real pipe with a second program, without admin rights and on its own
files. What needs a real yes to Windows can only be tried by hand.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
