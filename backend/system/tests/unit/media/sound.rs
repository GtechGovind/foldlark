use std::{thread::sleep, time::Duration};

use super::*;

/// Silence, so that nobody hears the test. A PC without speakers has nothing to check.
#[test]
fn time_goes_on_only_while_it_plays() {
    let Ok(speaker) = Speaker::open(48_000) else { return };
    assert!(speaker.is_current());
    let room = speaker.room().unwrap();
    assert!(room >= 9_000);
    speaker.write(&vec![[0.; 2]; room]).unwrap();
    assert_eq!(speaker.room().unwrap(), 0);
    assert_eq!(speaker.heard().unwrap(), 0.);
    speaker.start().unwrap();
    sleep(Duration::from_millis(120));
    speaker.stop().unwrap();
    let heard = speaker.heard().unwrap();
    assert!((0.02..0.25).contains(&heard), "{heard}");
    sleep(Duration::from_millis(50));
    assert!((speaker.heard().unwrap() - heard).abs() < 0.02);
    speaker.clear().unwrap();
    assert_eq!(speaker.heard().unwrap(), 0.);
}
