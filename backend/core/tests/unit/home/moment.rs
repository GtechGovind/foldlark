use super::{
    super::tests::{ago, edited, known, now, opened, rank_all},
    *,
};
use crate::home::{Fits, Known, NeverSuggest, Reason, Suggestions, Use, When, rank};

const FITS: Option<Fits> = Some(Fits { devices: &[], plain: &[] });

fn names(home: &Suggestions) -> Vec<&str> {
    home.files.iter().map(|file| file.what.file_name().unwrap().to_str().unwrap()).collect()
}

fn minutes(time: SystemTime, minutes: i64) -> SystemTime {
    let by = Duration::from_secs(minutes.unsigned_abs() * 60);
    if minutes < 0 { time - by } else { time + by }
}

#[test]
fn a_file_used_at_this_time_on_many_days_comes_up_and_says_why() {
    // It is 15:00. One file is opened every day at 15:00 and the other one at 8:00.
    let mut history = Vec::new();
    for day in 2..9 {
        history.push(opened(r"C:\a\afternoon", ago(day, 15)));
        history.push(opened(r"C:\b\morning", minutes(ago(day - 1, 8), 1)));
    }
    let never = NeverSuggest::default();
    let plain = rank_all(&known(&history, &never));
    assert_eq!(names(&plain), ["morning", "afternoon"]);
    let home = rank_all(&Known { fits: FITS, ..known(&history, &never) });
    assert_eq!(names(&home), ["afternoon", "morning"]);
    assert_eq!(home.files[0].reason, Reason::OftenAtThisTime);
}

#[test]
fn an_hour_more_or_less_and_a_journey_change_little() {
    let mut history = vec![edited(r"C:\x\today", ago(0, 14)), opened(r"C:\y\yesterday", ago(1, 19))];
    history.extend((1..12).map(|day| opened(r"C:\a\daily", ago(day, 15))));
    let never = NeverSuggest::default();
    let order = |shift: i64| {
        // The clock of the user moves, and what happened stays where it was.
        let known = known(&history, &never);
        let today_started = minutes(known.today_started, shift);
        let home = rank_all(&Known { fits: FITS, today_started, ..known });
        names(&home).iter().map(|name| (*name).to_owned()).collect::<Vec<_>>()
    };
    // Summer time, then a flight. What was used last is never pushed away.
    assert_eq!((order(60), order(-60)), (order(0), order(0)));
    for shift in [-8 * 60, 5 * 60, 11 * 60] {
        assert!(order(shift)[..2].contains(&"today".to_owned()), "{shift}");
    }
}

#[test]
fn files_of_the_current_project_and_of_a_connected_drive_come_up() {
    let history = [
        edited(r"C:\work\roof\offer", ago(0, 14)),
        opened(r"C:\work\roof\photos\one", ago(6, 9)),
        opened(r"C:\other\two", ago(5, 9)),
        opened(r"E:\trip\three", ago(8, 9)),
    ];
    let never = NeverSuggest::default();
    let home = rank_all(&Known { fits: FITS, ..known(&history, &never) });
    assert_eq!(names(&home), ["offer", "one", "two", "three"]);
    assert_eq!(home.files[0].reason, Reason::Edited(When::Today));
    assert_eq!(home.files[1].reason, Reason::InThisProject(r"C:\work\roof".into()));
    let devices = [r"E:\".into()];
    let home = rank_all(&Known { fits: Some(Fits { devices: &devices, plain: &[] }), ..known(&history, &never) });
    assert_eq!(names(&home)[1], "three");
    assert_eq!(home.files[1].reason, Reason::OnThisDevice(r"E:\".into()));
    // Downloads is no project.
    let plain = [r"C:\work\roof".into()];
    let home = rank_all(&Known { fits: Some(Fits { devices: &[], plain: &plain }), ..known(&history, &never) });
    assert_eq!(names(&home), ["offer", "two", "one", "three"]);
}

/// Four weeks of three people, minute by minute: when, and which file they went to.
fn recorded_days() -> Vec<Vec<(SystemTime, String)>> {
    let mut student = Vec::new();
    let mut office = Vec::new();
    let mut maker = Vec::new();
    for day in (0..28).rev() {
        let at = |hour: u64, minute: i64| minutes(ago(day, hour), minute);
        let jitter = (day * 7 % 40) as i64 - 20;
        // Lessons at the same hours of the day, and many files that are needed once.
        student.push((at(8, jitter), r"C:\school\timetable".to_owned()));
        for lesson in 0..4 {
            student.push((at(9 + lesson, jitter), format!(r"C:\school\subject{}\sheet{day}", (day + lesson) % 5)));
        }
        student.push((at(20, jitter), r"C:\diary\diary".to_owned()));
        // Mails in the morning, a report every afternoon, and one of three projects for some days.
        office.push((at(8, jitter), r"C:\office\tasks".to_owned()));
        for number in 0..5 {
            office
                .push((at(9 + number, jitter), format!(r"C:\office\project{}\part{}", day / 4 % 3, number + day % 2)));
        }
        office.push((at(16, jitter), r"C:\office\reports\report".to_owned()));
        // Works when there is time, without any pattern.
        for number in 0..(day % 4 + 1) {
            let file = (day * day + number * 5) % 11;
            maker.push((at((day * 5 + number * 3) % 22, jitter), format!(r"C:\maker\model{}\file{file}", file % 3)));
        }
    }
    [student, office, maker]
        .into_iter()
        .map(|mut uses| {
            uses.sort();
            uses
        })
        .collect()
}

#[test]
fn on_recorded_days_the_wanted_file_is_in_the_first_five_at_least_as_often_as_before() {
    let never = NeverSuggest::default();
    let mut all = [0, 0];
    for (person, uses) in recorded_days().iter().enumerate() {
        let history: Vec<Use> = uses.iter().map(|(time, path)| opened(path, *time)).collect();
        let mut hits = [0, 0];
        for (at, (time, wanted)) in uses.iter().enumerate().skip(uses.len() / 3) {
            if *time > now() || !history[..at].iter().any(|one| one.path == Path::new(wanted)) {
                continue;
            }
            let days = ago(0, 0).duration_since(*time).map_or(0, |before| before.as_secs().div_ceil(86_400));
            for (hit, fits) in hits.iter_mut().zip([None, FITS]) {
                let known = Known { now: *time, today_started: ago(days, 0), fits, ..known(&history[..at], &never) };
                let home = rank(&known, &|_| true, &|| false).unwrap();
                *hit += usize::from(home.files.iter().take(5).any(|file| file.what == Path::new(wanted)));
            }
        }
        assert!(hits[1] >= hits[0], "person {person}: {hits:?}");
        all = [all[0] + hits[0], all[1] + hits[1]];
    }
    assert!(all[1] > all[0], "{all:?}");
}
