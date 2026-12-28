use super::*;

fn command(program: &str, arguments: &str) -> OwnCommand {
    OwnCommand { name: "Mine".into(), program: program.into(), arguments: arguments.into() }
}

fn starts(arguments: &str, items: &[&str]) -> Vec<Vec<String>> {
    let items: Vec<ItemPath> = items.iter().map(ItemPath::from).collect();
    let starts = command("tool.exe", arguments).starts(&items, Path::new(r"C:\my folder")).unwrap();
    starts.into_iter().map(|all| all.into_iter().map(|one| one.into_string().unwrap()).collect()).collect()
}

#[test]
fn names_stay_whole_whatever_is_in_them() {
    let odd = [r"C:\a & del b.txt", r"C:\it's {folder} 100%.txt", r"C:\x; y | z.txt"];
    assert_eq!(starts("-v {items} --end", &odd), [["-v", odd[0], odd[1], odd[2], "--end"]]);
    // Once for each item, and what looks like a mark inside a name is only a name.
    assert_eq!(
        starts(r#"--in={item} "two words""#, &odd[..2]),
        [[format!("--in={}", odd[0]), "two words".into()], [format!("--in={}", odd[1]), "two words".into()]]
    );
    assert_eq!(starts(r#""{folder}\out" """#, &[]), [[r"C:\my folder\out", ""]]);
    assert_eq!(starts("", &odd), [Vec::<String>::new()]);
    assert!(starts("{item}", &[]).is_empty());
}

#[test]
fn programs_that_read_names_as_commands_do_not_get_any() {
    let problem = |program: &str, arguments: &str| command(program, arguments).problem();
    let bad = Some(CommandProblem::WouldRunNames);
    assert_eq!(problem(r"C:\Windows\System32\CMD.exe", "/c echo {item}"), bad);
    assert_eq!(problem("cmd", "/c cd {folder}"), bad);
    assert_eq!(problem("cmd", "/c ver"), None);
    assert_eq!(problem("powershell", "-NoProfile Get-Item {items}"), bad);
    assert_eq!(problem("pwsh.exe", r"-File C:\tools\a.ps1 {items}"), None);
    assert_eq!(problem("wsl", "ls {item}"), bad);
    assert_eq!(problem("wsl", "--exec ls {item}"), None);
    assert_eq!(problem("bash", r#"-c "rm {item}""#), bad);
    assert_eq!(problem("bash", "script.sh {items}"), None);
    assert_eq!(problem("python", "-c {item}"), bad);
    assert_eq!(problem("node", "-e {item}"), bad);
    assert_eq!(problem("tool", "-e {item}"), None);
}

#[test]
fn what_cannot_work_is_said_before_it_is_saved() {
    use CommandProblem::*;
    let problem = |arguments: &str| command("tool", arguments).problem();
    assert_eq!(problem(r#"{items} "open"#), Some(OpenQuote));
    assert_eq!(problem("--all={items}"), Some(ItemsNotAlone));
    assert_eq!(problem("{items} {item}"), Some(ItemsNotAlone));
    assert_eq!(command(" ", "").problem(), Some(NoProgram));
    assert_eq!(OwnCommand::default().problem(), Some(NoName));
    assert!(command("a", "{items}").needs_items() && !command("a", "{folder}").needs_items());
}
