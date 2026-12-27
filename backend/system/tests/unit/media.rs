use super::{samples::*, *};
use backend_core::logs;
use std::{
    cell::Cell,
    fs::{self, File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    process::Command,
    time::{Duration, SystemTime},
};
use windows::{
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::{
            GUID_ContainerFormatHeif, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_ContainerFormatTiff,
            WICDecodeMetadataCacheOnDemand, WICRect,
        },
        Storage::FileSystem::{FILE_ATTRIBUTE_OFFLINE, SetFileAttributesW},
    },
    core::HSTRING,
};

const GO_ON: &dyn Fn() -> bool = &|| false;

fn load(path: &Path, longest: u32) -> Result<Pixels, MediaError> {
    load_picture(path, longest, GO_ON)
}

#[test]
fn photos_are_turned_the_right_way_up() {
    let folder = TestFolder::new();
    let upright = ["rgbw", "grwb", "wbgr", "bwrg", "rbgw", "brwg", "wgbr", "gwrb"];
    for (orientation, expected) in (1..).zip(upright) {
        for container in [GUID_ContainerFormatJpeg, GUID_ContainerFormatTiff] {
            let path = folder.path("photo");
            encode(&path, container, &quarters(256, 128), orientation, 0).unwrap();
            let photo = load(&path, 64).unwrap();
            assert_eq!(seen(&photo), expected, "orientation {orientation}");
            assert_eq!((photo.width, photo.height), if orientation < 5 { (64, 32) } else { (32, 64) });
        }
    }
}

