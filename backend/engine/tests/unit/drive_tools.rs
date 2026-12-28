use super::*;

#[test]
fn what_is_no_image_is_not_mounted_and_says_why() {
    let folder = std::env::temp_dir().join(format!("engine-images-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let engine = Engine::new(&folder.join("data"));
    let gone = engine.mount(folder.join("gone.iso")).unwrap();
    assert_eq!(gone.next_blocking(), Some(Mounting::Failed("not_found")));
    std::fs::write(folder.join("text.iso"), "no image").unwrap();
    let damaged = engine.mount(folder.join("text.iso")).unwrap();
    assert!(matches!(damaged.next_blocking(), Some(Mounting::Failed("damaged" | "other"))));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn closing_the_question_of_windows_is_no_failure() {
    assert_eq!(told(Err(ShellError::Cancelled)), Mounting::Elsewhere);
    assert_eq!(told(Err(ShellError::NotFound)), Mounting::Failed("not_found"));
}
