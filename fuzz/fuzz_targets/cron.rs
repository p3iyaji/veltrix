//! Schedules' cron expressions (E23-04): nothing panics, and the next moment is always later.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::pipeline::cron::Cron;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(c) = Cron::parse(text) {
        let after: jiff::Timestamp = "2026-03-08T06:30:00Z".parse().unwrap();
        for tz in [
            jiff::tz::TimeZone::UTC,
            jiff::tz::TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap(),
        ] {
            if let Some(next) = c.next_after(after, &tz) {
                assert!(next > after);
            }
        }
    }
});
