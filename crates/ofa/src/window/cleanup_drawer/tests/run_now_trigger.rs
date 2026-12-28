//! A junk process run now from Settings never stands for a file clean up:
//! no file scope arms it, so a files run carrying it would delete nothing.
use super::*;
use crate::{config::AutoScopes, housekeeping::Trigger};
use removal::Requester;

#[test]
fn a_settings_run_now_is_under_no_file_clean_up_scope() {
    let all = AutoScopes {
        after_scan: true,
        schedule: true,
        ssh: true,
    };
    for runs_on in [auto::RunsOn::ThisMachine, auto::RunsOn::SshDevice] {
        assert!(!auto::scope_on(all, &Trigger::RunNow, runs_on));
        assert!(auto::scope_on(all, &Trigger::Schedule, runs_on));
    }
}

#[test]
fn a_settings_run_now_waits_as_a_run_now_from_a_phone() {
    assert_eq!(
        Requester::Auto(Trigger::RunNow).delay(45),
        cleanup::PHONE_DELAY_SECS
    );
}
