use super::*;
use crate::Shared;

/// "project" is a repository without any commit, and "data" is for the engine.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("engine-git-{name}-{}", std::process::id()));
        for inside in ["data", "project/.git/objects", "project/.git/refs/heads", "project/src"] {
            fs::create_dir_all(folder.join(inside)).unwrap();
        }
        fs::write(folder.join("project/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(folder.join("project/.gitignore"), "*.log\n").unwrap();
        for file in ["report.txt", "report.log", "src/report.log"] {
            fs::write(folder.join("project").join(file), "x").unwrap();
        }
        Self(folder)
    }

    fn project(&self) -> PathBuf {
        self.0.join("project")
    }

    /// With the real plugin.
    fn git(&self) -> Git {
        // Programs lie in a folder around that of the tests.
        let own = std::env::current_exe().unwrap();
        let program = own.ancestors().map(|above| above.join("foldlark-git.exe")).find(|program| program.exists());
        let program = program.expect("build it first: cargo build -p plugin-git");
        Git::with_plugin(Plugin::at(program, vec![self.0.join("data").into()]))
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The next picture that is complete.
fn complete(running: &Running<GitEvent>) -> Found {
    loop {
        match running.next_blocking().unwrap() {
            GitEvent::Found(found) if found.is_complete => return found,
            GitEvent::Found(_) => {}
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn states_come_and_follow_changes() {
    let folder = TestFolder::new("follow");
    let running = folder.git().watch(folder.project()).unwrap();
    let found = complete(&running);
    assert_eq!((found.branch.as_deref(), &found.commit), (Some("main"), &None));
    assert_eq!(found.states.get("report.txt"), Some(&State::New));
    assert_eq!(found.states.get("report.log"), Some(&State::Ignored));
    assert_eq!(found.states.get("src"), Some(&State::Ignored));

    // Deep inside, and then in what belongs to Git itself.
    fs::write(folder.project().join("src/new.txt"), "x").unwrap();
    while complete(&running).states.get("src") != Some(&State::New) {}
    fs::write(folder.project().join(".git/HEAD"), "ref: refs/heads/other\n").unwrap();
    while complete(&running).branch.as_deref() != Some("other") {}
    fs::write(folder.project().join(".git/HEAD"), "rubbish").unwrap();
    while running.next_blocking().unwrap() != GitEvent::Unreadable {}
}

#[test]
fn without_a_repository_there_is_nothing_until_one_is_made() {
    let folder = TestFolder::new("none");
    let running = folder.git().watch(folder.0.join("data")).unwrap();
    assert_eq!(running.next_blocking(), Some(GitEvent::None));
    fs::rename(folder.project().join(".git"), folder.0.join("data/.git")).unwrap();
    assert_eq!(complete(&running).branch.as_deref(), Some("main"));
}

#[test]
fn a_missing_plugin_changes_nothing() {
    let folder = TestFolder::new("missing");
    let git = Git::with_plugin(Plugin::at(folder.0.join("no such.exe"), Vec::new()));
    let running = git.watch(folder.project()).unwrap();
    assert_eq!(running.next_blocking(), Some(GitEvent::None));
    let paths = vec![folder.project().join("report.log")];
    assert!(git.ignored(paths, &Cancel::default()).is_empty());
}

#[test]
fn the_search_can_leave_out_what_is_ignored() {
    use crate::{search::Search, settings::SettingsStore};
    use backend_core::search::Words;
    use backend_index::Scope;

    let folder = TestFolder::new("search");
    let shared = Shared::new(&folder.0.join("data"));
    let search = Search::new(&shared, folder.git());
    let settings = SettingsStore::new(&shared);
    let names = || {
        let running = search.files(Words::parse("report").unwrap(), Scope::Below(folder.project())).unwrap();
        let answer = std::iter::from_fn(|| running.next_blocking()).last().unwrap().unwrap();
        assert_eq!(answer.total, answer.found.len());
        answer.found.len()
    };
    search.follow(&settings);
    assert_eq!(names(), 3);
    settings.change(|settings| settings.search_ignored = false).unwrap();
    search.follow(&settings);
    assert_eq!(names(), 1);
}
