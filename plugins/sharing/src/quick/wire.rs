//! Messages on a TCP connection: four bytes with the length, then the message.
//!
//! Source: google/nearby (Apache 2.0), connections/implementation/base_endpoint_channel.cc.

use std::{
    io::{Read, Write},
    net::TcpStream,
};

use crate::files::Code;

pub struct Wire(pub TcpStream);

impl Wire {
    pub fn read(&mut self, most: usize) -> Result<Vec<u8>, Code> {
        let mut size = [0; 4];
        self.0.read_exact(&mut size).map_err(|_| "connection_lost")?;
        let size = u32::from_be_bytes(size) as usize;
        if size > most {
            return Err("damaged");
        }
        // Takes memory only for what really comes.
        let mut message = Vec::with_capacity(size.min(64 * 1024));
        (&self.0).take(size as u64).read_to_end(&mut message).map_err(|_| "connection_lost")?;
        if message.len() == size { Ok(message) } else { Err("connection_lost") }
    }

    pub fn write(&mut self, message: &[u8]) -> Result<(), Code> {
        // In one piece, so that it does not travel as two packets.
        let whole = [&(message.len() as u32).to_be_bytes(), message].concat();
        self.0.write_all(&whole).map_err(|_| "connection_lost")
    }
}
