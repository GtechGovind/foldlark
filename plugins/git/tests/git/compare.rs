//! Every kind of change, in every folder, against `git status`.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};

use plugin_api::git::State::{self, *};

use crate::project::Project;

/// What `git status` says, folded into the items directly inside `folder`.
fn expected(project: &Project, folder: &str) -> BTreeMap<String, State> {
    let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let of = |path: &str| {
        let rest = path.strip_prefix(&prefix)?.trim_end_matches('/');
        Some(rest.split('/').next()?.to_owned()).filter(|name| !name.is_empty())
    };
    let known = project.git(&["ls-files", "-z"]);
    let known: BTreeSet<&str> = known.split('\0').filter(|path| !path.is_empty()).collect();
    let is_known = |name: &str| {
        let path = format!("{prefix}{name}");
        known.contains(path.as_str()) || known.iter().any(|known| known.starts_with(&format!("{path}/")))
    };
    let flags = ["status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=all", "--ignored=matching"];
    let mut states = BTreeMap::new();
    for line in project.git(&flags).split('\0').filter(|line| line.len() > 3) {
        let (code, path) = (&line[..2], &line[3..]);
        let Some(name) = of(path) else { continue };
        let on_disk = project.0.join(folder).join(&name);
        if !on_disk.exists() {
            continue;
        }
        let state = match code {
            "!!" if on_disk.is_dir() && is_known(&name) => continue,
            "!!" => Ignored,
            "??" if on_disk.is_dir() && is_known(&name) => Changed,
            "??" => New,
            "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU" => Conflict,
            " A" => {
                if on_disk.is_dir() {
                    Changed
                } else {
                    New
                }
            }
            code if !code.ends_with(' ') => Changed,
            _ => Staged,
        };
        let now = states.entry(name).or_insert(state);
        *now = (*now).max(state);
    }
    states
}

/// Compares all folders of the project.
fn check(project: &Project, what: &str) {
    let mut folders = vec![String::new()];
    while let Some(folder) = folders.pop() {
        let ours = project.status(&folder).states;
        // Inside an ignored folder Git names only the folder.
        if ours.is_empty() || ours.values().any(|state| *state != Ignored) {
            assert_eq!(ours, expected(project, &folder), "{what}, in {folder:?}");
        }
        for entry in fs::read_dir(project.0.join(&folder)).unwrap().flatten() {
            let name = entry.file_name().into_string().unwrap();
            if entry.path().is_dir() && name != ".git" && !entry.path().join(".git").exists() {
                folders.push(if folder.is_empty() { name } else { format!("{folder}/{name}") });
            }
        }
    }
}

fn filled(options: &[&str]) -> Option<Project> {
    let project = Project::new(options)?;
    project.write(".gitignore", "*.log\n/out/\ntemp\n!keep.log\n");
    for path in ["read me.txt", "src/a.rs", "src/b.rs", "src/deep/er/c.rs", "docs/ünï.txt", "docs/x/y.txt", "lib/one"]
    {
        project.write(path, &format!("contents of {path}\nsecond line\n"));
    }
    project.commit();
    Some(project)
}

