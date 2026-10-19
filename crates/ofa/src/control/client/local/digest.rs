//! `digest`, answered by this process from OFA's ledger: what one company's
//! runs spent and did since a day, and what waits for the user.
use super::{Output, company::Places};
use crate::{digest::Digest, ledger};
use chrono::{Local, NaiveDate};

pub(in crate::control::client) fn digest(
    slug: Option<&str>,
    since: Option<NaiveDate>,
) -> crate::Result<Output> {
    let path = ledger::path().ok_or(crate::Error::MissingStateRoot)?;
    let company = Places::find()?.company(slug)?;
    let day = since.unwrap_or_else(|| Local::now().date_naive());
    read(&path, &company.slug, company.display_name(), day)
}

pub(super) fn read(
    path: &std::path::Path,
    slug: &str,
    name: &str,
    day: NaiveDate,
) -> crate::Result<Output> {
    let digest = Digest::read(path, slug, name, day)?;
    Output::data(digest.text(), &digest.json())
}

#[cfg(test)]
mod tests;
