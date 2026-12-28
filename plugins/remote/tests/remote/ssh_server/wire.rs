//! Messages that nobody on the way can read.

use std::{
    io::{self, Read, Write},
    net::TcpStream,
};

use backend_system::security::hash::{Kind, hash, sign};

use super::secret::{Cipher, Pair, random};

pub fn text(bytes: &[u8]) -> Vec<u8> {
    [&(bytes.len() as u32).to_be_bytes()[..], bytes].concat()
}

/// A number with a zero in front when it would look negative.
fn large_number(bytes: &[u8]) -> Vec<u8> {
    let bytes = &bytes[bytes.iter().position(|byte| *byte != 0).unwrap()..];
    text(&if bytes[0] > 127 { [&[0], bytes].concat() } else { bytes.to_vec() })
}

pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, size: usize) -> &'a [u8] {
        let (taken, rest) = self.0.split_at(size);
        self.0 = rest;
        taken
    }

    pub fn number(&mut self) -> u32 {
        u32::from_be_bytes(self.take(4).try_into().unwrap())
    }

    pub fn long(&mut self) -> u64 {
        u64::from_be_bytes(self.take(8).try_into().unwrap())
    }

    pub fn text(&mut self) -> &'a [u8] {
        let size = self.number() as usize;
        self.take(size)
    }
}

struct Way {
    /// Messages so far.
    count: u32,
    secrets: Option<(Cipher, Vec<u8>)>,
}

impl Way {
    fn proof(&self, plain: &[u8]) -> Vec<u8> {
        let Some((_, key)) = &self.secrets else { return Vec::new() };
        sign(key, &[&self.count.to_be_bytes(), plain].concat()).unwrap()
    }
}

pub struct Wire {
    stream: TcpStream,
    from: Way,
    to: Way,
}

impl Wire {
    /// Agrees on secrets, and proves with `key` who we are.
    pub fn start(mut stream: TcpStream, key: &Pair) -> io::Result<Self> {
        const OWN: &[u8] = b"SSH-2.0-Small";
        stream.write_all(&[OWN, b"\r\n"].concat())?;
        let mut theirs = Vec::new();
        while !theirs.ends_with(b"\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte)?;
            theirs.push(byte[0]);
        }
        let theirs = theirs.trim_ascii_end();
        let new = || Way { count: 0, secrets: None };
        let mut wire = Self { stream, from: new(), to: new() };

        let lists = [
            "ecdh-sha2-nistp256",
            "ecdsa-sha2-nistp256",
            "aes128-ctr",
            "aes128-ctr",
            "hmac-sha2-256",
            "hmac-sha2-256",
            "none",
            "none",
            "",
            "",
        ];
        let lists: Vec<u8> = lists.iter().flat_map(|list| text(list.as_bytes())).collect();
        let own_offer = [&[20], &*random(16), &lists, &[0; 5]].concat();
        wire.write(&own_offer)?;
        let their_offer = wire.read()?;
        let start = wire.read()?;
        assert_eq!(start[0], 30);
        let their_point = Reader(&start[1..]).text();
        let pair = Pair::new(true);
        let (point, shared) = (pair.public(), large_number(&pair.agree(their_point)));

        let host = [text(b"ecdsa-sha2-nistp256"), text(b"nistp256"), text(&key.public())].concat();
        let all = [theirs, OWN, &their_offer, &own_offer, &host, their_point, &point].map(text).concat();
        let sum = |bytes: &[u8]| hash(Kind::Sha256, bytes).unwrap();
        let session = sum(&[all, shared.clone()].concat());
        let (r, s) = key.sign(&sum(&session));
        let signature = [text(b"ecdsa-sha2-nistp256"), text(&[large_number(&r), large_number(&s)].concat())].concat();
        wire.write(&[&[31], &*text(&host), &*text(&point), &*text(&signature)].concat())?;
        wire.write(&[21])?;
        let secret = |letter| sum(&[&*shared, &session, &[letter], &session].concat());
        wire.to.secrets = Some((Cipher::new(&secret(b'D')[..16], &secret(b'B')[..16]), secret(b'F')));
        assert_eq!(wire.read()?, [21]);
        wire.from.secrets = Some((Cipher::new(&secret(b'C')[..16], &secret(b'A')[..16]), secret(b'E')));
        Ok(wire)
    }

    pub fn write(&mut self, message: &[u8]) -> io::Result<()> {
        let mut padding = 16 - (message.len() + 5) % 16;
        if padding < 4 {
            padding += 16;
        }
        let size = (message.len() + 1 + padding) as u32;
        let mut plain = [&size.to_be_bytes()[..], &[padding as u8], message, &random(padding)].concat();
        let proof = self.to.proof(&plain);
        if let Some((cipher, _)) = &mut self.to.secrets {
            cipher.turn(&mut plain);
        }
        self.to.count = self.to.count.wrapping_add(1);
        self.stream.write_all(&[plain, proof].concat())
    }

    pub fn read(&mut self) -> io::Result<Vec<u8>> {
        let mut plain = vec![0; 16];
        self.stream.read_exact(&mut plain)?;
        if let Some((cipher, _)) = &mut self.from.secrets {
            cipher.turn(&mut plain);
        }
        let size = u32::from_be_bytes(plain[..4].try_into().unwrap()) as usize;
        assert!((12..300_000).contains(&size), "{size}");
        let mut rest = vec![0; size + 4 - 16];
        self.stream.read_exact(&mut rest)?;
        if let Some((cipher, _)) = &mut self.from.secrets {
            cipher.turn(&mut rest);
        }
        plain.extend(rest);
        let proof = self.from.proof(&plain);
        let mut theirs = vec![0; proof.len()];
        self.stream.read_exact(&mut theirs)?;
        assert_eq!(proof, theirs);
        self.from.count = self.from.count.wrapping_add(1);
        let padding = usize::from(plain[4]);
        Ok(plain[5..plain.len() - padding].to_vec())
    }
}
