# backend/system/src/media

Pictures, thumbnails, icons and file contents for preview.

- `file.rs`: opens a file for reading without locking it, and refuses files that are only in the cloud.
- `picture.rs`: any picture Windows has a codec for, as pixels. SVG has none, so it gives `no_codec`.
- `thumbnails.rs`: many small pictures, with the `thumbs.load` log.
- `cache.rs`: the saved copies on disk. Names are hashes and the folder has a size limit.
- `sheet.rs`: what a file says about itself, through the parts of Windows that read its kind.
- `taken.rs`: when a photo or video was taken.
- `words.rs`: the text in a picture, with Windows' own reader.
- `icons.rs`: the icon of a folder, a file type or a program.
