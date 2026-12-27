use super::*;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[test]
fn often_and_lately_used_folders_come_first() {
    let now = SystemTime::UNIX_EPOCH + DAY * 1000;
    let visit = |path: &str, days: u32| (ItemPath::from(path), now - DAY * days);
    let visits = vec![
        visit(r"C:\once", 0),
        visit(r"C:\often", 1),
        visit(r"c:\OFTEN", 2),
        visit(r"C:\often", 3),
        visit(r"C:\long ago", 80),
        visit(r"C:\long ago", 81),
        visit(r"C:\long ago", 82),
        // A clock that was wrong.
        (r"C:\tomorrow".into(), now + DAY),
    ];
    let ranked = rank_visited(visits, now);
    assert_eq!(ranked.len(), 4);
    // Under its newest spelling, and once.
    assert_eq!(ranked[0], ItemPath::from(r"C:\often"));
    assert_eq!(ranked[3], ItemPath::from(r"C:\long ago"));
}

#[test]
fn pieces_fit_in_order_and_the_last_one_in_the_name() {
    let fits = |path: &str, text: &str| super::fits(Path::new(path), &pieces(text));
    let path = r"D:\Work\Clients\Straße 2026";
    for text in
        ["", "2026", "str", "work 20", "wor cli stra", r"clients\str", "CLI STRASSE".replace("SS", "ß").as_str()]
    {
        assert!(fits(path, text), "{text}");
    }
    for text in ["work", "cli wor 20", "2025", "2026 2026"] {
        assert!(!fits(path, text), "{text}");
    }
    assert!(fits(r"D:\", "d") && !fits(r"D:\", "work d"));
    assert!(fits(r"\\nas\photos\2020", "nas 20"));
}
