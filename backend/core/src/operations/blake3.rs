//! The hash BLAKE3, after its public description. Windows itself does not know it.
//!
//! The input is cut into chunks of 1024 bytes, and the chunks are joined two by two like the branches of a tree.

const BLOCK: usize = 64;
const CHUNK: usize = 1024;

const START: [u32; 8] =
    [0x6A09_E667, 0xBB67_AE85, 0x3C6E_F372, 0xA54F_F53A, 0x510E_527F, 0x9B05_688C, 0x1F83_D9AB, 0x5BE0_CD19];
/// Where each word of a block goes for the next round.
const TURN: [usize; 16] = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8];

const CHUNK_START: u32 = 1;
const CHUNK_END: u32 = 2;
const PARENT: u32 = 4;
const ROOT: u32 = 8;

type Words = [u32; 8];

/// Hashes bytes as they come. Any size at a time.
#[derive(Clone)]
pub struct Blake3 {
    chunk: Chunk,
    /// Finished parts of the tree that still wait for their right side, the largest first.
    waiting: Vec<Words>,
}

#[derive(Clone)]
struct Chunk {
    state: Words,
    number: u64,
    block: [u8; BLOCK],
    filled: usize,
    /// Blocks of this chunk that are done.
    blocks: usize,
}

/// The last step of a chunk or of a joined pair. It gets another flag when it is the top of the tree.
struct Output {
    state: Words,
    block: [u32; 16],
    number: u64,
    length: u32,
    flags: u32,
}

impl Default for Blake3 {
    fn default() -> Self {
        Self { chunk: Chunk::new(0), waiting: Vec::new() }
    }
}

impl Blake3 {
    pub fn add(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            // The last chunk stays open, because it may be the top of the tree.
            if self.chunk.length() == CHUNK {
                let done = self.chunk.output().words();
                let next = self.chunk.number + 1;
                self.join(done, next);
                self.chunk = Chunk::new(next);
            }
            let (now, later) = bytes.split_at(bytes.len().min(CHUNK - self.chunk.length()));
            self.chunk.add(now);
            bytes = later;
        }
    }

    pub fn finish(&self) -> [u8; 32] {
        let mut output = self.chunk.output();
        for left in self.waiting.iter().rev() {
            output = pair(left, &output.words());
        }
        let words = compress(&output.state, &output.block, 0, output.length, output.flags | ROOT);
        let mut hash = [0; 32];
        for (bytes, word) in hash.as_chunks_mut().0.iter_mut().zip(words) {
            *bytes = word.to_le_bytes();
        }
        hash
    }

    /// Joins a finished chunk with the parts that are as large as what it makes. `chunks` counts it too.
    fn join(&mut self, mut done: Words, mut chunks: u64) {
        while chunks.is_multiple_of(2) {
            if let Some(left) = self.waiting.pop() {
                done = pair(&left, &done).words();
            }
            chunks /= 2;
        }
        self.waiting.push(done);
    }
}

impl Chunk {
    fn new(number: u64) -> Self {
        Self { state: START, number, block: [0; BLOCK], filled: 0, blocks: 0 }
    }

    fn length(&self) -> usize {
        self.blocks * BLOCK + self.filled
    }

    fn start_flag(&self) -> u32 {
        if self.blocks == 0 { CHUNK_START } else { 0 }
    }

    fn add(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            // The last block stays open, because it ends differently.
            if self.filled == BLOCK {
                self.state = compress(&self.state, &words(&self.block), self.number, BLOCK as u32, self.start_flag());
                self.blocks += 1;
                self.block = [0; BLOCK];
                self.filled = 0;
            }
            let (now, later) = bytes.split_at(bytes.len().min(BLOCK - self.filled));
            self.block[self.filled..self.filled + now.len()].copy_from_slice(now);
            self.filled += now.len();
            bytes = later;
        }
    }

    fn output(&self) -> Output {
        Output {
            state: self.state,
            block: words(&self.block),
            number: self.number,
            length: self.filled as u32,
            flags: self.start_flag() | CHUNK_END,
        }
    }
}

impl Output {
    fn words(&self) -> Words {
        compress(&self.state, &self.block, self.number, self.length, self.flags)
    }
}

fn pair(left: &Words, right: &Words) -> Output {
    let mut block = [0; 16];
    block[..8].copy_from_slice(left);
    block[8..].copy_from_slice(right);
    Output { state: START, block, number: 0, length: BLOCK as u32, flags: PARENT }
}

fn words(block: &[u8; BLOCK]) -> [u32; 16] {
    let mut words = [0; 16];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    words
}

fn compress(state: &Words, block: &[u32; 16], number: u64, length: u32, flags: u32) -> Words {
    let [a, b, c, d, e, f, g, h] = *state;
    let (low, high) = (number as u32, (number >> 32) as u32);
    let mut v = [a, b, c, d, e, f, g, h, START[0], START[1], START[2], START[3], low, high, length, flags];
    let mut m = *block;
    for round in 0..7 {
        if round > 0 {
            m = TURN.map(|from| m[from]);
        }
        // First the columns, then the diagonals.
        mix(&mut v, 0, 4, 8, 12, m[0], m[1]);
        mix(&mut v, 1, 5, 9, 13, m[2], m[3]);
        mix(&mut v, 2, 6, 10, 14, m[4], m[5]);
        mix(&mut v, 3, 7, 11, 15, m[6], m[7]);
        mix(&mut v, 0, 5, 10, 15, m[8], m[9]);
        mix(&mut v, 1, 6, 11, 12, m[10], m[11]);
        mix(&mut v, 2, 7, 8, 13, m[12], m[13]);
        mix(&mut v, 3, 4, 9, 14, m[14], m[15]);
    }
    std::array::from_fn(|at| v[at] ^ v[at + 8])
}

#[inline(always)]
fn mix(v: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, x: u32, y: u32) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(12);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
    v[d] = (v[d] ^ v[a]).rotate_right(8);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(7);
}

#[cfg(test)]
#[path = "../../tests/unit/operations/blake3.rs"]
mod tests;
