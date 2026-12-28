//! A repository in a folder of its own.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        LazyLock,
        atomic::{AtomicU32, Ordering},
    },
};

use plugin_api::git::{Answer, Head, Part, Question, State};

pub static HAS_GIT: LazyLock<bool> =
    LazyLock::new(|| Command::new("git").arg("--version").output().is_ok_and(|done| done.status.success()));

pub struct Project(pub PathBuf);

impl Project {
    /// `None` without Git.
    pub fn new(options: &[&str]) -> Option<Self> {
        let project = Self::folder();
        if !*HAS_GIT {
            return None;
        }
        project.git(&[&["init", "-q", "-b", "main"], options].concat());
        Some(project)
    }

    pub fn folder() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("foldlark-git-{}-{number}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn git(&self, arguments: &[&str]) -> String {
        self.git_in("", arguments)
    }

    /// Without the owner's own hooks, signatures and changes of line ends.
    pub fn git_in(&self, folder: &str, arguments: &[&str]) -> String {
        let settings = [
            "user.name=Test",
            "user.email=test@example.invalid",
            "commit.gpgsign=false",
            "core.hooksPath=NUL",
            "core.autocrlf=false",
            "core.longpaths=true",
            "protocol.file.allow=always",
            "gc.auto=0",
        ];
        let mut git = Command::new("git");
        git.current_dir(self.0.join(folder)).args(settings.iter().flat_map(|setting| ["-c", setting]));
        let done = git.args(arguments).output().unwrap();
        // A merge with conflicts is a failure for Git, and just what some tests want.
        let is_fine = done.status.success() || arguments.contains(&"merge");
        assert!(is_fine, "{arguments:?}: {}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout).unwrap()
    }

    /// With the file `input` as what somebody types.
    pub fn git_from(&self, input: &str, arguments: &[&str]) {
        let input = fs::File::open(self.0.join(input)).unwrap();
        let done = Command::new("git").current_dir(&self.0).args(arguments).stdin(input).status().unwrap();
        assert!(done.success());
    }

    pub fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "x"]);
    }

    pub fn status(&self, folder: &str) -> Status {
        status(&self.0.join(folder)).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        // Git writes its objects so that they cannot be deleted.
        let mut folders = vec![self.0.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let Ok(data) = entry.metadata() else { continue };
                if data.is_dir() {
                    folders.push(entry.path());
                } else if data.permissions().readonly() {
                    let mut open = data.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    open.set_readonly(false);
                    let _ = fs::set_permissions(entry.path(), open);
                }
            }
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
pub struct Status {
    pub head: Head,
    pub states: BTreeMap<String, State>,
    pub gone: u32,
}

pub fn status(folder: &Path) -> Result<Status, &'static str> {
    let parts = std::cell::RefCell::new(Vec::new());
    let send = |part| {
        parts.borrow_mut().push(part);
        true
    };
    let answer = plugin_git::answer(Question::Status { folder: folder.into() }, &send, &|| false)?;
    let Answer::Status { gone } = answer else { panic!("another answer") };
    let mut head = None;
    let mut states = BTreeMap::new();
    for part in parts.into_inner() {
        match part {
            Part::Head(found) => head = Some(found),
            Part::States(found) => {
                for (name, state) in found {
                    assert_eq!(states.insert(name.clone(), state), None, "{name} came twice");
                }
            }
            Part::FilesDone | Part::Busy => {}
        }
    }
    Ok(Status { head: head.unwrap(), states, gone })
}
