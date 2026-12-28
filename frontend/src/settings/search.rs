//! The page "Search": where Ctrl K looks, and the indexes behind it.

use backend_core::settings::{SearchIn, SearchWith};

use super::options::{Control::*, Group, Page, Part, Pick, Setting};

pub const PAGE: Page = Page {
    title: "settings.search",
    icon: "search",
    columns: [
        &[
            Group {
                title: "settings.look_in",
                rows: &[Setting { label: "settings.look_in", control: Part(Part::Drives) }],
            },
            Group {
                title: "settings.find_group",
                rows: &[
                    Setting {
                        label: "settings.search_apps",
                        control: Switch(|now| now.search_apps, |new, is_on| new.search_apps = is_on),
                    },
                    Setting {
                        label: "settings.search_pages",
                        control: Switch(|now| now.search_pages, |new, is_on| new.search_pages = is_on),
                    },
                    Setting {
                        label: "settings.search_ignored",
                        control: Switch(|now| now.search_ignored, |new, is_on| new.search_ignored = is_on),
                    },
                ],
            },
            Group {
                title: "settings.search_box",
                rows: &[Setting {
                    label: "settings.search_in",
                    control: List(&[
                        Pick {
                            label: "settings.everywhere",
                            is_chosen: |now| now.search_in == SearchIn::Everywhere,
                            choose: |new| new.search_in = SearchIn::Everywhere,
                        },
                        Pick {
                            label: "settings.this_folder",
                            is_chosen: |now| now.search_in == SearchIn::Folder,
                            choose: |new| new.search_in = SearchIn::Folder,
                        },
                    ]),
                }],
            },
        ],
        &[
            Group {
                title: "settings.index",
                rows: &[
                    Setting {
                        label: "settings.search_with",
                        control: List(&[
                            Pick {
                                label: "settings.search_with.own",
                                is_chosen: |now| now.search_with == SearchWith::Own,
                                choose: |new| new.search_with = SearchWith::Own,
                            },
                            Pick {
                                label: "settings.search_with.windows",
                                is_chosen: |now| now.search_with == SearchWith::Windows,
                                choose: |new| new.search_with = SearchWith::Windows,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.index.on",
                        control: Switch(|now| now.index, |new, is_on| new.index = is_on),
                    },
                    Setting { label: "settings.index.names", control: Part(Part::IndexState) },
                ],
            },
            Group {
                title: "settings.text_index",
                rows: &[
                    Setting {
                        label: "settings.text_index.on",
                        control: Switch(|now| now.text_index, |new, is_on| new.text_index = is_on),
                    },
                    Setting { label: "settings.text_index.folders", control: Part(Part::TextFolders) },
                    Setting { label: "settings.text_index.stored", control: Part(Part::TextIndex) },
                ],
            },
            Group {
                title: "settings.explore",
                rows: &[Setting { label: "settings.explore", control: Part(Part::Explore) }],
            },
        ],
    ],
};
