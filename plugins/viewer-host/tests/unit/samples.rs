//! Small files for tests, made here so that everybody can see what is in them.

#![allow(dead_code, reason = "each test uses some of them")]

use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    sync::atomic::{AtomicU32, Ordering},
};

/// An open file with these bytes. Windows deletes it when it is closed.
pub fn file(bytes: &[u8]) -> File {
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let name = format!("viewer-test-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true).custom_flags(DELETE_ON_CLOSE);
    let mut file = options.open(std::env::temp_dir().join(name)).unwrap();
    file.write_all(bytes).unwrap();
    file
}

/// A PDF file of numbered objects. The first one must be the catalog.
pub fn pdf_of(objects: &[Vec<u8>], more: &str) -> Vec<u8> {
    let mut file = b"%PDF-1.7\n".to_vec();
    let mut places = Vec::new();
    for (at, object) in objects.iter().enumerate() {
        places.push(file.len());
        file.extend(format!("{} 0 obj\n", at + 1).bytes());
        file.extend(object);
        file.extend(b"\nendobj\n");
    }
    let table = file.len();
    file.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    file.extend(places.iter().flat_map(|place| format!("{place:010} 00000 n \n").into_bytes()));
    let count = objects.len() + 1;
    file.extend(format!("trailer\n<</Size {count}/Root 1 0 R{more}>>\nstartxref\n{table}\n%%EOF\n").bytes());
    file
}

pub fn stream(facts: &str, bytes: &[u8]) -> Vec<u8> {
    let mut all = format!("<<{facts}/Length {}>>\nstream\n", bytes.len()).into_bytes();
    all.extend(bytes);
    all.extend(b"\nendstream");
    all
}

/// The objects of a file with these pages. Each is what is drawn on it, with the font `/F1`.
pub fn pages(contents: &[&str]) -> Vec<Vec<u8>> {
    let kids: String = (0..contents.len()).map(|at| format!("{} 0 R ", 4 + at * 2)).collect();
    let mut objects = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        format!(
            "<</Type/Pages/Kids[{kids}]/Count {}/MediaBox[0 0 200 100]/Resources<</Font<</F1 3 0 R>>>>>>",
            contents.len()
        )
        .into_bytes(),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_vec(),
    ];
    for (at, content) in contents.iter().enumerate() {
        objects.push(format!("<</Type/Page/Parent 2 0 R/Contents {} 0 R>>", 5 + at * 2).into_bytes());
        objects.push(stream("", content.as_bytes()));
    }
    objects
}

/// A PDF file with one line of text on each page.
pub fn pdf(lines: &[&str]) -> Vec<u8> {
    let contents: Vec<_> = lines.iter().map(|line| format!("BT /F1 12 Tf 20 50 Td ({line}) Tj ET")).collect();
    pdf_of(&pages(&contents.iter().map(String::as_str).collect::<Vec<_>>()), "")
}

/// A pyramid as numbers.
pub fn stl() -> Vec<u8> {
    let corners = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let mut file = vec![0; 80];
    file.extend(4_u32.to_le_bytes());
    for triangle in [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]] {
        file.extend([0; 12]);
        file.extend(triangle.iter().flat_map(|corner| corners[*corner]).flat_map(f32::to_le_bytes));
        file.extend([0; 2]);
    }
    file
}

/// A tone as sound, 16 bits, one channel.
pub fn wav(seconds: u32) -> Vec<u8> {
    const RATE: u32 = 8_000;
    let size = seconds * RATE * 2;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend([1_u16, 1].iter().flat_map(|number| number.to_le_bytes()));
    file.extend([RATE, RATE * 2].iter().flat_map(|number| number.to_le_bytes()));
    file.extend([2_u16, 16].iter().flat_map(|number| number.to_le_bytes()));
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    let tone = |at: u32| ((at as f32 * 440. * std::f32::consts::TAU / RATE as f32).sin() * 8000.) as i16;
    file.extend((0..seconds * RATE).flat_map(|at| tone(at).to_le_bytes()));
    file
}

/// An icon with red squares of these sizes.
pub fn icon(sizes: &[u8]) -> Vec<u8> {
    let mut file = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut pictures = Vec::new();
    for size in sizes {
        let side = usize::from(*size);
        // The rows of the old mask are filled to four bytes.
        let bytes = 40 + side * side * 4 + side.div_ceil(32) * 4 * side;
        file.extend([*size, *size, 0, 0, 1, 0, 32, 0]);
        file.extend((bytes as u32).to_le_bytes());
        file.extend(((6 + sizes.len() * 16 + pictures.len()) as u32).to_le_bytes());
        let start = pictures.len();
        pictures.extend([40, u32::from(*size), u32::from(*size) * 2].iter().flat_map(|number| number.to_le_bytes()));
        pictures.extend([1, 0, 32, 0]);
        pictures.extend([0; 24]);
        pictures.extend([0, 0, 255, 255].repeat(side * side));
        pictures.resize(start + bytes, 0);
    }
    file.extend(pictures);
    file
}

/// Numbers that look like chance and are the same in every run.
pub fn random(seed: u64, count: usize) -> Vec<u8> {
    let mut state = seed | 1;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as u8
    };
    (0..count).map(|_| next()).collect()
}
