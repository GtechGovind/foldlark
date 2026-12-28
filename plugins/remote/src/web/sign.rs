//! Signs requests for S3 (version 4 of the signature), so the secret key itself is never sent.

use backend_system::security::hash::{Kind, hash, hex, sign};

use crate::{
    session::{FAILED, Problem},
    time::compact,
};

pub struct Signer {
    pub key: String,
    pub secret: String,
    pub region: String,
    /// With the port when it is not the usual one, as WinHTTP sends it.
    pub host: String,
}

pub struct ToSign<'a> {
    pub verb: &'a str,
    /// Encoded.
    pub path: &'a str,
    /// Names and values, not encoded.
    pub query: &'a [(&'a str, &'a str)],
    /// Names in small letters. All of them are signed.
    pub headers: &'a [(&'a str, String)],
    pub body: &'a [u8],
}

impl Signer {
    /// All headers for a request that is sent at this time.
    pub fn headers<'a>(&self, request: &ToSign<'a>, seconds: u64) -> Result<Vec<(&'a str, String)>, Problem> {
        let sum = |bytes: &[u8]| hash(Kind::Sha256, bytes).map(|sum| hex(&sum)).map_err(|_| FAILED);
        let now = compact(seconds);
        let (day, time) = now.split_at(8);
        let time = format!("{day}T{time}Z");
        let body = sum(request.body)?;
        let mut headers = request.headers.to_vec();
        headers.push(("x-amz-content-sha256", body.clone()));
        headers.push(("x-amz-date", time.clone()));

        let mut signed: Vec<(&str, &str)> = headers.iter().map(|(name, value)| (*name, value.trim())).collect();
        signed.push(("host", &self.host));
        signed.sort_unstable();
        let lines: String = signed.iter().map(|(name, value)| format!("{name}:{value}\n")).collect();
        let names = signed.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(";");

        let query = query(request.query);
        let whole = format!("{}\n{}\n{query}\n{lines}\n{names}\n{body}", request.verb, request.path);
        let scope = format!("{day}/{}/s3/aws4_request", self.region);
        let text = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{}", sum(whole.as_bytes())?);

        let mut key = format!("AWS4{}", self.secret).into_bytes();
        for part in [day, &self.region, "s3", "aws4_request", &text] {
            key = sign(&key, part.as_bytes()).map_err(|_| FAILED)?;
        }
        let proof = hex(&key);
        let header =
            format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={names}, Signature={proof}", self.key);
        headers.push(("Authorization", header));
        Ok(headers)
    }
}

/// What comes after the question mark, in the order that signing wants.
pub fn query(parts: &[(&str, &str)]) -> String {
    let encode = |text: &str| super::encode(text.as_bytes(), false);
    let mut parts: Vec<_> = parts.iter().map(|(name, value)| format!("{}={}", encode(name), encode(value))).collect();
    parts.sort_unstable();
    parts.join("&")
}

#[cfg(test)]
#[path = "../../tests/unit/web/sign.rs"]
mod tests;
