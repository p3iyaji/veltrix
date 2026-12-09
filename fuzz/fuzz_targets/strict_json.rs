//! Strict JSON for `.veltrix/` files (E13-01). Checks: nothing panics; whatever the strict
//! parser accepts, serde_json reads to the same value; and whatever serde_json reads but the
//! strict parser refuses is refused for a duplicate key, a byte-order mark or the size limit.
#![no_main]

use libfuzzer_sys::fuzz_target;
use veltrix_core::config::strict_json;

fuzz_target!(|data: &[u8]| {
    let strict = strict_json::parse(".veltrix/project.json", data);
    let lax = serde_json::from_slice::<serde_json::Value>(data);
    match (strict, lax) {
        (Ok(s), Ok(l)) => assert_eq!(s, l),
        (Ok(_), Err(e)) => panic!("accepted what serde_json refuses: {e}"),
        (Err(f), Ok(_)) => assert!(
            matches!(f.rule.as_str(), "G003" | "G004"),
            "refused valid JSON as {}: {}",
            f.rule,
            f.message
        ),
        (Err(_), Err(_)) => {}
    }
});
