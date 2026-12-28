# backend/system/src/security

Who may use a file, where it came from, and whether it can be trusted.

- `origin.rs`: the mark of a download. It shows the address and can be taken away.
- `permissions.rs`: who can do what, in a few steps from nothing to everything.
- `signature.rs`: who signed a program, and whether that is still right.
- `scan.rs`: lets Microsoft Defender look for viruses. Nothing is removed.
- `holders.rs`: which programs have a file open.
- `secrets.rs`: passwords in Windows' own store.
- `update.rs`: whether an update is from the owner of the app and whole.