#[test]
fn every_kind_of_change() {
    let Some(project) = filled(&[]) else { return };
    check(&project, "clean");
    assert!(project.status("").states.is_empty());

    project.write("src/a.rs", "changed");
    check(&project, "changed");
    project.git(&["add", "src/a.rs"]);
    check(&project, "staged");
    assert_eq!(project.status("src").states["a.rs"], Staged);
    assert_eq!(project.status("").states["src"], Staged);
    project.write("src/a.rs", "changed again");
    check(&project, "staged and changed");

    project.write("new.txt", "x");
    project.write("fresh/deep/new.txt", "x");
    project.write("docs/x/new.txt", "x");
    fs::create_dir_all(project.0.join("empty/also empty")).unwrap();
    check(&project, "new");
    project.git(&["add", "new.txt", "fresh"]);
    check(&project, "new and staged");

    project.write("a.log", "x");
    project.write("keep.log", "x");
    project.write("out/x/y.txt", "x");
    project.write("src/out/x.txt", "x");
    project.write("docs/temp/x.txt", "x");
    project.write("only/a.log", "x");
    check(&project, "ignored");
    assert_eq!(project.status("out/x").states["y.txt"], Ignored);
    assert_eq!(project.status("").states["only"], Ignored);

    fs::remove_file(project.0.join("docs/ünï.txt")).unwrap();
    check(&project, "removed");
    assert_eq!(project.status("docs").gone, 1);
    project.git(&["rm", "-q", "-r", "lib", "--cached"]);
    check(&project, "no longer followed");
    project.git(&["rm", "-q", "docs/x/y.txt"]);
    check(&project, "removed and staged");
    assert_eq!(project.status("docs/x").gone, 1);

    project.write("later.txt", "x");
    project.git(&["add", "-N", "later.txt"]);
    check(&project, "announced");
    project.git(&["commit", "-q", "-m", "x"]);
    check(&project, "after a commit");
}

#[test]
fn an_unchanged_file_with_a_new_date_is_no_change() {
    let Some(project) = filled(&[]) else { return };
    let text = fs::read_to_string(project.0.join("src/a.rs")).unwrap();
    project.write("src/a.rs", &text);
    assert!(project.status("src").states.is_empty());
    // The same with the line ends of Windows.
    project.write("src/b.rs", &fs::read_to_string(project.0.join("src/b.rs")).unwrap().replace('\n', "\r\n"));
    assert!(project.status("src").states.is_empty());
    // As long as before and written in the same moment, but not the same.
    project.write("src/a.rs", &text.replace('s', "z"));
    assert_eq!(project.status("src").states["a.rs"], Changed);
}

#[test]
fn versions_to_join() {
    let Some(project) = filled(&[]) else { return };
    project.git(&["checkout", "-q", "-b", "other/branch"]);
    project.write("src/a.rs", "theirs");
    project.commit();
    assert_eq!(project.status("src").head.branch.as_deref(), Some("other/branch"));
    project.git(&["checkout", "-q", "main"]);
    project.write("src/a.rs", "ours");
    project.commit();
    project.git(&["merge", "-q", "other/branch"]);
    check(&project, "conflict");
    assert_eq!(project.status("").states["src"], Conflict);
}

#[test]
fn stores_of_every_kind() {
    let Some(project) = filled(&[]) else { return };
    for round in 0..12 {
        project.write("src/a.rs", &format!("{}\nround {round}", "a longer line that stays the same\n".repeat(50)));
        project.write(&format!("many/file {round}"), "x");
        project.commit();
    }
    // Everything in one file, many objects as changes to others, and the branches in one list.
    project.git(&["gc", "-q", "--aggressive"]);
    check(&project, "packed");
    project.write("many/file 3", "y");
    project.write("src/deep/new", "y");
    project.git(&["add", "-A"]);
    check(&project, "packed and staged");
    for version in ["2", "3", "4"] {
        project.git(&["update-index", "--index-version", version]);
        check(&project, "another version of the list");
    }
    // Without the notes about folders, each one is compared.
    project.git(&["read-tree", "HEAD"]);
    fs::remove_file(project.0.join(".git/index")).unwrap();
    project.git(&["-c", "core.commitGraph=false", "read-tree", "--prefix=", "HEAD"]);
    check(&project, "without notes");
}

#[test]
fn longer_names() {
    let Some(project) = filled(&["--object-format=sha256"]) else { return };
    project.write("src/a.rs", "changed");
    project.git(&["add", "src/a.rs"]);
    project.write("new.txt", "x");
    check(&project, "sha256");
}

