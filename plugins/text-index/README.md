# plugins/text-index

Search inside files: directly, or from an index of the folders the user chose.

- **Starts** when someone looks for text or details of files, or when the index is on and has to follow changes.
  It closes itself after a minute without a question.
- **Reads** only the folders it is asked about, and never a file that is only in the cloud. It changes none of them.
- **Writes** only `text-index` in the app's data folder, and its log.
- Documents are read by the filters that Windows and Office install, and only in a second process of this program.
  A damaged document ends that process and is passed over. The rest goes on.

## Folders in `src`

- `documents`: the text and the details of documents, music and photos, and the second process that reads them.
- `index`: the SQLite file that says which files may hold a text, and how it is kept up to date.

`find.rs` is one search, `look.rs` looks for words in text, and `read.rs` turns files of any encoding into text.

## Good to know

- The index only says which files may match. Each is read again before it is shown, so nothing old is ever a result.
- A pattern, words of one or two letters, and details are always looked for directly.
- Files above 100 MB and those that hold no text are passed over after a look at their beginning, and counted.
- The index waits while the PC runs on battery or other programs need the processor.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
