use super::super::samples::*;
use super::*;
use std::{path::Path, sync::mpsc};

fn wanted(id: usize, path: &Path) -> Wanted {
    let details = fs::metadata(path).unwrap();
    Wanted { id, path: path.into(), size: details.len(), modified: details.modified().ok() }
}

#[test]
fn thumbnails_come_with_their_ids_and_bad_files_are_left_out() {
    let folder = TestFolder::new();
    let mut files = Vec::new();
    for id in 0..20 {
        let path = folder.file(&format!("{id}.bmp"), &bmp(400, 200, [10, 20, 200]));
        files.push(wanted(id, &path));
    }
    files.push(wanted(90, &folder.file("bad.png", b"no picture")));
    files.push(wanted(91, &folder.file("text.txt", b"text")));
    for _ in 0..2 {
        let job = folder.engine().media.thumbnails(files.clone(), 128).unwrap();
        let mut ids: Vec<_> = std::iter::from_fn(|| job.next_blocking())
            .map(|(id, picture)| {
                assert_eq!((picture.width, picture.height), (128, 64));
                // Blue, green, red. The saved copy is a JPEG, so it is only nearly the same.
                let near = picture.pixels[..3].iter().zip([10_u8, 20, 200]).all(|(a, b)| a.abs_diff(b) < 8);
                assert!(near && picture.pixels[3] == 255, "{:?}", &picture.pixels[..4]);
                id
            })
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, (0..20).collect::<Vec<_>>());
    }
    assert_eq!(fs::read_dir(folder.path("data").join("thumbnails")).unwrap().count(), 20);
}

#[test]
fn icons_come_for_folders_files_and_programs() {
    let folder = TestFolder::new();
    let inside = folder.path("folder.txt");
    fs::create_dir(&inside).unwrap();
    let text = folder.file("a.txt", b"a");
    // Not a real program, so it gets the icon of its kind.
    let program = folder.file("a.exe", b"a");
    let all = vec![(5, inside), (6, text), (7, program), (8, folder.path("gone.txt"))];
    let job = folder.engine().media.icons(all, 32).unwrap();
    let icons: Vec<_> = std::iter::from_fn(|| job.next_blocking()).collect();
    assert_eq!(icons.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [5, 6, 7, 8]);
    assert_ne!(icons[0].1, icons[1].1);
    assert_eq!(icons[1].1, icons[3].1);
}

#[test]
fn a_cancelled_job_stops_waiting_for_its_turn() {
    let slots = Slots::new(1);
    let (cancel, other) = (Cancel::default(), Cancel::default());
    let held = slots.take(&cancel);
    thread::scope(|scope| {
        let (sender, stopped) = mpsc::channel();
        let (slots, waiting) = (&slots, &other);
        scope.spawn(move || sender.send(slots.take(waiting).is_none()).unwrap());
        assert!(stopped.recv_timeout(Duration::from_millis(60)).is_err());
        other.stop();
        assert!(stopped.recv_timeout(Duration::from_secs(2)).unwrap());
    });
    drop(held);
    assert!(slots.take(&cancel).is_some());
}

#[test]
fn dropping_the_job_stops_the_thumbnails() {
    let folder = TestFolder::new();
    let path = folder.file("a.bmp", &bmp(1500, 1500, [1, 2, 3]));
    // Another date for each, so that no saved copy is used.
    let day = |id| std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(id);
    let files = (0..400).map(|id| Wanted { modified: Some(day(id)), ..wanted(0, &path) }).collect();
    let engine = folder.engine();
    let job = engine.media.thumbnails(files, 256).unwrap();
    assert!(job.next_blocking().is_some());
    drop(job);
    // All places are free again long before 400 pictures are made.
    let free = || *engine.media.0.picture_slots.free.lock().unwrap() == super::super::PICTURE_WORKERS;
    assert!((0..200).any(|_| {
        thread::sleep(Duration::from_millis(10));
        free()
    }));
    assert!(fs::read_dir(folder.path("data").join("thumbnails")).unwrap().count() < 400);
}
