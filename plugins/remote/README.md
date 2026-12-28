# plugins/remote

Folders on other computers: SFTP, FTP, WebDAV and S3. The program is `foldlark-remote`.

It starts when the user opens a server or works with files on one, and closes after a minute without work.

## What it may touch

- Only the servers that the user added, at the address and port they gave. Another address that a server names is
  never followed.
- The files on this PC that the user copies, and names such as `.foldlark-1a2b3c.part` beside the target until a file
  is complete.
- Its own entries in the Windows store of passwords (`Foldlark:...`), and only to read them.

Passwords are in no message, log, setting or command line.

## How it works

| Kind | Through | Why |
|---|---|---|
| SFTP | `System32\OpenSSH\ssh.exe`, started by its full path | Windows keeps it up to date, and it does everything that is secret. We speak only the file protocol inside |
| FTP | `src/ftp` | Windows' own client (WinINet) keeps passwords in its cache and cannot go on with an upload. The protocol is a few lines of text |
| WebDAV, S3 | WinHTTP | Knows the proxy of this PC, and always checks certificates |

- **Who the server is.** For SFTP, nothing but the greeting is sent until the user has said yes to the key of the
  server. When the key is another one later, `ssh.exe` ends the connection before the password, and the app asks.
  Nothing from `~/.ssh` counts, because it may start programs or trust other servers.
- **Passwords for `ssh.exe`.** It starts this program again to ask, and gives it only the name of the entry in the
  store.
- **Cut off.** A connection that was lost is made again up to four times. SFTP and FTP go on where the file ended, S3
  sends only the pieces that are missing, and an upload to WebDAV starts again, because the protocol has nothing else.
- **Complete or not there.** A file has its real name only when all of it has arrived.
- **Links** to folders inside a folder are not followed. They are told and left out.

## Folders

| Folder | Job |
|---|---|
| `src/ssh` | `ssh.exe`, its questions, and the file protocol |
| `src/ftp` | Commands and lists of FTP |
| `src/web` | WinHTTP, WebDAV, S3, signing, XML |
| `src/work` | Copying, moving, deleting, with progress |
| `tests/remote` | Small servers of all four kinds on this PC, and what must be the same with each |

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
