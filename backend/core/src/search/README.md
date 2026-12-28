# backend/core/src/search

The rules of a search, without any files or names of its own.

- `letters.rs`: turns a letter into its small form, so capitals do not matter in any language.
- `words.rs`: splits what was typed into words and says how well a name matches them.
- `filter.rs`: kind, size, date and details, typed as `type:photo changed:week size:>10mb artist:abba`.
- `typed.rs`: cuts the typed text into its parts. The chips change this text and nothing else.
- `inside.rs`: what must be inside a file, typed after `text:` or `pattern:`, and the messages to `plugins/text-index`.
- `rank.rs`: one number per result. A higher number is shown first.

A name matches when it contains every word, in any order. A file matches when every word is somewhere inside it.
