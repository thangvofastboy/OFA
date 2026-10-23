use super::*;
use crate::power::Profile;

#[test]
fn the_power_profile_is_balanced_until_chosen() -> anyhow::Result<()> {
    assert_eq!(Config::parse("")?.power.profile, Profile::Balanced);
    for profile in Profile::ALL {
        let text = format!("[power]\nprofile = \"{}\"\n", profile.key());
        assert_eq!(Config::parse(&text)?.power.profile, profile);
    }
    Ok(())
}

#[test]
fn an_unknown_profile_or_key_is_refused() {
    assert!(Config::parse("[power]\nprofile = \"turbo\"\n").is_err());
    assert!(Config::parse("[power]\ncpu = 50\n").is_err());
}
