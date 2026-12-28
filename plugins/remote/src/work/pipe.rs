//! Turns what a server gives into something that can be read, so that it can go to this PC or to another server
//! without being kept in between.

use std::{
    io::{self, Read},
    sync::mpsc::{Receiver, sync_channel},
    thread,
};

use backend_core::settings::Server;

use crate::{
    here::Inner,
    pool,
    session::{CANCELLED, FAILED, Problem},
    stop::Stop,
};

/// Pieces that wait. More would only use memory.
const WAITING: usize = 32;

struct Pipe {
    pieces: Receiver<Result<Vec<u8>, Problem>>,
    now: Vec<u8>,
    read: usize,
}

impl Read for Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.read == self.now.len() {
            match self.pieces.recv() {
                Ok(Ok(piece)) => (self.now, self.read) = (piece, 0),
                Ok(Err(problem)) => return Err(io::Error::other(Inner(problem))),
                Err(_) => return Ok(0),
            }
        }
        let size = buffer.len().min(self.now.len() - self.read);
        buffer[..size].copy_from_slice(&self.now[self.read..self.read + size]);
        self.read += size;
        Ok(size)
    }
}

/// Gives `work` the file from the byte `from` on.
pub fn read_from(
    server: &Server,
    path: &str,
    from: u64,
    stop: &Stop,
    work: impl FnOnce(&mut dyn Read) -> Result<(), Problem>,
) -> Result<(), Problem> {
    let (send, pieces) = sync_channel(WAITING);
    thread::scope(|scope| {
        let reader = move || {
            let result = pool::with(server, stop, |session| {
                // Nobody takes more when the other end had a problem.
                session.read(path, from, &mut |piece| send.send(Ok(piece.to_vec())).map_err(|_| CANCELLED))
            });
            if let Err(problem) = result {
                let _ = send.send(Err(problem));
            }
        };
        thread::Builder::new().name("read".into()).spawn_scoped(scope, reader).map_err(|_| FAILED)?;
        work(&mut Pipe { pieces, now: Vec::new(), read: 0 })
    })
}
