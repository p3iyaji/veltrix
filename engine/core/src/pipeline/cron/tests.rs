use super::*;
use jiff::civil::date;

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

/// New York: clocks go forward at 02:00 on 2026-03-08 and back at 02:00 on 2026-11-01.
fn ny() -> TimeZone {
    TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap()
}

#[test]
fn fields_parse_with_lists_ranges_steps_and_names() {
    let c = Cron::parse("*/15 9-17 * * mon-fri").unwrap();
    assert!(c.matches(date(2026, 12, 23).at(9, 45, 0, 0))); // a Wednesday
    assert!(!c.matches(date(2026, 12, 23).at(9, 50, 0, 0)));
    assert!(!c.matches(date(2026, 12, 23).at(18, 0, 0, 0)));
    assert!(!c.matches(date(2026, 12, 26).at(10, 0, 0, 0))); // a Saturday
    // 7 is Sunday; names in any case; `a/s` runs to the end.
    let c = Cron::parse("5/20 0 * DEC 7").unwrap();
    assert!(c.matches(date(2026, 12, 27).at(0, 45, 0, 0)));
    assert!(!c.matches(date(2026, 12, 27).at(0, 0, 0, 0)));
    // Both day fields restricted: either matches.
    let c = Cron::parse("0 3 1 * sun").unwrap();
    assert!(c.matches(date(2026, 12, 1).at(3, 0, 0, 0))); // the 1st, a Tuesday
    assert!(c.matches(date(2026, 12, 6).at(3, 0, 0, 0))); // a Sunday
    assert!(!c.matches(date(2026, 12, 2).at(3, 0, 0, 0)));
    // Only one restricted: that one decides.
    let c = Cron::parse("0 3 */1 * sun").unwrap();
    assert!(!c.matches(date(2026, 12, 1).at(3, 0, 0, 0)));
}

#[test]
fn bad_expressions_say_what_is_wrong() {
    for (text, says) in [
        ("0 3 * *", "has 4 field(s)"),
        ("60 * * * *", "minute field \"60\" is outside 0–59"),
        ("* 5-2 * * *", "runs backwards"),
        ("*/0 * * * *", "step of 0"),
        ("* * 0 * *", "outside 1–31"),
        ("* * * foo *", "isn't a number"),
        ("* * * * 8", "outside 0–7"),
        ("1,,2 * * * *", "isn't a number"),
    ] {
        let e = Cron::parse(text).unwrap_err();
        assert!(e.contains(says), "{text}: {e}");
    }
}

#[test]
fn the_next_moment_in_local_time() {
    let tz = ny();
    let c = Cron::parse("0 3 * * *").unwrap();
    // 03:00 EST is 08:00Z.
    assert_eq!(
        c.next_after(ts("2026-12-23T07:00:00Z"), &tz),
        Some(ts("2026-12-23T08:00:00Z"))
    );
    // Exactly at the moment: the next day's.
    assert_eq!(
        c.next_after(ts("2026-12-23T08:00:00Z"), &tz),
        Some(ts("2026-12-24T08:00:00Z"))
    );
    // In summer 03:00 EDT is 07:00Z.
    assert_eq!(
        c.next_after(ts("2026-07-01T00:00:00Z"), &tz),
        Some(ts("2026-07-01T07:00:00Z"))
    );
    // Never: 30 February.
    assert_eq!(
        Cron::parse("0 0 30 2 *")
            .unwrap()
            .next_after(ts("2026-01-01T00:00:00Z"), &tz),
        None
    );
    // 29 February: the next leap year.
    assert_eq!(
        Cron::parse("0 12 29 2 *")
            .unwrap()
            .next_after(ts("2026-03-01T00:00:00Z"), &tz),
        Some(ts("2028-02-29T17:00:00Z"))
    );
}

#[test]
fn daylight_saving_gaps_and_folds() {
    let tz = ny();
    // 02:30 doesn't exist on 2026-03-08: it runs once, at 03:00 EDT (07:00Z), the end of the gap.
    let c = Cron::parse("30 2 * * *").unwrap();
    assert_eq!(
        c.next_after(ts("2026-03-08T05:00:00Z"), &tz),
        Some(ts("2026-03-08T07:00:00Z"))
    );
    assert_eq!(
        c.next_after(ts("2026-03-08T07:00:00Z"), &tz),
        Some(ts("2026-03-09T06:30:00Z"))
    );
    // Every minute through the gap: 01:59 EST, then 03:00 EDT, then 03:01, never twice.
    let every = Cron::parse("* * * * *").unwrap();
    assert_eq!(
        every.next_after(ts("2026-03-08T06:58:30Z"), &tz),
        Some(ts("2026-03-08T06:59:00Z"))
    );
    assert_eq!(
        every.next_after(ts("2026-03-08T06:59:00Z"), &tz),
        Some(ts("2026-03-08T07:00:00Z"))
    );
    assert_eq!(
        every.next_after(ts("2026-03-08T07:00:00Z"), &tz),
        Some(ts("2026-03-08T07:01:00Z"))
    );
    // 01:30 happens twice on 2026-11-01: only the first (EDT, 05:30Z) runs.
    let c = Cron::parse("30 1 * * *").unwrap();
    assert_eq!(
        c.next_after(ts("2026-11-01T04:00:00Z"), &tz),
        Some(ts("2026-11-01T05:30:00Z"))
    );
    assert_eq!(
        c.next_after(ts("2026-11-01T05:30:00Z"), &tz),
        Some(ts("2026-11-02T06:30:00Z"))
    );
    // From inside the second 01:xx hour (01:10 EST, 06:10Z): not again that night.
    assert_eq!(
        c.next_after(ts("2026-11-01T06:10:00Z"), &tz),
        Some(ts("2026-11-02T06:30:00Z"))
    );
}
