//! What the app does with add-ons.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use backend_core::settings::{Trouble, Want};
use backend_engine::{
    Engine, Running,
    extensions::{Offer, Outcome, STOPPED},
    media::Preview,
};
use plugin_api::archives::{Format, How, Level};
use serde_json::{Value, json};

use crate::build;

struct Place {
    folder: PathBuf,
    /// Where the programs of the add-ons are.
    examples: PathBuf,
    engine: Engine,
}

type Check = fn(&Place);

pub fn all(folder: &Path) {
    let examples = PathBuf::from(std::env::args_os().nth(1).unwrap());
    let engine = Engine::new(&folder.join("data"));
    let place = Place { folder: folder.into(), examples, engine };
    let checks: [(&str, Check); 7] = [
        ("the example from its zip to its answers", example),
        ("a zip that is no add-on is refused", refused),
        ("a hostile one reaches nothing", reaches_nothing),
        ("three failures in a row switch it off", switches_off),
        ("what makes no sense is not shown", makes_no_sense),
        ("an update that wants more asks again", updates),
        ("removing leaves nothing", removes),
    ];
    for (name, check) in checks {
        check(&place);
        println!("{name} ... ok");
    }
}

fn one<T: Send + 'static>(job: std::io::Result<Running<T>>) -> T {
    job.unwrap().next_blocking().unwrap()
}

impl Place {
    fn file(&self, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let path = self.folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    /// The zip of an add-on.
    fn zip(&self, manifest: &str, program: &str) -> PathBuf {
        let zip = self.folder.join("add-on.zip");
        let _ = fs::remove_file(&zip);
        let manifest = self.file("made/addon.json", manifest);
        let how = How { format: Format::Zip, level: Level::Fast, password: None, part_size: None };
        build::pack(&[(&manifest, "addon.json"), (&self.examples.join(program), program)], &zip, how).answer.unwrap();
        zip
    }

    fn look_into(&self, zip: &Path) -> Result<Offer, &'static str> {
        one(self.engine.extensions.look_into(zip.into()))
    }

    fn install(&self, manifest: &Value) {
        let offer = self.look_into(&self.zip(&manifest.to_string(), "hostile.exe")).unwrap();
        assert_eq!(one(self.engine.extensions.install(offer)), Ok(()));
    }

    fn run(&self, id: &str, action: &str, items: &[&PathBuf]) -> Result<Outcome, &'static str> {
        let items = items.iter().map(|item| (*item).clone()).collect();
        one(self.engine.extensions.run(id.into(), action.into(), items))
    }

    fn column(&self, id: &str, column: &str, files: &[&PathBuf]) -> Result<Vec<Option<String>>, &'static str> {
        let files = files.iter().map(|file| (*file).clone()).collect();
        one(self.engine.extensions.column(id.into(), column.into(), files))
    }

    fn preview(&self, file: &Path) -> Preview {
        one(self.engine.media.preview(file.into(), 200, 80))
    }

    fn trouble(&self) -> Option<Trouble> {
        self.engine.settings.read(|settings| {
            let extension = settings.extensions.iter().find(|one| one.manifest.id == "test.hostile").unwrap();
            assert_eq!(extension.is_off, extension.trouble.is_some());
            extension.trouble
        })
    }

    fn installed(&self) -> Vec<String> {
        let all = build::all(&self.folder.join("data").join("addons"));
        all.into_keys().filter(|name| !name.starts_with("work/") && !name.ends_with('/')).collect()
    }
}

fn hostile(version: &str, wants: &[&str]) -> Value {
    let named = |id: &str| json!({"id": id, "name": id});
    let actions = ["tricks", "save", "twice", "fails", "parts", "memory"].map(named);
    json!({
        "interface": 1, "id": "test.hostile", "name": "Hostile", "version": version, "program": "hostile.exe",
        "wants": wants, "actions": actions, "columns": [named("good")],
        "viewers": if wants.contains(&"read") { json!([{"id": "bad", "endings": ["bad"]}]) } else { json!([]) },
    })
}

