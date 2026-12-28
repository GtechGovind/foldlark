use super::*;

fn picture() -> Picture {
    Picture { width: 3, height: 2, pixels: (0..6).flat_map(|at| [at; 4]).collect() }
}

fn points(picture: &Picture) -> Vec<u8> {
    picture.pixels.iter().step_by(4).copied().collect()
}

#[test]
fn pictures_turn_to_the_right() {
    let turned = picture().turned(1);
    assert_eq!((turned.width, turned.height, points(&turned)), (2, 3, vec![3, 0, 4, 1, 5, 2]));
    assert_eq!(points(&picture().turned(2)), [5, 4, 3, 2, 1, 0]);
    assert_eq!(points(&turned.turned(3)), points(&picture()));
}

#[test]
fn sizes_have_limits() {
    assert_eq!(fitting(800, 1.5), (800, 1200));
    assert_eq!(fitting(0, 1.), (1, 1));
    for shape in [0., 1e-9, 0.3, 1., 50., 1e9, f32::INFINITY] {
        let (width, height) = fitting(u32::MAX, shape);
        assert!(width > 0 && height > 0 && u64::from(width) * u64::from(height) <= 50 << 20, "{shape}");
    }
    let (width, height) = limited(u32::MAX, u32::MAX);
    assert!(u64::from(width) * u64::from(height) <= 48 << 20);
}
