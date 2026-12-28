use super::*;

/// Reads a code the way a phone does, without the code above except for the masks and the free places.
fn read(rows: &[Vec<bool>]) -> String {
    let first: Vec<_> = (0..6).map(|at| (8, at)).chain([(8, 7), (8, 8), (7, 8)]).collect();
    let places = first.into_iter().chain((0..6).rev().map(|at| (at, 8)));
    let format = places.fold(0_u32, |sum, (row, column)| sum << 1 | u32::from(rows[row][column]));
    // The table of the standard for 15 % repair, masks 0 to 7.
    let known = [0x5412, 0x5125, 0x5E7C, 0x5B4B, 0x45F9, 0x40CE, 0x4F97, 0x4AA0];
    let mask = known.iter().position(|known| *known == format).unwrap() as u8;

    let (_, fixed) = frame();
    let mut bits = Vec::new();
    let (mut column, mut up) = (32_i32, true);
    while column > 0 {
        column -= i32::from(column == 6);
        for step in 0..SIZE {
            let row = if up { SIZE - 1 - step } else { step };
            for column in [column as usize, column as usize - 1] {
                if !fixed[row][column] {
                    bits.push(rows[row][column] ^ is_turned(mask, row, column));
                }
            }
        }
        (column, up) = (column - 2, !up);
    }
    assert_eq!(bits.len(), 807, "version 4 has 100 bytes and 7 bits");
    let bytes: Vec<_> = bits
        .as_chunks::<8>()
        .0
        .iter()
        .map(|bits| bits.iter().fold(0_u8, |sum, bit| sum << 1 | u8::from(*bit)))
        .collect();
    let block = |which| bytes.iter().skip(which).step_by(2).copied().collect::<Vec<_>>();
    let mut data: Vec<u8> = Vec::new();
    for block in [block(0), block(1)] {
        // A block without damage is zero at every root of the generator.
        let mut root = 1;
        for _ in 0..REPAIR {
            assert_eq!(block.iter().fold(0, |sum, byte| times(sum, root) ^ byte), 0);
            root = times(root, 2);
        }
        data.extend(&block[..BLOCK]);
    }
    assert_eq!(data[0] >> 4, 4);
    let half = |at: usize| data[at] << 4 | data[at + 1] >> 4;
    String::from_utf8((0..usize::from(half(0))).map(|at| half(at + 1)).collect()).unwrap()
}

#[test]
fn a_reader_finds_the_address_again() {
    for text in ["", "a", "http://192.168.178.123:65535/AAAAAAAAAAAAAAAAAAAAAA", &"x".repeat(62)] {
        let rows = draw(text).unwrap();
        assert!(rows.len() == SIZE && rows.iter().all(|row| row.len() == SIZE));
        assert_eq!(read(&rows), text);
    }
    assert_eq!(draw(&"x".repeat(63)), None);
}

#[test]
fn the_bytes_for_repair_are_those_of_the_standard() {
    // The example in annex I of the standard: "01234567" in a code of version 1.
    let data = [0x10, 0x20, 0x0C, 0x56, 0x61, 0x80, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11];
    assert_eq!(repair(&data, 10), [0xA5, 0x24, 0xD4, 0xC1, 0xED, 0x36, 0xC7, 0x87, 0x2C, 0x55]);
}

#[test]
fn the_corners_are_where_a_camera_looks() {
    let rows = draw("http://10.0.0.1:1/").unwrap();
    let corner = ["#######.", "#.....#.", "#.###.#.", "#.###.#.", "#.###.#.", "#.....#.", "#######.", "........"];
    for (at, line) in corner.iter().enumerate() {
        for (column, sign) in line.chars().enumerate() {
            let dark = sign == '#';
            assert_eq!(rows[at][column], dark);
            assert_eq!(rows[at][SIZE - 1 - column], dark);
            assert_eq!(rows[SIZE - 1 - at][column], dark);
        }
    }
    assert!(rows[SIZE - 8][8] && rows[26][26] && !rows[25][26] && rows[24][26]);
}
