//! A folder with files for one test, and an engine that works on it.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Once,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::Duration,
};

use backend_engine::{
    Engine,
    operations::{Event, Failure, Question, Reply, Summary, Task},
};
use backend_system::operations::list_recycle_bin;
use plugin_api::archives::{Format, How, Level};

pub struct Place {
    pub root: PathBuf,
    pub engine: Option<Engine>,
}

pub struct Ran {
    pub summary: Summary,
    pub failures: Vec<Failure>,
    pub questions: Vec<Question>,
}

impl Place {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        static PROGRAM: Once = Once::new();
        // The app looks for its plugins beside itself.
        PROGRAM.call_once(|| {
            let beside = std::env::current_exe().unwrap().with_file_name("foldlark-archives.exe");
            fs::copy(env!("CARGO_BIN_EXE_foldlark-archives"), beside).unwrap();
        });
        let name = format!("foldlark-in-app-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(name);
        fs::create_dir(&root).unwrap();
        // The temporary folder may be written in the short form.
        let long = fs::canonicalize(&root).unwrap();
        let root = PathBuf::from(long.to_str().unwrap().trim_start_matches(r"\\?\"));
        Self { engine: Some(Engine::new(&root.join("data"))), root }
    }

    pub fn engine(&self) -> &Engine {
        self.engine.as_ref().unwrap()
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name.replace('/', "\\"))
    }

    pub fn file(&self, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        fs::create_dir_all(self.path(name)).unwrap();
        self.path(name)
    }

    /// Every file below `name` with its text, and every folder, sorted.
    pub fn tree(&self, name: &str) -> Vec<String> {
        let (mut all, root) = (Vec::new(), self.path(name));
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                let short = path.strip_prefix(&root).unwrap().to_str().unwrap().replace('\\', "/");
                if path.is_dir() {
                    all.push(short + "/");
                    folders.push(path);
                } else {
                    all.push(format!(
                        "{short}={}",
                        String::from_utf8_lossy(&fs::read(&path).unwrap_or(b"busy".into()))
                    ));
                }
            }
        }
        all.sort();
        all
    }

    pub fn run(&self, task: Task) -> Ran {
        self.run_with(task, |question| panic!("nobody expected {question:?}"))
    }

    pub fn run_with(&self, task: Task, answer: impl FnMut(&Question) -> Reply) -> Ran {
        let ran = self.wait(task, answer);
        assert_eq!(ran.summary.problem, None);
        ran
    }

    /// For work that never begins. Why, and what each item had to do with it.
    pub fn refused(&self, task: Task) -> (Option<&'static str>, Vec<&'static str>) {
        let ran = self.wait(task, |question| panic!("nobody expected {question:?}"));
        assert_eq!(ran.summary.done, 0);
        (ran.summary.problem, ran.failures.iter().map(|failure| failure.code).collect())
    }

    fn wait(&self, task: Task, mut answer: impl FnMut(&Question) -> Reply) -> Ran {
        let job = self.engine().operations.start(task).unwrap();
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
        self.has_no_leftovers();
        ran
    }

    /// Like [`Self::run`], when nothing may fail either.
    pub fn done(&self, task: Task) -> Summary {
        let ran = self.run(task);
        assert_eq!(ran.failures, []);
        ran.summary
    }

    /// Packs what is in the folder `name`.
    pub fn pack(&self, name: &str, to: &str, format: Format) -> PathBuf {
        let items = fs::read_dir(self.path(name)).unwrap().map(|entry| entry.unwrap().path()).collect();
        let to = self.path(to);
        self.done(Task::Pack { items, to: to.clone(), how: how(format) });
        to
    }

    fn has_no_leftovers(&self) {
        let left: Vec<_> = self.tree("").into_iter().filter(|name| name.contains("~foldlark")).collect();
        assert!(left.is_empty(), "{left:?}");
    }
}

pub fn how(format: Format) -> How {
    How { format, level: Level::Normal, password: None, part_size: None }
}

/// Takes what a test put into the Recycle Bin out again. True when nothing was there any more.
fn clean_bin(root: &Path) -> bool {
    let mut ours = Vec::new();
    let listed = list_recycle_bin(&|| false, &mut |batch| {
        ours.extend(batch.into_iter().filter(|item| item.original.starts_with(root)).map(|item| item.in_bin));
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
        // The database and the plugin's log must be closed first.
        self.engine = None;
        for _ in 0..100 {
            let bin_is_clean = clean_bin(&self.root);
            if (fs::remove_dir_all(&self.root).is_ok() || !self.root.exists()) && bin_is_clean {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}
