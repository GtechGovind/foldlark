//! Fails when a part uses another part it may not, or when a test sits between the code. The rules are in
//! `docs/architecture.md`.

use std::{collections::BTreeMap, fs, path::Path};

const OUR_PARTS: [&str; 6] =
    ["frontend", "backend-engine", "backend-core", "backend-system", "backend-index", "plugin-"];

/// What each part may use. Longer names come first, because "plugin-" matches every plugin.
const MAY_USE: [(&str, &[&str]); 7] = [
    ("frontend", &["backend-engine", "backend-core"]),
    ("backend-engine", &["backend-core", "backend-system", "backend-index", "plugin-api"]),
    ("backend-core", &[]),
    ("backend-system", &["backend-core"]),
    ("backend-index", &["backend-core", "backend-system"]),
    ("plugin-api", &["backend-core", "backend-system"]),
    ("plugin-", &["plugin-api", "backend-core", "backend-system", "backend-index"]),
];

#[test]
fn every_part_uses_only_what_it_may() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut packages = BTreeMap::new();
    for folder in ["frontend", "backend", "plugins"] {
        read_packages(&root.join(folder), &mut packages);
    }
    assert!(packages.len() >= 4, "too few packages found, so the check would prove nothing");

    for (package, dependencies) in &packages {
        let allowed = MAY_USE.iter().find(|(part, _)| package.starts_with(part)).map(|(_, allowed)| *allowed);
        let allowed = allowed.unwrap_or_else(|| panic!("{package} is not in docs/architecture.md"));
        for dependency in dependencies.iter().filter(|name| OUR_PARTS.iter().any(|part| name.starts_with(part))) {
            assert!(allowed.contains(&dependency.as_str()), "{package} must not use {dependency}");
        }
    }
    let core = &packages["backend-core"];
    assert!(
        !core.iter().any(|name| name.starts_with("windows") || name.starts_with("gpui")),
        "core must stay free of Windows and GPUI"
    );
}

#[test]
fn no_test_sits_between_the_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut folders: Vec<_> = ["frontend", "backend", "plugins", "tools"].map(|folder| root.join(folder)).into();
    let mut read = 0;
    while let Some(folder) = folders.pop() {
        for path in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                folders.extend((!path.ends_with("tests") && !path.ends_with("target")).then_some(path));
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                let code = fs::read_to_string(&path).unwrap();
                let is_test = |line: &str| line.trim().starts_with("#[") && line.trim().ends_with("test]");
                assert!(!code.lines().any(is_test), "{} holds a test: move it to tests/unit", path.display());
                read += 1;
            }
        }
    }
    assert!(read > 100, "too few files found, so the check would prove nothing");
}

/// What opens a connection, or lets others open one to us.
const CONNECTS: [&str; 13] = [
    "TcpStream::connect(",
    "TcpStream::connect_timeout(",
    "TcpListener::bind(",
    "UdpSocket::bind(",
    "WinHttpConnect(",
    "InternetConnectW(",
    "InternetOpenUrlW(",
    "URLDownloadToFileW(",
    "WSASocketW(",
    "HttpClient::new(",
    "StreamSocket::new(",
    "DatagramSocket::new(",
    // Windows' own program connects for us.
    r"OpenSSH\ssh.exe",
];

/// Connections in this code beyond those that the user can see in the list of connections.
fn unlisted_connections(code: &str) -> usize {
    let count = |what: &str| code.matches(what).count();
    CONNECTS.iter().map(|call| count(call)).sum::<usize>().saturating_sub(count("ledger::connect("))
}

#[test]
fn nothing_connects_without_a_line_in_the_list_of_connections() {
    assert_eq!(unlisted_connections("let stream = TcpStream::connect(to)?;"), 1);
    assert_eq!(unlisted_connections("let line = ledger::connect(host, Purpose::Update); WinHttpConnect(a, b)"), 0);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut folders: Vec<_> = ["frontend", "backend", "plugins"].map(|folder| root.join(folder)).into();
    let mut read = 0;
    while let Some(folder) = folders.pop() {
        for path in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                folders.extend((!path.ends_with("tests") && !path.ends_with("target")).then_some(path));
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                let unlisted = unlisted_connections(&fs::read_to_string(&path).unwrap());
                assert!(
                    unlisted == 0,
                    "{} connects without a line in the list: call backend_core::logs::ledger::connect first",
                    path.display()
                );
                read += 1;
            }
        }
    }
    assert!(read > 100, "too few files found, so the check would prove nothing");
}

/// Collects the name and dependencies of every `Cargo.toml` at or one level below `folder`.
fn read_packages(folder: &Path, packages: &mut BTreeMap<String, Vec<String>>) {
    let below = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    for manifest in below.chain([folder.to_owned()]).map(|folder| folder.join("Cargo.toml")) {
        let Ok(text) = fs::read_to_string(&manifest) else { continue };
        let name = text.lines().find_map(|line| line.strip_prefix("name = ")).unwrap().trim_matches('"').to_owned();
        let mut in_dependencies = false;
        let mut dependencies = Vec::new();
        for line in text.lines() {
            if line.starts_with('[') {
                // Test helpers do not end up in the program, so they are free.
                in_dependencies = line.contains("dependencies") && !line.contains("dev-dependencies");
            } else if in_dependencies && let Some(end) = line.find([' ', '.', '=']) {
                dependencies.push(line[..end].to_owned());
            }
        }
        packages.insert(name, dependencies);
    }
}
