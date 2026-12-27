//! Small files of many kinds, made here so that none has to be kept.

/// Bytes that are no text.
pub fn noise(length: u32) -> Vec<u8> {
    (1..=length).map(|number| (number.wrapping_mul(2_654_435_761) >> 24) as u8).collect()
}

/// A Word document with one paragraph for each text. The filter of Office wants the parts for looks too.
pub fn docx(paragraphs: &[&str]) -> Vec<u8> {
    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    const OPEN: &str = "http://schemas.openxmlformats.org";
    const LOOKS: [(&str, &str); 3] = [("styles", "styles"), ("settings", "settings"), ("fontTable", "fonts")];
    let space = format!(r#"xmlns:w="{OPEN}/wordprocessingml/2006/main""#);
    let kind = |part: &str, kind: &str| {
        let own = "application/vnd.openxmlformats-officedocument.wordprocessingml";
        format!(r#"<Override PartName="/word/{part}.xml" ContentType="{own}.{kind}+xml"/>"#)
    };
    let links = |list: &[(&str, &str)]| {
        let link = |(kind, to): &(&str, &str)| {
            format!(
                r#"<Relationship Id="r{kind}" Type="{OPEN}/officeDocument/2006/relationships/{kind}" Target="{to}.xml"/>"#
            )
        };
        let all: String = list.iter().map(link).collect();
        format!(r#"{HEAD}<Relationships xmlns="{OPEN}/package/2006/relationships">{all}</Relationships>"#)
    };
    let kinds = LOOKS.iter().fold(kind("document", "document.main"), |all, (part, _)| all + &kind(part, part));
    let kinds = format!(
        r#"{HEAD}<Types xmlns="{OPEN}/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{kinds}</Types>"#
    );
    let body: String = paragraphs.iter().map(|text| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")).collect();
    let mut files = vec![
        ("[Content_Types].xml".to_owned(), kinds),
        ("_rels/.rels".to_owned(), links(&[("officeDocument", "word/document")])),
        ("word/document.xml".to_owned(), format!("{HEAD}<w:document {space}><w:body>{body}</w:body></w:document>")),
        ("word/_rels/document.xml.rels".to_owned(), links(&LOOKS.map(|(part, _)| (part, part)))),
    ];
    files.extend(LOOKS.map(|(part, tag)| (format!("word/{part}.xml"), format!("{HEAD}<w:{tag} {space}></w:{tag}>"))));
    zip(&files)
}

/// Files in a zip, not made smaller.
fn zip(files: &[(String, String)]) -> Vec<u8> {
    let (mut all, mut list) = (Vec::new(), Vec::new());
    for (name, content) in files {
        let mut facts = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
        facts.extend(checksum(content.as_bytes()).to_le_bytes());
        facts.extend([content.len() as u32, content.len() as u32].iter().flat_map(|size| size.to_le_bytes()));
        facts.extend([name.len() as u16, 0].iter().flat_map(|size| size.to_le_bytes()));
        let start = all.len() as u32;
        all.extend([b"PK\x03\x04", &facts[..], name.as_bytes(), content.as_bytes()].concat());
        list.extend([b"PK\x01\x02\x14\x00", &facts[..], &[0; 10], &start.to_le_bytes(), name.as_bytes()].concat());
    }
    let (count, start, size) = (files.len() as u16, all.len() as u32, list.len() as u32);
    all.extend(list);
    all.extend(b"PK\x05\x06\0\0\0\0");
    all.extend([count, count].iter().flat_map(|count| count.to_le_bytes()));
    all.extend([size, start].iter().flat_map(|number| number.to_le_bytes()));
    all.extend([0, 0]);
    all
}

fn checksum(bytes: &[u8]) -> u32 {
    let step = |sum: u32, _| if sum & 1 == 1 { sum >> 1 ^ 0xEDB8_8320 } else { sum >> 1 };
    !bytes.iter().fold(u32::MAX, |sum, byte| (0..8).fold(sum ^ u32::from(*byte), step))
}

/// One page with one line.
pub fn pdf(text: &str) -> Vec<u8> {
    let content = format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"
            .into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let (mut all, mut starts) = (String::from("%PDF-1.4\n"), Vec::new());
    for (at, object) in objects.iter().enumerate() {
        starts.push(all.len());
        all += &format!("{} 0 obj\n{object}\nendobj\n", at + 1);
    }
    let table = all.len();
    all += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for start in starts {
        all += &format!("{start:010} 00000 n \n");
    }
    all += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", objects.len() + 1);
    all.into_bytes()
}

/// Some silence with a title and an artist.
pub fn mp3(title: &str, artist: &str) -> Vec<u8> {
    let part = |name: &str, text: &str| {
        let text: Vec<u8> = [1, 0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        [name.as_bytes(), &(text.len() as u32).to_be_bytes(), &[0, 0], &text].concat()
    };
    let parts = [part("TIT2", title), part("TPE1", artist)].concat();
    let size = parts.len() as u32;
    let size = [size >> 21, size >> 14 & 127, size >> 7 & 127, size & 127].map(|part| part as u8);
    let sound: Vec<u8> = [0xFF, 0xFB, 0x90, 0x00].into_iter().chain([0; 413]).collect();
    [b"ID3\x03\0\0", &size[..], &parts, &sound.repeat(20)].concat()
}

/// The beginning of a photo as cameras write it. There is no picture behind it.
pub fn photo(camera: &str, taken: &str) -> Vec<u8> {
    let entry = |tag: u16, kind: u16, count: u32, value: u32| {
        [&tag.to_le_bytes()[..], &kind.to_le_bytes(), &count.to_le_bytes(), &value.to_le_bytes()].concat()
    };
    let (camera, taken) = (format!("{camera}\0"), format!("{taken}\0"));
    // Two lists of 30 and 18 bytes after a head of 8, then the texts.
    let (more, texts) = (8 + 2 + 2 * 12 + 4, 8 + 30 + 18);
    let head = [
        b"II*\0\x08\0\0\0".to_vec(),
        vec![2, 0],
        entry(0x0110, 2, camera.len() as u32, texts),
        entry(0x8769, 4, 1, more),
        vec![0; 4],
        vec![1, 0],
        entry(0x9003, 2, taken.len() as u32, texts + camera.len() as u32),
        vec![0; 4],
        camera.into_bytes(),
        taken.into_bytes(),
    ];
    let facts = [b"Exif\0\0".to_vec(), head.concat()].concat();
    // One grey pixel follows, so that it is a whole picture.
    const PICTURE: &[u8] = &[
        0xFF, 0xDB, 0, 67, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0xFF,
        0xC0, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0, 0xFF, 0xC4, 0, 20, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0xFF, 0xC4, 0, 20, 0x10, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xDA, 0, 8, 1, 1, 0, 0,
        0x3F, 0, 0x7F, 0xFF, 0xD9,
    ];
    [&[0xFF, 0xD8, 0xFF, 0xE1], &(facts.len() as u16 + 2).to_be_bytes()[..], &facts, PICTURE].concat()
}
