//! Sorts new files in the folders that have rules for it, as long as the app runs.

use backend_engine::rules::{FolderRules, RulesNews};
use gpui::{App, Global, Task};

use super::Backend;
use crate::{transfers, window};

/// The rules that are followed now, and what hears the news.
struct Following(Vec<FolderRules>, #[allow(dead_code, reason = "ends the work when it is dropped")] Task<()>);

impl Global for Following {}

/// Call it at the start and after each change of the settings. The same rules go on undisturbed.
pub fn follow_rules(cx: &mut App) {
    let engine = Backend::engine(cx);
    if engine.is_private {
        // The user's own copy of the app does it, and nothing may move because a private window is open.
        return;
    }
    let rules = engine.settings.read(|settings| settings.folder_rules.clone());
    let is_same = match cx.try_global::<Following>() {
        Some(now) => now.0 == rules,
        None => rules.is_empty(),
    };
    if is_same {
        return;
    }
    let task = if rules.iter().any(|set| set.as_they_arrive) { listen(rules.clone(), cx) } else { Task::ready(()) };
    cx.set_global(Following(rules, task));
}

fn listen(rules: Vec<FolderRules>, cx: &mut App) -> Task<()> {
    let Ok(news) = Backend::engine(cx).rules.follow(rules) else {
        window::tell("window.busy", cx);
        return Task::ready(());
    };
    cx.spawn(async move |cx| {
        while let Some(news) = news.next().await {
            cx.update(|cx| match news {
                // Now it can be undone.
                RulesNews::Sorted(_) => transfers::history_changed(cx),
                RulesNews::Stays("circle") => window::tell("tools.rules.circle", cx),
                RulesNews::Stays(_) => window::tell("tools.rules.stays_there", cx),
            });
        }
    })
}
