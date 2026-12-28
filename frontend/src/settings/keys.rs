//! The page "Keys and mouse".

use backend_core::settings::{Backspace, OpensIn, Typing};

use super::options::{Control::*, Group, Page, Part, Pick, Range, Setting, Words};

pub const PAGE: Page = Page {
    title: "settings.keys",
    icon: "mouse",
    columns: [
        &[
            Group {
                title: "settings.mouse",
                rows: &[
                    Setting {
                        label: "settings.open_with",
                        control: Choice(&[
                            Pick {
                                label: "settings.one_click",
                                is_chosen: |now| now.one_click,
                                choose: |new| new.one_click = true,
                            },
                            Pick {
                                label: "settings.two_clicks",
                                is_chosen: |now| !now.one_click,
                                choose: |new| new.one_click = false,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.middle_click",
                        control: Choice(&[
                            Pick {
                                label: "settings.in_tab",
                                is_chosen: |now| now.middle_click == OpensIn::Tab,
                                choose: |new| new.middle_click = OpensIn::Tab,
                            },
                            Pick {
                                label: "settings.in_window",
                                is_chosen: |now| now.middle_click == OpensIn::Window,
                                choose: |new| new.middle_click = OpensIn::Window,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.side_buttons",
                        control: Switch(|now| now.side_buttons, |new, is_on| new.side_buttons = is_on),
                    },
                    Setting {
                        label: "settings.empty_goes_up",
                        control: Switch(|now| now.empty_goes_up, |new, is_on| new.empty_goes_up = is_on),
                    },
                    Setting {
                        label: "settings.stack_scroll",
                        control: Switch(|now| now.stack_scroll, |new, is_on| new.stack_scroll = is_on),
                    },
                ],
            },
            Group {
                title: "settings.touchpad",
                rows: &[
                    Setting {
                        label: "settings.swipe",
                        control: Switch(|now| now.swipe, |new, is_on| new.swipe = is_on),
                    },
                    Setting {
                        label: "settings.swipe_distance",
                        control: Slider(Range {
                            least: 60,
                            most: 240,
                            step: 10,
                            is_doubling: false,
                            read: |now| now.swipe_distance,
                            write: |new, value| new.swipe_distance = value,
                            words: Words::Names(&[
                                "settings.shortest",
                                "settings.short",
                                "settings.long",
                                "settings.longest",
                            ]),
                        }),
                    },
                ],
            },
        ],
        &[
            Group {
                title: "settings.keyboard",
                rows: &[
                    Setting {
                        label: "settings.backspace",
                        control: Choice(&[
                            Pick {
                                label: "settings.goes_back",
                                is_chosen: |now| now.backspace == Backspace::Back,
                                choose: |new| new.backspace = Backspace::Back,
                            },
                            Pick {
                                label: "settings.goes_up",
                                is_chosen: |now| now.backspace == Backspace::Up,
                                choose: |new| new.backspace = Backspace::Up,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.typing",
                        control: Choice(&[
                            Pick {
                                label: "settings.jumps",
                                is_chosen: |now| now.typing == Typing::Jump,
                                choose: |new| new.typing = Typing::Jump,
                            },
                            Pick {
                                label: "settings.filters",
                                is_chosen: |now| now.typing == Typing::Filter,
                                choose: |new| new.typing = Typing::Filter,
                            },
                        ]),
                    },
                ],
            },
            Group {
                title: "settings.everywhere_keys",
                rows: &[Setting { label: "settings.summon", control: Part(Part::Summon) }],
            },
            Group {
                title: "settings.shortcuts",
                rows: &[Setting { label: "settings.all_shortcuts", control: Part(Part::Shortcuts) }],
            },
        ],
    ],
};
