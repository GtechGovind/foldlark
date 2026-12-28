//! `undofold-updater`: looks for a newer version and fetches it, only when the app asks.
#![windows_subsystem = "windows"]

fn main() -> std::io::Result<()> {
    plugin_updater::run(&plugin_updater::GITHUB)
}