#[test]
fn a_commit_without_a_branch_and_none_at_all() {
    let Some(project) = filled(&[]) else { return };
    let head = project.status("").head;
    let commit = project.git(&["rev-parse", "HEAD"]);
    assert_eq!(head.branch.as_deref(), Some("main"));
    assert_eq!(head.commit.as_deref(), commit.get(..7));
    project.git(&["checkout", "-q", "--detach"]);
    let head = project.status("").head;
    assert_eq!((head.branch, head.commit.as_deref()), (None, commit.get(..7)));

    let empty = Project::new(&[]).unwrap();
    empty.write("a.txt", "x");
    let status = empty.status("");
    assert_eq!((status.head.branch.as_deref(), status.head.commit), (Some("main"), None));
    assert_eq!(status.states["a.txt"], New);
    empty.git(&["add", "a.txt"]);
    assert_eq!(empty.status("").states["a.txt"], Staged);
}

#[test]
fn other_repositories_inside_and_beside() {
    let (Some(project), Some(inner)) = (filled(&[]), filled(&[])) else { return };
    let from = inner.0.to_str().unwrap().replace('\\', "/");
    project.git(&["submodule", "add", "-q", &from, "module"]);
    project.commit();
    check(&project, "with a module");
    assert_eq!(project.status("module").head.branch.as_deref(), Some("main"));
    project.write("module/read me.txt", "changed");
    assert_eq!(project.status("").states["module"], Changed);
    project.git_in("module", &["checkout", "-q", "--", "."]);
    assert!(project.status("").states.is_empty());
    project.write("module/new", "x");
    project.git_in("module", &["add", "-A"]);
    project.git_in("module", &["commit", "-q", "-m", "x"]);
    assert_eq!(project.status("").states["module"], Changed);

    // A second working folder of the same repository.
    let second = Project::folder();
    let path = second.0.join("copy");
    project.git(&["worktree", "add", "-q", "-b", "second", path.to_str().unwrap()]);
    let status = crate::project::status(&path).unwrap();
    assert_eq!(status.head.branch.as_deref(), Some("second"));
    // The module was not fetched there, which is no change.
    assert!(status.states.is_empty(), "{status:?}");
    fs::write(path.join("read me.txt"), "changed").unwrap();
    assert_eq!(crate::project::status(&path).unwrap().states["read me.txt"], Changed);
}

#[test]
fn folders_left_out_on_purpose() {
    let Some(project) = filled(&[]) else { return };
    project.git(&["sparse-checkout", "set", "--sparse-index", "docs"]);
    assert!(!project.0.join("src").exists());
    let status = project.status("");
    assert!(status.states.is_empty() && status.gone == 0, "{status:?}");
    project.write("docs/x/y.txt", "changed");
    assert_eq!(project.status("").states["docs"], Changed);
}

/// Many changes by chance. Whatever they are, Git and we must agree.
#[test]
fn whatever_happens() {
    let Some(project) = filled(&[]) else { return };
    let mut chance = 42_u32;
    let mut next = |below: u32| {
        chance = chance.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (chance >> 16) % below
    };
    let folders = ["", "src/", "src/deep/", "docs/", "fresh/", "out/", "x/temp/"];
    for round in 0..20 {
        for _ in 0..4 {
            let path = format!("{}{}", folders[next(7) as usize], ["a.rs", "b.log", "c", "keep.log"][next(4) as usize]);
            match next(6) {
                0 | 1 => project.write(&path, &format!("{}", next(3))),
                2 => _ = fs::remove_file(project.0.join(&path)),
                3 if project.0.join(&path).exists() => _ = project.git(&["add", "-f", &path]),
                4 => project
                    .write(".gitignore", ["*.log\n/out/", "temp\n", "*.log\n!keep.log\n/src/deep"][next(3) as usize]),
                _ if next(4) == 0 => {
                    project.git(&["add", "-A"]);
                    project.git(&["commit", "-q", "--allow-empty", "-m", "x"]);
                }
                _ => {}
            }
        }
        check(&project, &format!("round {round}"));
    }
}
