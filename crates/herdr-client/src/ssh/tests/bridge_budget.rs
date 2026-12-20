use super::*;

#[test]
fn the_bridge_banner_gets_the_probe_budget() {
    // A slow connect or jump host the probe accepted must not fail the bridge.
    let slow = Instant::now() - Duration::from_secs(20);
    let mut stream = scripted(bytes(READY));
    assert_eq!(
        await_ready(&mut stream, &AtomicBool::new(false), slow).unwrap(),
        Vec::<u8>::new()
    );
    let expired = Instant::now() - PROBE_TIMEOUT;
    let mut never_read = scripted(vec![Err(io::Error::other("must not be read"))]);
    assert!(matches!(
        await_ready(&mut never_read, &AtomicBool::new(false), expired),
        Err(Error::SshTimeout)
    ));
}
