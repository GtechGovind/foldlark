//! The keys that show or hide the app from everywhere, on the page "Keys and mouse".

use backend_core::settings::SummonKeys;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, div,
};

use super::{SettingsView, controls::list, draw::row, options::Pick};
use crate::{
    app::summon_is_taken,
    ui::{
        text::t,
        theme::{colors, letters},
    },
};

pub const KEYS: &[Pick] = &[
    Pick {
        label: "settings.off",
        is_chosen: |now| now.summon == SummonKeys::Off,
        choose: |new| new.summon = SummonKeys::Off,
    },
    Pick {
        label: "settings.summon.ctrl_shift_space",
        is_chosen: |now| now.summon == SummonKeys::CtrlShiftSpace,
        choose: |new| new.summon = SummonKeys::CtrlShiftSpace,
    },
    Pick {
        label: "settings.summon.alt_shift_space",
        is_chosen: |now| now.summon == SummonKeys::AltShiftSpace,
        choose: |new| new.summon = SummonKeys::AltShiftSpace,
    },
    Pick {
        label: "settings.summon.windows_shift_e",
        is_chosen: |now| now.summon == SummonKeys::WindowsShiftE,
        choose: |new| new.summon = SummonKeys::WindowsShiftE,
    },
    Pick {
        label: "settings.summon.ctrl_shift_f12",
        is_chosen: |now| now.summon == SummonKeys::CtrlShiftF12,
        choose: |new| new.summon = SummonKeys::CtrlShiftF12,
    },
];

impl SettingsView {
    pub(super) fn summon(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let taken = summon_is_taken(cx).then(|| {
            div()
                .id("summon-taken")
                .debug_selector(|| "summon-taken".into())
                .role(Role::Alert)
                .aria_label(t("settings.summon.taken"))
                .text_size(letters(13., cx))
                .text_color(colors(cx).danger)
                .child(t("settings.summon.taken"))
        });
        div().child(row(t(label), list(label, KEYS, &self.now, cx))).children(taken).into_any_element()
    }
}
