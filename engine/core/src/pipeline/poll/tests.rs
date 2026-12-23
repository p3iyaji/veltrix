use super::*;

#[test]
fn triggers_intervals_and_backoff() {
    let p = json!({"triggers": [
        {"type": "manual"},
        {"type": "git_poll", "branches": ["main", "release/*"]},
        {"type": "git_poll", "remote": "upstream", "branches": ["main"], "interval": "30s"},
        {"type": "git_poll", "branches": ["main", "release/*"], "interval": "10m"},
        {"type": "git_hook", "events": ["post-commit"]}
    ]});
    let t = poll_triggers(&p);
    assert_eq!(t.len(), 2, "duplicates are checked once: {t:?}");
    assert_eq!(t[0].key, "git_poll:origin:main,release/*");
    assert_eq!(t[0].interval, DEFAULT_INTERVAL);
    assert_eq!(t[1].remote, "upstream");
    // At least a minute.
    assert_eq!(t[1].interval, MIN_INTERVAL);

    let m = Duration::from_secs(60);
    assert_eq!(backoff(m, 0), m);
    assert_eq!(backoff(m, 1), Duration::from_secs(120));
    assert_eq!(backoff(m, 3), Duration::from_secs(480));
    assert_eq!(backoff(m, 10), MAX_BACKOFF);
    assert_eq!(backoff(m, 99), MAX_BACKOFF);
    // An interval longer than the cap isn't shortened.
    assert_eq!(
        backoff(Duration::from_secs(7200), 2),
        Duration::from_secs(7200)
    );
}
