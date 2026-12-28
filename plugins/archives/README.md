# plugins/archives

Looks into archives, unpacks, makes, changes and tests them. The program is `undofold-archives.exe`.

It starts when the app first needs an archive and ends by itself after a minute without work. The app asks it
through `backend/engine`; the questions and answers are in `plugins/api/src/archives.rs`.

The formats come from Windows itself: `archiveint.dll`, which Windows' own `tar.exe` uses too.

| | Open | Make and change | Password |
|---|---|---|---|
| zip | yes | yes | yes (makes AES-256) |
| 7z | yes | yes | no |
| tar, tar.gz, tar.xz, tar.bz2, tar.zst | yes | yes | the format has none |
| rar, cab, iso, lha | yes | no | no |
| one packed file, such as `.gz`, `.xz` or `.zst` | yes | no | no |
| cut into parts (`.001`, `.part1.rar`, `.r00`) | yes | make `.001` | as above |

## What it may touch

It reads the archive and the files to pack. It writes only new files, in the folder that the app names, and never
over an existing one. It has no network code and cannot start other programs.

## Safety

An archive is untrusted. A crash here does not reach the app.

- Names that lead out of the folder, name a device or hide a stream are refused (`names.rs`).
- Links are never made. One that points to a file inside becomes a copy of it (`unpack.rs`).
- What grows suspiciously large is stopped and needs a clear yes, and free space is looked at first (`guard.rs`).
- Files get the download mark of the archive, so Windows still warns before running them (`mark.rs`).

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
