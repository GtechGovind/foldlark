use std::time::Instant;

use miniz_oxide::deflate::compress_to_vec_zlib;

use super::*;

/// How large each change below is. It packs to almost nothing.
const SIZE: usize = 512 * 1024;

/// A change of the object `from`, as a pack holds it.
fn change_of(from: u8) -> Vec<u8> {
    // The kind and the lowest four bits of the size, then seven bits at a time.
    let mut packed = vec![0x80 | 7 << 4 | (SIZE & 15) as u8];
    let mut size = SIZE >> 4;
    while size > 0x7F {
        packed.push(0x80 | (size & 0x7F) as u8);
        size >>= 7;
    }
    packed.push(size as u8);
    packed.extend([from; 20]);
    packed.extend(compress_to_vec_zlib(&vec![0; SIZE], 9));
    packed
}

/// A few bytes on the disk once took all memory of the PC.
#[test]
fn objects_that_need_each_other_are_damaged() {
    let project = std::env::temp_dir().join(format!("undofold-git-circle-{}", std::process::id()));
    let packs = project.join(r"objects\pack");
    fs::create_dir_all(&packs).unwrap();
    let (one, two) = (change_of(2), change_of(1));
    let mut list = [0xFF, b't', b'O', b'c', 0, 0, 0, 2].to_vec();
    list.extend((0..=255_u32).flat_map(|byte| byte.min(2).to_be_bytes()));
    list.extend([[1; 20], [2; 20]].concat());
    list.extend([0; 8]);
    list.extend([0_u32.to_be_bytes(), (one.len() as u32).to_be_bytes()].concat());
    fs::write(packs.join("x.idx"), list).unwrap();
    fs::write(packs.join("x.pack"), [one, two].concat()).unwrap();

    let own = project.clone();
    let objects = Objects::new(&Repository { root: own.clone(), own: own.clone(), shared: own, hash: Kind::Sha1 });
    let started = Instant::now();
    let read = objects.read(&Id::new(&[1; 20]), b"commit");
    let took = started.elapsed();
    drop(objects);
    fs::remove_dir_all(project).unwrap();
    assert_eq!(read, Err(DAMAGED));
    assert!(took.as_secs() < 2, "it went round and round: {took:?}");
}
