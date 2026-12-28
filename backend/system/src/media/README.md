# backend/system/src/media

Pictures, thumbnails, icons and file contents for preview.

- `file.rs`: opens a file for reading without locking it, and refuses files that are only in the cloud.
- `picture.rs`: any picture Windows has a codec for, as pixels. SVG has none, so it gives `no_codec`.
- `thumbnails.rs`: many small pictures, with the `thumbs.load` log.
- `cache.rs`: the saved copies on disk. Names are hashes and the folder has a size limit.
- `taken.rs`: when a photo or video was taken.
- `words.rs`: the text in a picture, with Windows' own reader.
- `details.rs`: title, artist, stars and other details, through the parts of Windows that read each kind of file.
- `properties.rs`: every property that Windows knows, and its text for a file, for the columns of a list.
- `icons.rs`: the icon of a folder, a file type or a program.
- `shared.rs`: memory that another process of ours can be handed, for pixels and sound.
- `sound.rs`: the speaker. It plays what it is given and says what was heard so far.
