//! Icon files with a folder in one colour, for File Explorer and every other program.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Red, green and blue.
pub type Rgb = [u8; 3];

const SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 256];
/// The drawing is this wide and high, like our folder icon in the app.
const WHOLE: f32 = 30.;
/// Each point is looked at this often in both directions, for soft edges.
const FINE: u32 = 4;

/// Where [`colored_folder`] keeps the icon for a folder in these colours.
pub fn colored_folder_file(store: &Path, back: Rgb, front: Rgb) -> PathBuf {
    let hex = |[red, green, blue]: Rgb| format!("{red:02x}{green:02x}{blue:02x}");
    store.join(format!("folder-{}-{}.ico", hex(back), hex(front)))
}

/// The icon file for a folder in these colours. It is drawn the first time, and kept in `store`.
pub fn colored_folder(store: &Path, back: Rgb, front: Rgb) -> io::Result<PathBuf> {
    let file = colored_folder_file(store, back, front);
    if !file.exists() {
        fs::create_dir_all(store)?;
        // Under another name first, so that a half written file is never used.
        let new = file.with_extension("new");
        fs::write(&new, icon(back, front))?;
        fs::rename(new, &file)?;
    }
    Ok(file)
}

fn icon(back: Rgb, front: Rgb) -> Vec<u8> {
    let pictures: Vec<Vec<u8>> = SIZES.iter().map(|size| picture(*size, back, front)).collect();
    let mut file = Vec::new();
    // Nothing, then "icon", then how many.
    for number in [0, 1, SIZES.len() as u16] {
        file.extend(number.to_le_bytes());
    }
    let mut start = (6 + 16 * SIZES.len()) as u32;
    for (size, picture) in SIZES.iter().zip(&pictures) {
        // 256 is written as 0. Then no palette, one plane and 32 bits.
        file.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((picture.len() as u32).to_le_bytes());
        file.extend(start.to_le_bytes());
        start += picture.len() as u32;
    }
    file.extend(pictures.concat());
    file
}

/// One size: a header, the points from the bottom up, and an empty mask.
fn picture(size: u32, back: Rgb, front: Rgb) -> Vec<u8> {
    let mut all = Vec::new();
    all.extend(40_u32.to_le_bytes());
    // The mask counts as a second picture above the first.
    all.extend(size.to_le_bytes());
    all.extend((size * 2).to_le_bytes());
    all.extend([1, 0, 32, 0]);
    all.extend([0; 24]);
    for y in (0..size).rev() {
        for x in 0..size {
            all.extend(point(x, y, size, back, front));
        }
    }
    all.resize(all.len() + (size.div_ceil(32) * 4 * size) as usize, 0);
    all
}

/// Blue, green, red and how solid it is.
fn point(x: u32, y: u32, size: u32, back: Rgb, front: Rgb) -> [u8; 4] {
    let (mut sum, mut hits) = ([0_u32; 3], 0);
    for part in 0..FINE * FINE {
        let at = |whole: u32, part: u32| (whole as f32 + (part as f32 + 0.5) / FINE as f32) * WHOLE / size as f32;
        let (x, y) = (at(x, part % FINE), at(y, part / FINE));
        if is_folder(x, y) {
            hits += 1;
            let color = if y >= 12.5 { front } else { back };
            for (sum, color) in sum.iter_mut().zip(color) {
                *sum += u32::from(color);
            }
        }
    }
    let [red, green, blue] = sum.map(|sum| sum.checked_div(hits).unwrap_or(0) as u8);
    [blue, green, red, (hits * 255 / (FINE * FINE)) as u8]
}

/// Whether a place of the drawing is part of the folder.
fn is_folder(x: f32, y: f32) -> bool {
    const ROUND: f32 = 2.5;
    let is_cut =
        |corner_x: f32, corner_y: f32, is_beyond: bool| is_beyond && (x - corner_x).hypot(y - corner_y) > ROUND;
    if !(3. ..=27.).contains(&x) || !(5.5..=25.).contains(&y) {
        return false;
    }
    // The tab ends in a slope, one to the right for each one down.
    let is_tab = y < 8.5;
    !(is_tab && x > 6. + y
        || is_cut(5.5, 8., x < 5.5 && y < 8.)
        || is_cut(24.5, 11., x > 24.5 && y < 11.)
        || is_cut(5.5, 22.5, x < 5.5 && y > 22.5)
        || is_cut(24.5, 22.5, x > 24.5 && y > 22.5))
}

#[cfg(test)]
#[path = "../../tests/unit/folders/colored.rs"]
mod tests;
