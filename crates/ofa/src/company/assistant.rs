//! The `[assistant]` table: a small helper model that filters raw data,
//! classifies, decides, and summarizes so the company's main agent works
//! from less and cleaner input (`crate::assist`). It is off unless a file
//! turns it on, because what it reads leaves this machine for the model's
//! provider.
use super::{Problem, fields::Fields};
use toml_edit::TableLike;

/// The model the helper uses when the table names none.
pub(crate) const DEFAULT_MODEL: &str = "haiku";

/// One `[assistant]` table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AssistantPolicy {
    pub(crate) enabled: bool,
    pub(crate) model: Option<String>,
}

impl AssistantPolicy {
    /// The model to run: the table's, else [`DEFAULT_MODEL`].
    pub(crate) fn model(&self) -> &str {
        self.model.as_deref().unwrap_or(DEFAULT_MODEL)
    }
}

/// Reads the `[assistant]` table.
pub(super) fn parse(table: &dyn TableLike) -> Result<AssistantPolicy, Problem> {
    let mut fields = Fields::new(table, "assistant");
    let policy = AssistantPolicy {
        enabled: fields.flag("enabled")?.unwrap_or(false),
        model: fields.text("model")?,
    };
    fields.finish()?;
    if let Some(model) = &policy.model
        && !crate::orchestrator::valid_model(model)
    {
        return Err(Problem::InvalidAssistantModel {
            model: model.clone(),
        });
    }
    Ok(policy)
}
