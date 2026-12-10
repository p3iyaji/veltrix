//! Compose files (E14-03): nothing panics.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::discovery::parsers::compose;

fuzz_target!(|data: &[u8]| {
    let _ = compose::parse(data);
});
