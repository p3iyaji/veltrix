//! The vault: secret values, encrypted, in `<data>/vault.db` (Engine Spec §10.4, decision E13;
//! SQLite spec §7; backlog E05-04).
//!
//! - **Encryption:** XChaCha20-Poly1305 with a random 24-byte nonce per value. The associated
//!   data is `id (16 bytes) ‖ scope (UTF-8) ‖ version (u32 big-endian)`, so a ciphertext moved to
//!   another secret, scope or version fails to decrypt.
//! - **Key:** a random 256-bit data-encryption key (DEK) in the OS keychain (macOS Keychain,
//!   Windows Credential Manager, Secret Service on Linux), service `dev.veltrix.vault`, one
//!   account per data directory. It lives in memory only inside the cipher, which zeroises it.
//! - **`dek_check`:** a known plaintext encrypted with the DEK. At start-up it tells a wrong or
//!   missing key apart from real secrets, without touching them.
//! - **Never overwritten:** when the keychain has no key, or the wrong one, for an existing
//!   vault, the vault is reported `VAULT_KEYCHAIN_UNAVAILABLE` and nothing is written. A new key
//!   is made only for a vault with no `dek_check` and no secrets.
//! - Decrypted values are `SecretString`s: zeroised on drop, never printed by `Debug`.
//!
//! Who may read a value, and the `secret.access` audit event for each read, belong to the job
//! that uses it (§10.4, E06/E27). Linux without a Secret Service gets a passphrase-wrapped key
//! in E05-05.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, AeadInOut, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use secrecy::{ExposeSecret, SecretString};
use zeroize::Zeroizing;

use crate::db::{self, DbError, Migration};
use crate::instance::now_utc_millis;
use crate::ipc::fnv1a_64;
use crate::ipc::secret::{hex, os_random};
use crate::secure_fs;

/// File name inside `<data>`.
pub const VAULT_DB: &str = "vault.db";
/// Keychain service name (§10.4).
pub const KEYCHAIN_SERVICE: &str = "dev.veltrix.vault";
/// Debug builds only: `file` keeps the key in `<data>/test-vault.key` instead of the OS
/// keychain, so tests don't touch the user's keychain. Release builds ignore it.
pub const TEST_KEYSTORE_ENV: &str = "VELTRIX_TEST_KEYSTORE";

const DEK_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const DEK_CHECK_PLAINTEXT: &[u8] = b"VELTRIX vault key check v1";
const DEK_CHECK_AAD: &[u8] = b"dek_check";

/// Embedded vault migrations (SQLite spec §10).
pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "initial",
    sql: include_str!("../../../schemas/sqlite/vault/V1__initial.sql"),
}];

/// Where the data-encryption key is kept.
pub trait KeyStore: Send + Sync + fmt::Debug {
    /// The stored key, or `None` if there is none.
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String>;
    /// Stores `key`, replacing any key at the same place.
    fn store(&self, key: &[u8]) -> Result<(), String>;
}

/// The OS keychain, through `keyring-core` and the platform's store.
#[derive(Debug)]
pub struct OsKeychain {
    account: String,
}

impl OsKeychain {
    /// The key for the vault in `data_dir`. Keychains are already per OS user; the account
    /// tells data directories apart (tests, portable installs), as the pipe name does.
    pub fn for_data_dir(data_dir: &Path) -> Self {
        Self::with_account(format!(
            "data-{:016x}",
            fnv1a_64(data_dir.as_os_str().as_encoded_bytes())
        ))
    }

    fn with_account(account: String) -> Self {
        Self { account }
    }

    /// Removes the key (tests of the real keychain clean up after themselves).
    pub fn delete(&self) -> Result<(), String> {
        os_keychain::delete(&self.account)
    }
}

impl KeyStore for OsKeychain {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        os_keychain::load(&self.account)
    }

    fn store(&self, key: &[u8]) -> Result<(), String> {
        os_keychain::store(&self.account, key)
    }
}

/// macOS and Windows: `keyring-core` with the platform's native store.
#[cfg(any(target_os = "macos", windows))]
mod os_keychain {
    use zeroize::Zeroizing;

    use super::KEYCHAIN_SERVICE;

