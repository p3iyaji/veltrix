//! `pnpm-lock.yaml` (E14-03): nothing panics, however the YAML is shaped.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::discovery::parsers::pnpm;

fuzz_target!(|data: &[u8]| {
    let _ = pnpm::parse(data, None);
    let _ = pnpm::parse(data, Some("apps/web"));
});
