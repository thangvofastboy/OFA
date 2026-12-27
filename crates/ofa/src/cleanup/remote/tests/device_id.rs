//! The removal pins the device the scan's script ran on, not only the
//! Herdr daemon: the scan's `N` names it, the request carries it, and a
//! device that is another, or a scan that could not say, removes nothing.
use super::*;
use parse_mod::{DeviceId, Error as ParseError, Parser};
use removal_mod::{Removed, Trigger, remove_with};
use std::{io::Write, sync::atomic::AtomicBool, time::Duration};

fn parse(bytes: &[u8]) -> Result<parse_mod::Parsed, ParseError> {
    let rows = table_mod::rows();
    let mut parser = Parser::new(&rows, 64 * 1024);
    let _ = parser.write_all(bytes);
    parser.finish()
}

fn build_cache() -> RemoteItem {
    RemoteItem::BuildCache { kib: 3 }
}

fn pin() -> DockerPin {
    DockerPin {
        daemon: "d1".into(),
        host: "unix:///run/user/1000/docker.sock".into(),
    }
}

#[test]
fn only_32_hex_digits_or_a_uuid_name_a_device() {
    assert!(DeviceId::parse(TEST_ID).is_some());
    assert!(DeviceId::parse("01234567-89ab-cdef-0123-456789abcdef").is_some());
    let both = format!("{TEST_ID}:01234567-89ab-cdef-0123-456789abcdef");
    assert!(DeviceId::parse(&both).is_some());
    for bad in [
        "",
        "0123",
        &TEST_ID.to_uppercase(),
        &format!("{TEST_ID}0"),
        "0123456789abcdef0123456789abcdeg",
        "0123456789abcdef-0123456789abcde",
        "01234567 89ab-cdef-0123-456789abcdef",
        &format!("{TEST_ID}:"),
        &format!(":{TEST_ID}"),
        &format!("{TEST_ID}:{TEST_ID}:{TEST_ID}"),
        &format!("{TEST_ID}:not-an-id"),
    ] {
        assert!(DeviceId::parse(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn the_scan_keeps_the_id_the_device_named_once_right_after_its_system() {
    let parsed = parse(&records(&[&["U", "Linux"], &["N", TEST_ID], &["F", "8"]])).unwrap();
    assert_eq!(parsed.device_id, Some(test_id()));
    let none = parse(&records(&[&["U", "Linux"], &["F", "8"]])).unwrap();
    assert_eq!(none.device_id, None);
    assert!(matches!(
        parse(&records(&[&["U", "Linux"], &["N", "xyz"]])),
        Err(ParseError::BadDeviceId)
    ));
    for twice in [
        records(&[&["U", "Linux"], &["N", TEST_ID], &["N", TEST_ID]]),
        records(&[&["U", "Linux"], &["F", "8"], &["N", TEST_ID]]),
        records(&[&["N", TEST_ID], &["U", "Linux"]]),
    ] {
        assert!(parse(&twice).is_err(), "{twice:?}");
    }
}

#[test]
fn a_scan_that_named_no_device_sends_nothing_to_it() {
    let mut calls = 0;
    let mut runner = |_: &str,
                      _: &[u8],
                      _: &mut (dyn Write + Send),
                      _: herdr_client::ScriptLimits,
                      _: &AtomicBool| {
        calls += 1;
        Ok(0)
    };
    let removal = remove_with(
        &mut runner,
        &[] as &[&str],
        Pins {
            device_id: None,
            docker: Some(&pin()),
        },
        &[build_cache(), build_cache()],
        Trigger::User,
        Duration::from_secs(5),
        &AtomicBool::new(false),
    );
    assert_eq!(calls, 0);
    assert_eq!(removal.results, [Removed::NotStarted, Removed::NotStarted]);
    assert!(matches!(removal.stopped, Some(Error::Device)));
}

#[test]
fn the_request_carries_the_id_and_a_device_saying_it_is_another_removes_nothing() {
    let mut inputs = Vec::new();
    let mut runner = |_: &str,
                      input: &[u8],
                      output: &mut (dyn Write + Send),
                      _: herdr_client::ScriptLimits,
                      _: &AtomicBool| {
        inputs.push(String::from_utf8(input.to_vec()).unwrap());
        let answer = records(&[&["U", "Linux"], &["W", "device"]]);
        output.write_all(&answer).map_err(herdr_client::Error::Io)?;
        Ok(0)
    };
    let removal = remove_with(
        &mut runner,
        &[] as &[&str],
        Pins {
            device_id: Some(&test_id()),
            docker: Some(&pin()),
        },
        &[build_cache()],
        Trigger::User,
        Duration::from_secs(5),
        &AtomicBool::new(false),
    );
    assert_eq!(inputs.len(), 1);
    assert!(
        inputs[0].ends_with(&format!("\nN {TEST_ID}\nZ\n")),
        "{}",
        inputs[0]
    );
    assert_eq!(removal.results, [Removed::NotStarted]);
    assert!(matches!(removal.stopped, Some(Error::Device)));
}

#[test]
fn no_test_reaches_a_real_ssh_device() {
    let host = crate::teleport::Host::new(&herdr_client::ConnectTarget::Ssh {
        target: "me@box".into(),
        session: "work".into(),
    })
    .unwrap();
    let cancelled = AtomicBool::new(false);
    let scanned = scan(&host, &[] as &[&str], &cancelled);
    assert!(matches!(scanned, Err(Error::Unavailable { host }) if host == "me@box"));
    let removal = removal_mod::remove(
        &host,
        &[] as &[&str],
        Pins {
            device_id: Some(&test_id()),
            docker: None,
        },
        &[build_cache()],
        Trigger::User,
        &cancelled,
    );
    assert_eq!(removal.results, [Removed::NotStarted]);
    assert!(matches!(removal.stopped, Some(Error::Unavailable { host }) if host == "me@box"));
}
