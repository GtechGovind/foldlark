//! What to change about many pictures at once.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PictureChange {
    /// Pixels of the longest side. Smaller pictures keep their size.
    pub longest: Option<u32>,
    /// `None` keeps the kind of file.
    pub format: Option<PictureFormat>,
    pub turn: Turn,
    /// Leaves out what the file says besides the picture: the place, the camera, names and dates.
    pub without_details: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureFormat {
    Jpeg,
    Png,
    Tiff,
}

impl PictureFormat {
    /// The ending of its files, without the dot.
    pub fn ending(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Tiff => "tif",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turn {
    #[default]
    None,
    Right,
    Half,
    Left,
}
