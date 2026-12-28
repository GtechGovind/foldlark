use super::*;

const MB: u64 = 1 << 20;

fn guard(archive: u64, allow_large: bool) -> Guard {
    Guard::new(&std::env::temp_dir(), archive, allow_large)
}

#[test]
fn a_bomb_is_noticed_before_and_while_writing() {
    assert_eq!(guard(MB, false).announce(2048 * MB), Err(TOO_LARGE));
    // It says nothing about its size, or lies.
    let mut lies = guard(MB, false);
    lies.announce(MB).unwrap();
    let written = (0..).take_while(|_| lies.write(MB).is_ok()).count();
    assert!((200..204).contains(&written), "{written} MB");
}

#[test]
fn normal_and_allowed_ones_pass() {
    // Small ones may be packed as tightly as they like.
    assert_eq!(guard(1, false).announce(100 * MB), Ok(()));
    assert_eq!(guard(100 * MB, false).announce(2048 * MB), Ok(()));
    assert_eq!(guard(1, true).announce(2048 * MB), Ok(()));
}

#[test]
fn what_does_not_fit_is_refused_first() {
    assert_eq!(guard(u64::MAX, false).announce(u64::MAX), Err("disk_full"));
}
