//! Our icons: one line of path data each, drawn in the text's colour.

use std::{borrow::Cow, sync::Arc};

use backend_engine::search::Pixels as AppPixels;
use gpui::{
    App, AssetSource, Image, IntoElement, ParentElement, Pixels, Result, Rgba, SharedString, Styled, Svg, div, svg,
};

use super::theme::colors;

/// Gives GPUI the icons by name, such as "icons/back.svg".
pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let name = path.strip_prefix("icons/").and_then(|path| path.strip_suffix(".svg"));
        Ok(name.and_then(find).map(|svg| Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(LINES.iter().map(|(name, _)| format!("icons/{name}.svg").into()).collect())
    }
}

/// An icon from the list below. Give it a colour with `text_color`.
pub fn icon(name: &'static str, size: Pixels) -> Svg {
    svg().path(format!("icons/{name}.svg")).size(size).flex_none()
}

/// The yellow folder.
pub fn folder(size: Pixels, cx: &App) -> impl IntoElement {
    let back = colors(cx).accent;
    let front = gpui::rgb(0xFF_E08A);
    layers([("folder-back", back), ("folder-front", front)], size)
}

/// A sheet in the colour of its kind, such as `colors(cx).image`.
pub fn file(kind: Rgba, size: Pixels) -> impl IntoElement {
    layers([("file-page", Rgba { a: 0.22, ..kind }), ("file-lines", kind)], size)
}

/// The real icon of an app.
///
/// Puts the simplest header that knows transparency before the pixels, so GPUI can draw them.
pub fn app(icon: AppPixels) -> Arc<Image> {
    let (width, height) = (icon.width, icon.height);
    let header = format!("P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n");
    Arc::new(Image::from_bytes(gpui::ImageFormat::Pnm, [header.as_bytes(), &icon.rgba].concat()))
}

fn layers(layers: [(&'static str, Rgba); 2], size: Pixels) -> impl IntoElement {
    div()
        .relative()
        .flex_none()
        .size(size)
        .children(layers.map(|(name, color)| icon(name, size).absolute().top_0().left_0().text_color(color)))
}

fn find(name: &str) -> Option<String> {
    let path = |list: &[(&str, &'static str)]| list.iter().find(|(own, _)| *own == name).map(|(_, path)| *path);
    if let Some(path) = path(&SHAPES) {
        return Some(format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}"/></svg>"#
        ));
    }
    path(&LINES).map(|path| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#
        )
    })
}

/// Filled shapes.
const SHAPES: [(&str, &str); 4] = [
    ("file-lines", "M14 2l5 5h-5zM8 12.1h8v1.8H8zM8 16.1h5v1.8H8z"),
    ("file-page", "M5 4a2 2 0 0 1 2-2h7l5 5v13a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2z"),
    ("folder-back", "M2.5 6.5a2 2 0 0 1 2-2h5l2.2 2.500h7.8a2 2 0 0 1 2 2v8.5a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z"),
    ("folder-front", "M2.5 10.5h19v7a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z"),
];

/// Line icons. The last five have the names the component library asks for.
const LINES: [(&str, &str); 51] = [
    ("back", "M15 5l-7 7 7 7"),
    ("check", "M5 12l5 5 9-10"),
    ("clock", "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4.5l3 2"),
    ("close", "M6 6l12 12M18 6L6 18"),
    ("cloud", "M7 18a4 4 0 0 1-.5-8A6 6 0 0 1 18 9.500a4.300 4.300 0 0 1-.5 8.500z"),
    ("copy", "M9 9h11v11H9zM5 15H4V4h11v1"),
    ("cut", "M6 15a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM18 15a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM8 16L17 4M16 16L7 4"),
    ("download", "M12 4v11M7 11l5 5 5-5M5 20h14"),
    ("drive", "M4 14h16v5H4zM4 14l3-9h10l3 9M16.5 16.5h.01"),
    ("edit", "M4 20l1-5L16 4l4 4L9 19z"),
    ("eye", "M3 12s3.500-6 9-6 9 6 9 6-3.500 6-9 6-9-6-9-6zM12 9.500a2.500 2.500 0 1 0 0 5 2.500 2.500 0 0 0 0-5z"),
    ("file", "M6 3h8l5 5v13H6zM14 3v5h5"),
    ("folder", "M3 6h7l2 2h9v11H3z"),
    ("forward", "M9 5l7 7-7 7"),
    (
        "gear",
        "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 3v3M12 18v3M3 12h3M18 12h3M5.600 5.600l2.100 2.100M16.300 16.300l2.100 2.100M18.400 5.600l-2.100 2.100M7.700 16.300l-2.100 2.100",
    ),
    ("help", "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM9.5 9.5a2.5 2.500 0 1 1 3.500 2.300c-.7.300-1 .8-1 1.700M12 17h.01"),
    ("git", "M7 4v16M7 14c6 0 10-2 10-7M17 4.500v.01"),
    ("grid", "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z"),
    ("home", "M4 11l8-7 8 7v9h-5v-6H9v6H4z"),
    ("image", "M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.5 9h.01"),
    ("list", "M4 6h16M4 12h16M4 18h16"),
    ("lock", "M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3"),
    ("maximize", "M6 6h12v12H6z"),
    ("minimize", "M5 12h14"),
    ("more", "M6 12h.01M12 12h.01M18 12h.01"),
    ("move", "M4 12h15M13 6l6 6-6 6"),
    ("network", "M12 4v6M5 20v-5h14v5M12 10v5M9 4h6v5H9zM3 20h4M17 20h4"),
    ("paste", "M8 5H5v16h14V5h-3M8 3h8v5H8zM9 13h6M9 17h4"),
    ("pause", "M8 5v14M16 5v14"),
    ("pin", "M9 4h6l-1 6 3 3H7l3-3zM12 13v7"),
    ("play", "M8 5l11 7-11 7z"),
    ("plus", "M12 5v14M5 12h14"),
    ("refresh", "M19 12a7 7 0 1 1-2-5l2 2M19 4v5h-5"),
    ("search", "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4.5 4.5"),
    ("share", "M12 15V4M8 8l4-4 4 4M5 12v8h14v-8"),
    ("shelf", "M4 13h4l2 3h4l2-3h4v7H4zM12 3v8M9 8l3 3 3-3"),
    ("shield", "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6z"),
    ("sort", "M7 5v14M4 16l3 3 3-3M13 6h8M13 12h6M13 18h4"),
    ("split", "M4 5h16v14H4zM12 5v14"),
    ("storage", "M12 4a8 8 0 1 0 8 8h-8zM15 3.500A8 8 0 0 1 20.500 9H15z"),
    ("tag", "M4 4h8l8 8-8 8-8-8zM8 8h.01"),
    ("terminal", "M4 5h16v14H4zM7 9l3 3-3 3M12 15h5"),
    ("trash", "M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13"),
    ("undo", "M9 7L4 12l5 5M4 12h10a6 6 0 0 1 6 6"),
    ("up", "M12 19V5M6 11l6-6 6 6"),
    ("zip", "M5 4h14v16H5zM12 4v2M12 8v2M12 12v3"),
    ("check-circle", "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM8 12l3 3 5-6"),
    ("chevron-down", "M6 9l6 6 6-6"),
    ("chevron-right", "M9 6l6 6-6 6"),
    ("chevron-up", "M6 15l6-6 6 6"),
    ("loader-circle", "M20 12a8 8 0 1 1-6-7.7"),
];
