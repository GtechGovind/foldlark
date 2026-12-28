use super::*;

#[test]
fn what_is_no_image_is_not_mounted_and_says_why() {
    let folder = crate::free_folder::free_folder("engine-images");
    let engine = Engine::new(&folder.join("data"));
    let gone = engine.mount(folder.join("gone.iso")).unwrap();
    assert_eq!(gone.next_blocking(), Some(Mounting::Failed("not_found")));
    std::fs::write(folder.join("text.iso"), "no image").unwrap();
    let damaged = engine.mount(folder.join("text.iso")).unwrap();
    assert!(matches!(damaged.next_blocking(), Some(Mounting::Failed("damaged" | "other"))));
}

#[test]
fn closing_the_question_of_windows_is_no_failure() {
    assert_eq!(told(Err(ShellError::Cancelled)), Mounting::Elsewhere);
    assert_eq!(told(Err(ShellError::NotFound)), Mounting::Failed("not_found"));
}
