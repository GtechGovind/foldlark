# plugins

Extra services, one separate program each. `api` is shared code, `extensions` is an example of an add-on with its
tests, and `airdrop` and `index-service` hold no program.

| Folder | What it does |
|---|---|
| [api](api/README.md) | The messages between the app and a plugin, and starting and ending plugin programs |
| [archives](archives/README.md) | Looks into archives, extracts, makes, changes and tests them |
| [viewer-host](viewer-host/README.md) | Shows PDF, fonts, icons, 3D models, sound and video, locked in without rights |
| [shell-host](shell-host/README.md) | Runs code of other installed programs: their menu entries, icons and previews |
| [git](git/README.md) | Reads the branch and the changes of a Git repository, and runs nothing |
| [remote](remote/README.md) | Folders on servers: SFTP, FTP, WebDAV and S3 |
| [sharing](sharing/README.md) | Sends files to devices nearby and receives them |
| [text-index](text-index/README.md) | Looks for text inside files, and keeps the optional list for it |
| [updater](updater/README.md) | Fetches the signed note about the newest release, and its setup |
| [dialog-helper](dialog-helper/README.md) | Recent folders in the Open and Save windows of other programs |
| [admin-helper](admin-helper/README.md) | Does one job as administrator, then ends |
| [command-line](command-line/README.md) | The command `foldlark`, which opens and controls the app from a terminal |
| [extensions](extensions/README.md) | The example add-on, and the tests for add-ons |
| [airdrop](airdrop/README.md) | No program yet: the place for sharing with Apple devices |
| [index-service](index-service/README.md) | No program, on purpose, and the reasons why |

See [architecture.md](../docs/architecture.md), [plugins.md](../docs/plugins.md) and
[code-guide.md](../docs/code-guide.md).
