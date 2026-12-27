use super::*;

#[test]
fn a_large_page_keeps_its_shape_and_fits_into_a_message() {
    assert_eq!(fitting((1000, 580)), (1000, 580));
    let (width, height) = fitting((8192, 4096));
    assert!(u64::from(width) * u64::from(height) * 8 < 16 << 20);
    assert!((f64::from(width) / f64::from(height) - 2.).abs() < 0.01);
    assert_eq!(fitting((0, 0)), (1, 1));
}
