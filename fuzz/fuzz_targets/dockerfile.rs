//! Dockerfiles (E14-03): nothing panics; every stage has an image.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::discovery::parsers::dockerfile;

fuzz_target!(|data: &[u8]| {
    for s in dockerfile::parse(data) {
        assert!(!s.image.is_empty());
    }
});
