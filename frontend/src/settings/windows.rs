//! The page "Windows": in place of File Explorer, what comes from outside, and the app itself.

use super::options::{Control::*, Group, Page, Part, Setting};

pub const PAGE: Page = Page {
    title: "settings.windows",
    icon: "monitor",
    columns: [
        &[
            Group {
                title: "settings.main_app",
                rows: &[
                    Setting { label: "settings.takeover", control: Part(Part::Takeover) },
                    Setting { label: "settings.autoplay", control: Part(Part::AutoPlay) },
                    Setting { label: "settings.import", control: Part(Part::FromExplorer) },
                ],
            },
            Group {
                title: "settings.sharing",
                rows: &[Setting {
                    label: "settings.receive_nearby",
                    control: Switch(|now| now.receive_nearby, |new, is_on| new.receive_nearby = is_on),
                }],
            },
        ],
        &[
            Group {
                title: "settings.other_apps",
                rows: &[Setting {
                    label: "settings.dialog_folders",
                    control: Switch(|now| now.dialog_folders, |new, is_on| new.dialog_folders = is_on),
                }],
            },
            Group {
                title: "settings.app",
                rows: &[
                    Setting { label: "settings.version", control: Part(Part::Version) },
                    Setting { label: "settings.look_for_updates", control: Part(Part::DailyLook) },
                    Setting { label: "settings.file", control: Part(Part::SettingsFile) },
                    Setting { label: "settings.carry", control: Part(Part::Carry) },
                    Setting { label: "settings.share", control: Part(Part::SharedFolder) },
                    Setting { label: "settings.all", control: Part(Part::Reset) },
                    Setting { label: "settings.quit", control: Part(Part::Quit) },
                ],
            },
            Group {
                title: "settings.wrong",
                rows: &[
                    Setting { label: "settings.diagnostics", control: Part(Part::Diagnostics) },
                    Setting {
                        label: "settings.show_frame_times",
                        control: Switch(|now| now.show_frame_times, |new, is_on| new.show_frame_times = is_on),
                    },
                ],
            },
        ],
    ],
};
