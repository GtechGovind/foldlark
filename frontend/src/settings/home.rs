//! The page "Start and Home".

use backend_core::settings::{NewTab, OpensIn, StartIn};

use super::options::{Control::*, Group, Page, Part, Pick, Range, Setting, Words};

pub const PAGE: Page = Page {
    title: "settings.home",
    icon: "home",
    columns: [
        &[
            Group {
                title: "settings.start",
                rows: &[
                    Setting {
                        label: "settings.start_in",
                        control: List(&[
                            Pick {
                                label: "settings.last_tabs",
                                is_chosen: |now| now.start_in == StartIn::LastTime,
                                choose: |new| new.start_in = StartIn::LastTime,
                            },
                            Pick {
                                label: "settings.home_place",
                                is_chosen: |now| now.start_in == StartIn::Home,
                                choose: |new| new.start_in = StartIn::Home,
                            },
                            Pick {
                                label: "settings.downloads",
                                is_chosen: |now| now.start_in == StartIn::Downloads,
                                choose: |new| new.start_in = StartIn::Downloads,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.start_with_windows",
                        control: Switch(|now| now.start_with_windows, |new, is_on| new.start_with_windows = is_on),
                    },
                    Setting {
                        label: "settings.keep_running",
                        control: Switch(|now| now.keep_running, |new, is_on| new.keep_running = is_on),
                    },
                ],
            },
            Group {
                title: "settings.home_place",
                rows: &[
                    Setting {
                        label: "settings.show_home",
                        control: Switch(|now| now.show_home, |new, is_on| new.show_home = is_on),
                    },
                    Setting { label: "settings.home_parts", control: Part(Part::HomeParts) },
                    Setting {
                        label: "settings.recent_files",
                        control: Slider(Range {
                            least: 4,
                            most: 20,
                            step: 1,
                            is_doubling: false,
                            read: |now| now.recent_files,
                            write: |new, value| new.recent_files = value,
                            words: Words::Number,
                        }),
                    },
                ],
            },
        ],
        &[
            Group {
                title: "settings.tabs",
                rows: &[
                    Setting {
                        label: "settings.new_tab",
                        control: List(&[
                            Pick {
                                label: "settings.home_place",
                                is_chosen: |now| now.new_tab == NewTab::Home,
                                choose: |new| new.new_tab = NewTab::Home,
                            },
                            Pick {
                                label: "settings.same_folder",
                                is_chosen: |now| now.new_tab == NewTab::SameFolder,
                                choose: |new| new.new_tab = NewTab::SameFolder,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.from_outside",
                        control: Choice(&[
                            Pick {
                                label: "settings.in_tab",
                                is_chosen: |now| now.from_outside == OpensIn::Tab,
                                choose: |new| new.from_outside = OpensIn::Tab,
                            },
                            Pick {
                                label: "settings.in_window",
                                is_chosen: |now| now.from_outside == OpensIn::Window,
                                choose: |new| new.from_outside = OpensIn::Window,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.double_click_tab",
                        control: Switch(
                            |now| now.double_click_closes_tab,
                            |new, is_on| new.double_click_closes_tab = is_on,
                        ),
                    },
                ],
            },
            Group {
                title: "settings.never",
                rows: &[Setting { label: "settings.never.folders", control: Part(Part::Never) }],
            },
        ],
    ],
};
