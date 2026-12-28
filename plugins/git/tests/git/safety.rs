//! Repositories that were made to do harm, or that are broken.

use std::fs;

use plugin_api::git::{NO_REPOSITORY, Question, State};

use crate::project::{Project, status};

#[test]
fn nothing_in_a_repository_is_ever_run() {
    let Some(project) = Project::new(&[]) else { return };
    project.write("a.txt", "x");
    project.write("b.txt", "x");
    project.commit();
    let mark = project.0.join("it ran");
    let run = format!("cmd /c echo x> \"{}\"", mark.display()).replace('\\', "\\\\").replace('"', "\\\"");
    let settings = format!(
        "\n[core]\n fsmonitor = \"{run}\"\n pager = \"{run}\"\n editor = \"{run}\"\n sshCommand = \"{run}\"\n \
         hooksPath = hooks\n[filter \"x\"]\n clean = \"{run}\"\n smudge = \"{run}\"\n process = \"{run}\"\n \
         required = true\n[diff \"x\"]\n command = \"{run}\"\n textconv = \"{run}\"\n[alias]\n status = \"!{run}\"\n"
    );
    let own = project.0.join(".git/config");
    fs::write(&own, fs::read_to_string(&own).unwrap() + &settings).unwrap();
    project.write(".gitattributes", "* filter=x diff=x\n");
    project.write("hooks/post-index-change", "#!/bin/sh\ntouch 'it ran'\n");
    project.write("a.txt", "changed");
    // The same contents with a new date, so that it must be read.
    project.write("b.txt", "x");
    let states = project.status("").states;
    assert_eq!(states.get("a.txt"), Some(&State::Changed));
    assert_eq!(states.get("b.txt"), None);
    assert!(!mark.exists(), "a program ran");
}

#[test]
fn a_list_of_files_elsewhere_is_not_followed() {
    let project = Project::folder();
    for target in ["//192.0.2.1/share/x", r"\\192.0.2.1\share\x", "Z:/no/such/place", "../nothing here"] {
        project.write(".git", &format!("gitdir: {target}\n"));
        // A server that does not answer would take many seconds.
        let started = std::time::Instant::now();
        assert_eq!(status(&project.0).err(), Some(NO_REPOSITORY));
        assert!(started.elapsed().as_secs() < 2);
    }
}

#[test]
fn no_repository_and_its_own_folder() {
    let folder = Project::folder();
    assert_eq!(status(&folder.0).err(), Some(NO_REPOSITORY));
    let Some(project) = Project::new(&[]) else { return };
    assert_eq!(status(&project.0.join(".git/objects")).err(), Some(NO_REPOSITORY));
    assert_eq!(status(&project.0.join("no such folder")).err(), Some("not_found"));
}

#[test]
fn damaged_files_give_a_reason() {
    let Some(project) = Project::new(&[]) else { return };
    project.write("a.txt", "x");
    project.write("sub/b.txt", "x");
    project.commit();
    let own = |name: &str| project.0.join(".git").join(name);
    let index = fs::read(own("index")).unwrap();
    fs::write(own("index"), &index[..index.len() / 2]).unwrap();
    assert_eq!(status(&project.0).err(), Some("damaged_repository"));
    fs::write(own("index"), &index).unwrap();

    for head in ["", "rubbish", "ref: ../../secret", "ref: refs/heads/../../x", "ref: refs/heads/C:/x"] {
        fs::write(own("HEAD"), head).unwrap();
        assert_eq!(status(&project.0).err(), Some("damaged_repository"), "{head:?}");
    }
    fs::write(own("HEAD"), "ref: refs/heads/main").unwrap();
    // Without the store, files can still be compared.
    fs::rename(own("objects"), own("lost")).unwrap();
    project.write("a.txt", "changed");
    assert_eq!(status(&project.0).unwrap().states["a.txt"], State::Changed);
    fs::rename(own("lost"), own("objects")).unwrap();
}

#[test]
fn a_question_can_be_stopped() {
    let Some(project) = Project::new(&[]) else { return };
    project.write("a.txt", "x");
    let question = Question::Status { folder: project.0.clone() };
    assert_eq!(plugin_git::answer(question, &|_| false, &|| true), Err("stopped"));
}

#[test]
fn ignored_paths_for_the_search() {
    let Some(project) = Project::new(&[]) else { return };
    project.write(".gitignore", "*.log\n/out/\n");
    for path in ["a.txt", "a.log", "forced.log", "out/x.txt", "out/deep/y.txt"] {
        project.write(path, "x");
    }
    project.git(&["add", "-f", "a.txt", "forced.log"]);
    let paths = ["a.txt", "a.log", "forced.log", "out", "out/x.txt", "out/deep/y.txt", "gone/a.log"];
    let mut paths: Vec<_> = paths.iter().map(|path| project.0.join(path)).collect();
    paths.push(r"C:\".into());
    let answer = plugin_git::answer(Question::Ignored { paths }, &|_| true, &|| false).unwrap();
    let expected = vec![false, true, false, true, true, true, false, false];
    assert_eq!(answer, plugin_api::git::Answer::Ignored(expected));
}
