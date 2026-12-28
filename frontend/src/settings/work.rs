//! The page "Copy and delete".

use backend_core::settings::SameName;

use super::options::{Control::*, Group, Page, Pick, Setting};

pub const PAGE: Page = Page {
    title: "settings.work",
    icon: "copy",
    columns: [
        &[
            Group {
                title: "settings.copying",
                rows: &[
                    Setting {
                        label: "settings.same_name",
                        control: List(&[
                            Pick {
                                label: "settings.ask",
                                is_chosen: |now| now.same_name == SameName::Ask,
                                choose: |new| new.same_name = SameName::Ask,
                            },
                            Pick {
                                label: "settings.keep_both",
                                is_chosen: |now| now.same_name == SameName::KeepBoth,
                                choose: |new| new.same_name = SameName::KeepBoth,
                            },
                            Pick {
                                label: "settings.skip",
                                is_chosen: |now| now.same_name == SameName::Skip,
                                choose: |new| new.same_name = SameName::Skip,
                            },
                            Pick {
                                label: "settings.newer_only",
                                is_chosen: |now| now.same_name == SameName::NewerOnly,
                                choose: |new| new.same_name = SameName::NewerOnly,
                            },
                            Pick {
                                label: "settings.replace",
                                is_chosen: |now| now.same_name == SameName::Replace,
                                choose: |new| new.same_name = SameName::Replace,
                            },
                        ]),
                    },
                    Setting {
                        label: "settings.tell_when_done",
                        control: Switch(|now| now.tell_when_done, |new, is_on| new.tell_when_done = is_on),
                    },
                ],
            },
            Group {
                title: "settings.copying_on_drives",
                rows: &[
                    Setting {
                        label: "settings.verify_copies",
                        control: Switch(|now| now.verify_copies, |new, is_on| new.verify_copies = is_on),
                    },
                    Setting {
                        label: "settings.exact_copies",
                        control: Switch(|now| now.exact_copies, |new, is_on| new.exact_copies = is_on),
                    },
                    Setting {
                        label: "settings.quiet_copies",
                        control: Switch(|now| now.quiet_copies, |new, is_on| new.quiet_copies = is_on),
                    },
                ],
            },
        ],
        &[Group {
            title: "settings.deleting",
            rows: &[
                Setting {
                    label: "settings.ask_before_delete",
                    control: Switch(|now| now.ask_before_delete, |new, is_on| new.ask_before_delete = is_on),
                },
                Setting {
                    label: "settings.use_recycle_bin",
                    control: Switch(|now| now.use_recycle_bin, |new, is_on| new.use_recycle_bin = is_on),
                },
            ],
        }],
    ],
};
