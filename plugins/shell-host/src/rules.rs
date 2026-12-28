//! Which add-ons an administrator allows. Windows' own rules, which File Explorer follows too.

use backend_system::shell::{registry::Key, rules::is_set};
use windows::core::GUID;

use crate::add_ons::parse;

const EXTENSIONS: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions";

pub struct Rules {
    blocked: Vec<GUID>,
    /// Only these. `None` when all others are allowed.
    approved: Option<Vec<GUID>>,
}

impl Rules {
    pub fn now() -> Self {
        let listed = |name: &str| {
            let path = format!(r"{EXTENSIONS}\{name}");
            let keys = [Key::of_machine(), Key::of_user()].into_iter().filter_map(|root| root.open(&path).ok()?);
            keys.flat_map(|key| key.value_names()).filter_map(|name| parse(&name)).collect()
        };
        Self {
            blocked: listed("Blocked"),
            approved: is_set("EnforceShellExtensionSecurity").then(|| listed("Approved")),
        }
    }

    pub fn allows(&self, class: &GUID) -> bool {
        !self.blocked.contains(class) && self.approved.as_ref().is_none_or(|approved| approved.contains(class))
    }
}

#[cfg(test)]
#[path = "../tests/unit/rules.rs"]
mod tests;
