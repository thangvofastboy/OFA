//! Estimated USD prices per million tokens, from the bundled
//! `assets/pricing.toml` and an optional `pricing.toml` beside the GUI config
//! whose entries replace the bundled ones key by key. A model is priced by
//! the longest key its name starts with.
use super::{Error, Result};
use crate::ledger::Tokens;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

const BUNDLED: &str = include_str!("../../assets/pricing.toml");
/// The largest override file read; a price list is a few kilobytes.
pub(crate) const MAX_OVERRIDE_BYTES: u64 = 256 * 1024;
/// No real price per million tokens comes near this; larger is a typo.
const MAX_PRICE: f64 = 100_000.;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    models: BTreeMap<String, Entry>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    input: f64,
    output: f64,
    cache_write: Option<f64>,
    cache_read: Option<f64>,
}

/// One model's prices, USD per million tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Price {
    pub(crate) input: f64,
    pub(crate) output: f64,
    pub(crate) cache_write: f64,
    pub(crate) cache_read: f64,
}

impl Price {
    /// What `tokens` cost, in millionths of a dollar: a token count times a
    /// price per million tokens is exactly that.
    pub(crate) fn micro_usd(&self, tokens: &Tokens) -> i64 {
        let cost = tokens.input as f64 * self.input
            + tokens.output as f64 * self.output
            + tokens.cache_write as f64 * self.cache_write
            + tokens.cache_read as f64 * self.cache_read;
        // Saturating float-to-int conversion; prices are validated finite.
        cost.round() as i64
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pricing {
    /// Lowercase key prefixes with their prices.
    prices: BTreeMap<String, Price>,
}

impl Pricing {
    /// The bundled list alone.
    pub(crate) fn bundled() -> Result<Self> {
        let file: File = toml::from_str(BUNDLED).map_err(Error::BundledPricing)?;
        Self::from_file(file, Path::new("assets/pricing.toml"))
    }

    /// The bundled list with `path`'s entries over it; a missing file is no
    /// override.
    pub(crate) fn load(path: Option<&Path>) -> Result<Self> {
        let mut pricing = Self::bundled()?;
        if let Some(path) = path
            && let Some(text) = read_override(path)?
        {
            pricing.extend(Self::parse(&text, path)?);
        }
        Ok(pricing)
    }

    /// Parses a price list in the bundled file's format.
    pub(crate) fn parse(text: &str, path: &Path) -> Result<Self> {
        let file: File = toml::from_str(text).map_err(|source| Error::Pricing {
            path: path.to_owned(),
            source,
        })?;
        Self::from_file(file, path)
    }

    /// Replaces or adds `other`'s entries.
    pub(crate) fn extend(&mut self, other: Self) {
        self.prices.extend(other.prices);
    }

    fn from_file(file: File, path: &Path) -> Result<Self> {
        let prices = file
            .models
            .into_iter()
            .map(|(model, entry)| {
                let price = Price {
                    input: entry.input,
                    output: entry.output,
                    cache_write: entry.cache_write.unwrap_or(entry.input * 1.25),
                    cache_read: entry.cache_read.unwrap_or(entry.input * 0.1),
                };
                let valid = [
                    price.input,
                    price.output,
                    price.cache_write,
                    price.cache_read,
                ]
                .iter()
                .all(|value| value.is_finite() && (0. ..=MAX_PRICE).contains(value));
                if !valid {
                    return Err(Error::Price {
                        path: path.to_owned(),
                        model,
                    });
                }
                Ok((model.to_ascii_lowercase(), price))
            })
            .collect::<Result<_>>()?;
        Ok(Self { prices })
    }

    /// The price of `model`: of the longest key its normalized name starts
    /// with, or `None` when no key matches.
    pub(crate) fn price(&self, model: &str) -> Option<&Price> {
        let name = normalize(model);
        self.prices
            .iter()
            .filter(|(key, _)| name.starts_with(key.as_str()))
            .max_by_key(|(key, _)| key.len())
            .map(|(_, price)| price)
    }

    /// What `tokens` of `model` cost, in millionths of a dollar; `None` for
    /// a model with no price.
    pub(crate) fn micro_usd(&self, model: &str, tokens: &Tokens) -> Option<i64> {
        self.price(model).map(|price| price.micro_usd(tokens))
    }
}

/// The user's price list, beside the GUI config.
pub(crate) fn override_path() -> Option<PathBuf> {
    crate::config::Config::path()
        .ok()
        .map(|config| config.with_file_name("pricing.toml"))
}

/// A model name as the keys are written: lowercase, without a router's
/// `provider/` prefix or a cloud's `[region.]anthropic.` prefix.
fn normalize(model: &str) -> String {
    let lower = model.trim().to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or_default();
    match name.find("anthropic.") {
        Some(at) => name[at + "anthropic.".len()..].to_owned(),
        None => name.to_owned(),
    }
}

fn read_override(path: &Path) -> Result<Option<String>> {
    let read = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(read(error)),
    };
    if metadata.len() > MAX_OVERRIDE_BYTES {
        return Err(Error::PricingTooLarge {
            path: path.to_owned(),
            limit: MAX_OVERRIDE_BYTES,
        });
    }
    fs::read_to_string(path).map(Some).map_err(read)
}
