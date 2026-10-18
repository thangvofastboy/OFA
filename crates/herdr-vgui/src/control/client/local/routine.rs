//! `routine`: `list` is answered here from the company files and the
//! ledger's `routine_fires`; `run` asks the running app to open the
//! routine's dispatch dialog, which the user confirms there.
use super::{Output, company::Places};
use crate::{
    cli::control::RoutineCommand,
    company::{Company, Routine},
    control::{
        client::Context,
        protocol::{Request, work::WorkOp},
    },
    ledger::{LastFire, Store},
};
use chrono::{DateTime, Local, TimeZone, Utc};
use serde_json::{Value, json};
use std::{fmt::Display, path::Path};

pub(in crate::control::client) fn routine(
    command: RoutineCommand,
    context: &Context,
) -> crate::Result<Output> {
    match command {
        RoutineCommand::List { company } => list_at(
            &Places::find()?,
            crate::ledger::path().as_deref(),
            company.as_deref(),
            &Local::now(),
        ),
        RoutineCommand::Run { name, company } => {
            context.act(Request::Work, WorkOp::Routine { name, company })
        }
    }
}

/// The routines of the company `slug` (the chosen one without), with their
/// last fire from the ledger at `ledger` and their next run after `now`.
pub(super) fn list_at<Tz: TimeZone>(
    places: &Places,
    ledger: Option<&Path>,
    slug: Option<&str>,
    now: &DateTime<Tz>,
) -> crate::Result<Output>
where
    Tz::Offset: Display,
{
    let company = places.company(slug)?;
    let fires = match ledger.map(Store::open_read).transpose()?.flatten() {
        Some(store) => store.last_routine_fires(&company.slug, false)?,
        None => Vec::new(),
    };
    let rows: Vec<Value> = company
        .routines
        .iter()
        .map(|routine| shown(&company, routine, last(&fires, routine), now))
        .collect();
    let text = company
        .routines
        .iter()
        .map(|routine| line(routine, last(&fires, routine), now))
        .collect::<Vec<_>>()
        .join("\n");
    let output = Output::data(text, &json!({ "company": company.slug, "routines": rows }))?;
    Ok(if company.routines.is_empty() {
        Output::data(
            format!("{} has no routines", company.display_name()),
            &json!({ "company": company.slug, "routines": [] }),
        )?
        .nothing()
    } else {
        output
    })
}

fn last<'a>(fires: &'a [LastFire], routine: &Routine) -> Option<&'a LastFire> {
    fires.iter().find(|fire| fire.routine == routine.name)
}

fn next<Tz: TimeZone>(routine: &Routine, now: &DateTime<Tz>) -> Option<DateTime<Tz>> {
    routine
        .enabled
        .then(|| routine.cron.next_after(now))
        .flatten()
}

fn local<Tz: TimeZone>(at: &DateTime<Utc>, zone: &Tz) -> String
where
    Tz::Offset: Display,
{
    at.with_timezone(zone).format("%Y-%m-%d %H:%M").to_string()
}

fn line<Tz: TimeZone>(routine: &Routine, fire: Option<&LastFire>, now: &DateTime<Tz>) -> String
where
    Tz::Offset: Display,
{
    let next = match next(routine, now) {
        Some(at) => crate::routines::next_run(&at, now),
        None if routine.enabled => "never".to_owned(),
        None => "off".to_owned(),
    };
    let last = fire.map_or_else(
        || "never".to_owned(),
        |fire| {
            format!(
                "{} ({})",
                local(&fire.at, &now.timezone()),
                fire.outcome.as_str()
            )
        },
    );
    let template = &routine.template;
    let what = [
        template.repo.as_deref(),
        template.issue.as_deref(),
        template.member.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ");
    format!(
        "{} {:<20} {:<16} next {next}; last {last}{}",
        if routine.enabled { '*' } else { ' ' },
        routine.name,
        routine.cron,
        if what.is_empty() {
            String::new()
        } else {
            format!("; {what}")
        }
    )
}

/// A routine as `--json` prints it.
fn shown<Tz: TimeZone>(
    company: &Company,
    routine: &Routine,
    fire: Option<&LastFire>,
    now: &DateTime<Tz>,
) -> Value {
    let template = &routine.template;
    json!({
        "name": routine.name,
        "company": company.slug,
        "enabled": routine.enabled,
        "cron": routine.cron.text(),
        "catch_up": routine.catch_up.key(),
        "next_run": next(routine, now).map(|at| at.with_timezone(&Utc)),
        "last_run": fire.map(|fire| fire.at),
        "last_outcome": fire.map(|fire| fire.outcome.as_str()),
        "repo": template.repo,
        "issue": template.issue,
        "prompt": template.prompt,
        "member": template.member,
        "persona": template.persona,
        "agent": template.kind.map(|kind| kind.name()),
        "model": template.model,
        "host": template.host,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