fn example(place: &Place) {
    let offer = place.look_into(&place.zip(include_str!("../../addon.json"), "line-count.exe")).unwrap();
    assert_eq!(offer.new_wants(), [Want::Names, Want::Read, Want::Write]);
    assert!(offer.must_ask() && offer.old.is_none());
    // Before the yes there is nothing.
    assert!(place.installed().is_empty());
    assert_eq!(place.run("example.line-count", "count", &[]), Err("addon_off"));
    assert_eq!(one(place.engine.extensions.install(offer)), Ok(()));
    assert_eq!(place.installed(), ["example.line-count/1.0.0/addon.json", "example.line-count/1.0.0/line-count.exe"]);

    let (a, b) = (place.file("files/a.txt", "1\n2\n3"), place.file("files/b.txt", ""));
    let id = "example.line-count";
    let told = place.run(id, "count", &[&a, &b]).unwrap();
    assert_eq!(told, Outcome { tell: Some("3 lines in 2 files.".into()), files: Vec::new() });
    // One that is gone has an empty cell, and the others stay in their rows.
    let gone = place.folder.join("files/gone.txt");
    assert_eq!(place.column(id, "lines", &[&a, &gone, &b]).unwrap(), [Some("3".into()), None, Some("0".into())]);
    assert_eq!(place.run(id, "count", &[&a, &gone]), Err("not_found"));

    let saved = place.run(id, "list", &[&a]).unwrap().files;
    assert_eq!(fs::read_to_string(&saved[0]).unwrap(), "a.txt\t3\r\n");
    assert!(saved[0].ends_with("Lines.tsv") && saved[0].starts_with(place.folder.join("data")));
    let mut mark = saved[0].clone().into_os_string();
    mark.push(":Zone.Identifier");
    assert!(fs::read_to_string(mark).unwrap().contains("ZoneId=3"));

    let ini = place.file("files/some.ini", "; comment\n[One]\na = 1\nb=2");
    let Preview::Table(table) = place.preview(&ini) else { panic!("no table") };
    assert_eq!(table.rows, [["Section", "Name", "Value"], ["One", "a", "1"], ["One", "b", "2"]]);
    // The file is not kept open.
    fs::remove_file(ini).unwrap();
}

fn refused(place: &Place) {
    let manifest = hostile("1", &["names"]).to_string();
    let zip = |entries: &[(&str, &str, Option<u32>)]| {
        let entries: Vec<_> = entries.iter().map(|(name, content, says)| (name.as_bytes(), *content, *says)).collect();
        place.look_into(&place.file("bad.zip", build::zip(&entries))).map(drop)
    };
    let good = ("addon.json", manifest.as_str(), None);
    let program = ("hostile.exe", "MZ", None);
    assert_eq!(zip(&[good, program]), Ok(()));
    assert_eq!(zip(&[program]), Err("addon_none"));
    assert_eq!(zip(&[good]), Err("addon_no_program"));
    assert_eq!(zip(&[good, ("hostile.exe", "echo", None)]), Err("addon_no_program"));
    assert_eq!(zip(&[("addon.json", "{", None), program]), Err("addon_unreadable"));
    let newer = manifest.replacen("\"interface\":1", "\"interface\":2", 1);
    assert_eq!(zip(&[("addon.json", &newer, None), program]), Err("addon_too_new"));
    for name in ["../hit.txt", "..\\hit.txt", "/hit.txt", "C:\\hit.txt", "a/../../hit.txt", "con", "a.txt:b"] {
        assert!(zip(&[good, program, (name, "x", None)]).is_err(), "{name}");
    }
    assert_eq!(zip(&[good, program, ("large", "x", Some(200 << 20))]), Err("addon_too_large"));
    let names: Vec<_> = (0..200).map(|number| number.to_string()).collect();
    let mut many = vec![good, program];
    many.extend(names.iter().map(|name| (name.as_str(), "", None)));
    assert_eq!(zip(&many), Err("addon_too_large"));
    assert!(place.look_into(&place.file("no.zip", "no zip")).is_err());
    assert_eq!(place.look_into(&place.file("a.7z", "x")).map(drop), Err("addon_none"));
    // Nothing got out, and nothing of it is left.
    assert!(!build::all(&place.folder).keys().any(|name| name.ends_with("hit.txt")));
    assert_eq!(place.installed().len(), 2);
}

fn reaches_nothing(place: &Place) {
    place.install(&hostile("1", &["names", "write"]));
    let file = place.file("files/c.bad", "secret");
    let told = place.run("test.hostile", "tricks", &[&file]).unwrap();
    assert_eq!(told.tell.as_deref(), Some("worked: []"));
    let files = place.run("test.hostile", "save", &[&file]).unwrap().files;
    let names: Vec<_> = files.iter().map(|file| file.file_name().unwrap().to_str().unwrap()).collect();
    assert_eq!(names, ["out.txt", "hit.txt", "atxt.exe", "_con"]);
    assert!(files.iter().all(|file| file.parent() == files[0].parent()));
    assert!(files[0].starts_with(place.folder.join("data").join("addons").join("work")));
    assert_eq!(place.run("test.hostile", "twice", &[&file]), Err("already_exists"));
    // Its own code never gets to the screen.
    assert_eq!(place.run("test.hostile", "fails", &[&file]), Err("addon_failed"));
}

