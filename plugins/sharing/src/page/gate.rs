//! Who may enter: the one phone that scanned the code, and nobody else on the network.

use std::{
    net::IpAddr,
    sync::{Mutex, PoisonError},
};

use crate::{
    crypto::{random, same, text},
    files::Code,
};

pub struct Gate {
    /// In the QR code. Opens the page once.
    secret: String,
    /// Given to the phone that opened it. Needed for everything after that.
    pass: String,
    /// Shown on both screens.
    pub code: String,
    phone: Mutex<Option<IpAddr>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guest {
    /// Has the secret, and nobody has used it yet.
    First,
    /// Has the pass, and calls from the same place as before.
    Known,
    /// Has the secret, but it was used.
    Late,
    Stranger,
}

impl Gate {
    pub fn new() -> Result<Self, Code> {
        let number = u32::from_le_bytes(random()?) % 10_000;
        Ok(Self {
            secret: text(&random::<16>()?),
            pass: text(&random::<16>()?),
            code: format!("{number:04}"),
            phone: Mutex::default(),
        })
    }

    pub fn secret(&self) -> &str {
        &self.secret
    }

    pub fn pass(&self) -> &str {
        &self.pass
    }

    /// `key` is the first part of the path.
    pub fn who(&self, key: &str, from: IpAddr) -> Guest {
        let phone = *self.phone.lock().unwrap_or_else(PoisonError::into_inner);
        // Both are always compared, so the time says nothing.
        let (secret, pass) = (same(key.as_bytes(), self.secret.as_bytes()), same(key.as_bytes(), self.pass.as_bytes()));
        match phone {
            Some(phone) if pass && phone == from => Guest::Known,
            Some(_) if secret => Guest::Late,
            None if secret => Guest::First,
            _ => Guest::Stranger,
        }
    }

    /// Lets the first one in. False when somebody was faster.
    pub fn enter(&self, from: IpAddr) -> bool {
        let mut phone = self.phone.lock().unwrap_or_else(PoisonError::into_inner);
        phone.is_none() && phone.replace(from).is_none()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/page/gate.rs"]
mod tests;
