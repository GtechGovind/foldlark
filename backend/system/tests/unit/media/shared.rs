use super::*;

#[test]
fn both_sides_see_the_same_bytes_and_nothing_beyond() {
    let app = SharedMemory::new(100).unwrap();
    let plugin = SharedMemory::open(app.as_handle().try_clone_to_owned().unwrap(), 100).unwrap();
    assert!(plugin.write(90, &[7; 10]));
    assert_eq!(app.read(88, 4).unwrap(), [0, 0, 7, 7]);
    assert!(!plugin.write(91, &[7; 10]));
    assert!(!plugin.write(usize::MAX, &[7]));
    assert_eq!(app.read(91, 10), None);
    assert_eq!(app.read(usize::MAX, 2), None);
}

#[test]
fn memory_that_is_too_small_is_refused() {
    let app = SharedMemory::new(100).unwrap();
    // Windows only counts whole pages.
    assert!(SharedMemory::open(app.as_handle().try_clone_to_owned().unwrap(), 1 << 20).is_err());
}
