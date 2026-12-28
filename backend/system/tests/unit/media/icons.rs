use super::*;
use std::thread;

#[test]
fn icons_come_in_the_wanted_size() {
    let program = Path::new(r"C:\Windows\explorer.exe");
    for of in [IconOf::Folder, IconOf::Type("txt"), IconOf::Type("no-such-type"), IconOf::Program(program)] {
        for size in [16, 32, 48, 256] {
            let icon = load_icon(of, size).unwrap();
            assert!(icon.width <= size && icon.width * 2 > size.min(48), "{of:?} {size} gave {}", icon.width);
            assert!(icon.rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0));
        }
    }
    assert_eq!(load_icon(IconOf::Program(Path::new(r"C:\no\such.exe")), 32), Err(MediaError::NotFound));
}

#[test]
fn a_file_without_an_ending_has_the_plain_icon() {
    assert_eq!(load_icon(IconOf::Type(""), 48).unwrap(), load_icon(IconOf::Type("no-such-type"), 48).unwrap());
}

#[test]
fn many_threads_can_ask_for_the_first_icon_at_once() {
    thread::scope(|scope| {
        let threads: Vec<_> = (0..16).map(|_| scope.spawn(|| load_icon(IconOf::Type("txt"), 32))).collect();
        assert!(threads.into_iter().all(|thread| thread.join().unwrap().is_ok()));
    });
}
