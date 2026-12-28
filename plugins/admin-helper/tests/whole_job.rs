//! Whole jobs through a real pipe with a real second program, but without admin rights and only on files the test
//! made. This test starts itself again, and then it is the helper.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::{
    env,
    ffi::OsStr,
    fs,
    os::windows::io::AsHandle,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use backend_core::operations::{
    admin::{AdminWork, Carry, RightsNote, Seen},
    danger::ProtectedPlaces,
};
use backend_system::{
    folders::{For, Held},
    security::rights,
    shell::{ShellError, pipe::Started},
};
use plugin_admin_helper::{Places, run};
use plugin_api::{AdminHelper, PluginError, Wish, do_one_job};

const ROOT: &str = "UNDOFOLD_TEST_ROOT";
type Check = fn(&Path);
type Answer = Result<Vec<Option<String>>, PluginError>;

fn main() {
    if let (Some(pipe), Some(root)) =
        (env::args().nth(1).filter(|name| name.starts_with("undofold-")), env::var_os(ROOT))
    {
        let places = places(Path::new(&root));
        return do_one_job(&pipe, &env::current_exe().unwrap(), |work, app| run(work, app, &places)).unwrap();
    }
    let checks: [(&str, Check); 13] = [
        ("copy", copy),
        ("replace", replace),
        ("rename and move", rename_and_move),
        ("delete", delete),
        ("new", new),
        ("one changed item stops everything", changed),
        ("links are not followed", links),
        ("folders of windows are refused", folders_of_windows),
        ("nonsense is refused", nonsense),
        ("stopping", stopping),
        ("ownership goes and comes back", ownership),
        ("ownership that is refused", ownership_refused),
        ("no to windows, and programs that are no helpers", no_helper),
    ];
    for (number, (name, check)) in checks.into_iter().enumerate() {
        let root = env::temp_dir().join(format!("admin-test-{}-{number}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let root = fs::canonicalize(root).unwrap();
        // SAFETY: only this thread runs now.
        unsafe { env::set_var(ROOT, &root) };
        check(&root);
        fs::remove_dir_all(&root).unwrap();
        println!("{name} ... ok");
    }
}

fn places(root: &Path) -> Places {
    let one = |name| vec![root.join(name)];
    let protected = ProtectedPlaces { system: one("Windows"), programs: one("Programs"), user: one("Users\\ann") };
    Places { protected, notes: root.join("notes") }
}

/// The helper is this program, started like any other.
fn start(program: &Path, pipe: &OsStr) -> Result<Started, ShellError> {
    let child = Command::new(program).arg(pipe).stdout(Stdio::null()).spawn()?;
    Ok(child.as_handle().try_clone_to_owned()?.into())
}

fn ask(work: AdminWork) -> Answer {
    AdminHelper::without_rights(env::current_exe().unwrap(), start).run(work, &mut |_| Wish::GoOn)
}

fn fine(work: AdminWork) {
    let answer = ask(work).unwrap();
    assert!(answer.iter().all(Option::is_none), "{answer:?}");
}

fn refused(work: AdminWork, code: &str) {
    assert_eq!(ask(work), Err(PluginError::Failed(code.into())));
}

fn seen(path: &Path) -> Seen {
    Held::look(path, true, &|| false).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn into(path: &Path) -> Seen {
    Held::look(path, false, &|| false).unwrap()
}

fn carry(from: &Path, to: &Path) -> Carry {
    let name = to.file_name().unwrap().to_str().unwrap().to_owned();
    let replaces = to.is_file().then(|| seen(to));
    Carry { from: seen(from), into: into(to.parent().unwrap()), name, replaces }
}

/// A folder with a file and a deeper file.
fn tree(root: &Path, name: &str) -> PathBuf {
    let tree = root.join(name);
    fs::create_dir_all(tree.join("deep")).unwrap();
    fs::write(tree.join("one"), "one").unwrap();
    fs::write(tree.join("deep\\two"), vec![7; 3_000_000]).unwrap();
    tree
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(folder).unwrap().map(|item| item.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn copy(root: &Path) {
    let tree = tree(root, "tree");
    fs::write(root.join("file:mark"), "from the internet").unwrap();
    fs::write(root.join("file"), "text").unwrap();
    fs::create_dir(root.join("to")).unwrap();
    let to = root.join("to");
    fine(AdminWork::Copy(vec![carry(&root.join("file"), &to.join("new")), carry(&tree, &to.join("tree"))]));
    assert_eq!(fs::read_to_string(to.join("new")).unwrap(), "text");
    assert_eq!(fs::read_to_string(to.join("new:mark")).unwrap(), "from the internet");
    assert_eq!(fs::read(to.join("tree\\deep\\two")).unwrap().len(), 3_000_000);
    let date = |path: PathBuf| fs::metadata(path).unwrap().modified().unwrap();
    assert_eq!(date(to.join("new")), date(root.join("file")));
    assert_eq!(names(&to), ["new", "tree"]);
    refused(AdminWork::Copy(vec![carry(&tree, &tree.join("deep\\again"))]), "into_itself");
    let taken = Carry { replaces: None, ..carry(&root.join("file"), &to.join("new")) };
    refused(AdminWork::Copy(vec![taken]), "already_exists");
}

fn replace(root: &Path) {
    let (new, old) = (root.join("new"), root.join("to\\old"));
    fs::create_dir(root.join("to")).unwrap();
    fs::write(&new, "new").unwrap();
    fs::write(&old, "old").unwrap();
    let mut only_reading = fs::metadata(&old).unwrap().permissions();
    only_reading.set_readonly(true);
    fs::set_permissions(&old, only_reading).unwrap();
    fine(AdminWork::Copy(vec![carry(&new, &old)]));
    assert_eq!(fs::read_to_string(&old).unwrap(), "new");
    assert_eq!(names(&root.join("to")), ["old"]);
    // The user agreed to lose that file, and not the one that is there now.
    let work = AdminWork::Move(vec![carry(&new, &old)]);
    fs::write(&old, "newer work").unwrap();
    refused(work, "changed");
    assert_eq!(fs::read_to_string(&old).unwrap(), "newer work");

    // A program that runs cannot go. Then everything stays as it was.
    let program = root.join("to\\program.exe");
    fs::copy(r"C:\Windows\System32\cmd.exe", &program).unwrap();
    let mut running = Command::new(&program).arg("/k").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let size = fs::metadata(&program).unwrap().len();
    for work in [AdminWork::Copy, AdminWork::Move] {
        let answer = ask(work(vec![carry(&new, &program)])).unwrap();
        assert!(answer[0].is_some());
        assert_eq!((names(&root.join("to")).len(), fs::metadata(&program).unwrap().len()), (2, size));
        assert_eq!(fs::read_to_string(&new).unwrap(), "new");
    }
    running.kill().unwrap();
    running.wait().unwrap();
}

fn rename_and_move(root: &Path) {
    let first = tree(root, "tree");
    fs::create_dir(root.join("to")).unwrap();
    fine(AdminWork::Move(vec![carry(&first, &root.join("TREE"))]));
    assert_eq!(names(root), ["TREE", "to"]);
    fine(AdminWork::Move(vec![carry(&first, &root.join("other"))]));
    fine(AdminWork::Move(vec![carry(&root.join("other"), &root.join("to\\moved"))]));
    assert_eq!(names(root), ["to"]);
    assert_eq!(names(&root.join("to\\moved")), ["deep", "one"]);
}

fn delete(root: &Path) {
    let (tree, file) = (tree(root, "tree"), root.join("file"));
    fs::write(&file, "").unwrap();
    let held = fs::File::open(tree.join("one")).unwrap();
    fine(AdminWork::Delete(vec![seen(&file)]));
    fine(AdminWork::Delete(vec![seen(&tree)]));
    drop(held);
    assert!(names(root).is_empty());
}

fn new(root: &Path) {
    let make = |name: &str, is_folder| AdminWork::New { into: into(root), name: name.into(), is_folder };
    fine(make("file.txt", false));
    fine(make("folder", true));
    assert_eq!(names(root), ["file.txt", "folder"]);
    assert_eq!(fs::read(root.join("file.txt")).unwrap(), b"");
    refused(make("folder", true), "already_exists");
    refused(make("..\\outside", false), "forbidden_character");
    refused(make("file.txt:hidden", false), "forbidden_character");
    refused(make("CON", false), "reserved_name");
}

fn changed(root: &Path) {
    let (first, second) = (tree(root, "first"), tree(root, "second"));
    let work = AdminWork::Delete(vec![seen(&first), seen(&second)]);
    fs::write(second.join("deep\\late"), "").unwrap();
    refused(work, "changed");
    assert_eq!(names(root), ["first", "second"]);
    // The same name and content, but another file.
    let work = AdminWork::Delete(vec![seen(&first.join("one"))]);
    fs::rename(first.join("one"), root.join("aside")).unwrap();
    fs::copy(root.join("aside"), first.join("one")).unwrap();
    refused(work, "changed");
    let work = AdminWork::Delete(vec![seen(&root.join("aside"))]);
    fs::remove_file(root.join("aside")).unwrap();
    refused(work, "changed");
}

/// Every user may make this kind of link to a folder.
fn junction(link: &Path, to: &Path) {
    let plain = |path: &Path| path.to_str().unwrap().trim_start_matches(r"\\?\").to_owned();
    let made = Command::new("cmd").args(["/c", "mklink", "/J", &plain(link), &plain(to)]).output().unwrap();
    assert!(made.status.success());
}

fn links(root: &Path) {
    let (tree, valuable) = (tree(root, "tree"), tree(root, "valuable"));
    fs::create_dir(root.join("to")).unwrap();
    // The folder is swapped for a link to another one while Windows asks the user.
    let work = AdminWork::Delete(vec![seen(&tree.join("one"))]);
    fs::rename(&tree, root.join("aside")).unwrap();
    junction(&tree, &valuable);
    refused(work, "changed");
    refused(AdminWork::Copy(vec![carry(&tree, &root.join("to\\x"))]), "has_links");
    junction(&root.join("aside\\link"), &valuable);
    refused(AdminWork::Copy(vec![carry(&root.join("aside"), &root.join("to\\x"))]), "has_links");
    // Deleting takes the link, and not what is behind it.
    fine(AdminWork::Delete(vec![seen(&root.join("aside")), seen(&tree)]));
    assert_eq!(names(&valuable), ["deep", "one"]);
    assert_eq!(names(root), ["to", "valuable"]);
}

fn folders_of_windows(root: &Path) {
    for name in ["Windows", "Programs", "Users\\ann"] {
        tree(root, name);
        refused(AdminWork::Delete(vec![seen(&root.join(name))]), "windows_folder");
        refused(AdminWork::Move(vec![carry(&root.join(name), &root.join("x"))]), "windows_folder");
        refused(AdminWork::TakeOwnership(seen(&root.join(name))), "windows_folder");
    }
    refused(AdminWork::Delete(vec![seen(&root.join("Users"))]), "windows_folder");
    refused(AdminWork::TakeOwnership(seen(&root.join("Windows\\deep"))), "windows_folder");
    refused(AdminWork::TakeOwnership(seen(root)), "windows_folder");
    assert!(!root.join("notes").exists());
}

fn nonsense(root: &Path) {
    fs::write(root.join("file"), "").unwrap();
    let with = |path: &str| Seen { path: path.into(), ..seen(&root.join("file")) };
    refused(AdminWork::Delete(vec![with(r"\\server\share\file")]), "not_local");
    refused(AdminWork::Delete(vec![with(r"\\.\PhysicalDrive0")]), "not_local");
    refused(AdminWork::Delete(vec![with("file")]), "bad_name");
    refused(AdminWork::Delete(vec![with(root.to_str().unwrap())]), "changed");
    refused(AdminWork::Delete(vec![with("x"); 10_001]), "too_many");
    refused(AdminWork::GiveBack(7), "not_found");
}

fn stopping(root: &Path) {
    fs::create_dir(root.join("to")).unwrap();
    // Long enough that it is asked at least once whether to go on.
    fs::File::create(root.join("large")).unwrap().set_len(4 << 30).unwrap();
    let work = AdminWork::Copy(vec![carry(&root.join("large"), &root.join("to\\copy"))]);
    let (mut asked, mut rested) = (0, Vec::new());
    let answer = AdminHelper::without_rights(env::current_exe().unwrap(), start).run(work, &mut |progress| {
        asked += 1;
        if rested.len() < 3 {
            rested.push(progress);
            return Wish::Rest;
        }
        if progress.bytes == 0 { Wish::GoOn } else { Wish::Stop }
    });
    assert!(rested.iter().all(|progress| *progress == rested[0]), "it must stand still: {rested:?}");
    assert_eq!(answer, Ok(vec![Some("cancelled".into())]));
    assert!(asked > 0 && names(&root.join("to")).is_empty());
}

fn all_rights(folder: &Path) -> Vec<String> {
    ["", "one", "deep", "deep\\two"]
        .map(|name| rights(&Held::open(&folder.join(name), For::Rights).unwrap()).unwrap())
        .into()
}

fn ownership(root: &Path) {
    let folder = tree(root, "folder");
    let before = all_rights(&folder);
    fine(AdminWork::TakeOwnership(seen(&folder)));
    let after = all_rights(&folder);
    assert!(before.iter().zip(&after).all(|(before, after)| before != after));
    let note: RightsNote = serde_json::from_slice(&fs::read(root.join("notes\\1.json")).unwrap()).unwrap();
    assert_eq!((note.path.as_path(), note.items.len()), (folder.as_path(), 4));
    // Only somebody with admin rights can look in there, and may also change the note.
    let is_admin = fs::read_dir(r"C:\Windows\System32\config").is_ok();
    assert!(is_admin || fs::write(root.join("notes\\1.json"), "{}").is_err(), "the user must not change the note");

    // A file that came later keeps its rights, and one that was replaced too.
    fs::rename(folder.join("one"), root.join("aside")).unwrap();
    fs::write(folder.join("one"), "another one").unwrap();
    let other = all_rights(&folder)[1].clone();
    fine(AdminWork::GiveBack(1));
    let now = all_rights(&folder);
    assert_eq!((&now[0], &now[1], &now[2], &now[3]), (&before[0], &other, &before[2], &before[3]));
    assert!(names(&root.join("notes")).is_empty());
}

fn ownership_refused(root: &Path) {
    let folder = tree(root, "folder");
    let before = all_rights(&folder);
    fs::hard_link(folder.join("one"), root.join("the same file")).unwrap();
    refused(AdminWork::TakeOwnership(seen(&folder)), "has_other_names");
    fs::remove_file(root.join("the same file")).unwrap();
    assert_eq!(all_rights(&folder), before);

    fs::create_dir_all(root.join("notes")).unwrap();
    let note = |user: &str, id| RightsNote {
        path: folder.clone(),
        user: user.into(),
        when: std::time::SystemTime::now(),
        rights: vec!["O:SYD:".into()],
        items: vec![backend_core::operations::admin::NotedItem { below: vec![], id, rights: 0 }],
    };
    let write = |note| fs::write(root.join("notes\\1.json"), serde_json::to_vec(&note).unwrap()).unwrap();
    write(note("S-1-5-21-1-2-3-1001", seen(&folder).id));
    refused(AdminWork::GiveBack(1), "access_denied");
    let me = rights(&Held::open(&folder, For::Rights).unwrap()).unwrap();
    let me = me.strip_prefix("O:").unwrap().split_once("D:").unwrap().0.to_owned();
    write(note(&me, [1, 2, 3]));
    // Some users are written with letters by Windows, and then this is somebody else's note.
    assert!(
        matches!(ask(AdminWork::GiveBack(1)), Err(PluginError::Failed(code)) if code == "changed" || code == "access_denied")
    );
    assert_eq!(all_rights(&folder), before);
}

fn no_helper(root: &Path) {
    fs::write(root.join("file"), "").unwrap();
    let work = || AdminWork::Delete(vec![seen(&root.join("file"))]);
    let me = env::current_exe().unwrap();
    let no = AdminHelper::without_rights(me.clone(), |_, _| Err(ShellError::Cancelled));
    assert_eq!(no.run(work(), &mut |_| Wish::GoOn), Err(PluginError::Stopped));
    let whoami = |_: &Path, _: &OsStr| start(Path::new(r"C:\Windows\System32\whoami.exe"), OsStr::new("/?"));
    let other = AdminHelper::without_rights(me.clone(), whoami);
    assert_eq!(other.run(work(), &mut |_| Wish::GoOn), Err(PluginError::Broken));
    let missing = AdminHelper::without_rights(root.join("none.exe"), start);
    assert_eq!((missing.is_there(), missing.run(work(), &mut |_| Wish::GoOn)), (false, Err(PluginError::Missing)));
    // The app is gone before it said anything.
    assert!(do_one_job("undofold-admin-0123456789abcdef0123456789abcdef", &me, |_, _| panic!("no job")).is_err());
    assert!(root.join("file").exists());
}
