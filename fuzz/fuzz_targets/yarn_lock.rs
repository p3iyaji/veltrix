//! `yarn.lock`, v1 and Berry, with its `package.json` (E14-03): nothing panics. Input: the
//! lock file, a NUL byte, then the manifest.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::discovery::parsers::yarn;

/// `data` up to the first NUL, and the rest (if any) as the manifest.
fn split(data: &[u8]) -> (&[u8], Option<&[u8]>) {
    match data.iter().position(|b| *b == 0) {
        Some(i) => (&data[..i], Some(&data[i + 1..])),
        None => (data, None),
    }
}

fuzz_target!(|data: &[u8]| {
    let (lock, man) = split(data);
    let _ = yarn::parse(lock, man);
});
