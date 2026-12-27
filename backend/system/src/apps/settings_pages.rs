/// A page of Windows Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsPage {
    /// A short fixed word. The name people read is in `assets/languages`.
    pub code: &'static str,
    /// Opening this address shows the page.
    pub address: &'static str,
}

const fn page(code: &'static str, address: &'static str) -> SettingsPage {
    SettingsPage { code, address }
}

/// The pages people look for most. Addresses are from Microsoft's `ms-settings:` list.
pub const SETTINGS_PAGES: &[SettingsPage] = &[
    page("about", "ms-settings:about"),
    page("apps", "ms-settings:appsfeatures"),
    page("background", "ms-settings:personalization-background"),
    page("bluetooth", "ms-settings:bluetooth"),
    page("camera_privacy", "ms-settings:privacy-webcam"),
    page("clipboard", "ms-settings:clipboard"),
    page("colors", "ms-settings:colors"),
    page("date_time", "ms-settings:dateandtime"),
    page("default_apps", "ms-settings:defaultapps"),
    page("display", "ms-settings:display"),
    page("ethernet", "ms-settings:network-ethernet"),
    page("keyboard", "ms-settings:easeofaccess-keyboard"),
    page("language", "ms-settings:regionlanguage"),
    page("lock_screen", "ms-settings:lockscreen"),
    page("microphone_privacy", "ms-settings:privacy-microphone"),
    page("mouse", "ms-settings:mousetouchpad"),
    page("network", "ms-settings:network-status"),
    page("night_light", "ms-settings:nightlight"),
    page("notifications", "ms-settings:notifications"),
    page("power", "ms-settings:powersleep"),
    page("printers", "ms-settings:printers"),
    page("sign_in", "ms-settings:signinoptions"),
    page("sound", "ms-settings:sound"),
    page("startup_apps", "ms-settings:startupapps"),
    page("storage", "ms-settings:storagesense"),
    page("taskbar", "ms-settings:taskbar"),
    page("themes", "ms-settings:themes"),
    page("update", "ms-settings:windowsupdate"),
    page("vpn", "ms-settings:network-vpn"),
    page("wifi", "ms-settings:network-wifi"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_listed_once_and_only_opens_settings() {
        // In order of code, so a second one would stand next to the first.
        assert!(SETTINGS_PAGES.is_sorted_by(|a, b| a.code < b.code));
        assert!(SETTINGS_PAGES.iter().all(|page| page.address.starts_with("ms-settings:")));
    }
}
