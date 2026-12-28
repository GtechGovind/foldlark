use super::*;

#[test]
fn items_are_kept_once_and_in_their_order() {
    let path = |name: &str| ItemPath::from(name);
    let mut basket = Basket::default();
    assert_eq!(basket.add([path(r"C:\b"), path(r"D:\a"), path(r"C:\b")]), 2);
    assert_eq!(basket.add([path(r"D:\a"), path(r"C:\c")]), 1);
    assert_eq!(basket.paths(), [path(r"C:\b"), path(r"D:\a"), path(r"C:\c")]);

    basket.found(&path(r"D:\a"), Held::Gone);
    basket.found(&path(r"C:\c"), Held::Folder);
    basket.found(&path(r"C:\never"), Held::File);
    assert_eq!((basket.gone(), basket.all().len()), (1, 3));
    // Collecting it again does not hide that it is gone. The next look at the disk decides.
    basket.add([path(r"D:\a")]);
    assert_eq!(basket.gone(), 1);
    assert_eq!(basket.remove(&[path(r"D:\a"), path(r"D:\other")]), 1);
    basket.clear();
    assert_eq!(basket, Basket::default());
}

#[test]
fn many_items_are_quick() {
    let paths = || (0..50_000).map(|number| ItemPath::from(format!(r"C:\files\{number}")));
    let mut basket = Basket::default();
    assert_eq!(basket.add(paths()), 50_000);
    assert_eq!(basket.add(paths()), 0);
}
