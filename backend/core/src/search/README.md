# backend/core/src/search

The rules of a search, without any files or names of its own.

- `letters.rs`: turns a letter into its small form, so capitals do not matter in any language.
- `words.rs`: splits what was typed into words and says how well a name matches them.
- `rank.rs`: one number per result. A higher number is shown first.

A name matches when it contains every word, in any order.
