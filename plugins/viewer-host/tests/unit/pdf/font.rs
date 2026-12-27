use super::*;
use crate::samples;

fn read(font: &str, codes: &[u8]) -> (String, f32) {
    let mut objects = samples::pages(&[]);
    objects[2] = font.as_bytes().to_vec();
    objects.push(samples::stream(
        "",
        b"1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <0003> <00660069> endbfchar
          2 beginbfrange <0010> <0012> <0041> <0020> <0021> [<0058> <D83DDE00>] endbfrange",
    ));
    let store = Store::new(samples::pdf_of(&objects, ""), "").unwrap();
    let font = Font::new(store.resolve(&Object::Reference(3)).dict().unwrap(), &store);
    let letters: Vec<_> = font.read(codes).collect();
    (letters.iter().map(|letter| letter.text.as_str()).collect(), letters.iter().map(|letter| letter.width).sum())
}

#[test]
fn the_list_of_the_font_wins() {
    let font = "<</Type/Font/Subtype/Type0/Encoding/Identity-H/ToUnicode 4 0 R
        /DescendantFonts[<</DW 500/W[3 [600] 16 18 250]>>]>>";
    let (text, width) = read(font, &[0, 3, 0, 0x10, 0, 0x12, 0, 0x20, 0, 0x21]);
    assert_eq!(text, "fiACX😀");
    assert!((width - (0.6 + 0.25 * 2. + 0.5 * 2.)).abs() < 1e-5);
}

#[test]
fn codes_of_one_byte_follow_their_list() {
    let font = "<</Type/Font/Subtype/Type1/BaseFont/X/FirstChar 65/Widths[500 700]
        /Encoding<</BaseEncoding/MacRomanEncoding/Differences[66/eacute/uni20AC 200/f_unknown]>>>>";
    let (text, width) = read(font, b"ABC\x8A\xC8");
    assert_eq!(text, "Aé€ä");
    assert!((width - (0.5 + 0.7 + 0.5 * 3.)).abs() < 1e-5);
}

#[test]
fn common_fonts_have_widths_without_saying_them() {
    let font = "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>";
    let (text, width) = read(font, b"Hi \x80");
    assert_eq!(text, "Hi €");
    assert!((width - (0.722 + 0.222 + 0.278 + 0.5)).abs() < 1e-5);
}
