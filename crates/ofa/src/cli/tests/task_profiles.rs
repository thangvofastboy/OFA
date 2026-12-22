//! `--profile` on `task spawn` and `task start`, and the start dialog's
//! allowed profiles, parsed as text for the app to check.
use super::*;
use control::{ControlCommand, TaskCommand};

fn command(args: &[&str]) -> TaskCommand {
    match LaunchOptions::parse(args.iter().copied()).map(|options| options.mode) {
        Ok(LaunchMode::Control(invocation)) => match invocation.command {
            ControlCommand::Task(command) => command,
            other => panic!("{args:?} parsed as {other:?}"),
        },
        other => panic!("{args:?} parsed as {other:?}"),
    }
}

#[test]
fn task_spawn_and_start_take_a_profile_as_text() {
    assert!(matches!(
        command(&["task", "spawn", "--profile", "alt", "Review", "it"]),
        TaskCommand::Spawn { profile: Some(profile), prompt, .. }
            if profile == "alt" && prompt == "Review it"
    ));
    assert!(matches!(
        command(&["task", "spawn", "Review"]),
        TaskCommand::Spawn { profile: None, .. }
    ));
    assert!(matches!(
        command(&["task", "start", "goal", "--profile", "auto"]),
        TaskCommand::Start { profile: Some(profile), .. } if profile == "auto"
    ));
}

#[test]
fn task_start_reads_the_allowed_profiles_and_keeps_an_empty_list() {
    let allowed = |limit: &str| match command(&["task", "start", "goal", "--limit", limit]) {
        TaskCommand::Start { limits, .. } => limits.allowed_profiles,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        allowed("allowed_profiles=work, alt"),
        Some(vec!["work".to_owned(), "alt".to_owned()])
    );
    // Empty allows any enabled profile.
    assert_eq!(allowed("allowed_profiles="), Some(Vec::new()));
}
