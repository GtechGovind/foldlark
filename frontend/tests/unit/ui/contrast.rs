use super::*;

/// The four contrast themes that come with Windows 11: Aquatic, Desert, Dusk and Night sky.
const THEMES: [[u32; 6]; 4] = [
    [0x20_2020, 0xFF_FFFF, 0x20_2020, 0x8E_E3F0, 0x26_3B50, 0x75_E9FC],
    [0xFF_FAEF, 0x3D_3D3D, 0xFF_FAEF, 0x90_3909, 0xFF_F5E3, 0x1C_5E75],
    [0x2D_3236, 0xFF_FFFF, 0x2D_3236, 0xA1_BFDE, 0x21_2D3B, 0x70_EBDE],
    [0x00_0000, 0xFF_FFFF, 0x00_0000, 0xD6_B4FD, 0x2B_2B2B, 0x80_80FF],
];

#[test]
fn everything_can_be_read_in_every_contrast_theme() {
    for [window, text, button, selected, on_selected, link] in THEMES {
        let colors = colors(&ContrastColors { window, text, button, selected, on_selected, link });
        assert_eq!((colors.panel, colors.text, colors.accent), (rgb(window), rgb(text), rgb(selected)));
        assert_eq!(colors.dark, window != 0xFF_FAEF);
        for behind in [colors.frame, colors.background, colors.panel, colors.raised, colors.selected, colors.line] {
            assert!(contrast(colors.text, behind) >= 4.5, "{window:06X} {behind:?}");
        }
        for behind in [colors.panel, colors.raised, colors.selected] {
            assert!(contrast(colors.accent_text, behind) >= 4.5, "{window:06X} {behind:?}");
        }
        assert!(contrast(colors.on_accent, colors.accent) >= 4.5, "{window:06X}");
        // The selected row and the edges stand out.
        assert!(contrast(colors.selected, colors.panel) >= 1.3, "{window:06X} {:?}", colors.selected);
        assert!(contrast(colors.line, colors.panel) >= 1.5, "{window:06X} {:?}", colors.line);
        assert!(contrast(colors.folder_front, colors.panel) >= 3., "{window:06X}");
    }
}

#[test]
fn an_own_contrast_theme_with_odd_colours_still_shows_its_texts() {
    // Yellow on blue, with a link that is hard to see.
    let odd = ContrastColors {
        window: 0x00_00FF,
        text: 0xFF_FF00,
        button: 0,
        selected: 0xFF_FFFF,
        on_selected: 0,
        link: 0x33_33FF,
    };
    let colors = colors(&odd);
    assert!(contrast(colors.accent_text, colors.panel) >= 4.5);
    assert!(contrast(colors.text, colors.selected) >= 4.5);
}
