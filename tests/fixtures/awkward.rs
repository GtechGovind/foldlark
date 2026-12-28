//! Builds the files that file managers fall over. A test includes this file with `#[path]` and gives it a folder of
//! its own. Everything is made when the test runs, because Git cannot hold most of it.

use std::{
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
};

/// Names that Windows' own programs refuse, and names in many scripts.
const NAMES: [&str; 14] = [
    "CON",
    "NUL.txt",
    "dots...",
    "space ",
    " before.txt",
    "日本語.txt",
    "العربية.txt",
    "हिन्दी.txt",
    "🙂.txt",
    "e\u{301}.txt",
    "é.txt",
    "a;b&c^%PATH%.txt",
    "-force",
    "many.dots.in.a.name.tar.gz",
];

/// A folder full of trouble. Dropping it makes everything removable again.
pub struct Awkward {
    /// Holds all of it.
    pub root: PathBuf,
    /// Files that can be read, with their text.
    pub files: Vec<(PathBuf, String)>,
    /// A folder that leads back to `root`.
    pub circle: PathBuf,
    /// A folder that this user may not open.
    pub locked: PathBuf,
    /// A file that another program holds.
    pub busy: PathBuf,
    _held: File,
}

impl Awkward {
    /// `root` is made. All paths in the answer have the long form.
    pub fn build(root: &Path) -> Self {
        fs::create_dir_all(root).unwrap();
        let root = fs::canonicalize(root).unwrap();
        let mut files: Vec<_> = NAMES.iter().map(|name| (root.join(name), format!("text of {name}"))).collect();
        let deep =
            (0..6).fold(root.join("deep"), |folder, _| folder.join("a folder with a rather long name of its own"));
        fs::create_dir_all(&deep).unwrap();
        files.push((deep.join("at the end.txt"), "far below".into()));
        assert!(files.last().unwrap().0.as_os_str().len() > 300);
        files.push((root.join("empty.txt"), String::new()));
        files.push((root.join("x".repeat(251) + ".txt"), "the longest name".into()));
        files.push((root.join("read only.txt"), "read only".into()));
        for (file, text) in &files {
            fs::write(file, text).unwrap();
        }
        let read_only = root.join("read only.txt");
        let mut rights = fs::metadata(&read_only).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(read_only, rights).unwrap();

        let circle = root.join("circle");
        // Links of the other kind need a right that not everyone has.
        run("cmd", &["/c", "mklink", "/J", &plain(&circle), &plain(&root)]);
        let locked = root.join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("secret.txt"), "secret").unwrap();
        // Everyone, by a name that is the same in every language.
        run("icacls", &[&plain(&locked), "/deny", "*S-1-1-0:(RX)"]);
        let busy = root.join("busy.txt");
        fs::write(&busy, "busy").unwrap();
        let held = File::options().read(true).share_mode(0).open(&busy).unwrap();
        Self { root, files, circle, locked, busy, _held: held }
    }

    /// Everything right inside, by name.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.root).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names.into_iter().map(|name| name.into_string().unwrap()).collect()
    }
}

impl Drop for Awkward {
    fn drop(&mut self) {
        // A test may have deleted or moved any of it.
        if self.locked.exists() {
            let _ = Command::new("icacls").args([&plain(&self.locked), "/remove:d", "*S-1-1-0"]).output();
        }
        let _ = fs::remove_dir(&self.circle);
        let read_only = self.root.join("read only.txt");
        if let Ok(found) = fs::metadata(&read_only) {
            let mut rights = found.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            rights.set_readonly(false);
            let _ = fs::set_permissions(read_only, rights);
        }
    }
}

/// Without the long form, which the programs of Windows do not know.
pub fn plain(path: &Path) -> String {
    path.to_str().unwrap().trim_start_matches(r"\\?\").to_owned()
}

fn run(program: &str, arguments: &[&str]) {
    let done = Command::new(program).args(arguments).output().unwrap();
    assert!(done.status.success(), "{program}: {}", String::from_utf8_lossy(&done.stderr));
}
