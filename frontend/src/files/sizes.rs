//! How large everything in the list is, in pixels.

use super::FolderView;

/// Between the sheet and the rows.
const EDGE: f32 = 10.;
/// Inside a row, on both sides.
pub const SIDE: f32 = 14.;
/// Between the parts of a row.
pub const GAP: f32 = 14.;
/// The icon in a row.
pub const ROW_ICON: f32 = 30.;
/// Between two icons in the icon view.
pub const BETWEEN: f32 = 6.;
/// The title of a group above icons. Lines are made to come close to it.
const TITLE: f32 = 37.5;
/// How high a line of text is, in parts of its size.
pub const TEXT_LINE: f32 = 1.35;

/// The smallest, usual and largest icons.
pub const ICONS: [f32; 3] = [48., 96., 256.];

/// One item of the icon view.
pub struct Tile {
    pub width: f32,
    pub height: f32,
    /// The room for the picture, across the whole tile.
    pub picture: f32,
    pub icon: f32,
    /// Width and height of a picture of what is inside.
    pub thumbnail: (f32, f32),
}

impl FolderView {
    /// The tile for icons of this size, 150 wide at the usual one.
    pub(super) fn tile(&self, icons: f32) -> Tile {
        let thumbnail = ((icons * 4. / 3.).round(), (icons * 11. / 12.).round());
        let picture = thumbnail.1 + 4.;
        Tile {
            width: (thumbnail.0 + 22.).max(96.),
            // Above the picture, between it and the name, and below.
            height: 12. + picture + 9. + (self.tile_text() * TEXT_LINE).round() + 10.,
            picture,
            icon: (icons * 5. / 6.).round(),
            thumbnail,
        }
    }

    pub(super) fn tile_text(&self) -> f32 {
        self.text - 0.5
    }

    /// Between the pane and the rows. The two sides of a split have their own room around them.
    pub(super) fn edge(&self) -> f32 {
        if self.is_split { 0. } else { EDGE }
    }

    /// Between the pane and the first item on a line.
    pub(super) fn left(&self) -> f32 {
        self.edge() + if self.icons.is_some() { 4. } else { 0. }
    }

    /// Above the first line. A title brings its own room.
    pub(super) fn top(&self) -> f32 {
        if self.icons.is_some() && self.rows.groups.is_empty() { 8. } else { 0. }
    }

    pub(super) fn in_a_row(&self) -> usize {
        let Some(icons) = self.icons else { return 1 };
        let room = self.width - 2. * self.left() + BETWEEN;
        ((room / (self.tile(icons).width + BETWEEN)) as usize).max(1)
    }

    /// From one tile to the next.
    pub(super) fn tile_step(&self) -> f32 {
        self.icons.map_or(self.width, |icons| self.tile(icons).width + BETWEEN)
    }

    /// From one row to the next, or from one row of icons to the next.
    pub(super) fn row_step(&self) -> f32 {
        self.icons.map_or(self.row, |icons| self.tile(icons).height + BETWEEN)
    }

    /// Lines that one row of icons takes. Only titles need lines lower than that.
    pub(super) fn lines_in_row(&self) -> usize {
        if self.icons.is_none() || self.rows.groups.is_empty() {
            return 1;
        }
        ((self.row_step() / TITLE).round() as usize).max(1)
    }

    pub(super) fn line_height(&self) -> f32 {
        self.row_step() / self.lines_in_row() as f32
    }
}
