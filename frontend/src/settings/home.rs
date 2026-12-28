//! The page "Start and Home".

use backend_core::settings::{NewTab, OpensIn, StartIn};

use super::{
    options::{Control::*, Group, Page, Part, Pick, Range, Setting, Words},
    windows::{KEEP_RUNNING, START_WITH_WINDOWS},
};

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
                    START_WITH_WINDOWS,
                    KEEP_RUNNING,
                ],
            },
            Group {
                title: "settings.home_place",
                rows: &[
                    Setting {
                        label: "settings.home_continue",
                        control: Switch(|now| now.home_continue, |new, is_on| new.home_continue = is_on),
                    },
                    Setting {
                        label: "settings.home_together",
                        control: Switch(|now| now.home_together, |new, is_on| new.home_together = is_on),
                    },
                    Setting {
                        label: "settings.home_devices",
                        control: Switch(|now| now.home_devices, |new, is_on| new.home_devices = is_on),
                    },
                    Setting {
                        label: "settings.home_apps",
                        control: Switch(|now| now.home_apps, |new, is_on| new.home_apps = is_on),
                    },
                    Setting {
                        label: "settings.home_downloads",
                        control: Switch(|now| now.home_downloads, |new, is_on| new.home_downloads = is_on),
                    },
                    Setting {
                        label: "settings.home_recent",
                        control: Switch(|now| now.home_recent, |new, is_on| new.home_recent = is_on),
                    },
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
                    Setting {
                        label: "settings.home_drives",
                        control: Switch(|now| now.home_drives, |new, is_on| new.home_drives = is_on),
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
