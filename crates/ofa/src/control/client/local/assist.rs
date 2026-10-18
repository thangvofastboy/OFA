//! `assist`, answered by this process: the standard input goes through the
//! company's helper model and its answer comes back. The helper is off
//! unless the company's `[assistant]` table turns it on, and the app need
//! not run.
use super::{Output, company::Places};
use crate::{
    assist::{self, MAX_INPUT},
    cli::control::AssistCommand,
    company::Company,
};
use std::io::Read;

pub(in crate::control::client) fn assist(command: &AssistCommand) -> crate::Result<Output> {
    let company = Places::find()?.company(command.company.as_deref())?;
    // Reads a little past the bound; the sanitizer keeps the end and says so.
    let mut input = String::new();
    std::io::stdin()
        .take(4 * MAX_INPUT as u64)
        .read_to_string(&mut input)
        .map_err(assist::Error::Pipe)?;
    answer(&company, command, &input)
}

pub(super) fn answer(
    company: &Company,
    command: &AssistCommand,
    input: &str,
) -> crate::Result<Output> {
    let answer = assist::ask(company, command.task, input)?;
    let mut text = answer.text.clone();
    if answer.truncated {
        text.push_str("\n(The input was cut to its last part before it was sent.)");
    }
    Output::data(text, &answer)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::assist::Task;

    #[test]
    fn an_off_assistant_is_an_error_naming_the_company() {
        let company = Company {
            slug: "shop".into(),
            ..Company::default()
        };
        let command = AssistCommand {
            task: Task::Condense,
            company: None,
        };
        let error = answer(&company, &command, "text").err().unwrap();
        assert!(matches!(
            error,
            crate::Error::Assist(assist::Error::Disabled { company }) if company == "shop"
        ));
    }
}
