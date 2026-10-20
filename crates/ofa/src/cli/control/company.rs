//! `company` and `org`: the company profiles, answered here from their
//! files. `company use` saves the choice a running app follows.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompanyCommand {
    List,
    /// One company's settings; the chosen one without a slug.
    Show(Option<String>),
    /// Start a company from template `template`, called `name` or the
    /// template's default.
    Init {
        template: String,
        name: Option<String>,
    },
    /// Have the assistant draft a company from `description`, called
    /// `name` or the draft's own name.
    Generate {
        description: String,
        name: Option<String>,
    },
    /// The templates `init` knows.
    Templates,
    /// Work for this company from now on.
    Use(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrgCommand {
    /// The organization chart of a company; the chosen one without a slug.
    List(Option<String>),
}

pub(super) fn company(args: &mut Args) -> Result<CompanyCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(CompanyCommand::List);
    };
    Ok(match verb.to_str() {
        Some("list") => CompanyCommand::List,
        Some("templates") => CompanyCommand::Templates,
        Some("init") => {
            let name = args.text_option("--name")?;
            CompanyCommand::Init {
                template: args.required_text("TEMPLATE")?,
                name,
            }
        }
        Some("generate") => {
            let name = args.text_option("--name")?;
            CompanyCommand::Generate {
                description: args.required_text("DESCRIPTION")?,
                name,
            }
        }
        Some("show") => CompanyCommand::Show(args.optional_text()?),
        Some("use") => CompanyCommand::Use(args.required_text("SLUG")?),
        _ => return Err(unknown("company", verb)),
    })
}

pub(super) fn org(args: &mut Args) -> Result<OrgCommand, CliError> {
    let company = args.text_option("--company")?;
    match args.verb() {
        None => Ok(OrgCommand::List(company)),
        Some(verb) if verb == "list" => Ok(OrgCommand::List(company)),
        Some(verb) => Err(unknown("org", verb)),
    }
}
