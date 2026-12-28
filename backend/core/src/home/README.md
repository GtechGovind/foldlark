# backend/core/src/home

Chooses the files, folders and apps to show on Home, with one true reason for each.

- `mod.rs`: what goes in, what comes out, and the ranking
- `score.rs`: the points, and the days they are counted in
- `together.rs`: files and apps that were used together
- `never.rs`: the "never suggest" rules

It reads nothing itself: history, pins, apps and the time are passed in. Pins keep their own order, and
`store/home.rs` saves them. The words the user reads are in `assets/languages`.
