use super::*;

const LINUX: &str = "x86_64-unknown-linux-gnu";

#[test]
fn packages_are_accepted_under_the_ofa_name_and_the_old_herdr_name() -> anyhow::Result<()> {
    for format in [Format::Deb, Format::Rpm, Format::Arch] {
        let old = format.name("20261222.1", LINUX)?;
        let new = old.replacen("Herdr-", "OFA-", 1);
        assert!(format.accepts("20261222.1", LINUX, &old)?);
        assert!(format.accepts("20261222.1", LINUX, &new)?);
    }
    Ok(())
}

#[test]
fn other_names_versions_and_formats_are_refused() -> anyhow::Result<()> {
    for asset in [
        "ofa-20261222.1-x86_64-unknown-linux-gnu.deb",
        "OFA-20261222.2-x86_64-unknown-linux-gnu.deb",
        "OFA-20261222.1-x86_64-unknown-linux-gnu.rpm",
        "OFA-OFA-20261222.1-x86_64-unknown-linux-gnu.deb",
    ] {
        assert!(!Format::Deb.accepts("20261222.1", LINUX, asset)?, "{asset}");
    }
    assert!(matches!(
        Format::Deb.accepts("20261222.1", "x86_64-pc-windows-msvc", "OFA-x.deb"),
        Err(Error::UnsupportedTarget)
    ));
    Ok(())
}
