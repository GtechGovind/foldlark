//! Every PowerShell here runs without its history, because that file belongs to the user of this PC.

use std::{
    fs,
    io::{Read, Write},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use super::*;
use crate::signal::wait_any;

fn read(mut output: File) -> (thread::JoinHandle<()>, mpsc::Receiver<Vec<u8>>) {
    let (sender, drawn) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(count @ 1..) = output.read(&mut buffer) {
            let _ = sender.send(buffer[..count].to_vec());
        }
    });
    (reader, drawn)
}

/// Reads until `wanted` was drawn. A PC under load may take long to start PowerShell.
fn read_until(output: &mpsc::Receiver<Vec<u8>>, wanted: &str) -> String {
    let (start, mut text) = (Instant::now(), Vec::new());
    while !String::from_utf8_lossy(&text).contains(wanted) {
        assert!(start.elapsed() < Duration::from_secs(90), "{:?}", String::from_utf8_lossy(&text));
        if let Ok(more) = output.recv_timeout(Duration::from_secs(1)) {
            text.extend(more);
        }
    }
    String::from_utf8_lossy(&text).into_owned()
}

#[test]
fn powershell_runs_inside_and_lets_go_of_its_folder() {
    let folder = env::temp_dir().join(format!("console it's {}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let (console, Pipes { output, mut input }) = Console::open(&folder, 100, 30, History::NotKept).unwrap();
    let (reader, drawn) = read(output);
    // It says when it waits for a command.
    read_until(&drawn, "\u{1b}]133;A");
    // The name shows that it is there, and the sum that the command ran.
    input.write_all(b"\"$((Split-Path -Leaf $PWD)) $(40 + 2)\"\r").unwrap();
    read_until(&drawn, &format!("{} 42", folder.file_name().unwrap().to_string_lossy()));
    console.resize(80, 20).unwrap();
    // A folder that a program was started in cannot be deleted.
    fs::remove_dir(&folder).unwrap();
    input.write_all(b"exit\r").unwrap();
    assert_eq!(wait_any(&[console.ended()], Some(Duration::from_secs(60))), Some(0));
    drop(console);
    reader.join().unwrap();
}

#[test]
fn a_folder_that_is_gone_starts_nothing() {
    let gone = env::temp_dir().join("console-that-is-not-there");
    assert_eq!(Console::open(&gone, 80, 25, History::NotKept).err(), Some(ShellError::NotFound));
}

#[test]
fn our_own_lines_stay_out_of_the_history() {
    let folder = env::temp_dir().join(format!("console-history-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let (console, Pipes { output, mut input }) = Console::open(&folder, 200, 30, History::NotKept).unwrap();
    let (reader, drawn) = read(output);
    read_until(&drawn, "\u{1b}]133;A");
    let file = folder.join("history.txt");
    // From here on a history is written, but to a file of this test.
    let to_file =
        format!("Set-PSReadLineOption -HistorySavePath '{}' -HistorySaveStyle SaveIncrementally\r", file.display());
    for line in [to_file.as_str(), " Write-Output \"own $(1 + 1)\"\r", "Write-Output \"typed $(1 + 2)\"\r"] {
        input.write_all(line.as_bytes()).unwrap();
    }
    read_until(&drawn, "typed 3");
    drop(console);
    reader.join().unwrap();
    let history = fs::read_to_string(&file).unwrap();
    assert!(history.contains("typed") && !history.contains("own"), "{history}");
    fs::remove_dir_all(&folder).unwrap();
}
