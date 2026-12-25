use super::*;
#[test]
fn control_and_backoff() {
    let c = Control::default();
    let other = c.clone();
    c.pause();
    assert_eq!(other.check(), Err(Fault::Paused));
    c.cancel();
    assert_eq!(other.wait(Duration::from_secs(1)), Err(Fault::Cancelled));
    assert_eq!(backoff(0, Some("7")), Duration::from_secs(7));
}
