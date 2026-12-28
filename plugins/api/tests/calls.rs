//! Real programs talking to each other. This test starts itself again, and then it is the plugin.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    io::Write,
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

use plugin_api::{Plugin, PluginError, Reply, Wish, serve};

const LONG: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(400);

fn main() {
    match std::env::args().nth(2).as_deref() {
        Some("good") => return serve("test", answer).unwrap(),
        Some("rubbish") => return std::io::stdout().write_all(b"Hello, I am no plugin").unwrap(),
        Some("other version") => return hello(999),
        Some("ends at once") => return hello(2),
        _ => {}
    }
    let checks: [(&str, fn()); 7] = [
        ("answers and parts", answers_and_parts),
        ("many at once", many_at_once),
        ("stopping", stopping),
        ("resting", resting),
        ("hanging and crashing", hanging_and_crashing),
        ("gives up after three new starts", gives_up),
        ("programs that are no plugins", no_plugins),
    ];
    for (name, check) in checks {
        check();
        println!("{name} ... ok");
    }
}

fn hello(version: u32) {
    let hello = format!(r#"{{"Hello":{{"version":{version}}}}}"#);
    std::io::stdout().write_all(&(hello.len() as u32).to_le_bytes()).unwrap();
    std::io::stdout().write_all(hello.as_bytes()).unwrap();
}

/// What the test plugin does.
fn answer(question: String, reply: &Reply) -> Result<u32, &'static str> {
    match question.as_str() {
        "process" => return Ok(std::process::id()),
        "parts" => (0..3).for_each(|number| assert!(reply.part(&number))),
        "until stopped" => {
            while reply.part(&0) && reply.may_go_on() {
                thread::sleep(Duration::from_millis(5));
            }
        }
        "hang" => thread::sleep(LONG),
        "crash" => std::process::abort(),
        "no" => return Err("no_such_thing"),
        number => return number.parse().map_err(|_| "no_number"),
    }
    Ok(1)
}

fn plugin(kind: &str) -> Plugin {
    // The first argument is the folder for logs. This one is a file, so there are none.
    let program = std::env::current_exe().unwrap();
    Plugin::at(program.clone(), vec![program.into(), kind.into()])
}

fn ask(plugin: &Plugin, question: &str) -> Result<u32, PluginError> {
    plugin.call(&question, LONG, &|| false, &mut |_: u32| ())
}

fn answers_and_parts() {
    let plugin = plugin("good");
    let mut parts = Vec::new();
    assert_eq!(plugin.call(&"parts", LONG, &|| false, &mut |part: u32| parts.push(part)), Ok(1));
    assert_eq!(parts, [0, 1, 2]);
    assert_eq!(ask(&plugin, "no"), Err(PluginError::Failed("no_such_thing".into())));
    let wrong: Result<u32, _> = plugin.call(&[1], LONG, &|| false, &mut |_: u32| ());
    assert_eq!(wrong, Err(PluginError::Failed("unknown_request".into())));
    // Still the same program.
    assert_eq!(ask(&plugin, "process"), ask(&plugin, "process"));
}

fn many_at_once() {
    let plugin = plugin("good");
    thread::scope(|scope| {
        for number in 0..32_u32 {
            let plugin = &plugin;
            scope.spawn(move || assert_eq!(ask(plugin, &number.to_string()), Ok(number)));
        }
    });
}

fn stopping() {
    let plugin = plugin("good");
    let before = ask(&plugin, "process");
    let parts = AtomicU32::new(0);
    let started = Instant::now();
    let is_stopped = || parts.load(Ordering::Relaxed) > 2;
    let mut count = |_: u32| _ = parts.fetch_add(1, Ordering::Relaxed);
    let stopped: Result<u32, _> = plugin.call(&"until stopped", LONG, &is_stopped, &mut count);
    assert_eq!(stopped, Err(PluginError::Stopped));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(ask(&plugin, "process"), before);
}

fn resting() {
    let plugin = plugin("good");
    let (parts, started) = (AtomicU32::new(0), Instant::now());
    let rest = SHORT * 2;
    let seen_resting = AtomicU32::new(0);
    let wish = || match started.elapsed() {
        now if now < SHORT / 2 => Wish::GoOn,
        now if now < rest => {
            // It takes a moment until it hears of it.
            if now < SHORT {
                seen_resting.store(parts.load(Ordering::Relaxed), Ordering::Relaxed);
            }
            Wish::Rest
        }
        _ if parts.load(Ordering::Relaxed) > seen_resting.load(Ordering::Relaxed) + 2 => Wish::Stop,
        now => {
            assert!(now < LONG, "it must go on");
            Wish::GoOn
        }
    };
    let mut at_end_of_rest = 0;
    let mut count = |_: u32| {
        let count = parts.fetch_add(1, Ordering::Relaxed) + 1;
        if started.elapsed() < rest {
            at_end_of_rest = count;
        }
    };
    // It is silent for longer than is allowed, but only because we want it to be.
    let stopped: Result<u32, _> = plugin.call_resting(&"until stopped", SHORT / 2, &wish, &mut count);
    assert_eq!(stopped, Err(PluginError::Stopped));
    assert!(at_end_of_rest <= seen_resting.load(Ordering::Relaxed) + 1, "it must stand still");

    // Stopped while it stands still, it ends as well, and the program goes on.
    let before = ask(&plugin, "process");
    let started = Instant::now();
    let wish = || match started.elapsed() {
        now if now < SHORT / 4 => Wish::GoOn,
        now if now < SHORT => Wish::Rest,
        _ => Wish::Stop,
    };
    let stopped: Result<u32, _> = plugin.call_resting(&"until stopped", SHORT, &wish, &mut |_: u32| ());
    assert_eq!(stopped, Err(PluginError::Stopped));
    assert_eq!(ask(&plugin, "process"), before);
}

fn hanging_and_crashing() {
    let plugin = plugin("good");
    let first = ask(&plugin, "process").unwrap();
    let slow: Result<u32, _> = plugin.call(&"hang", SHORT, &|| false, &mut |_: u32| ());
    assert_eq!(slow, Err(PluginError::TooSlow));
    let second = ask(&plugin, "process").unwrap();
    assert_ne!(first, second);
    assert_eq!(ask(&plugin, "crash"), Err(PluginError::Broken));
    assert_ne!(ask(&plugin, "process").unwrap(), second);
}

fn gives_up() {
    let plugin = plugin("good");
    for _ in 0..4 {
        assert_eq!(ask(&plugin, "crash"), Err(PluginError::Broken));
    }
    let started = Instant::now();
    assert_eq!(ask(&plugin, "1"), Err(PluginError::GaveUp));
    assert!(started.elapsed() < Duration::from_millis(50));
}

fn no_plugins() {
    assert_eq!(ask(&plugin("rubbish"), "1"), Err(PluginError::Broken));
    assert_eq!(ask(&plugin("ends at once"), "1"), Err(PluginError::Broken));
    assert_eq!(ask(&plugin("other version"), "1"), Err(PluginError::OtherVersion));
    assert_eq!(ask(&Plugin::at("C:/no such program.exe".into(), Vec::new()), "1"), Err(PluginError::Missing));
}
