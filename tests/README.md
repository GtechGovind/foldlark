# tests

Tests of the whole workspace. `structure.rs` fails when a part uses another part it may not, when a test sits between
the code, or when a view names a colour.

`shared` has what the tests of several parts use, such as a folder of their own, and `fixtures` what they build.
Each part has its own tests in its `tests` folder.

See [architecture.md](../docs/architecture.md) and [code-guide.md](../docs/code-guide.md).
