use backend_core::navigation::{Place, Tabs};

use super::*;

/// A folder of its own under the system temp folder, removed at the end.
struct Folder(crate::free_folder::FreeFolder);

impl Folder {
    fn new(name: &str) -> Self {
        let path = crate::free_folder::free_folder(&format!("workspaces-{name}"));
        Self(path)
    }

    /// Like a new start of the app.
    fn start(&self) -> Workspaces {
        Workspaces::new(&Shared::new(&self.0))
    }
}

fn window(name: &str, folder: &str) -> SavedWindow {
    let tab = Tabs::new(Place::Folder(folder.into())).active().unwrap().save();
    SavedWindow { tabs: vec![tab], workspace: Some(name.into()), ..SavedWindow::default() }
}

fn answer<T: Send + 'static>(job: io::Result<Running<Done<T>>>) -> Done<T> {
    job.unwrap().next_blocking().unwrap()
}

#[test]
fn workspaces_are_there_after_a_restart_as_their_windows_left_them() {
    let folder = Folder::new("restart");
    let all = folder.start();
    assert_eq!(answer(all.names()), Ok(Vec::new()));
    answer(all.add(window("Work", r"C:\A"))).unwrap();
    answer(all.add(window("Photos", r"C:\B"))).unwrap();
    assert_eq!(answer(all.add(window("work", r"C:\C"))), Err("name_taken"));
    // The newest look counts, also when it is asked for at once.
    for number in 0..20 {
        all.keep(&[window("Work", &format!(r"C:\{number}"))]);
    }
    assert_eq!(answer(all.open("Work")), Ok(window("Work", r"C:\19")));
    answer(all.rename("Photos", "Pictures")).unwrap();
    all.keep(&[window("Pictures", r"C:\D"), SavedWindow { workspace: None, ..window("", r"C:\E") }]);
    all.finish();
    let again = folder.start();
    assert_eq!(answer(again.names()), Ok(vec!["Work".into(), "Pictures".into()]));
    assert_eq!(answer(again.open("Pictures")), Ok(window("Pictures", r"C:\D")));
    answer(again.remove("Work")).unwrap();
    assert_eq!(answer(again.open("Work")), Err("not_there"));
}

#[test]
fn a_damaged_file_is_kept_and_said_once() {
    let folder = Folder::new("damaged");
    fs::write(folder.0.join(FILE), "{ not ours").unwrap();
    let all = folder.start();
    assert_eq!(answer(all.names()), Err("damaged"));
    assert_eq!(answer(all.names()), Ok(Vec::new()));
    fs::write(folder.0.join(FILE), "{ again").unwrap();
    assert_eq!(answer(all.names()), Err("damaged"));
    answer(all.add(window("Work", r"C:\A"))).unwrap();
    let kept = ["1", "2"].map(|number| folder.0.join(format!("{FILE}.damaged-{number}")));
    assert_eq!(kept.map(|file| fs::read_to_string(file).unwrap()), ["{ not ours", "{ again"]);
}

#[test]
fn nothing_is_lost_when_the_file_cannot_be_written() {
    let folder = Folder::new("blocked");
    let all = folder.start();
    answer(all.add(window("Work", r"C:\A"))).unwrap();
    // A folder with the name of the new file.
    let blocker = folder.0.join(format!("{FILE}.new"));
    fs::create_dir(&blocker).unwrap();
    all.keep(&[window("Work", r"C:\B")]);
    assert!(answer(all.open("Work")).is_err());
    fs::remove_dir(&blocker).unwrap();
    assert_eq!(answer(all.open("Work")), Ok(window("Work", r"C:\B")));
}
