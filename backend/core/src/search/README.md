# backend/core/src/search

The rules of a search, without any files or names of its own.

- `letters.rs`: turns a letter into its small form, so capitals do not matter in any language.
- `words.rs`: splits what was typed into words and says how well a name matches them.
- `near.rs`: names with a small typing mistake, one from four letters and two from eight. They come last.
- `pattern.rs`: names like `*.pdf` and `regex:\d{4}`, with a limit for their size.
- `filter.rs`: the rest that can be typed, and the mistakes in it that the box explains.
- `dates.rs`: the days of `date:2024-05`, `date:>2023` and `date:week`.
- `typed.rs`: cuts the typed text into its parts. The chips change this text and nothing else.
- `inside.rs`: what must be inside a file, typed after `text:` or `pattern:`, and the messages to `plugins/text-index`.
- `rank.rs`: one number per result. A higher number is shown first.

What can be typed: `kind:photo` (or `type:`), `ext:pdf`, `size:>10mb`, `date:week` (or `changed:`), `path:work`,
`tag:tax`, `*.pdf`, `regex:\d{4}`, `text:budget`, and details such as `artist:abba`. All of it works together.

A name matches when it contains every word, in any order. A file matches when every word is somewhere inside it.
