# plugins/updater

Fetches files of our releases from GitHub. The program is `foldlark-updater`.

**When it starts:** only after "Look for a newer version" in Settings, page "Windows", or once a day when the user
has turned that on. It is off at first. It closes itself after a minute without a question.

**What it does:** it reads `update-x64.txt` of the newest release (`update-arm64.txt` on ARM), a few lines that the
owner of the app signed. If the user wants that version, it saves the setup program of it. It uses Windows for the
connection, with the proxy and the certificates of the PC, and only `https`.

**What it may touch:** the internet, only for these two files, and one file in `%LOCALAPPDATA%\Foldlark\updates` that
the app names. It sends no version, no cookie and nothing about the user. GitHub sees the IP address, as for every
download.

**Who checks what arrives:** not this program. The app does it (`backend/engine/src/updates.rs`), with the public key
inside it and Windows' own cryptography (`backend/system/src/security/update.rs`), after the download and again
right before the setup starts. So this program can bring rubbish or nothing, but never an update that is not ours.

| When this happens | The app |
|---|---|
| A wrong or no signature | Forgets what arrived |
| An older version, or an old file shown again | Stays with what it knows |
| Half a download, a full disk, a stop | Removes what is there. The next try begins anew |
| A copy, a move or a delete runs | Waits for its end. Nothing new begins after that |
| The setup did not work | The old version runs on and says so at the next start |

`installer/README.md` says how a release is signed.

`backend/engine/tests/updates` tries all of this against a server on this PC. No test asks GitHub.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