    /// Sets the platform's credential store as keyring-core's default, once per process.
    fn install_default_store() -> Result<(), String> {
        static INSTALLED: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
        INSTALLED
            .get_or_init(|| {
                #[cfg(target_os = "macos")]
                let store = apple_native_keyring_store::keychain::Store::new();
                #[cfg(windows)]
                let store = windows_native_keyring_store::Store::new();
                let store = store.map_err(|e| format!("no keychain is available: {e}"))?;
                keyring_core::set_default_store(store);
                Ok(())
            })
            .clone()
    }

    fn entry(account: &str) -> Result<keyring_core::Entry, String> {
        install_default_store()?;
        keyring_core::Entry::new(KEYCHAIN_SERVICE, account).map_err(|e| e.to_string())
    }

    pub fn load(account: &str) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        match entry(account)?.get_secret() {
            Ok(k) => Ok(Some(Zeroizing::new(k))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn store(account: &str, key: &[u8]) -> Result<(), String> {
        entry(account)?.set_secret(key).map_err(|e| e.to_string())
    }

    pub fn delete(account: &str) -> Result<(), String> {
        match entry(account)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Linux: the Secret Service over the user's D-Bus session, with plain transfer (the bus
/// belongs to the user; owner decision, E05-04). Items are found by two attributes.
#[cfg(target_os = "linux")]
mod os_keychain {
    use std::collections::HashMap;

    use dbus_secret_service::{EncryptionType, SecretService};
    use zeroize::Zeroizing;

    use super::KEYCHAIN_SERVICE;

    fn attributes(account: &str) -> HashMap<&str, &str> {
        HashMap::from([("service", KEYCHAIN_SERVICE), ("account", account)])
    }

    fn connect() -> Result<SecretService, String> {
        SecretService::connect(EncryptionType::Plain)
            .map_err(|e| format!("no Secret Service on the session bus: {e}"))
    }

    pub fn load(account: &str) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        let ss = connect()?;
        let found = ss
            .search_items(attributes(account))
            .map_err(|e| e.to_string())?;
        let Some(item) = found.unlocked.first().or(found.locked.first()) else {
            return Ok(None);
        };
        item.ensure_unlocked().map_err(|e| e.to_string())?;
        item.get_secret()
            .map(|k| Some(Zeroizing::new(k)))
            .map_err(|e| e.to_string())
    }

    pub fn store(account: &str, key: &[u8]) -> Result<(), String> {
        let ss = connect()?;
        let collection = ss.get_default_collection().map_err(|e| e.to_string())?;
        collection.ensure_unlocked().map_err(|e| e.to_string())?;
        collection
            .create_item(
                "VELTRIX vault key",
                attributes(account),
                key,
                true, // replace an item with the same attributes
                "application/octet-stream",
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn delete(account: &str) -> Result<(), String> {
        let ss = connect()?;
        let found = ss
            .search_items(attributes(account))
            .map_err(|e| e.to_string())?;
        for item in found.unlocked.iter().chain(found.locked.iter()) {
            item.delete().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// Elsewhere there is no supported keychain: the vault reports itself unavailable.
#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
mod os_keychain {
    use zeroize::Zeroizing;

    const NONE: &str = "no supported keychain on this system";

    pub fn load(_: &str) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        Err(NONE.into())
    }
    pub fn store(_: &str, _: &[u8]) -> Result<(), String> {
        Err(NONE.into())
    }
    pub fn delete(_: &str) -> Result<(), String> {
        Err(NONE.into())
    }
}

/// Debug builds only: the key in a file next to the vault (tests).
#[derive(Debug)]
pub struct FileKeyStore {
    path: PathBuf,
}

impl FileKeyStore {
    /// A key file at `path`.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl KeyStore for FileKeyStore {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        match std::fs::read(&self.path) {
            Ok(k) => Ok(Some(Zeroizing::new(k))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn store(&self, key: &[u8]) -> Result<(), String> {
        secure_fs::write_private_atomic(&self.path, key).map_err(|e| e.to_string())
    }
}

/// The key store the engine uses for `data_dir`: the OS keychain, or in a debug build with
/// `VELTRIX_TEST_KEYSTORE=file`, a key file (tests).
pub fn key_store_for(data_dir: &Path) -> Box<dyn KeyStore> {
    if cfg!(debug_assertions) && std::env::var(TEST_KEYSTORE_ENV).as_deref() == Ok("file") {
        Box::new(FileKeyStore::new(data_dir.join("test-vault.key")))
    } else {
        Box::new(OsKeychain::for_data_dir(data_dir))
    }
}

/// Vault errors.
#[derive(Debug)]
pub enum VaultError {
    /// The key can't be read, is missing, or doesn't open this vault (`VAULT_KEYCHAIN_UNAVAILABLE`).
    KeychainUnavailable(String),
    /// A value didn't decrypt: wrong scope, version or id, or a damaged row (`VAULT_DECRYPT_FAILED`).
    DecryptFailed,
    /// The vault file is inconsistent (`VAULT_CORRUPT`).
    Corrupt(String),
    /// The database failed.
    Db(DbError),
}

impl VaultError {
    /// The VELTRIX error code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::KeychainUnavailable(_) => "VAULT_KEYCHAIN_UNAVAILABLE",
            Self::DecryptFailed => "VAULT_DECRYPT_FAILED",
            Self::Corrupt(_) => "VAULT_CORRUPT",
            Self::Db(e) => e.code(),
        }
    }
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeychainUnavailable(why) => write!(
                f,
                "the vault key isn't available ({why}); secrets can't be read until it is"
            ),
            Self::DecryptFailed => f.write_str("a secret couldn't be decrypted"),
            Self::Corrupt(why) => write!(f, "the vault is damaged: {why}"),
            Self::Db(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for VaultError {}

impl From<rusqlite::Error> for VaultError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(DbError::Sqlite(e))
    }
}

impl From<DbError> for VaultError {
    fn from(e: DbError) -> Self {
        Self::Db(e)
    }
}

/// The open vault.
pub struct Vault {
    conn: Mutex<Connection>,
    cipher: XChaCha20Poly1305,
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Vault(…)") // never the key
    }
}

fn aad(id: &[u8; 16], scope: &str, version: u32) -> Vec<u8> {
    let mut a = Vec::with_capacity(16 + scope.len() + 4);
    a.extend_from_slice(id);
    a.extend_from_slice(scope.as_bytes());
    a.extend_from_slice(&version.to_be_bytes());
    a
}

fn random<const N: usize>() -> Result<[u8; N], VaultError> {
    let mut b = [0u8; N];
    os_random(&mut b).map_err(|e| VaultError::Corrupt(format!("no OS randomness: {e}")))?;
    Ok(b)
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

impl Vault {
    /// Opens (creating if needed) `<data>/vault.db` with the key from `keys`.
    pub fn open(data_dir: &Path, keys: &dyn KeyStore) -> Result<Self, VaultError> {
        let path = data_dir.join(VAULT_DB);
        drop(secure_fs::open_private_file(&path).map_err(|e| VaultError::Db(DbError::Io(e)))?);
        let mut conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db::apply_pragmas(&conn)?;
        db::run_migrations(&mut conn, MIGRATIONS, ("vault_meta", "format_version"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        db::quick_check(&conn)?;

        let dek_check: Option<String> = conn
            .query_row(
                "SELECT value FROM vault_meta WHERE key = 'dek_check'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let cipher = match dek_check {
            None => Self::create_key(&conn, keys)?,
            Some(check) => Self::unlock(&check, keys)?,
        };
        Ok(Self {
            conn: Mutex::new(conn),
            cipher,
        })
    }

    /// A brand-new vault: make a key, keep it in the key store, prove it reads back, then write
    /// `dek_check`. Refused if the vault already holds secrets.
    fn create_key(conn: &Connection, keys: &dyn KeyStore) -> Result<XChaCha20Poly1305, VaultError> {
        let secrets: i64 = conn.query_row("SELECT count(*) FROM secrets", [], |r| r.get(0))?;
        if secrets > 0 {
            return Err(VaultError::Corrupt(
                "secrets exist without a key check; refusing to make a new key".into(),
            ));
        }
        let key = Zeroizing::new(random::<DEK_LEN>()?);
        keys.store(key.as_slice())
            .map_err(VaultError::KeychainUnavailable)?;
        match keys.load().map_err(VaultError::KeychainUnavailable)? {
            Some(back) if back.as_slice() == key.as_slice() => {}
            _ => {
                return Err(VaultError::KeychainUnavailable(
                    "the key didn't read back from the keychain".into(),
                ));
            }
        }
        let cipher = XChaCha20Poly1305::new_from_slice(key.as_slice())
            .map_err(|_| VaultError::Corrupt("bad key length".into()))?;
        let nonce = random::<NONCE_LEN>()?;
        let ct = cipher
            .encrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: DEK_CHECK_PLAINTEXT,
                    aad: DEK_CHECK_AAD,
                },
            )
            .map_err(|_| VaultError::Corrupt("encryption failed".into()))?;
        let mut check = nonce.to_vec();
        check.extend_from_slice(&ct);
        conn.execute(
            "INSERT INTO vault_meta (key, value) VALUES ('kdf', 'keychain'), ('dek_check', ?1)",
            [hex(&check)],
        )?;
        tracing::info!("vault created; its key is in the OS keychain");
        Ok(cipher)
    }

    /// An existing vault: the stored key must open `dek_check`. Nothing is written.
    fn unlock(check_hex: &str, keys: &dyn KeyStore) -> Result<XChaCha20Poly1305, VaultError> {
        let key = keys
            .load()
            .map_err(VaultError::KeychainUnavailable)?
            .ok_or_else(|| {
                VaultError::KeychainUnavailable(
                    "the keychain has no key for this vault (was it reset?)".into(),
                )
            })?;
        let cipher = XChaCha20Poly1305::new_from_slice(key.as_slice()).map_err(|_| {
            VaultError::KeychainUnavailable("the keychain holds a key of the wrong size".into())
        })?;
        let check = unhex(check_hex)
            .filter(|c| c.len() > NONCE_LEN)
            .ok_or_else(|| VaultError::Corrupt("dek_check is malformed".into()))?;
        let (nonce, ct) = check.split_at(NONCE_LEN);
        let nonce = XNonce::try_from(nonce).map_err(|_| VaultError::Corrupt("nonce".into()))?;
        match cipher.decrypt(
            &nonce,
            Payload {
                msg: ct,
                aad: DEK_CHECK_AAD,
            },
        ) {
            Ok(pt) if pt == DEK_CHECK_PLAINTEXT => Ok(cipher),
            _ => Err(VaultError::KeychainUnavailable(
                "the keychain's key doesn't open this vault".into(),
            )),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        // A poisoned lock only means another thread panicked mid-call; SQLite's transaction
        // rolled back, so the connection is still consistent.
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Stores a new version of secret `id` in `scope`; returns the version.
    pub fn put(
        &self,
        id: [u8; 16],
        scope: &str,
        value: &SecretString,
        operation: [u8; 16],
    ) -> Result<u32, VaultError> {
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: u32 = tx.query_row(
            "SELECT coalesce(max(version), 0) + 1 FROM secrets WHERE id = ?1",
            [id.as_slice()],
            |r| r.get(0),
        )?;
        let nonce = random::<NONCE_LEN>()?;
        let ct = self
            .cipher
            .encrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: value.expose_secret().as_bytes(),
                    aad: &aad(&id, scope, version),
                },
            )
            .map_err(|_| VaultError::Corrupt("encryption failed".into()))?;
        tx.execute(
            "INSERT INTO secrets (id, version, scope, nonce, ciphertext, created_at,
               created_by_operation) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id.as_slice(),
                version,
                scope,
                nonce.as_slice(),
                ct,
                now_utc_millis(),
                operation.as_slice()
            ],
        )?;
        tx.commit()?;
        Ok(version)
    }

    /// The latest version of secret `id`, decrypted for `scope`. `None` if there is no such
    /// secret; [`VaultError::DecryptFailed`] if the scope doesn't match.
    pub fn get(
        &self,
        id: [u8; 16],
        scope: &str,
    ) -> Result<Option<(u32, SecretString)>, VaultError> {
        let row = self
            .lock()
            .query_row(
                "SELECT version, nonce, ciphertext FROM secrets WHERE id = ?1
                 ORDER BY version DESC LIMIT 1",
                [id.as_slice()],
                |r| {
                    Ok((
                        r.get::<_, u32>(0)?,
                        r.get::<_, Vec<u8>>(1)?,
                        r.get::<_, Vec<u8>>(2)?,
                    ))
                },
            )
            .optional()?;
        let Some((version, nonce, ct)) = row else {
            return Ok(None);
        };
        let nonce = XNonce::try_from(nonce.as_slice()).map_err(|_| VaultError::DecryptFailed)?;
        let mut buf = Zeroizing::new(ct);
        self.cipher
            .decrypt_in_place(&nonce, &aad(&id, scope, version), &mut *buf)
            .map_err(|_| VaultError::DecryptFailed)?;
        let text = String::from_utf8(std::mem::take(&mut *buf)).map_err(|e| {
            // Don't leave the plaintext behind in the error's buffer.
            drop(Zeroizing::new(e.into_bytes()));
            VaultError::DecryptFailed
        })?;
        Ok(Some((version, SecretString::from(text))))
    }

    /// Every secret id in the vault with its newest version.
    pub fn latest_versions(&self) -> Result<std::collections::HashMap<[u8; 16], u32>, VaultError> {
        let conn = self.lock();
        let mut stmt = conn.prepare("SELECT id, max(version) FROM secrets GROUP BY id")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, u32>(1)?)))?;
        let mut out = std::collections::HashMap::new();
        for row in rows {
            let (id, version) = row?;
            if let Ok(id) = <[u8; 16]>::try_from(id) {
                out.insert(id, version);
            }
        }
        Ok(out)
    }

    /// Deletes every version of secret `id`; returns how many were removed.
    pub fn delete(&self, id: [u8; 16]) -> Result<usize, VaultError> {
        Ok(self
            .lock()
            .execute("DELETE FROM secrets WHERE id = ?1", [id.as_slice()])?)
    }
}

/// The vault's state for `engine.status` and for operations that need secrets.
#[derive(Debug)]
pub enum VaultState {
    /// Open and unlocked.
    Ready(Vault),
    /// Can't be used; the error says why. The engine runs on without secrets.
    Unavailable(VaultError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[derive(Debug, Default)]
    struct MemoryKeys(Mutex<Option<Vec<u8>>>);

    impl KeyStore for MemoryKeys {
        fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
            Ok(self.0.lock().unwrap().clone().map(Zeroizing::new))
        }
        fn store(&self, key: &[u8]) -> Result<(), String> {
            *self.0.lock().unwrap() = Some(key.to_vec());
            Ok(())
        }
    }

