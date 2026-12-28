use super::*;

#[test]
fn the_newest_and_the_slowest_frame_show() {
    let times = FrameTimes::default();
    assert_eq!(times.words(), "0.0 ms, slowest 0.0 ms");
    times.add(Duration::from_millis(9));
    times.add(Duration::from_micros(2100));
    assert_eq!(times.words(), "2.1 ms, slowest 9.0 ms");
    (0..KEEP).for_each(|_| times.add(Duration::from_millis(1)));
    assert_eq!(times.words(), "1.0 ms, slowest 1.0 ms", "old frames are forgotten");
}
