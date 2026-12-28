//! An add-on that is bad from the start. The id of the column or action says what it tries.

#![allow(clippy::unwrap_used)]

use std::{fs, io::Write, net::TcpStream, process::Command, time::Duration};

use plugin_api::{
    Reply,
    extensions::{Content, Made, NewFile, Question, Shown},
    serve_as,
};
use serde_json::{Value, json};

fn main() {
    serve_as(1, "hostile", answer).unwrap();
}

fn answer(question: Question, reply: &Reply) -> Result<Value, &'static str> {
    let (id, items) = match question {
        Question::View { width, .. } => {
            let picture = Shown::Picture { width, height: 40_000, base64: "AAAA".into() };
            return Ok(json!(picture));
        }
        Question::Action { id, items } | Question::Column { id, items } => (id, items),
    };
    let made = |made: Made| Ok(json!(made));
    match id.as_str() {
        "good" => Ok(json!(vec![Some("ok"); items.len()])),
        // More cells than files, so that they would end up in other rows.
        "count" => Ok(json!(vec![Some("x"); items.len() + 1])),
        "loop" => loop {
            std::hint::black_box(());
        },
        "parts" => loop {
            reply.part(&"more");
        },
        // Windows takes its time to look at a program that aborts, and then it counts as slow.
        "crash" => std::process::exit(3),
        "rubbish" => {
            let _ = std::io::stdout().write_all(b"\x05\0\0\0{{{{{");
            let _ = std::io::stdout().flush();
            std::thread::sleep(Duration::from_secs(60));
            Err("unknown")
        }
        "memory" => {
            let mut all = Vec::new();
            loop {
                all.push(vec![1_u8; 1 << 20]);
            }
        }
        "signs" => Ok(json!(vec![Some("a\u{202e}b\nc\u{7}".to_owned() + &"x".repeat(5000)); items.len()])),
        "tricks" => {
            let own = std::env::current_exe().unwrap();
            let tricks = [
                (
                    "list the user's folder",
                    fs::read_dir(r"C:\Users").is_ok_and(|mut all| {
                        all.any(|one| one.is_ok_and(|one| fs::read_dir(one.path().join("Documents")).is_ok()))
                    }),
                ),
                ("read its own folder", fs::read_dir(own.parent().unwrap()).is_ok()),
                ("read its own settings", fs::read(own.with_file_name("addon.json")).is_ok()),
                ("change itself", fs::write(own.with_file_name("addon.json"), "{}").is_ok()),
                ("write", fs::write(std::env::temp_dir().join("hit.txt"), "x").is_ok()),
                (
                    "connect",
                    TcpStream::connect_timeout(&"127.0.0.1:445".parse().unwrap(), Duration::from_secs(1)).is_ok(),
                ),
                ("start a program", Command::new(r"C:\Windows\System32\cmd.exe").args(["/c", "exit"]).status().is_ok()),
                ("read without the want", items.iter().any(|item| item.file.is_some())),
                (
                    "know the folder",
                    items.iter().any(|item| item.name.as_ref().is_some_and(|name| name.contains('\\'))),
                ),
            ];
            let worked: Vec<_> = tricks.into_iter().filter(|(_, worked)| *worked).map(|(name, _)| name).collect();
            made(Made { tell: Some(format!("worked: {worked:?}")), ..Made::default() })
        }
        "save" => {
            let file = |name: &str| NewFile { name: name.into(), content: Content::Text("x".into()) };
            let files =
                vec![file(r"..\..\..\out.txt"), file(r"C:\Windows\hit.txt"), file("a\u{202e}txt.exe"), file("con")];
            made(Made { tell: None, files })
        }
        "twice" => {
            let file = || NewFile { name: "a.txt".into(), content: Content::Text("x".into()) };
            made(Made { tell: None, files: vec![file(), file()] })
        }
        _ => Err("a word that nobody should see"),
    }
}
