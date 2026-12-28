//! Writes paths as text for other programs.

use std::{
    io,
    path::{Path, PathBuf},
};

use backend_core::items::{PathStyle, path_text};
use backend_system::drives::on_network;

use crate::{Running, shell::Shell};

impl Shell {
    /// Sends the paths as one text, a line for each. An error code when one of them cannot be written this way.
    ///
    /// Relative paths start in `from`. Without it, they start in the project they belong to, which is the nearest
    /// folder that Git knows, or in the folder of the first item.
    pub fn path_text(
        &self,
        paths: Vec<PathBuf>,
        style: PathStyle,
        from: Option<PathBuf>,
    ) -> io::Result<Running<Result<String, &'static str>>> {
        Running::start("path text", move |events, _| {
            let base = match (style, from, paths.first()) {
                (PathStyle::Relative, None, Some(first)) => project(first),
                (_, from, _) => from.unwrap_or_default(),
            };
            let write = |path: &PathBuf| match style {
                PathStyle::Network => path_text(&on_network(path), style, &base),
                _ => path_text(path, style, &base),
            };
            let lines: Option<Vec<String>> = paths.iter().map(write).collect();
            events.send(lines.map(|lines| lines.join("\r\n")).ok_or(reason(style)));
        })
    }
}

fn project(item: &Path) -> PathBuf {
    let folder = item.parent().unwrap_or(item);
    folder.ancestors().find(|folder| folder.join(".git").exists()).unwrap_or(folder).to_owned()
}

fn reason(style: PathStyle) -> &'static str {
    match style {
        PathStyle::Network => "no_network_path",
        PathStyle::Linux => "no_linux_path",
        PathStyle::Web => "no_web_path",
        _ => "no_relative_path",
    }
}

#[cfg(test)]
#[path = "../tests/unit/path_text.rs"]
mod tests;
