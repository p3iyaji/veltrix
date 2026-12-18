//! Coverage reports (E20-05: Clover, Cobertura, lcov): nothing panics, and percentages are
//! finite when there's anything to measure.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::pipeline::reports;

fuzz_target!(|data: &[u8]| {
    if let Ok(c) = reports::coverage(data) {
        if let Some(p) = c.lines_percent() {
            assert!(p.is_finite());
        }
        if let Some(p) = c.branches_percent() {
            assert!(p.is_finite());
        }
        let _ = c.text();
    }
});
