//! What the tests share: a fresh temporary folder with real files in it.

use std::{
    fs,
    sync::atomic::{AtomicU32, Ordering},
};

use backend_core::operations::conflicts::Answer;
use backend_system::operations::{BinItem, list_recycle_bin};

use super::*;

/// A folder of its own for one test, with the app's data beside the files. It is removed at the end.
pub struct Place {
    pub root: PathBuf,
    pub operations: Operations,
    uses_bin: bool,
}

/// How one task went.
pub struct Ran {
    pub summary: Summary,
    pub failures: Vec<Failure>,
    pub questions: Vec<Question>,
}

impl Place {
    /// Works as on a USB drive, where deletes and replaces are for good.
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("explorer-engine-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(name);
        fs::create_dir(&root).unwrap();
        // The temporary folder may be written in the short 8.3 form.
        let long = fs::canonicalize(&root).unwrap();
        let root = PathBuf::from(long.to_str().unwrap().trim_start_matches(r"\\?\"));
        Self { operations: operations_in(&root, false), root, uses_bin: false }
    }

    /// Uses the real Recycle Bin. What these tests leave there is removed at the end, and nothing else.
    pub fn with_bin() -> Self {
        let mut place = Self::new();
        place.uses_bin = true;
        place.operations = operations_in(&place.root, true);
        place
    }

    /// Like closing the app and starting it again.
    pub fn restart(&mut self) {
        self.operations = operations_in(&self.root, self.uses_bin);
        wait_for_end(&self.path("data"));
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name.replace('/', "\\"))
    }

    pub fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        fs::create_dir_all(self.path(name)).unwrap();
        self.path(name)
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap_or_else(|_| "nothing".into())
    }

    /// Every file below `name` with its text, and every folder, sorted.
    pub fn tree(&self, name: &str) -> Vec<String> {
        let mut all = Vec::new();
        let mut folders = vec![self.path(name)];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                let short = path.strip_prefix(self.path(name)).unwrap().to_str().unwrap().replace('\\', "/");
                if path.is_dir() {
                    all.push(format!("{short}/"));
                    folders.push(path);
                } else {
                    all.push(format!("{short}={}", fs::read_to_string(&path).unwrap()));
                }
            }
        }
        all.sort();
        all
    }

    pub fn run(&self, task: Task) -> Ran {
        self.run_with(task, |question| panic!("nobody expected {question:?}"))
    }

    pub fn run_with(&self, task: Task, mut answer: impl FnMut(&Question) -> Reply) -> Ran {
        let job = self.operations.start(task).unwrap();
        let mut ran = Ran { summary: Summary::default(), failures: Vec::new(), questions: Vec::new() };
        while let Some(event) = job.next_blocking() {
            match event {
                Event::Ask(question) => {
                    job.reply(answer(&question));
                    ran.questions.push(question);
                }
                Event::Failed(failures) => ran.failures.extend(failures),
                Event::Finished(summary) => ran.summary = summary,
                Event::Waiting | Event::Progress(_) => {}
            }
        }
        assert_eq!(ran.summary.failed, ran.failures.len());
        ran
    }

    pub fn history(&self) -> History {
        self.operations.history(50).unwrap().next_blocking().unwrap().unwrap()
    }
}

/// Removes what the test with this folder left in the Recycle Bin. True when nothing was there any more.
fn clean_bin(root: &Path) -> bool {
    let mut ours = Vec::new();
    let is_ours = |item: &BinItem| item.original.starts_with(root);
    let listed = list_recycle_bin(&|| false, &mut |batch| {
        ours.extend(batch.into_iter().filter(is_ours).map(|item| item.in_bin));
    });
    for in_bin in &ours {
        let _ = if in_bin.is_dir() { fs::remove_dir_all(in_bin) } else { fs::remove_file(in_bin) };
        // Without its note Windows forgets the item, so the note goes last.
        if !in_bin.exists() {
            let name = in_bin.file_name().unwrap().to_str().unwrap();
            let _ = fs::remove_file(in_bin.with_file_name(name.replacen("$R", "$I", 1)));
        }
    }
    listed.is_ok() && ours.is_empty()
}

impl Drop for Place {
    fn drop(&mut self) {
        // The database must be closed first, and a job that just ended may hold it a moment longer.
        self.operations = operations_in(Path::new(""), false);
        // Other programs, such as a virus scanner, may look at the files right now.
        for _ in 0..100 {
            // Undo uses the bin even in a place that works as if it had none.
            let bin_is_clean = clean_bin(&self.root);
            if (fs::remove_dir_all(&self.root).is_ok() || !self.root.exists()) && bin_is_clean {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Waits until no copy of the app uses `data`. A job that just ended may hold it a moment longer.
pub fn wait_for_end(data: &Path) {
    // The gate stays.
    while fs::read_dir(data.join("running")).is_ok_and(|files| files.count() > 1) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn operations_in(root: &Path, bin: bool) -> Operations {
    let shared = Shared::new(&root.join("data"));
    let mut operations = Operations::new(&shared, &Archives::new(&shared));
    if !bin {
        operations.has_bin = |_| false;
    }
    operations
}

pub fn all(answer: Answer) -> impl FnMut(&Question) -> Reply {
    move |question| match question {
        Question::Conflict { .. } => Reply::Conflict { answer, same_for_the_rest: true },
        _ => Reply::Yes,
    }
}
