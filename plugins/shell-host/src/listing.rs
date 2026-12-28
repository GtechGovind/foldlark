//! Answers what other programs add to a menu.

use std::sync::Arc;

use plugin_api::{
    Reply,
    shell::{Entry, MenuPart, Target},
};

use crate::{
    add_ons::{Found, find},
    cloud::service,
    files::Files,
    jobs::{Job, LIMIT, ask_all},
    kinds::kinds,
};

pub fn menu(target: &Target, skip: &[String], one_by_one: bool, reply: &Reply) -> Result<(), &'static str> {
    let files = Arc::new(Files::of(target).map_err(|_| "not_found")?);
    let mut found = find(&kinds(target), target.items.len(), target.is_drop, service(target).as_ref());
    found.retain(|found| !skip.contains(&found.add_on.id));
    if !one_by_one {
        ask(found, &files, reply);
        return Ok(());
    }
    for found in found {
        if !reply.part(&MenuPart::Begins(found.add_on.clone())) {
            break;
        }
        ask(vec![found], &files, reply);
    }
    Ok(())
}

fn ask(found: Vec<Found>, files: &Arc<Files>, reply: &Reply) {
    let add_ons: Vec<_> = found.iter().map(|found| found.add_on.clone()).collect();
    let job = |found: Found| {
        let files = files.clone();
        let id = found.add_on.id.clone();
        Job { id, ask: Box::new(move || found.entries(&files)) as Box<dyn FnOnce() -> Result<Vec<Entry>, _> + Send> }
    };
    let jobs = found.into_iter().map(job).collect();
    ask_all(jobs, LIMIT, &|| !reply.is_cancelled(), &mut |at, answer| {
        let add_on = add_ons[at].clone();
        match answer {
            None => _ = reply.part(&MenuPart::Slow(add_on)),
            Some(Ok(entries)) if !entries.is_empty() => _ = reply.part(&MenuPart::Entries(add_on, entries)),
            // Most add-ons have nothing for most files, and some answer that with an error.
            Some(_) => {}
        }
    });
}
