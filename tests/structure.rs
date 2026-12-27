//! Fails when a part uses another part it may not. The rules are in `.context/structure.md`.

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
        let allowed = allowed.unwrap_or_else(|| panic!("{package} is not in structure.md"));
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
