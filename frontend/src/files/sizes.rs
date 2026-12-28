//! How large everything in the list is, in pixels.

use backend_core::settings::ViewAs;

use super::FolderView;
use crate::ui::touch;

/// Between the sheet and the rows.
const EDGE: f32 = 10.;
/// Inside a row, on both sides.
pub const SIDE: f32 = 14.;
/// Between the parts of a row.
pub const GAP: f32 = 14.;
/// The icon in a row.
pub const ROW_ICON: f32 = 30.;
/// The icon beside a name when only names are shown.
pub const SMALL_ICON: f32 = 20.;
/// How high a line with only a name is, in parts of a row.
const NAMES_LINE: f32 = 0.75;
/// One column of names at least and at most, and the room between two.
pub const NAMES_WIDTH: f32 = 236.;
const NAMES_MOST: f32 = 440.;
pub const NAMES_GAP: f32 = 8.;
/// Inside a tile, left and right of the name.
pub const TILE_SIDE: f32 = 10.;
/// The picture in a tile with facts, and how wide that tile is.
const FACT_PICTURE: (f32, f32) = (64., 48.);
const FACT_WIDTH: f32 = 264.;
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
    /// The size of the icons, or `None` for lines.
    pub(super) fn icons(&self) -> Option<f32> {
        (self.view_as == ViewAs::Icons).then_some(self.icon_size)
    }

    /// The tile of the views that have several items beside each other.
    pub(super) fn grid(&self) -> Option<Tile> {
        match self.view_as {
            ViewAs::Rows | ViewAs::Names | ViewAs::Columns => None,
            ViewAs::Icons => Some(self.tile(self.icon_size)),
            ViewAs::Tiles => Some(self.fact_tile()),
        }
    }

    pub(super) fn is_grid(&self) -> bool {
        matches!(self.view_as, ViewAs::Icons | ViewAs::Tiles)
    }

    /// The tile with a picture on the left, and three lines of text beside it.
    pub(super) fn fact_tile(&self) -> Tile {
        let height = FACT_PICTURE.1;
        Tile {
            width: FACT_WIDTH,
            height: (3. * self.text * TEXT_LINE).round().max(height) + 20.,
            picture: height,
            icon: height,
            thumbnail: FACT_PICTURE,
        }
    }

    /// Columns of names go on to the right, not down.
    pub(super) fn is_sideways(&self) -> bool {
        self.view_as == ViewAs::Names
    }

    /// How wide a column of names is. A few share the whole width.
    pub(super) fn names_width(&self) -> f32 {
        let columns = self.drawn_lines().div_ceil(self.lines_down()).max(1);
        ((self.width - 2. * self.left()) / columns as f32 - NAMES_GAP).clamp(NAMES_WIDTH, NAMES_MOST)
    }

    /// The lines in one column. All of them, unless there are more columns to the right.
    pub(super) fn lines_down(&self) -> usize {
        if self.is_sideways() { ((self.height / self.line_height()) as usize).max(1) } else { usize::MAX }
    }

    /// The tile for icons of this size, 150 wide at the usual one.
    pub(super) fn tile(&self, icons: f32) -> Tile {
        let thumbnail = ((icons * 4. / 3.).round(), (icons * 11. / 12.).round());
        let picture = thumbnail.1 + 4.;
        Tile {
            width: (thumbnail.0 + 22.).max(96.),
            // Above the picture, between it and the name, and below.
            height: 12. + picture + 9. + (self.tile_text() * TEXT_LINE * self.name_lines as f32).round() + 10.,
            picture,
            icon: (icons * 5. / 6.).round(),
            thumbnail,
        }
    }

    /// How large the names are in the view of now.
    pub(super) fn name_text(&self) -> f32 {
        match self.view_as {
            ViewAs::Rows | ViewAs::Columns => self.text + 0.5,
            ViewAs::Names => self.text,
            ViewAs::Icons | ViewAs::Tiles => self.tile_text(),
        }
    }

    /// The room for a name below an icon.
    pub(super) fn tile_name_width(&self) -> f32 {
        self.tile(self.icon_size).width - 2. * TILE_SIDE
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
        self.edge() + if self.is_grid() { 4. } else { 0. }
    }

    /// Above the first line. A title brings its own room.
    pub(super) fn top(&self) -> f32 {
        if self.is_grid() && self.rows.groups.is_empty() { 8. } else { 0. }
    }

    pub(super) fn in_a_row(&self) -> usize {
        let Some(tile) = self.grid() else { return 1 };
        let room = self.width - 2. * self.left() + BETWEEN;
        ((room / (tile.width + BETWEEN)) as usize).max(1)
    }

    /// From one tile to the next.
    pub(super) fn tile_step(&self) -> f32 {
        self.grid().map_or(self.width, |tile| tile.width + BETWEEN)
    }

    /// From one row to the next, or from one row of icons to the next.
    pub(super) fn row_step(&self) -> f32 {
        match self.view_as {
            ViewAs::Rows | ViewAs::Columns => self.row,
            ViewAs::Names => touch::target((self.row * NAMES_LINE).round()),
            ViewAs::Icons => self.tile(self.icon_size).height + BETWEEN,
            ViewAs::Tiles => self.fact_tile().height + BETWEEN,
        }
    }

    /// Lines that one row of icons takes. Only titles need lines lower than that.
    pub(super) fn lines_in_row(&self) -> usize {
        if !self.is_grid() || self.rows.groups.is_empty() {
            return 1;
        }
        ((self.row_step() / TITLE).round() as usize).max(1)
    }

    pub(super) fn line_height(&self) -> f32 {
        self.row_step() / self.lines_in_row() as f32
    }
}
