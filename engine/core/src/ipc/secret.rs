//! Session token and connection IDs (Engine Spec §4.2, §4.3).

use std::fmt;
use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

/// Fills `buf` from the operating system's cryptographic random source: `/dev/urandom` on
/// macOS and Linux, `BCryptGenRandom` (system-preferred RNG) on Windows.
pub fn os_random(buf: &mut [u8]) -> io::Result<()> {
    imp::fill(buf)
}

#[cfg(unix)]
mod imp {
    use std::io::{self, Read};

    pub fn fill(buf: &mut [u8]) -> io::Result<()> {
        std::fs::File::open("/dev/urandom")?.read_exact(buf)
    }
}

#[cfg(windows)]
mod imp {
    use std::io;

    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };

    pub fn fill(buf: &mut [u8]) -> io::Result<()> {
        for chunk in buf.chunks_mut(u32::MAX as usize) {
            #[allow(unsafe_code)]
            // SAFETY: the pointer and length describe `chunk`, which is valid for writes; a null
            // algorithm handle is required with BCRYPT_USE_SYSTEM_PREFERRED_RNG.
            let status = unsafe {
                BCryptGenRandom(
                    std::ptr::null_mut(),
                    chunk.as_mut_ptr(),
                    chunk.len() as u32,
                    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                )
            };
            if status != 0 {
                return Err(io::Error::other(format!(
                    "BCryptGenRandom failed with NTSTATUS {status:#x}"
                )));
            }
        }
        Ok(())
    }
}

/// A fresh random token per engine start: 32 bytes from the OS random source, base64url
/// without padding (43 characters). Written only to the owner-only `engine.json`.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken(String);

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(…)") // never print the value
    }
}

impl serde::Serialize for SessionToken {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl SessionToken {
    /// Generates a new token.
    pub fn generate() -> io::Result<Self> {
        let mut bytes = [0u8; 32];
        os_random(&mut bytes)?;
        Ok(Self(base64url(&bytes)))
    }

    /// A fixed token, for tests and fuzzing only.
    pub fn from_test_value(value: &str) -> Self {
        Self(value.to_owned())
    }

    /// A token read back from `engine.json` by a client.
    pub(crate) fn from_engine_json(value: String) -> Self {
        Self(value)
    }

    /// The token text, for `engine.json`.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Compares `candidate` with the token in time that depends only on the lengths, so the
    /// comparison can't be used to guess the token byte by byte.
    pub fn matches(&self, candidate: &str) -> bool {
        constant_time_eq(self.0.as_bytes(), candidate.as_bytes())
    }
}

/// Constant-time equality for byte strings. The length isn't secret (the token always has 43
/// characters), so unequal lengths return early.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let diff = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    // black_box stops the optimiser from turning the fold back into an early-exit comparison.
    std::hint::black_box(diff) == 0
}

/// base64url without padding (RFC 4648 §5).
pub fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// A UUIDv7 (RFC 9562): 48-bit Unix milliseconds, then random bits. Used for connection IDs.
pub fn uuid_v7() -> io::Result<String> {
    Ok(uuid_string(&uuid_v7_bytes()?))
}

/// A new UUIDv7 as its 16 bytes (the database stores IDs as BLOBs).
pub fn uuid_v7_bytes() -> io::Result<[u8; 16]> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut b = [0u8; 16];
    b[..6].copy_from_slice(&millis.to_be_bytes()[2..]);
    os_random(&mut b[6..])?;
    b[6] = (b[6] & 0x0f) | 0x70; // version 7
    b[8] = (b[8] & 0x3f) | 0x80; // RFC 9562 variant
    Ok(b)
}

/// The canonical text form of a UUID: lowercase hex, `8-4-4-4-12`.
pub fn uuid_string(b: &[u8; 16]) -> String {
    let h = hex(b);
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// The 16 bytes of a UUID in canonical lowercase form, or `None`.
pub fn parse_uuid(s: &str) -> Option<[u8; 16]> {
    if !crate::registry::is_uuid(s) {
        return None;
    }
    let digits: Vec<u8> = s.bytes().filter(|b| *b != b'-').collect();
    let mut out = [0u8; 16];
    for (i, pair) in digits.chunks(2).enumerate() {
        let text = std::str::from_utf8(pair).ok()?;
        out[i] = u8::from_str_radix(text, 16).ok()?;
    }
    Some(out)
}

/// Lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64url_reference_values() {
        // RFC 4648 §10 vectors, in the URL-safe alphabet without padding.
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
    }

    #[test]
    fn tokens_are_43_url_safe_characters_and_unique() {
        let a = SessionToken::generate().unwrap();
        let b = SessionToken::generate().unwrap();
        assert_eq!(a.expose().len(), 43);
        assert!(
            a.expose()
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        );
        assert_ne!(a, b);
        assert!(a.matches(a.expose()));
        assert!(!a.matches(b.expose()));
        assert!(!a.matches(""));
        assert!(!a.matches(&a.expose()[..42]));
        assert_eq!(format!("{a:?}"), "SessionToken(…)");
    }

    #[test]
    fn random_bytes_differ() {
        let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
        os_random(&mut a).unwrap();
        os_random(&mut b).unwrap();
        assert_ne!(a, b);
        assert_ne!(a, [0u8; 32]);
    }

    #[test]
    fn uuid_v7_shape() {
        let u = uuid_v7().unwrap();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "7");
        assert!(matches!(&u[19..20], "8" | "9" | "a" | "b"));
        assert_ne!(u, uuid_v7().unwrap());
    }

    #[test]
    fn uuids_parse_back_to_their_bytes() {
        let b = uuid_v7_bytes().unwrap();
        assert_eq!(parse_uuid(&uuid_string(&b)), Some(b));
        assert_eq!(parse_uuid("0193A4B2-0000-7000-8000-000000000001"), None);
        assert_eq!(parse_uuid("0193a4b2-0000-7000-8000-00000000000"), None);
    }
}
