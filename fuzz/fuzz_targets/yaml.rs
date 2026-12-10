//! Discovery's safe YAML (E14-02, E14-03): nothing panics, and nothing it accepts nests deeper
//! than its limit.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::discovery::{formats, yaml};

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data)
        && let Ok(p) = yaml::parse(text)
    {
        assert!(formats::depth(&p.value) <= yaml::MAX_DEPTH);
    }
});
