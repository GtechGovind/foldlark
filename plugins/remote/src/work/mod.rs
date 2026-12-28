//! Copies, moves, makes and deletes.

mod copy;
mod pipe;
mod place;
mod report;
mod tree;

use backend_core::{items::ItemKind, settings::Server};
use plugin_api::remote::{Answer, End, Part, Step, codes::is_about_server};

use crate::{
    pool,
    session::{BAD_NAME, EXISTS, FAILED, Problem, split},
    stop::Stop,
};
use copy::Copy;
pub use place::Place;
pub use report::Report;
use tree::{Item, walk};

/// What every step needs.
pub struct Job<'a> {
    pub servers: &'a [Server],
    pub stop: &'a Stop,
    pub report: Report<'a>,
}

pub fn run(servers: &[Server], steps: &[Step], stop: &Stop, send: &(dyn Fn(Part) + Sync)) -> Result<Answer, Problem> {
    let job = Job { servers, stop, report: Report::new(send) };
    let mut planned: Vec<Result<Vec<Item>, Problem>> = Vec::new();
    // Everything is counted first, so that the progress has an end.
    for step in steps {
        let plan = match planned.last() {
            Some(Err(problem)) if is_about_server(problem) => Err(*problem),
            _ => job.plan(step),
        };
        if let Ok(items) = &plan {
            job.report.expect(items, matches!(step, Step::Copy { .. }));
        }
        planned.push(plan);
        stop.check()?;
    }
    let mut lost: Option<Problem> = None;
    for (at, (step, plan)) in steps.iter().zip(planned).enumerate() {
        let ended = stop.check().and_then(|()| lost.map_or(Ok(()), Err)).and_then(|()| job.perform(step, plan?));
        // Trying each of the others for a while would only take long.
        lost = ended.err().filter(|problem| is_about_server(problem));
        send(Part::Ended(at, ended.map_err(str::to_owned)));
    }
    job.report.flush();
    Ok(Answer::Done)
}

/// Everything inside too.
pub fn count(server: &Server, paths: &[String], stop: &Stop) -> Result<Answer, Problem> {
    let (mut items, mut bytes) = (0, 0);
    for path in paths {
        let all = walk(&Place::There(server, path.clone()), true, stop)?;
        items += all.len() as u64;
        bytes += all.iter().map(|item| item.entry.size).sum::<u64>();
    }
    Ok(Answer::Count { items, bytes })
}

impl<'a> Job<'a> {
    pub fn place(&self, end: &End) -> Result<Place<'a>, Problem> {
        Ok(match end {
            End::Here(path) => Place::Here(path.clone()),
            End::There { server, path } => Place::There(self.server(*server)?, path.clone()),
        })
    }

    fn server(&self, at: usize) -> Result<&'a Server, Problem> {
        self.servers.get(at).ok_or(FAILED)
    }

    /// What a step is about, with folders before what is inside them.
    fn plan(&self, step: &Step) -> Result<Vec<Item>, Problem> {
        match step {
            Step::Copy { from, moving, .. } => walk(&self.place(from)?, !moving, self.stop),
            Step::New { .. } => Ok(Vec::new()),
            Step::Delete { server, path } => {
                if path.is_empty() {
                    return Err(crate::session::DENIED);
                }
                walk(&Place::There(self.server(*server)?, path.clone()), false, self.stop)
            }
        }
    }

    fn perform(&self, step: &Step, items: Vec<Item>) -> Result<(), Problem> {
        match step {
            Step::Copy { from, to, replace, moving } => {
                let (from, to) = (self.place(from)?, self.place(to)?);
                if to.is_top() {
                    return Err(EXISTS);
                }
                if *moving && self.rename(&from, &to, &items, *replace)? {
                    self.report.add(items.len() as u64, items.iter().map(|item| item.entry.size).sum());
                    return Ok(());
                }
                Copy { job: self, from, to, replace: *replace, moving: *moving }.run(&items)
            }
            Step::New { server, path, kind } => {
                if split(path).1.is_empty() {
                    return Err(BAD_NAME);
                }
                pool::with(self.server(*server)?, self.stop, |session| match kind {
                    ItemKind::Folder => session.new_folder(path),
                    ItemKind::File if session.look(path)?.is_some() => Err(EXISTS),
                    ItemKind::File => session.write(path, 0, 0, &mut std::io::empty()),
                })
            }
            Step::Delete { server, path } => {
                let place = Place::There(self.server(*server)?, path.clone());
                pool::with(self.server(*server)?, self.stop, |session| {
                    if session.removes_all()
                        && let Some(top) = items.first()
                    {
                        session.remove(path, top.entry.kind)?;
                        self.report.add(items.len() as u64, 0);
                        return Ok(());
                    }
                    // What is inside goes before its folder.
                    for item in items.iter().rev() {
                        self.stop.check()?;
                        let Place::There(_, path) = place.inside(&item.path) else { return Err(FAILED) };
                        session.remove(&path, item.own_kind())?;
                        self.report.add(1, 0);
                    }
                    Ok(())
                })
            }
        }
    }

    /// Moves in one step when both places are on one server. False when the server cannot.
    fn rename(&self, from: &Place, to: &Place, items: &[Item], replace: bool) -> Result<bool, Problem> {
        let (Place::There(server, from), Place::There(other, to)) = (from, to) else { return Ok(false) };
        let Some(top) = items.first().filter(|_| server == other) else { return Ok(false) };
        if from == to || to.strip_prefix(&**from).is_some_and(|rest| rest.starts_with('/')) {
            return Err("into_itself");
        }
        match pool::with(server, self.stop, |session| session.rename(from, to, top.entry.kind, replace)) {
            Ok(()) => Ok(true),
            // Such as from one drive of the server to another.
            Err(FAILED | "not_supported") => Ok(false),
            Err(problem) => Err(problem),
        }
    }
}
