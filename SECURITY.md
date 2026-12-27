# Security

## Report a problem

Please do not open a public issue. Use
[Report a vulnerability](https://github.com/GtechGovind/explorer/security/advisories/new) on GitHub. Only you and the
people who look after the project can read it.

Tell us the version, what somebody could do with the problem, and how to see it. A small example helps most. We will
answer as soon as we can, tell you what we found, and name you in the notes of the fix if you like.

## Which versions get fixes

Only the newest one.

## What we want to hear about

- A file, folder, archive or network place that makes the app run something, or change or show files it should not.
- A way to lose or change files without being asked.
- A way for another user of the PC to reach your files through the app.
- Private data in the logs. They must never hold names, paths or search words.

The app never runs as administrator, sends nothing, and changes the registry only for the signed-in user.

## Check what you downloaded

Each release has the file `SHA256SUMS.txt`. In PowerShell:

```text
Get-FileHash RustExplorer-0.1.0-x64-setup.exe
```

If you have the GitHub command line, it also proves that GitHub built the file from this code:

```text
gh attestation verify RustExplorer-0.1.0-x64-setup.exe --repo GtechGovind/explorer
```
