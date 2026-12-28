use super::*;

/// The published test values: bytes that count from 0 to 250 again and again.
const KNOWN: [(usize, &str); 5] = [
    (0, "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"),
    (1024, "42214739f095a406f3fc83deb889744ac00df831c10daa55189b5d121c855af7"),
    (1025, "d00278ae47eb27b34faecf67b4fe263f82d5412916c1ffd97c8cb7fb814b8444"),
    (2048, "e776b6028c7cd22a4d0ba182a8bf62205d2ef576467e838ed6f2529b85fba24a"),
    (8193, "bab6c09cb8ce8cf459261398d2e7aef35700bf488116ceb94a36d0f5f1b7bc3b"),
];

fn hex(hash: [u8; 32]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn it_gives_the_published_values_in_any_portions() {
    for (length, known) in KNOWN {
        let input: Vec<u8> = (0..length).map(|at| (at % 251) as u8).collect();
        for portion in [1, 63, 64, 65, 1000, 1024, 9000] {
            let mut hash = Blake3::default();
            input.chunks(portion).for_each(|bytes| hash.add(bytes));
            assert_eq!(hex(hash.finish()), known, "{length} bytes, {portion} at a time");
        }
    }
    let mut hash = Blake3::default();
    hash.add(b"abc");
    assert_eq!(hex(hash.finish()), "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85");
}
