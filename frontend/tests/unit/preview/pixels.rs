use super::*;

#[test]
fn turning_moves_every_pixel_to_the_right_place() {
    // 1 2 3
    // 4 5 6
    let pixels = (1..=6).flat_map(|number| [number; 4]).collect();
    let image = to_image(Picture { width: 3, height: 2, pixels }).unwrap();
    for (turns, width, expected) in [(1, 2, [4, 1, 5, 2, 6, 3]), (2, 3, [6, 5, 4, 3, 2, 1]), (3, 2, [3, 6, 2, 5, 1, 4])]
    {
        let turned = turned(&image, turns).unwrap();
        assert_eq!(i32::from(turned.size(0).width), width);
        let seen: Vec<u8> = turned.as_bytes(0).unwrap().iter().step_by(4).copied().collect();
        assert_eq!(seen, expected);
    }
}
