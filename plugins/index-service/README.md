# plugins/index-service

There is no program here, on purpose. The story asked for a Windows service with admin rights that keeps the name
index complete. The index now does that itself, as the signed-in user, so no service is needed.

## What the service was for, and what does it now

| Wanted | Now, without admin rights |
|---|---|
| Changes made while the app was closed are known, also after a restart | `backend/index/src/drive/journal.rs` reads Windows' own list of changes of the drive. Since Windows 10, every user may read it, without names |
| No second reading of the whole drive at the start | Only the changed folders are read. 28 MB of the list, nearly all that Windows keeps, took 2.7 s for `C:` and 0.9 s for `D:` in a slow test build |
| A first full scan in under 10 seconds | 4 million names took 9 to 19 s on the owner's PC. It happens once, in the background, and then again after a week |
| It never shows names the user may not see | The app reads every folder itself, so Windows decides. Nothing passes from an administrator to a user |
| The list was begun again or does not reach back far enough | The drive is read completely, as before |
| Switching it off leaves nothing behind | Nothing was installed |

## Why not a service all the same

What it could still save is a few seconds of the first scan. For that, a program with the highest rights would run
all day on every PC, and all of this would have to be right:

- The app is installed for one user, in a folder that this user can write to. Any program of the user could replace the
  service there and become administrator. So a copy must be in `Program Files`, which the uninstaller of the app cannot
  remove without a prompt, and which gets no updates without one.
- It reads the raw file table, where Windows checks no rights. It would have to work out for each folder and each user
  who may list it. One mistake there shows names of other people.
- Every program of the user can talk to it, so each message is a way in.

It could not share much with `backend/index` either: the scan there reads folders, and the raw table needs its own
reader of about 500 lines.

If a PC is ever found where the list of changes is not enough, this is the place to start again.
