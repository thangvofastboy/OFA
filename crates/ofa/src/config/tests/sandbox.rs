#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn no_sandbox_until_an_image_is_named() -> anyhow::Result<()> {
    assert!(Config::parse("")?.sandbox.sandbox().is_none());
    assert!(
        Config::parse("[sandbox]\nimage = \"  \"\n")?
            .sandbox
            .sandbox()
            .is_none()
    );
    let parsed = Config::parse("[sandbox]\nimage = \"rust:1\"\nmemory_mb = 2048\ncpus = 1.5\n")?;
    let sandbox = parsed.sandbox.sandbox().unwrap();
    assert_eq!(sandbox.image, "rust:1");
    assert_eq!(sandbox.memory_mb, Some(2048));
    assert_eq!(sandbox.cpus, Some(1.5));
    Ok(())
}

#[test]
fn an_unknown_key_in_the_sandbox_table_is_refused() {
    assert!(Config::parse("[sandbox]\nnetwork = \"host\"\n").is_err());
}

#[test]
fn an_image_that_reads_as_a_docker_option_is_no_image() -> anyhow::Result<()> {
    let parsed = Config::parse("[sandbox]\nimage = \"--privileged\"\n")?;
    assert!(parsed.sandbox.sandbox().is_none());
    Ok(())
}