/// The error of Windows itself, which differs from PC to PC when a codec is missing.
fn windows_says(path: &Path) -> windows::core::Result<()> {
    let imaging = super::picture::imaging().unwrap();
    // SAFETY: every object is alive, and the buffer has room for one line of a picture of 1000 pixels.
    unsafe {
        let path = HSTRING::from(path);
        let decoder = imaging.CreateDecoderFromFilename(&path, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let line = WICRect { X: 0, Y: 0, Width: 1, Height: 1 };
        frame.CopyPixels(&line, 4000, &mut [0; 4000])
    }
}

#[test]
fn every_kind_opens_or_says_that_windows_has_no_codec() {
    let folder = TestFolder::new();
    let png = folder.path("a.png");
    encode(&png, GUID_ContainerFormatPng, &quarters(100, 50), 1, 0).unwrap();
    // Not larger than it is, and without any loss.
    assert_eq!(load(&png, 5000).unwrap(), quarters(100, 50));

    fs::write(folder.path("a.gif"), GIF).unwrap();
    assert_eq!(load(&folder.path("a.gif"), 64).unwrap().rgba, [255, 0, 0, 255]);

    for (name, bytes) in [("a.webp", WEBP), ("a.avif", AVIF)] {
        fs::write(folder.path(name), bytes).unwrap();
        match load(&folder.path(name), 64) {
            Err(MediaError::NoCodec) => eprintln!("{name}: this PC has no codec"),
            Err(error) => panic!("{name}: {error:?}, and Windows says {:?}", windows_says(&folder.path(name))),
            Ok(picture) => assert_eq!(seen(&picture), "rgbw", "{name}"),
        }
    }

    let heic = folder.path("a.heic");
    match encode(&heic, GUID_ContainerFormatHeif, &quarters(256, 128), 6, 2) {
        Err(_) => eprintln!("a.heic: this PC cannot write one"),
        Ok(()) => assert_eq!(seen(&load(&heic, 64).unwrap()), "brwg"),
    }

    fs::write(folder.path("a.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    assert_eq!(load(&folder.path("a.svg"), 64), Err(MediaError::NoCodec));
}

#[test]
fn see_through_edges_keep_their_colour_when_shrunk() {
    let folder = TestFolder::new();
    let mut picture = quarters(64, 64);
    for (index, pixel) in picture.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        // Red stripes on invisible black.
        *pixel = if index % 64 % 3 == 0 { [255, 0, 0, 255] } else { [0, 0, 0, 0] };
    }
    let cache = ThumbnailCache::open(&folder.path("saved"), 1 << 20).unwrap();
    cache.save(1, &picture).unwrap();
    let small = cache.load(1, 16).unwrap();
    assert!(small.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[0] > 250 && pixel[3] < 255));
}

#[test]
fn damaged_and_huge_pictures_fail_politely() {
    let folder = TestFolder::new();
    let good = folder.path("good.jpg");
    encode(&good, GUID_ContainerFormatJpeg, &quarters(512, 512), 1, 0).unwrap();
    let bytes = fs::read(&good).unwrap();
    let bad = folder.path("bad.jpg");
    for part in [&bytes[..0], &bytes[..40], b"this is no picture"] {
        fs::write(&bad, part).unwrap();
        assert_eq!(load(&bad, 64), Err(MediaError::Damaged), "{} bytes", part.len());
    }
    // Windows may show the part of a photo that is there. It only must not crash.
    for length in (0..bytes.len()).step_by(97) {
        fs::write(&bad, &bytes[..length]).unwrap();
        let _ = load(&bad, 64);
        let mut wrong = bytes.clone();
        wrong[length] ^= 0xFF;
        fs::write(&bad, wrong).unwrap();
        let _ = load(&bad, 64);
    }

    // The same small file, but its header says 60,000 pixels wide and high.
    let mut huge = bytes.clone();
    let header = huge.windows(4).position(|part| part == [0xFF, 0xC0, 0, 17]).unwrap();
    huge[header + 5..header + 9].copy_from_slice(&[0xEA, 0x60, 0xEA, 0x60]);
    fs::write(&bad, huge).unwrap();
    assert_eq!(load(&bad, 64), Err(MediaError::TooLarge));
}

#[test]
fn a_file_only_in_the_cloud_is_never_read() {
    let folder = TestFolder::new();
    let path = folder.path("a.gif");
    fs::write(&path, GIF).unwrap();
    // SAFETY: the name lives during the call. The file is our own.
    unsafe { SetFileAttributesW(&HSTRING::from(path.as_path()), FILE_ATTRIBUTE_OFFLINE) }.unwrap();
    assert_eq!(load(&path, 64), Err(MediaError::CloudOnly));
    assert_eq!(PreviewFile::open(&path).unwrap_err().code(), "cloud_only");
    assert_eq!(load_icon(IconOf::Program(&path), 32), Err(MediaError::CloudOnly));
}

#[test]
fn a_preview_never_locks_the_file() {
    let folder = TestFolder::new();
    let path = folder.path("notes.txt");
    fs::write(&path, "0123456789").unwrap();
    let preview = PreviewFile::open(&path).unwrap();
    let mut part = [0; 6];
    assert_eq!((preview.size(), preview.read_at(6, &mut part).unwrap()), (10, 4));
    assert_eq!(&part[..4], b"6789");
    fs::write(&path, "new").unwrap();
    assert_eq!(preview.read_at(0, &mut part).unwrap(), 3);
    fs::rename(&path, folder.path("moved.txt")).unwrap();
    fs::remove_file(folder.path("moved.txt")).unwrap();

    let picture = folder.path("a.jpg");
    encode(&picture, GUID_ContainerFormatJpeg, &quarters(512, 512), 1, 0).unwrap();
    let deleted = Cell::new(false);
    let delete = || {
        // Called while the picture is open.
        if !deleted.replace(true) {
            fs::remove_file(&picture).unwrap();
        }
        false
    };
    assert_eq!(seen(&load_picture(&picture, 64, &delete).unwrap()), "rgbw");
    assert!(!picture.exists());
}

#[test]
fn reasons_are_clear_when_a_file_cannot_be_opened() {
    let folder = TestFolder::new();
    let path = folder.path("a.gif");
    assert_eq!(load(&path, 64), Err(MediaError::NotFound));
    fs::write(&path, GIF).unwrap();
    let alone = OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    assert_eq!(load(&path, 64), Err(MediaError::InUse));
    drop(alone);
    assert_eq!(load_picture(&path, 64, &|| true), Err(MediaError::Stopped));
}

#[test]
fn a_far_picture_is_the_same_and_tells_how_much_is_here() {
    let folder = TestFolder::new();
    let path = folder.path("a.tif");
    encode(&path, GUID_ContainerFormatTiff, &quarters(1024, 512), 6, 0).unwrap();
    let mut told = Vec::new();
    let far = load_far_picture(&path, 64, GO_ON, &mut |done| told.push(done)).unwrap();
    assert_eq!(far, load(&path, 64).unwrap());
    assert!(told.is_sorted() && told.last() == Some(&fs::metadata(&path).unwrap().len()));

    // Stopped in the middle, before all of it is read.
    let parts = Cell::new(0);
    let stop = || parts.replace(parts.get() + 1) == 1;
    assert_eq!(load_far_picture(&path, 64, &stop, &mut |_| {}), Err(MediaError::Stopped));
    let broken = folder.path("a.jpg");
    fs::write(&broken, "no picture").unwrap();
    assert_eq!(load_far_picture(&broken, 64, GO_ON, &mut |_| {}), Err(MediaError::Damaged));
}

fn wanted(path: &Path) -> Wanted {
    let details = fs::metadata(path).unwrap();
    Wanted { path: path.to_owned(), size: details.len(), modified: details.modified().ok() }
}

fn thumbnails(wanted: &[Wanted], cache: &ThumbnailCache) -> Vec<Thumbnail> {
    let mut all = Vec::new();
    load_thumbnails(wanted, 64, cache, GO_ON, &mut |batch| all.extend(batch));
    all
}

#[test]
fn a_second_visit_reads_the_saved_copy_and_a_bad_file_stops_nothing() {
    let folder = TestFolder::new();
    let cache = ThumbnailCache::open(&folder.path("saved"), 1 << 20).unwrap();
    let (good, bad) = (folder.path("private-name.jpg"), folder.path("bad.jpg"));
    encode(&good, GUID_ContainerFormatJpeg, &quarters(512, 256), 6, 0).unwrap();
    fs::write(&bad, "no picture").unwrap();
    let files = [wanted(&bad), wanted(&good)];

    let first = thumbnails(&files, &cache);
    assert_eq!(first.iter().map(|thumbnail| thumbnail.index).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(first[0].result, Err(MediaError::Damaged));
    assert_eq!(seen(first[1].result.as_ref().unwrap()), "brwg");

    // Without the photo only the saved copy can answer, and it is not turned a second time.
    fs::remove_file(&good).unwrap();
    let second = thumbnails(&files, &cache);
    assert_eq!(seen(second[1].result.as_ref().unwrap()), "brwg");
    let names: Vec<_> = fs::read_dir(folder.path("saved")).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names.len(), 1);
    assert!(!names[0].to_string_lossy().contains("private"));

    // A changed photo is not answered with the old copy.
    let changed = Wanted { modified: Some(SystemTime::now() + Duration::from_secs(5)), ..files[1].clone() };
    assert_eq!(thumbnails(&[changed], &cache)[0].result, Err(MediaError::NotFound));
}

#[test]
fn scrolled_past_thumbnails_are_cancelled() {
    let folder = TestFolder::new();
    let cache = ThumbnailCache::open(&folder.path("saved"), 1 << 20).unwrap();
    let path = folder.path("a.png");
    encode(&path, GUID_ContainerFormatPng, &quarters(2000, 2000), 1, 0).unwrap();
    // Different sizes make each one new work.
    let files: Vec<Wanted> = (0..500).map(|size| Wanted { size, ..wanted(&path) }).collect();
    let got = Cell::new(0);
    load_thumbnails(&files, 64, &cache, &|| got.get() > 0, &mut |batch| got.set(got.get() + batch.len()));
    assert!(got.get() > 0 && got.get() < 50);
}

#[test]
fn saved_copies_stay_under_the_limit_and_the_oldest_go_first() {
    let folder = TestFolder::new();
    let saved = folder.path("saved");
    let picture = quarters(64, 64);
    let cache = ThumbnailCache::open(&saved, u64::MAX).unwrap();
    fs::write(saved.join("notes.txt"), "not ours").unwrap();
    for key in 0..10 {
        cache.save(key, &picture).unwrap();
        // Key 9 is the oldest.
        let old = SystemTime::now() - Duration::from_secs(1000 + key * 100);
        let file = OpenOptions::new().write(true).open(saved.join(format!("{key:016x}.thumb"))).unwrap();
        file.set_modified(old).unwrap();
    }
    let one = fs::metadata(saved.join(format!("{:016x}.thumb", 0))).unwrap().len();

    // Room for five, so opening it leaves four.
    let small = ThumbnailCache::open(&saved, one * 5).unwrap();
    let there = |key| small.load(key, 64).is_some();
    assert_eq!((0..10).filter(|key| there(*key)).collect::<Vec<_>>(), [0, 1, 2, 3]);
    small.save(20, &picture).unwrap();
    small.save(21, &picture).unwrap();
    assert!(there(20) && there(21) && there(0) && !there(3));
    assert!(saved.join("notes.txt").exists());

    // A broken copy counts as missing.
    File::create(saved.join(format!("{:016x}.thumb", 0))).unwrap();
    assert!(!there(0));
}

#[test]
fn very_long_paths_and_other_scripts_work() {
    let folder = TestFolder::new();
    let deep = (0..5).fold(folder.path("写真"), |path, _| path.join("ф".repeat(80)));
    fs::create_dir_all(&deep).unwrap();
    let path = deep.join("😀 фото.gif");
    fs::write(&path, GIF).unwrap();
    assert_eq!(load(&path, 64).unwrap().rgba, [255, 0, 0, 255]);
    assert_eq!(PreviewFile::open(&path).unwrap().size(), GIF.len() as u64);
    assert!(load_icon(IconOf::Program(&path), 32).is_ok());
}

#[test]
fn a_copy_that_cannot_be_saved_leaves_nothing_behind() {
    let folder = TestFolder::new();
    let saved = folder.path("saved");
    let cache = ThumbnailCache::open(&saved, 1 << 20).unwrap();
    // A folder with the name of the copy makes the last step fail.
    fs::create_dir(saved.join(format!("{:016x}.thumb", 1))).unwrap();
    assert!(cache.save(1, &quarters(8, 8)).is_err());
    assert_eq!(fs::read_dir(&saved).unwrap().count(), 1);
}

/// The log belongs to the whole program, so this test runs itself again in a program of its own.
#[test]
fn thumbnails_write_the_promised_log() {
    const FOLDER: &str = "MEDIA_TEST_LOG_FOLDER";
    if let Some(folder) = std::env::var_os(FOLDER) {
        let folder = Path::new(&folder);
        logs::start_logging(folder, "test").unwrap();
        let cache = ThumbnailCache::open(&folder.join("saved"), 1 << 20).unwrap();
        fs::write(folder.join("private-name.gif"), GIF).unwrap();
        let files = [wanted(&folder.join("private-name.gif"))];
        thumbnails(&files, &cache);
        load_thumbnails(&files, 64, &cache, &|| true, &mut |_| {});
        logs::flush(Duration::from_secs(5));
        return;
    }
    let folder = TestFolder::new();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "media::tests::thumbnails_write_the_promised_log"])
        .env(FOLDER, folder.path(""))
        .output()
        .unwrap()
        .status;
    assert!(status.success());
    let log = fs::read_to_string(folder.path("test.log")).unwrap();
    let endings = ["load.start", "load.done", "load.start", "load.cancelled"];
    let lines: Vec<&str> = log.lines().filter(|line| line.contains("\"thumbs.")).collect();
    assert_eq!(lines.len(), endings.len());
    assert!(lines.iter().zip(endings).all(|(line, ending)| line.contains(ending)));
    assert!(lines[1].contains("\"count\":1") && !log.contains("private"));
}