    #[derive(Debug)]
    struct BrokenKeys;

    impl KeyStore for BrokenKeys {
        fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
            Err("Secret Service not running".into())
        }
        fn store(&self, _: &[u8]) -> Result<(), String> {
            Err("Secret Service not running".into())
        }
    }

    const ID: [u8; 16] = [7; 16];
    const OP: [u8; 16] = [9; 16];
    const SCOPE: &str = "project:0101/env/production";

    fn secret(s: &str) -> SecretString {
        SecretString::from(s.to_owned())
    }

    #[test]
    fn values_round_trip_and_versions_count_up() {
        let t = TempDir::new("vault-rt");
        let keys = MemoryKeys::default();
        let v = Vault::open(t.path(), &keys).unwrap();
        assert_eq!(v.put(ID, SCOPE, &secret("s3cret"), OP).unwrap(), 1);
        assert_eq!(v.put(ID, SCOPE, &secret("rotated"), OP).unwrap(), 2);
        let (version, value) = v.get(ID, SCOPE).unwrap().unwrap();
        assert_eq!((version, value.expose_secret()), (2, "rotated"));
        assert!(v.get([1; 16], SCOPE).unwrap().is_none());
        assert_eq!(v.delete(ID).unwrap(), 2);
        assert!(v.get(ID, SCOPE).unwrap().is_none());
        // The value is never in the file in clear, nor in Debug output.
        drop(v);
        let raw = std::fs::read(t.path().join(VAULT_DB)).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"s3cret"));
        assert!(!format!("{:?}", secret("s3cret")).contains("s3cret"));
    }

    #[test]
    fn ciphertext_is_bound_to_its_id_scope_and_version() {
        let t = TempDir::new("vault-aad");
        let keys = MemoryKeys::default();
        let v = Vault::open(t.path(), &keys).unwrap();
        v.put(ID, SCOPE, &secret("a"), OP).unwrap();
        // Read for another scope: refused.
        assert!(matches!(
            v.get(ID, "project:0101/env/staging"),
            Err(VaultError::DecryptFailed)
        ));
        // Move the ciphertext to another id, or relabel its version: refused.
        let conn = v.lock();
        conn.execute(
            "INSERT INTO secrets SELECT ?1, version, scope, nonce, ciphertext, created_at,
               created_by_operation FROM secrets WHERE id = ?2",
            params![[2u8; 16].as_slice(), ID.as_slice()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO secrets SELECT id, 2, scope, nonce, ciphertext, created_at,
               created_by_operation FROM secrets WHERE id = ?1 AND version = 1",
            [ID.as_slice()],
        )
        .unwrap();
        drop(conn);
        assert!(matches!(
            v.get([2; 16], SCOPE),
            Err(VaultError::DecryptFailed)
        ));
        assert!(matches!(v.get(ID, SCOPE), Err(VaultError::DecryptFailed)));
    }

    #[test]
    fn reopening_with_the_same_key_reads_the_secrets() {
        let t = TempDir::new("vault-reopen");
        let keys = MemoryKeys::default();
        Vault::open(t.path(), &keys)
            .unwrap()
            .put(ID, SCOPE, &secret("kept"), OP)
            .unwrap();
        let v = Vault::open(t.path(), &keys).unwrap();
        assert_eq!(v.get(ID, SCOPE).unwrap().unwrap().1.expose_secret(), "kept");
    }

    #[test]
    fn a_reset_keychain_is_reported_and_the_vault_is_never_overwritten() {
        let t = TempDir::new("vault-reset");
        let keys = MemoryKeys::default();
        Vault::open(t.path(), &keys)
            .unwrap()
            .put(ID, SCOPE, &secret("precious"), OP)
            .unwrap();
        let before = std::fs::read(t.path().join(VAULT_DB)).unwrap();

        // The keychain was reset: no key.
        let empty = MemoryKeys::default();
        let e = Vault::open(t.path(), &empty).unwrap_err();
        assert_eq!(e.code(), "VAULT_KEYCHAIN_UNAVAILABLE", "{e}");
        assert!(empty.load().unwrap().is_none(), "no new key was made");

        // A different key (another machine's, say).
        let other = MemoryKeys::default();
        other.store(&[1; 32]).unwrap();
        let e = Vault::open(t.path(), &other).unwrap_err();
        assert_eq!(e.code(), "VAULT_KEYCHAIN_UNAVAILABLE", "{e}");
        assert_eq!(other.load().unwrap().unwrap().as_slice(), &[1; 32]);

        // The keychain service is down.
        let e = Vault::open(t.path(), &BrokenKeys).unwrap_err();
        assert_eq!(e.code(), "VAULT_KEYCHAIN_UNAVAILABLE");

        // The secret is still there for the right key.
        let v = Vault::open(t.path(), &keys).unwrap();
        assert_eq!(
            v.get(ID, SCOPE).unwrap().unwrap().1.expose_secret(),
            "precious"
        );
        drop(v);
        let secrets_after: i64 = Connection::open(t.path().join(VAULT_DB))
            .unwrap()
            .query_row("SELECT count(*) FROM secrets", [], |r| r.get(0))
            .unwrap();
        assert_eq!(secrets_after, 1);
        assert!(!before.is_empty());
    }

    #[test]
    fn a_new_vault_without_a_keychain_is_unavailable_not_half_made() {
        let t = TempDir::new("vault-nokc");
        let e = Vault::open(t.path(), &BrokenKeys).unwrap_err();
        assert_eq!(e.code(), "VAULT_KEYCHAIN_UNAVAILABLE");
        // Next time, with a working keychain, the vault is created normally.
        let keys = MemoryKeys::default();
        assert!(Vault::open(t.path(), &keys).is_ok());
    }

    #[test]
    fn versions_are_append_only() {
        let t = TempDir::new("vault-append");
        let keys = MemoryKeys::default();
        let v = Vault::open(t.path(), &keys).unwrap();
        v.put(ID, SCOPE, &secret("a"), OP).unwrap();
        let e = v
            .lock()
            .execute("UPDATE secrets SET scope = 'x'", [])
            .unwrap_err();
        assert!(e.to_string().contains("append-only"));
    }

    /// The real OS keychain: store, read back, delete. Run explicitly (`--ignored`); CI runs it
    /// on all three systems (Linux with a GNOME Keyring in a D-Bus session).
    #[test]
    #[ignore = "uses the real OS keychain"]
    fn os_keychain_round_trip() {
        let mut nonce = [0u8; 8];
        os_random(&mut nonce).unwrap();
        let kc = OsKeychain::with_account(format!("test-{}", hex(&nonce)));
        assert!(kc.load().unwrap().is_none());
        kc.store(&[42; 32]).unwrap();
        assert_eq!(kc.load().unwrap().unwrap().as_slice(), &[42; 32]);
        kc.delete().unwrap();
        assert!(kc.load().unwrap().is_none());
    }
}
