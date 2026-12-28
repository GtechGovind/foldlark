use super::*;

#[test]
fn a_name_never_leads_out_of_the_folder() {
    for (sent, saved) in [
        ("photo.jpg", "photo.jpg"),
        (r"..\file", "file"),
        ("../../start.bat", "start.bat"),
        (r"C:\Windows\win.ini", "win.ini"),
        ("C:evil.exe", "C_evil.exe"),
        ("a.txt:hidden", "a.txt_hidden"),
        ("..", "file"),
        ("", "file"),
        ("folder/", "file"),
        ("???", "file"),
        (" . ", "file"),
        ("end. . ", "end"),
        ("con", "_con"),
        ("NUL.txt", "_NUL.txt"),
        ("com¹.x", "_com¹.x"),
        ("line\nbreak\0.txt", "linebreak.txt"),
        ("photo\u{202E}gpj.exe", "photogpj.exe"),
        (".gitignore", ".gitignore"),
        ("été 日本 😀.png", "été 日本 😀.png"),
    ] {
        assert_eq!(received_name(sent), saved, "{sent:?}");
    }
}

#[test]
fn long_names_keep_their_ending() {
    let saved = received_name(&format!("{}.jpeg", "😀".repeat(400)));
    assert!(saved.ends_with("😀.jpeg") && length(&saved) <= LONGEST);
    assert!(length(&received_name(&format!("a.{}", "b".repeat(9000)))) <= LONGEST);
}

#[test]
fn whatever_comes_the_name_is_valid() {
    // The same numbers each time, so that a failure can be repeated.
    let mut seed = 7_u64;
    for _ in 0..20_000 {
        let name: String = (0..12)
            .filter_map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                let number = (seed >> 33) as u32;
                if number.is_multiple_of(3) { char::from_u32(number % 0x3000) } else { char::from_u32(number % 128) }
            })
            .collect();
        let saved = received_name(&name);
        assert_eq!(check_name(&saved), Ok(()), "{name:?} became {saved:?}");
        assert_eq!(received_name(&saved), saved, "{name:?}");
    }
}
