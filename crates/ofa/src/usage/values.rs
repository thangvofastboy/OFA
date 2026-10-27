//! Small readings and formats providers share: configured service addresses
//! and how amounts read in facts.

use crate::{Error, Result};

/// A response that parsed but does not hold what the service documents.
pub(crate) fn invalid() -> Error {
    Error::UsageJson(serde_json::error::Category::Data)
}

/// A configured service address, or `default` when none is set: HTTPS only
/// (a bare host gets it), without credentials, and without a trailing slash.
/// Keys go to this address, so anything else is refused.
pub(crate) fn https_base(raw: Option<String>, default: &str) -> Result<String> {
    let Some(raw) = raw.filter(|raw| !raw.is_empty()) else {
        return Ok(default.to_owned());
    };
    let url = if raw.contains("://") {
        raw
    } else {
        format!("https://{raw}")
    };
    let parsed = url::Url::parse(&url).map_err(|_| Error::UsageNotSignedIn)?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(Error::UsageNotSignedIn);
    }
    Ok(url.trim_end_matches('/').to_owned())
}

/// `$12.30`, never negative, for spend shown in facts.
pub(crate) fn usd(amount: f64) -> String {
    format!("${}", super::model::money(amount.max(0.)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn addresses_refuse_what_could_leak_a_key() {
        assert_eq!(
            https_base(None, "https://a.example").unwrap(),
            "https://a.example"
        );
        assert_eq!(
            https_base(Some("b.example/".into()), "").unwrap(),
            "https://b.example"
        );
        assert!(https_base(Some("http://b.example".into()), "").is_err());
        assert!(https_base(Some("https://u:p@b.example".into()), "").is_err());
    }

    #[test]
    fn formats() {
        assert_eq!(usd(-1.), "$0.00");
        assert_eq!(usd(1234567.891), "$1,234,567.89");
    }
}
