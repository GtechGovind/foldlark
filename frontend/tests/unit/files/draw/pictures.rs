use super::*;

impl FolderView {
    pub(in crate::files) fn loaded_pictures(&self) -> Vec<&str> {
        let mut names: Vec<_> = self.pictures.loaded.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }
}

#[gpui::test]
fn pixels_keep_their_place_and_colour(cx: &mut gpui::TestAppContext) {
    // Two rows of one pixel: solid blue, then half see-through red.
    let pixels = vec![255, 0, 0, 255, 0, 0, 255, 128];
    let image = bitmap(Picture { width: 1, height: 2, pixels: pixels.clone() });
    let image = image.to_image_data(cx.update(|cx| cx.svg_renderer())).unwrap();
    assert_eq!(image.size(0), gpui::size(1.into(), 2.into()));
    assert_eq!(image.as_bytes(0), Some(pixels.as_slice()));
}