fn switches_off(place: &Place) {
    let file = place.file("files/d.bad", "x");
    let id = "test.hostile";
    let column = |what| place.column(id, what, &[&file]);
    for (what, first, trouble) in [
        ("loop", "addon_slow", Trouble::Slow),
        ("crash", "addon_broken", Trouble::Crashed),
        ("rubbish", "addon_broken", Trouble::Crashed),
        ("parts", "addon_broken", Trouble::Crashed),
        ("count", "addon_broken", Trouble::Crashed),
    ] {
        let begun = Instant::now();
        assert_eq!(column(what), Err(first), "{what}");
        assert_eq!(column(what), Err(first), "{what}");
        // One good answer, and the count begins again.
        good(place, &file);
        assert_eq!(column(what), Err(first), "{what}");
        assert_eq!(column(what), Err(first), "{what}");
        assert_eq!(place.trouble(), None);
        assert_eq!(column(what), Err(STOPPED), "{what}");
        assert_eq!(place.trouble(), Some(trouble), "{what}");
        assert_eq!(column("good"), Err("addon_off"));
        assert!(begun.elapsed() < Duration::from_secs(20), "{what} took {:?}", begun.elapsed());
        place.engine.settings.change(|settings| settings.use_extension(id, true)).unwrap();
        good(place, &file);
    }
    // Its program ends at its own limit, and the next question starts it again.
    assert_eq!(place.run(id, "memory", &[&file]), Err("addon_broken"));
    good(place, &file);
}

/// A new start under load can take longer than a column may.
fn good(place: &Place, file: &PathBuf) {
    let answer = (0..2).map(|_| place.column("test.hostile", "good", &[file])).find(Result::is_ok);
    assert_eq!(answer, Some(Ok(vec![Some("ok".into())])));
}

fn makes_no_sense(place: &Place) {
    let file = place.file("files/e.bad", "as text");
    let cells = place.column("test.hostile", "signs", &[&file]).unwrap();
    let cell = cells[0].as_ref().unwrap();
    assert!(cell.starts_with("abcxxx") && cell.len() == 100, "{cell}");
    // Files that it may not make are not made.
    place.install(&hostile("2", &["names", "read"]));
    assert_eq!(place.run("test.hostile", "save", &[&file]), Err("addon_broken"));
    // The picture has another size than it says, so the app shows what it can itself.
    let Preview::Text(..) = place.preview(&file) else { panic!("no text") };
}

fn updates(place: &Place) {
    let look = |wants: &[&str]| place.look_into(&place.zip(&hostile("3", wants).to_string(), "hostile.exe")).unwrap();
    let more = look(&["names", "read", "write"]);
    assert!(more.must_ask());
    assert_eq!(more.new_wants(), [Want::Write]);
    drop(more);
    // Without a yes the old one stays.
    let version = |place: &Place| place.installed().iter().filter(|name| name.starts_with("test.hostile/2/")).count();
    assert_eq!(version(place), 2);
    let same = look(&["read", "names"]);
    assert!(!same.must_ask());
    assert_eq!(one(place.engine.extensions.install(same)), Ok(()));
    assert_eq!(version(place), 0);
    let file = place.file("files/f.bad", "x");
    good(place, &file);
    // More wants in its folder give it nothing. Only the user's yes does.
    let own = place.folder.join("data/addons/test.hostile/3/addon.json");
    fs::write(own, hostile("3", &["names", "read", "write"]).to_string()).unwrap();
    assert_eq!(place.run("test.hostile", "save", &[&file]), Err("addon_broken"));
    // The same version once more, while it runs.
    place.install(&hostile("3", &["names"]));
    good(place, &file);
}

fn removes(place: &Place) {
    for id in ["test.hostile", "example.line-count"] {
        assert_eq!(one(place.engine.extensions.remove(id.into())), Ok(()));
    }
    assert!(place.installed().is_empty());
    assert!(place.engine.settings.read(|settings| settings.extensions.is_empty()));
    let file = place.file("files/g.txt", "x");
    assert_eq!(place.column("test.hostile", "good", &[&file]), Err("addon_off"));
    let log = fs::read_to_string(place.folder.join("data/logs/app.log")).unwrap_or_default();
    assert!(!log.contains("hostile"));
}
