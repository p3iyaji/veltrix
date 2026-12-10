//! `.env` files (E14-03): nothing panics; names-only mode never keeps a value, and finds the
//! same names as reading with values.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::discovery::env;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let names = env::parse(&text, true);
    let full = env::parse(&text, false);
    assert!(names.iter().all(|v| v.value.is_none()));
    assert!(full.iter().all(|v| v.value.is_some()));
    let a: Vec<(&str, usize)> = names.iter().map(|v| (v.name.as_str(), v.line)).collect();
    let b: Vec<(&str, usize)> = full.iter().map(|v| (v.name.as_str(), v.line)).collect();
    assert_eq!(a, b);
});
