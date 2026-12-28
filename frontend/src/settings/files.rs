//! The page "Files and folders": what a folder shows, and how.

use backend_core::{
    items::SortBy,
    settings::{ColumnId, Settings, Terminal, ViewAs},
};

use super::options::{Control::*, Group, Page, Part, Pick, Range, Setting, Words};

fn is_sorted(now: &Settings, by: SortBy, descending: bool) -> bool {
    now.sort_by == by && now.sort_descending == descending
}

pub const PAGE: Page = Page {
    title: "settings.files",
    icon: "folder",
    columns: [
        &[
            Group {
                title: "settings.show",
                rows: &[
                    Setting {
                        label: "settings.show_hidden",
                        control: Switch(|now| now.show_hidden, |new, is_on| new.show_hidden = is_on),
                    },
                    Setting {
                        label: "settings.show_endings",
                        control: Switch(|now| now.show_endings, |new, is_on| new.show_endings = is_on),
                    },
                    Setting {
                        label: "settings.show_checksums",
                        control: Switch(
                            |now| now.shows_column(&ColumnId::Checksum),
                            |new, is_on| new.show_column(&ColumnId::Checksum, is_on),
                        ),
                    },
                    Setting {
                        label: "settings.show_protected",
                        control: Switch(|now| now.show_protected, |new, is_on| new.show_protected = is_on),
                    },
                    Setting {
                        label: "settings.show_git",
                        control: Switch(|now| now.show_git, |new, is_on| new.show_git = is_on),
                    },
                ],
            },
            Group {
                title: "settings.order",
                rows: &[
                    Setting {
                        label: "settings.sort",
                        control: List(&[
                            Pick {
                                label: "settings.sort.name",
                                is_chosen: |now| is_sorted(now, SortBy::Name, false),
                                choose: |new| (new.sort_by, new.sort_descending) = (SortBy::Name, false),
                            },
                            Pick {
                                label: "settings.sort.name_back",
                                is_chosen: |now| is_sorted(now, SortBy::Name, true),
                                choose: |new| (new.sort_by, new.sort_descending) = (SortBy::Name, true),
                            },
                            Pick {
                                label: "settings.sort.newest",
                                is_chosen: |now| is_sorted(now, SortBy::Date, true),
                                choose: |new| (new.sort_by, new.sort_descending) = (SortBy::Date, true),
                            },
                            Pick {
                                label: "settings.sort.oldest",
                                is_chosen: |now| is_sorted(now, SortBy::Date, false),
                                choose: |new| (new.sort_by, new.sort_descending) = (SortBy::Date, false),
                            },
                            Pick {
                                label: "settings.sort.type",
                                is_chosen: |now| is_sorted(now, SortBy::Type, false),
                                choose: |new| (new.sort_by, new.sort_descending) = (SortBy::Type, false),
                            },
                            Pick {
                                label: "settings.sort.type_back",
                                is_chosen: |now| is_sorted(now, SortBy::Type, true),
                                choose: |new| (new.sort_by, new.sort_descending) = (SortBy::Type, true),
                            },
                            Pick {
                                label: "settings.sort.largest",
                                is_chosen: |now| is_sorted(now, SortBy::Size, true),
                                choose: |new| (new.sort_by, new.sort_descending) = (SortBy::Size, true),
                            },
                            Pick {
                                label: "settings.sort.smallest",
                                is_chosen: |now| is_sorted(now, SortBy::Size, false),
                                choose: |new| (new.sort_by, new.sort_descending) = (SortBy::Size, false),
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.group",
                        control: List(&[
                            Pick {
                                label: "settings.group_none",
                                is_chosen: |now| now.group_by.is_none(),
                                choose: |new| new.group_by = None,
                            },
                            Pick {
                                label: "settings.group_date",
                                is_chosen: |now| now.group_by == Some(SortBy::Date),
                                choose: |new| new.group_by = Some(SortBy::Date),
                            },
                            Pick {
                                label: "settings.group_type",
                                is_chosen: |now| now.group_by == Some(SortBy::Type),
                                choose: |new| new.group_by = Some(SortBy::Type),
                            },
                            Pick {
                                label: "settings.group_size",
                                is_chosen: |now| now.group_by == Some(SortBy::Size),
                                choose: |new| new.group_by = Some(SortBy::Size),
                            },
                            Pick {
                                label: "settings.group_name",
                                is_chosen: |now| now.group_by == Some(SortBy::Name),
                                choose: |new| new.group_by = Some(SortBy::Name),
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.folders_first",
                        control: Switch(|now| now.folders_first, |new, is_on| new.folders_first = is_on),
                    },
                ],
            },
            Group {
                title: "settings.menus",
                rows: &[
                    Setting {
                        label: "settings.other_menus",
                        control: Switch(|now| now.other_menus, |new, is_on| new.other_menus = is_on),
                    },
                    Setting { label: "settings.add_ons", control: Part(super::options::Part::AddOns) },
                ],
            },
            Group {
                title: "settings.terminals",
                rows: &[Setting {
                    label: "settings.terminal",
                    control: List(&[
                        Pick {
                            label: "settings.terminal.automatic",
                            is_chosen: |now| now.terminal == Terminal::Automatic,
                            choose: |new| new.terminal = Terminal::Automatic,
                        },
                        Pick {
                            label: "settings.terminal.powershell",
                            is_chosen: |now| now.terminal == Terminal::PowerShell,
                            choose: |new| new.terminal = Terminal::PowerShell,
                        },
                        Pick {
                            label: "settings.terminal.prompt",
                            is_chosen: |now| now.terminal == Terminal::CommandPrompt,
                            choose: |new| new.terminal = Terminal::CommandPrompt,
                        },
                        Pick {
                            label: "settings.terminal.linux",
                            is_chosen: |now| now.terminal == Terminal::Linux,
                            choose: |new| new.terminal = Terminal::Linux,
                        },
                    ]),
                }],
            },
            Group {
                title: "settings.photos",
                rows: &[
                    Setting { label: "settings.photo_folders", control: Part(Part::PhotoFolders) },
                    Setting { label: "settings.import_folder", control: Part(Part::ImportFolder) },
                ],
            },
            Group {
                title: "settings.other_apps",
                rows: &[Setting { label: "settings.editor", control: Part(Part::Editor) }],
            },
        ],
        &[
            Group {
                title: "settings.layout",
                rows: &[
                    Setting {
                        label: "settings.remember_views",
                        control: Switch(|now| now.remember_views, |new, is_on| new.remember_views = is_on),
                    },
                    Setting {
                        label: "settings.open_as",
                        control: List(&[
                            Pick {
                                label: "settings.as_list",
                                is_chosen: |now| now.open_as == ViewAs::Rows,
                                choose: |new| new.open_as = ViewAs::Rows,
                            },
                            Pick {
                                label: "settings.as_names",
                                is_chosen: |now| now.open_as == ViewAs::Names,
                                choose: |new| new.open_as = ViewAs::Names,
                            },
                            Pick {
                                label: "settings.as_icons",
                                is_chosen: |now| now.open_as == ViewAs::Icons,
                                choose: |new| new.open_as = ViewAs::Icons,
                            },
                            Pick {
                                label: "settings.as_tiles",
                                is_chosen: |now| now.open_as == ViewAs::Tiles,
                                choose: |new| new.open_as = ViewAs::Tiles,
                            },
                            Pick {
                                label: "settings.as_columns",
                                is_chosen: |now| now.open_as == ViewAs::Columns,
                                choose: |new| new.open_as = ViewAs::Columns,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.icon_size",
                        control: Slider(Range {
                            least: 64,
                            most: 192,
                            step: 8,
                            is_doubling: false,
                            read: |now| now.icon_size,
                            write: |new, value| new.icon_size = value,
                            words: Words::Pixels,
                        }),
                    },
                    Setting {
                        label: "settings.full_dates",
                        control: Switch(|now| now.full_dates, |new, is_on| new.full_dates = is_on),
                    },
                    Setting {
                        label: "settings.mark_new",
                        control: Switch(|now| now.mark_new, |new, is_on| new.mark_new = is_on),
                    },
                    Setting {
                        label: "settings.mark_large",
                        control: Switch(|now| now.mark_large, |new, is_on| new.mark_large = is_on),
                    },
                    Setting {
                        label: "settings.mark_types",
                        control: Switch(|now| now.mark_types, |new, is_on| new.mark_types = is_on),
                    },
                    Setting {
                        label: "settings.details",
                        control: Switch(|now| now.show_details, |new, is_on| new.show_details = is_on),
                    },
                    Setting {
                        label: "settings.free_space",
                        control: Switch(|now| now.show_free_space, |new, is_on| new.show_free_space = is_on),
                    },
                ],
            },
            Group {
                title: "settings.toolbar",
                rows: &[Setting { label: "settings.toolbar.buttons", control: Part(Part::Toolbar) }],
            },
        ],
    ],
};
