//! How long very large projects take. Run it with `cargo test --release -p plugin-git -- --ignored --nocapture`.

use std::{fs, time::Instant};

use plugin_api::git::{Part, Question};

use crate::project::Project;

/// 500 folders with ten folders of a hundred files each.
#[test]
#[ignore = "makes 500,000 files, which takes minutes"]
fn speed_of_500_000_files() {
    let Some(project) = Project::new(&[]) else { return };
    let threads: Vec<_> = (0..500)
        .map(|folder| project.0.join(format!("folder {folder}")))
        .collect::<Vec<_>>()
        .chunks(50)
        .map(|folders| {
            let folders = folders.to_vec();
            std::thread::spawn(move || {
                for folder in folders {
                    for inside in 0..10 {
                        let folder = folder.join(format!("{inside}"));
                        fs::create_dir_all(&folder).unwrap();
                        (0..100).for_each(|file| fs::write(folder.join(format!("{file}.txt")), "x").unwrap());
                    }
                }
            })
        })
        .collect();
    threads.into_iter().for_each(|thread| thread.join().unwrap());
    project.commit();
    project.write("folder 250/5/50.txt", "changed");
    for round in ["first", "second"] {
        for folder in ["", "folder 250/5"] {
            let started = Instant::now();
            let states = std::cell::RefCell::new(Vec::new());
            let send = |part| {
                match part {
                    Part::FilesDone => println!("{round} time, {folder:?}: files after {:?}", started.elapsed()),
                    Part::States(more) => states.borrow_mut().extend(more),
                    _ => {}
                }
                true
            };
            plugin_git::answer(Question::Status { folder: project.0.join(folder) }, &send, &|| false).unwrap();
            println!("{round} time, {folder:?}: everything after {:?}", started.elapsed());
            assert_eq!(states.into_inner().len(), 1);
        }
    }
}

/// Without the files themselves, so this takes only seconds. It shows what the first look costs.
#[test]
#[ignore = "only says how long it takes"]
fn speed_of_reading_the_list_of_500_000_files() {
    let Some(project) = Project::new(&[]) else { return };
    let entry =
        |at: usize| format!("100644 {:040x} 0\tfolder {:03}/{}/{}.txt\n", 1, at / 1000, at / 100 % 10, at % 100);
    project.write("list", &(0..500_000).map(entry).collect::<String>());
    project.git_from("list", &["update-index", "--index-info"]);
    for round in ["first", "second"] {
        let started = Instant::now();
        project.status("");
        println!("{round} time: everything after {:?}", started.elapsed());
    }
}
