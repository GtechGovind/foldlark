//! The page "Preview".

use super::options::{Control::*, Group, Page, Range, Setting, Words};

pub const PAGE: Page = Page {
    title: "settings.preview",
    icon: "eye",
    columns: [
        &[Group {
            title: "settings.pictures",
            rows: &[Setting {
                label: "settings.thumbnails",
                control: Switch(|now| now.thumbnails, |new, is_on| new.thumbnails = is_on),
            }],
        }],
        &[Group {
            title: "settings.text",
            rows: &[Setting {
                label: "settings.code_text_size",
                control: Slider(Range {
                    least: 10,
                    most: 24,
                    step: 1,
                    is_doubling: false,
                    read: |now| now.code_text_size,
                    write: |new, value| new.code_text_size = value,
                    words: Words::Pixels,
                }),
            }],
        }],
    ],
};
