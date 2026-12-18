//! JUnit test reports (E20-05): nothing panics, and every test case counts exactly once.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::pipeline::reports;

fuzz_target!(|data: &[u8]| {
    if let Ok(j) = reports::junit(data) {
        assert_eq!(j.passed + j.failures + j.errors + j.skipped, j.tests);
        assert!(j.failed.len() <= reports::FAILED_LISTED);
        assert!(
            j.failed
                .iter()
                .all(|f| f.message.as_ref().is_none_or(|m| m.chars().count() <= 200))
        );
        let _ = j.text();
    }
});
