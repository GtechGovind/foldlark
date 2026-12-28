use std::{fs, path::Path, process::Command};

use super::*;

#[path = "signer.rs"]
mod signer;
use super::super::hash;
use signer::Signer;

const SETUP: &[u8] = b"a setup program";

fn key(signer: &Signer) -> UpdateKey {
    UpdateKey::read(&signer.public()).unwrap()
}

#[test]
fn a_signed_update_is_read_and_its_file_known() {
    let signer = Signer::new();
    let update = SignedUpdate::read(&signer.release("0.2.0", SETUP), &key(&signer)).unwrap();
    assert_eq!((update.version, update.bytes), (Version([0, 2, 0]), SETUP.len() as u64));
    assert_eq!(update.file(), setup_name(update.version));
    assert!(update.is_right(&mut &SETUP[..]));
    let longer = [SETUP, b"!"].concat();
    for wrong in [&SETUP[1..], &longer, b"A setup program", b""] {
        assert!(!update.is_right(&mut &wrong[..]));
    }
}

#[test]
fn nothing_but_what_the_owner_signed_counts() {
    let (signer, other) = (Signer::new(), Signer::new());
    let good = signer.release("0.2.0", SETUP);
    let (signature, signed) = good.split_once('\n').unwrap();
    let mut changed = vec![
        other.release("0.2.0", SETUP),
        good.replace("0.2.0", "0.3.0"),
        good.replace("0.2.0", "0.2.1"),
        signed.to_string(),
        format!("{signed}{good}"),
        format!("\n{signed}"),
        format!("{signature}0\n{signed}"),
        format!("{}\n{signed}", "0".repeat(128)),
        format!("{}\n{signed}", "ü".repeat(64)),
        format!("{good}\n"),
        good.trim_end().to_string(),
        String::new(),
    ];
    // Each sign of the signature matters.
    changed.extend((0..signature.len()).step_by(17).map(|at| {
        let sign = if &signature[at..=at] == "0" { "1" } else { "0" };
        format!("{}{sign}{}", &good[..at], &good[at + 1..])
    }));
    for text in changed {
        assert_eq!(SignedUpdate::read(&text, &key(&signer)), None, "{text}");
    }
}

#[test]
fn a_signed_line_without_sense_is_refused() {
    let signer = Signer::new();
    let hash = "0".repeat(64);
    for signed in [
        format!("Undofold-0.2-x64-setup.exe 5 {hash}\n"),
        format!("Undofold-0.02.0-x64-setup.exe 5 {hash}\n"),
        format!("Undofold-0.2.0-mips-setup.exe 5 {hash}\n"),
        format!(r"..\Undofold-0.2.0-x64-setup.exe 5 {hash}{}", "\n"),
        format!("Undofold-0.2.0-x64-setup.exe 5000000000 {hash}\n"),
        format!("Undofold-0.2.0-x64-setup.exe -5 {hash}\n"),
        "Undofold-0.2.0-x64-setup.exe 5 0\n".into(),
        format!("Undofold-0.2.0-x64-setup.exe 5 {hash} more\n"),
        "\n".into(),
    ] {
        assert_eq!(SignedUpdate::read(&signer.sign(&signed), &key(&signer)), None, "{signed}");
    }
}

#[test]
fn later_versions_are_greater() {
    let version = |text: &str| text.parse::<Version>();
    let ordered = ["0.1.0", "0.1.9", "0.1.10", "0.2.0", "1.0.0", "10.0.0"];
    assert!(ordered.windows(2).all(|two| version(two[0]).unwrap() < version(two[1]).unwrap()));
    for wrong in ["", "1", "1.0", "1.0.0.0", "1.0.0-beta", "v1.0.0", "1.0.-1", "+1.0.0", "1.0.4294967296"] {
        assert_eq!(version(wrong), Err(()), "{wrong}");
    }
    assert!(version(env!("CARGO_PKG_VERSION")).is_ok());
}

#[test]
fn only_a_real_key_is_a_key() {
    for text in ["", "# only words\n", "abc", &"g".repeat(128), &"a".repeat(127)] {
        assert!(UpdateKey::read(text).is_none(), "{text}");
    }
    // Digits that are no point on the curve verify nothing.
    let nonsense = UpdateKey::read(&"a".repeat(128)).unwrap();
    assert_eq!(SignedUpdate::read(&Signer::new().release("0.2.0", SETUP), &nonsense), None);
    // The file inside the app is empty until the owner has a key, or right.
    let digits = KEY_FILE.lines().any(|line| !line.is_empty() && !line.starts_with('#'));
    assert_eq!(UpdateKey::of_the_app().is_some(), digits);
}

/// The script of the owner, with a key of this test in a folder of its own.
#[test]
fn the_script_signs_what_the_app_reads() {
    let temp = Temp(std::env::temp_dir().join(format!("undofold-sign-{}", std::process::id())));
    fs::create_dir_all(&temp.0).unwrap();
    let at = |name: &str| temp.0.join(name).into_os_string();
    let kept = kept_keys();
    fs::write(at("public.txt"), "# words\n").unwrap();
    fs::write(at("Undofold-1.2.3-x64-setup.exe"), SETUP).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\installer\sign.ps1");
    let run = |more: &[&str], file: &str| {
        let made = Command::new("powershell")
            // A newer PowerShell around us would lend it modules that it cannot load.
            .env_remove("PSModulePath")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .args(more)
            .arg(at(file))
            .args(["-KeyFile".into(), at("key.txt"), "-Public".into(), at("public.txt")])
            .output()
            .unwrap();
        (made.status.success(), String::from_utf8_lossy(&made.stderr).into_owned())
    };
    let setup = "Undofold-1.2.3-x64-setup.exe";
    assert!(!run(&["-Setup"], setup).0, "without a key nothing is signed");
    assert_eq!(run(&["-NewKey", "-Backup"], "backup.txt"), (true, String::new()));
    assert!(!run(&["-NewKey", "-Backup"], "other.txt").0, "a key is never replaced");
    assert_eq!(run(&["-Setup"], setup), (true, String::new()));
    let backup = fs::read_to_string(at("backup.txt")).unwrap();
    assert!(!fs::read_to_string(at("key.txt")).unwrap().contains(&backup), "Windows locks it");
    // Another PC has only the backup.
    fs::remove_file(at("key.txt")).unwrap();
    assert_eq!(run(&["-Restore"], "backup.txt"), (true, String::new()));
    assert_eq!(run(&["-Setup"], setup), (true, String::new()));

    let key = UpdateKey::read(&fs::read_to_string(at("public.txt")).unwrap()).unwrap();
    let update = SignedUpdate::read(&fs::read_to_string(at("update-x64.txt")).unwrap(), &key).unwrap();
    assert_eq!(update.version.to_string(), "1.2.3");
    assert!(update.is_right(&mut fs::File::open(at(setup)).unwrap()));
    assert_eq!(kept_keys(), kept, "Windows keeps nothing of it");
}

struct Temp(std::path::PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// How many keys Windows keeps for the user.
fn kept_keys() -> usize {
    let folder = Path::new(&std::env::var_os("APPDATA").unwrap()).join(r"Microsoft\Crypto\Keys");
    fs::read_dir(folder).map_or(0, Iterator::count)
}
