use super::*;

fn paper(sizes: &[(f32, f32)]) -> Paper {
    Paper::new(&sizes.into())
}

#[test]
fn pages_lie_below_each_other_as_wide_as_they_are() {
    let paper = paper(&[(100., 200.), (50., 50.), (100., 100.)]);
    assert_eq!(paper.size(0, 400.), (400., 800.));
    assert_eq!(paper.size(1, 400.), (200., 200.));
    assert_eq!(paper.top(0, 400.), GAP);
    assert_eq!(paper.top(1, 400.), 800. + 2. * GAP);
    assert_eq!(paper.height(400.), 800. + 200. + 400. + 4. * GAP);
    assert_eq!(paper.at(0., 400.), 0);
    assert_eq!(paper.at(805., 400.), 0);
    assert_eq!(paper.at(800. + 2. * GAP, 400.), 1);
    assert_eq!(paper.at(1e9, 400.), 2);
}

#[test]
fn a_place_stays_when_the_pages_grow() {
    let paper = paper(&[(100., 200.); 50]);
    for y in [0., 5., 100., 810., 12_345.] {
        let page = paper.at(y, 400.);
        let there = paper.moved(y, 400., 1000.);
        assert_eq!(paper.at(there, 1000.), page, "{y}");
        assert!((paper.moved(there, 1000., 400.) - y).abs() < 1e-6, "{y}");
    }
}

#[test]
fn strange_sizes_do_no_harm() {
    let paper = paper(&[(0., 0.), (1e9, 1.), (1., 1e9), (100., 100.)]);
    for page in 0..4 {
        let (width, height) = paper.size(page, 800.);
        assert!(width > 0. && height > 0. && height < 1e6, "{width} {height}");
    }
    assert!(paper.height(800.).is_finite());
}
