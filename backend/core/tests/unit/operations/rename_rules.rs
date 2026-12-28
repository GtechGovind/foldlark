use std::time::Duration;

use super::*;

const NOON: u64 = 1_773_316_800; // 2026-03-12 12:00:00

fn rules(steps: Vec<RenameStep>) -> RenameRules {
    RenameRules { steps, with_ending: false }
}

fn replace(find: &str, with: &str, regex: bool, match_case: bool) -> RenameStep {
    RenameStep::Replace { find: find.into(), with: with.into(), regex, match_case }
}

fn all(rules: &RenameRules, names: &[&str]) -> Vec<Option<String>> {
    let changed = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(NOON));
    let photo = Photo { taken: changed, camera: Some(" A/B 7 ".into()), width: 40, height: 30 };
    let clock = |_| 3600;
    let renamer = Renamer::new(rules, &clock).unwrap();
    let name = |(at, name): (usize, &&str)| {
        let photo = name.ends_with(".jpg").then_some(&photo);
        renamer.name(&Subject { name, kind: ItemKind::File, changed, photo }, at)
    };
    names.iter().enumerate().map(name).collect()
}

fn one(step: RenameStep, name: &str) -> String {
    all(&rules(vec![step]), &[name]).remove(0).unwrap()
}

#[test]
fn text_is_replaced_as_written_and_regexes_use_their_groups() {
    assert_eq!(one(replace("a.b", "$1", false, true), "xa.b acb.txt"), "x$1 acb.txt");
    assert_eq!(one(replace("IMG", "Trip", false, false), "img_img.jpg"), "Trip_Trip.jpg");
    assert_eq!(one(replace("IMG", "Trip", false, true), "img.jpg"), "img.jpg");
    assert_eq!(one(replace(r"(\d+)-(\d+)", "$2x$1", true, true), "10-20.txt"), "20x10.txt");
    assert_eq!(one(replace(r"(\d+)", "$$$1$", true, true), "7.txt"), "$7$.txt");
    // The ending stays, and nothing to look for changes nothing.
    assert_eq!(one(replace("txt", "md", false, true), "txt.txt"), "md.txt");
    assert_eq!(one(replace("", "x", false, true), "a.txt"), "a.txt");
    let whole = RenameRules { steps: vec![replace("jpeg$", "jpg", true, false)], with_ending: true };
    assert_eq!(all(&whole, &["a.JPEG"]), [Some("a.jpg".into())]);
}

#[test]
fn a_bad_regex_names_its_step() {
    let clock = |_| 0;
    let bad = rules(vec![replace("a", "b", false, true), replace("(", "", true, true)]);
    assert_eq!(Renamer::new(&bad, &clock).err(), Some(BadRegex(1)));
    let heavy = rules(vec![replace(r"(\w{1000}){1000}", "", true, true)]);
    assert_eq!(Renamer::new(&heavy, &clock).err(), Some(BadRegex(0)));
}

#[test]
fn numbers_dates_and_photo_details_go_where_they_are_wanted() {
    let steps = vec![
        RenameStep::Date { date: WhichDate::Changed, style: DateStyle::Second, place: Put::Whole },
        RenameStep::Text { text: " ".into(), place: Put::End },
        RenameStep::Number { start: 9, step: 2, digits: 3, place: Put::End },
        RenameStep::Photo { detail: PhotoDetail::Size, place: Put::Start },
    ];
    // Without photo details the file is left alone, and keeps its number.
    let names = all(&rules(steps), &["a.jpg", "b.txt", "c.jpg"]);
    let name = |number: &str| Some(format!("40x302026-03-12 13.00.00 {number}.jpg"));
    assert_eq!(names, [name("009"), None, name("013")]);
    let date = |style| RenameStep::Date { date: WhichDate::Taken, style, place: Put::Whole };
    assert_eq!(one(date(DateStyle::Day), "a.jpg"), "2026-03-12.jpg");
    assert_eq!(one(date(DateStyle::Month), "a.jpg"), "2026-03.jpg");
    assert_eq!(one(date(DateStyle::Year), "a.jpg"), "2026.jpg");
    // A slash in the name of a camera is no folder.
    assert_eq!(one(RenameStep::Photo { detail: PhotoDetail::Camera, place: Put::Whole }, "a.jpg"), "A-B 7.jpg");
}

#[test]
fn capitals_know_words() {
    let name = "mY dOG'S day_äh.TXT";
    let change = |style| one(RenameStep::Capitals { style }, name);
    assert_eq!(change(Capitals::Small), "my dog's day_äh.TXT");
    assert_eq!(change(Capitals::Large), "MY DOG'S DAY_ÄH.TXT");
    assert_eq!(change(Capitals::First), "My dog's day_äh.TXT");
    assert_eq!(change(Capitals::Words), "My Dog's Day_Äh.TXT");
}

#[test]
fn steps_survive_the_settings_file() {
    let steps = vec![
        replace("a", "b", true, false),
        RenameStep::Number { start: 1, step: 1, digits: 2, place: Put::Start },
        RenameStep::Date { date: WhichDate::Taken, style: DateStyle::Month, place: Put::End },
        RenameStep::Capitals { style: Capitals::Words },
    ];
    let preset = RenamePreset { name: "Holiday".into(), rules: rules(steps) };
    let text = serde_json::to_string(&preset).unwrap();
    assert_eq!(serde_json::from_str::<RenamePreset>(&text).unwrap(), preset);
}
