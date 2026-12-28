use super::*;

const CLASS: &str = "CA6CC9F1-867A-481E-951E-A28C5E4F01EA";

#[test]
fn commands_are_read_from_a_manifest() {
    let manifest = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
        <Package xmlns="a" xmlns:desktop4="b" xmlns:desktop5="c"><Extensions>
        <desktop4:Extension Category="windows.fileExplorerContextMenus"><desktop4:FileExplorerContextMenus>
          <desktop4:ItemType Type="*"><desktop4:Verb Id="Edit" Clsid="{CLASS}"/></desktop4:ItemType>
          <desktop5:ItemType Type="Directory">
            <desktop5:Verb Id="Edit" Clsid="{CLASS}"/><desktop5:Verb Id="Again" Clsid="{CLASS}"/>
            <desktop5:Verb Id="Bad" Clsid="no class"/><desktop5:Verb Id="None"/>
          </desktop5:ItemType>
        </desktop4:FileExplorerContextMenus></desktop4:Extension>
        <Extension Category="other"><Verb Id="open" Clsid="{CLASS}">open</Verb></Extension>
        </Extensions></Package>"#
    );
    let class = parse(&format!("{{{CLASS}}}")).unwrap();
    let modern = |kind: &str| Modern { kind: kind.into(), class, package: "Pad".into() };
    assert_eq!(read(manifest.as_bytes(), "Pad").unwrap(), [modern("*"), modern("Directory")]);
}

#[test]
fn a_damaged_manifest_gives_what_was_read_before() {
    assert!(read(b"", "Pad").unwrap().is_empty());
    assert!(read(b"<Package><ItemType Type=\"*\">", "Pad").unwrap().is_empty());
    let bomb = br#"<!DOCTYPE a [<!ENTITY b "bbbb">]><Package><ItemType Type="&b;"/></Package>"#;
    assert!(read(bomb, "Pad").unwrap().is_empty());
}

#[test]
fn installed_packages_can_be_read() {
    for modern in all() {
        assert!(!modern.package.is_empty() && !modern.package.contains('_'), "{modern:?}");
    }
}
