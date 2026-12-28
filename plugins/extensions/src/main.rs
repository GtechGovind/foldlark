//! An example of an add-on: it counts lines, and shows `.ini` files as a table.
//!
//! It uses nothing of the app's own code, so it can be copied as it is. `docs/add-ons.md` explains the messages.

use std::{
    fs::File,
    io::{self, Read, Write},
    os::windows::io::{FromRawHandle, OwnedHandle},
};

use serde_json::{Value, json};

/// Larger files are left out, because a column has little time.
const MOST: u64 = 4 << 20;

fn main() -> io::Result<()> {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    send(&mut output, &json!({"Hello": {"version": 1}}))?;
    loop {
        let message = match receive(&mut input) {
            Ok(message) => message,
            // The app is gone, or needs the add-on no longer.
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        };
        // Everything else is a "Cancel". The answers here are quick, so there is nothing to stop.
        let Some(ask) = message.get("Ask") else { continue };
        let id = &ask["id"];
        let answer = match answer(&ask["body"]) {
            Some(body) => json!({"Done": {"id": id, "body": body}}),
            None => json!({"Failed": {"id": id, "code": "not_possible"}}),
        };
        send(&mut output, &answer)?;
    }
}

fn answer(question: &Value) -> Option<Value> {
    if let Some(column) = question.get("Column") {
        // One text for each file, in the same order.
        let cells = column["items"].as_array()?.iter().map(|item| Some(lines(&text(item)?).to_string()));
        return Some(json!(cells.collect::<Vec<_>>()));
    }
    if let Some(action) = question.get("Action") {
        let items = action["items"].as_array()?;
        let counts: Vec<_> = items.iter().filter_map(|item| Some((name(item), lines(&text(item)?)))).collect();
        if action["id"] == "list" {
            let rows: String = counts.iter().map(|(name, lines)| format!("{name}\t{lines}\r\n")).collect();
            return Some(json!({"files": [{"name": "Lines.tsv", "content": {"Text": rows}}]}));
        }
        let all: usize = counts.iter().map(|(_, lines)| lines).sum();
        return Some(json!({"tell": format!("{all} lines in {} files.", counts.len())}));
    }
    let item = &question.get("View")?["item"];
    Some(json!({"Table": ini(&text(item)?)}))
}

fn name(item: &Value) -> &str {
    item["name"].as_str().unwrap_or_default()
}

/// What is in the file that came with an item. `None` when it is too large.
fn text(item: &Value) -> Option<String> {
    let handle = item["file"].as_u64()?;
    // SAFETY: the app has just opened this file for us, and nothing else here takes the handle.
    let mut file: File = unsafe { OwnedHandle::from_raw_handle(handle as _) }.into();
    let mut bytes = Vec::new();
    if file.metadata().ok()?.len() > MOST {
        return None;
    }
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn lines(text: &str) -> usize {
    text.lines().count()
}

fn ini(text: &str) -> Vec<[&str; 3]> {
    let mut rows = vec![["Section", "Name", "Value"]];
    let mut section = "";
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with(';')) {
        if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            section = name;
        } else {
            let (name, value) = line.split_once('=').unwrap_or((line, ""));
            rows.push([section, name.trim(), value.trim()]);
        }
    }
    rows
}

/// A message is its length in four bytes, and then that many bytes of JSON.
fn receive(from: &mut impl Read) -> io::Result<Value> {
    let mut size = [0; 4];
    from.read_exact(&mut size)?;
    let mut bytes = vec![0; u32::from_le_bytes(size) as usize];
    from.read_exact(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn send(to: &mut impl Write, message: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(message)?;
    to.write_all(&(bytes.len() as u32).to_le_bytes())?;
    to.write_all(&bytes)?;
    to.flush()
}
