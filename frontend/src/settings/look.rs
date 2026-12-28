//! The page "Look": colours, glass, movement and sizes.

use backend_core::settings::{Blur, Language, Motion, Theme, Touch};

use super::options::{Control::*, Group, Page, Part, Pick, Range, Setting, Words};

const BLUR: [Blur; 4] = [Blur::Off, Blur::Low, Blur::Medium, Blur::High];

pub const PAGE: Page = Page {
    title: "settings.look",
    icon: "palette",
    columns: [
        &[
            Group {
                title: "settings.texts",
                rows: &[Setting {
                    label: "settings.language",
                    control: List(&[
                        Pick {
                            label: "settings.automatic",
                            is_chosen: |now| now.language == Language::Automatic,
                            choose: |new| new.language = Language::Automatic,
                        },
                        Pick {
                            label: "settings.language.english",
                            is_chosen: |now| now.language == Language::English,
                            choose: |new| new.language = Language::English,
                        },
                        Pick {
                            label: "settings.language.german",
                            is_chosen: |now| now.language == Language::German,
                            choose: |new| new.language = Language::German,
                        },
                    ]),
                }],
            },
            Group {
                title: "settings.colour",
                rows: &[
                    Setting {
                        label: "settings.theme",
                        control: Choice(&[
                            Pick {
                                label: "settings.automatic",
                                is_chosen: |now| now.theme == Theme::Automatic,
                                choose: |new| new.theme = Theme::Automatic,
                            },
                            Pick {
                                label: "settings.light",
                                is_chosen: |now| now.theme == Theme::Light,
                                choose: |new| new.theme = Theme::Light,
                            },
                            Pick {
                                label: "settings.dark",
                                is_chosen: |now| now.theme == Theme::Dark,
                                choose: |new| new.theme = Theme::Dark,
                            },
                        ]),
                    },
                    Setting { label: "settings.own_theme", control: Part(Part::OwnTheme) },
                    Setting { label: "settings.accent", control: Accent },
                    Setting {
                        label: "settings.folders",
                        control: Choice(&[
                            Pick {
                                label: "settings.yellow",
                                is_chosen: |now| !now.accent_folders,
                                choose: |new| new.accent_folders = false,
                            },
                            Pick {
                                label: "settings.accent",
                                is_chosen: |now| now.accent_folders,
                                choose: |new| new.accent_folders = true,
                            },
                        ]),
                    },
                ],
            },
            Group {
                title: "settings.glass",
                rows: &[
                    Setting {
                        label: "settings.blur",
                        control: Slider(Range {
                            least: 0,
                            most: 3,
                            step: 1,
                            is_doubling: false,
                            read: |now| BLUR.iter().position(|blur| *blur == now.blur).unwrap_or(0) as u16,
                            write: |new, value| new.blur = BLUR[usize::from(value.min(3))],
                            words: Words::Names(&["settings.off", "settings.low", "settings.medium", "settings.high"]),
                        }),
                    },
                    Setting {
                        label: "settings.see_through",
                        control: Slider(Range {
                            least: 0,
                            most: 60,
                            step: 1,
                            is_doubling: false,
                            read: |now| now.see_through,
                            write: |new, value| new.see_through = value,
                            words: Words::Percent,
                        }),
                    },
                    Setting {
                        label: "settings.shadow",
                        control: Slider(Range {
                            least: 0,
                            most: 100,
                            step: 1,
                            is_doubling: false,
                            read: |now| now.shadow,
                            write: |new, value| new.shadow = value,
                            words: Words::Percent,
                        }),
                    },
                ],
            },
            Group {
                title: "settings.motion",
                rows: &[
                    Setting {
                        label: "settings.motion",
                        control: Switch(
                            |now| now.motion == Motion::Automatic,
                            |new, is_on| new.motion = if is_on { Motion::Automatic } else { Motion::Off },
                        ),
                    },
                    Setting {
                        label: "settings.motion_speed",
                        control: Slider(Range {
                            least: 50,
                            most: 200,
                            step: 10,
                            is_doubling: true,
                            read: |now| now.motion_speed,
                            write: |new, value| new.motion_speed = value,
                            words: Words::Times,
                        }),
                    },
                    Setting {
                        label: "settings.movement",
                        control: Slider(Range {
                            least: 0,
                            most: 100,
                            step: 1,
                            is_doubling: false,
                            read: |now| now.movement,
                            write: |new, value| new.movement = value,
                            words: Words::Percent,
                        }),
                    },
                ],
            },
        ],
        &[
            Group { title: "", rows: &[Setting { label: "", control: Part(Part::Sample) }] },
            Group {
                title: "settings.size",
                rows: &[
                    Setting {
                        label: "settings.text_size",
                        control: Slider(Range {
                            least: 12,
                            most: 20,
                            step: 1,
                            is_doubling: false,
                            read: |now| now.text_size,
                            write: |new, value| new.text_size = value,
                            words: Words::Pixels,
                        }),
                    },
                    Setting {
                        label: "settings.row_height",
                        control: Slider(Range {
                            least: 28,
                            most: 60,
                            step: 1,
                            is_doubling: false,
                            read: |now| now.row_height,
                            write: |new, value| new.row_height = value,
                            words: Words::Pixels,
                        }),
                    },
                    Setting {
                        label: "settings.touch",
                        control: Choice(&[
                            Pick {
                                label: "settings.automatic",
                                is_chosen: |now| now.touch == Touch::Automatic,
                                choose: |new| new.touch = Touch::Automatic,
                            },
                            Pick {
                                label: "settings.on",
                                is_chosen: |now| now.touch == Touch::On,
                                choose: |new| new.touch = Touch::On,
                            },
                            Pick {
                                label: "settings.off",
                                is_chosen: |now| now.touch == Touch::Off,
                                choose: |new| new.touch = Touch::Off,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.corners",
                        control: Slider(Range {
                            least: 0,
                            most: 28,
                            step: 1,
                            is_doubling: false,
                            read: |now| now.corners,
                            write: |new, value| new.corners = value,
                            words: Words::Pixels,
                        }),
                    },
                    Setting {
                        label: "settings.sidebar_width",
                        control: Slider(Range {
                            least: 180,
                            most: 360,
                            step: 4,
                            is_doubling: false,
                            read: |now| now.sidebar_width,
                            write: |new, value| new.sidebar_width = value,
                            words: Words::Pixels,
                        }),
                    },
                    Setting {
                        label: "settings.terminal_height",
                        control: Slider(Range {
                            least: 120,
                            most: 600,
                            step: 20,
                            is_doubling: false,
                            read: |now| now.terminal_height,
                            write: |new, value| new.terminal_height = value,
                            words: Words::Pixels,
                        }),
                    },
                ],
            },
        ],
    ],
};
