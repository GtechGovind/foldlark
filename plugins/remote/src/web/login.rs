//! Proves to a web server who the user is, in the way that the server wants.

use backend_system::security::hash::{Kind, hash, hex};
use plugin_api::remote::codes::WRONG_PASSWORD;

use crate::session::{FAILED, Problem};

pub const REFUSED: Problem = WRONG_PASSWORD;

pub struct Login {
    pub user: String,
    pub secret: String,
    way: Way,
}

enum Way {
    /// The server has not asked yet.
    Unknown,
    Basic,
    Digest {
        realm: String,
        nonce: String,
        opaque: Option<String>,
        has_quality: bool,
        kind: Kind,
        uses: u32,
    },
}

impl Login {
    pub fn new(user: String, secret: String) -> Self {
        Self { user, secret, way: Way::Unknown }
    }

    /// Learns from what the server asks for. False when there is no way that we know, or when it says no again.
    pub fn learn(&mut self, asked: &[String]) -> bool {
        let digest = asked.iter().filter_map(|asked| strip(asked, "digest ")).find_map(|facts| {
            let kind = match fact(facts, "algorithm").as_deref() {
                None | Some("MD5") => Kind::Md5,
                Some("SHA-256") => Kind::Sha256,
                _ => return None,
            };
            let quality = fact(facts, "qop");
            let has_auth = quality.as_deref().is_some_and(|all| all.split(',').any(|one| one.trim() == "auth"));
            if quality.is_some() && !has_auth {
                return None;
            }
            let is_old = fact(facts, "stale").is_some_and(|stale| stale.eq_ignore_ascii_case("true"));
            let (realm, nonce) = (fact(facts, "realm")?, fact(facts, "nonce")?);
            let opaque = fact(facts, "opaque");
            Some((Way::Digest { realm, nonce, opaque, has_quality: has_auth, kind, uses: 0 }, is_old))
        });
        // The better way first: it does not show the password.
        if let Some((way, is_old)) = digest {
            // The same question again means that the answer was wrong, unless only its number was too old.
            let is_new = is_old || !matches!(self.way, Way::Digest { .. });
            self.way = way;
            return is_new;
        }
        let is_new = !matches!(self.way, Way::Basic) && asked.iter().any(|asked| strip(asked, "basic").is_some());
        if is_new {
            self.way = Way::Basic;
        }
        is_new
    }

    /// The header for one request.
    pub fn header(&mut self, verb: &str, address: &str) -> Result<Option<String>, Problem> {
        match &mut self.way {
            Way::Unknown => Ok(None),
            Way::Basic => Ok(Some(format!("Basic {}", base64(format!("{}:{}", self.user, self.secret).as_bytes())))),
            Way::Digest { realm, nonce, opaque, has_quality, kind, uses } => {
                *uses += 1;
                let sum = |text: String| hash(*kind, text.as_bytes()).map(|sum| hex(&sum)).map_err(|_| FAILED);
                let who = sum(format!("{}:{realm}:{}", self.user, self.secret))?;
                let what = sum(format!("{verb}:{address}"))?;
                // Our own number only has to be another one each time.
                let own = sum(format!("{:?}{uses}{who}", std::time::SystemTime::now()))?;
                let proof = if *has_quality {
                    sum(format!("{who}:{nonce}:{uses:08x}:{own}:auth:{what}"))?
                } else {
                    sum(format!("{who}:{nonce}:{what}"))?
                };
                let name = if *kind == Kind::Md5 { "MD5" } else { "SHA-256" };
                let quote = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
                let mut header = format!(
                    "Digest username=\"{}\", realm=\"{}\", nonce=\"{nonce}\", uri=\"{address}\", algorithm={name}, \
                     response=\"{proof}\"",
                    quote(&self.user),
                    quote(realm),
                );
                if *has_quality {
                    header += &format!(", qop=auth, nc={uses:08x}, cnonce=\"{own}\"");
                }
                if let Some(opaque) = opaque {
                    header += &format!(", opaque=\"{opaque}\"");
                }
                Ok(Some(header))
            }
        }
    }
}

fn strip<'a>(asked: &'a str, way: &str) -> Option<&'a str> {
    asked.get(..way.len()).filter(|start| start.eq_ignore_ascii_case(way)).map(|_| &asked[way.len()..])
}

/// Such as `realm` in `realm="a \"b\"", nonce=c`.
fn fact(facts: &str, name: &str) -> Option<String> {
    let mut rest = facts;
    loop {
        let (own, value) = rest.trim_start_matches([',', ' ']).split_once('=')?;
        let mut text = String::new();
        if let Some(quoted) = value.strip_prefix('"') {
            let mut letters = quoted.char_indices();
            loop {
                match letters.next()? {
                    (at, '"') => {
                        rest = &quoted[at + 1..];
                        break;
                    }
                    (_, '\\') => text.push(letters.next()?.1),
                    (_, letter) => text.push(letter),
                }
            }
        } else {
            let end = value.find(',').unwrap_or(value.len());
            text.push_str(value[..end].trim());
            rest = &value[end..];
        }
        if own.trim().eq_ignore_ascii_case(name) {
            return Some(text);
        }
    }
}

pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let all = chunk.iter().fold(0, |all, byte| all << 8 | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for place in 0..4 {
            let letter = LETTERS[(all >> (18 - 6 * place) & 63) as usize];
            text.push(if place <= chunk.len() { char::from(letter) } else { '=' });
        }
    }
    text
}

#[cfg(test)]
#[path = "../../tests/unit/web/login.rs"]
mod tests;
