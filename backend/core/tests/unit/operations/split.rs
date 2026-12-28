use super::*;

#[test]
fn parts_are_named_like_other_programs_do() {
    assert_eq!(part_name("film.mp4", 1), "film.mp4.001");
    assert_eq!(whole_name("film.mp4.001"), Some("film.mp4"));
    assert_eq!((whole_name("film.mp4.002"), whole_name(".001")), (None, None));
    assert_eq!(part_number("film.mp4", "FILM.mp4.012"), Some(12));
    for other in ["film.mp4", "film.mp4.sha256", "film.mp4.1", "other.mp4.001", "film.mp4x001", "é"] {
        assert_eq!(part_number("film.mp4", other), None, "{other}");
    }
}

#[test]
fn a_file_has_from_two_to_999_parts() {
    assert_eq!(count_parts(10, 10), Err("too_small"));
    assert_eq!(count_parts(0, 10), Err("too_small"));
    assert_eq!(count_parts(11, 10), Ok(2));
    assert_eq!(count_parts(9_990, 10), Ok(999));
    assert_eq!(count_parts(9_991, 10), Err("too_many_parts"));
}
