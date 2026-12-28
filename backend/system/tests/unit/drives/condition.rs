use super::*;

/// An answer as Windows gives it, with the log right after its description.
fn answer(log: &[u8]) -> Vec<u8> {
    let numbers = [3, 2, 2, 0, 40, log.len() as u32, 0, 0, 0, 0];
    let mut answer: Vec<u8> = numbers.into_iter().flat_map(u32::to_le_bytes).collect();
    answer.extend(log);
    answer
}

fn log(warnings: u8, kelvin: u16, used: u8) -> [u8; LOG_SIZE] {
    let mut log = [0; LOG_SIZE];
    log[0] = warnings;
    log[1..3].copy_from_slice(&kelvin.to_le_bytes());
    (log[3], log[5]) = (100, used);
    log
}

#[test]
fn the_log_of_a_disk_is_read() {
    let read = read_log(&answer(&log(0, 312, 7)));
    assert_eq!(read, Some(Log { warnings: 0, warmth: Some(39), used: 7 }));
    assert_eq!(read_log(&answer(&log(0, 0, 7))).unwrap().warmth, None);
}

#[test]
fn a_broken_answer_is_no_answer() {
    let whole = answer(&log(0, 312, 7));
    for length in [0, 3, 20, 40, 551] {
        assert_eq!(read_log(&whole[..length]), None, "{length}");
    }
    assert_eq!(read_log(&answer(&[0; LOG_SIZE])), None);
    // A place far outside of the answer.
    let mut wrong = whole;
    wrong[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(read_log(&wrong), None);
}

#[test]
fn nothing_known_is_never_good() {
    assert_eq!(judge(None, None, None), Condition::NotReported);
    // Windows says this about every USB stick.
    assert_eq!(judge(Some(Health::Good), None, None), Condition::NotReported);
    assert_eq!(judge(None, None, Some(false)), Condition::NotReported);
}

#[test]
fn a_disk_that_answers_is_judged_by_its_worst_sign() {
    let with = |warnings, used| Log { warnings, warmth: None, used };
    let own = |warnings, used| judge(Some(Health::Good), Some(&with(warnings, used)), None);
    assert_eq!(own(0, 3), Condition::Good);
    assert_eq!(own(TEMPERATURE, 3), Condition::TooHot);
    assert_eq!(own(LITTLE_SPARE | TEMPERATURE, 3), Condition::WornOut);
    assert_eq!(own(0, 100), Condition::WornOut);
    assert_eq!(own(NO_BACKUP, 3), Condition::Problem);
    assert_eq!(own(READ_ONLY | LITTLE_SPARE, 3), Condition::Failing);
    assert_eq!(own(UNRELIABLE, 3), Condition::Failing);
    // What Windows has noticed counts, also when the disk feels well.
    assert_eq!(judge(Some(Health::Warning), Some(&with(0, 3)), None), Condition::Problem);
    assert_eq!(judge(Some(Health::Bad), Some(&with(0, 3)), None), Condition::Failing);
    assert_eq!(judge(Some(Health::Good), None, Some(false)), Condition::Good);
    assert_eq!(judge(Some(Health::Good), None, Some(true)), Condition::Failing);
}

/// Only reads. A PC in a test farm may have a disk that says nothing.
#[test]
fn the_disk_of_this_pc_answers_or_says_nothing() {
    let windows = std::env::var("SystemDrive").unwrap() + "\\";
    let report = disk_report(Path::new(&windows)).unwrap();
    println!("{report:?}");
    assert_ne!(report.condition, Condition::Asleep, "Windows runs from it");
    assert_eq!(disk_report(Path::new("not a drive")), None);
}
