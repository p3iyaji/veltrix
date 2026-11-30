#![allow(clippy::redundant_closure_call)]
#![allow(clippy::needless_lifetimes)]
#![allow(clippy::match_single_binding)]
#![allow(clippy::clone_on_copy)]

#[doc = "audit.export: params."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditExportParams {
    #[doc = "Absolute path of a new file; never overwritten."]
    pub path: ::std::string::String,
}
#[doc = "audit.export: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditExportResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub last_hash: ::std::option::Option<Hash32>,
    pub path: ::std::string::String,
    pub records: u64,
}
#[doc = "audit.list: params."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditListParams {
    #[serde(default)]
    pub after_seq: u64,
    #[serde(default = "defaults::default_nzu64::<::std::num::NonZeroU64, 100>")]
    pub limit: ::std::num::NonZeroU64,
}
impl ::std::default::Default for AuditListParams {
    fn default() -> Self {
        Self {
            after_seq: Default::default(),
            limit: defaults::default_nzu64::<::std::num::NonZeroU64, 100>(),
        }
    }
}
#[doc = "audit.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditListResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_after_seq: ::std::option::Option<i64>,
    pub records: ::std::vec::Vec<AuditRecord>,
}
#[doc = "One audit record with its hashes (Engine Spec §14); also one line of an export."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditRecord {
    pub action: ::std::string::String,
    pub actor: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub correlation_id: ::std::option::Option<Uuid>,
    #[doc = "Details; never secret values."]
    pub data: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub hash: Hash32,
    pub id: Uuid,
    pub prev_hash: Hash32,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub project_id: ::std::option::Option<Uuid>,
    pub seq: ::std::num::NonZeroU64,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub subject_id: ::std::option::Option<Uuid>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub subject_type: ::std::option::Option<::std::string::String>,
    pub ts: Timestamp,
}
#[doc = "audit.verify: params."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct AuditVerifyParams {}
#[doc = "audit.verify: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditVerifyResult {
    pub checked: u64,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub first_broken: ::std::option::Option<AuditVerifyResultFirstBroken>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub from_checkpoint: ::std::option::Option<i64>,
    pub last_good_seq: u64,
    pub ok: bool,
}
#[doc = "`AuditVerifyResultFirstBroken`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditVerifyResultFirstBroken {
    pub reason: AuditVerifyResultFirstBrokenReason,
    pub seq: i64,
}
#[doc = "`AuditVerifyResultFirstBrokenReason`"]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
pub enum AuditVerifyResultFirstBrokenReason {
    #[serde(rename = "records_missing")]
    RecordsMissing,
    #[serde(rename = "prev_hash_mismatch")]
    PrevHashMismatch,
    #[serde(rename = "record_altered")]
    RecordAltered,
}
impl ::std::fmt::Display for AuditVerifyResultFirstBrokenReason {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::RecordsMissing => f.write_str("records_missing"),
            Self::PrevHashMismatch => f.write_str("prev_hash_mismatch"),
            Self::RecordAltered => f.write_str("record_altered"),
        }
    }
}
impl ::std::str::FromStr for AuditVerifyResultFirstBrokenReason {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "records_missing" => Ok(Self::RecordsMissing),
            "prev_hash_mismatch" => Ok(Self::PrevHashMismatch),
            "record_altered" => Ok(Self::RecordAltered),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for AuditVerifyResultFirstBrokenReason {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for AuditVerifyResultFirstBrokenReason {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Who is connecting; decides the allow-list (Engine Spec §4.3)."]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
pub enum ClientKind {
    #[serde(rename = "desktop")]
    Desktop,
    #[serde(rename = "git-credential")]
    GitCredential,
    #[serde(rename = "trigger")]
    Trigger,
}
impl ::std::fmt::Display for ClientKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Desktop => f.write_str("desktop"),
            Self::GitCredential => f.write_str("git-credential"),
            Self::Trigger => f.write_str("trigger"),
        }
    }
}
impl ::std::str::FromStr for ClientKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "desktop" => Ok(Self::Desktop),
            "git-credential" => Ok(Self::GitCredential),
            "trigger" => Ok(Self::Trigger),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ClientKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ClientKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "engine.debug_logging: params."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineDebugLoggingParams {
    pub enabled: bool,
}
#[doc = "engine.debug_logging: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineDebugLoggingResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub debug_until: ::std::option::Option<Timestamp>,
    pub level: EngineDebugLoggingResultLevel,
}
#[doc = "`EngineDebugLoggingResultLevel`"]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
pub enum EngineDebugLoggingResultLevel {
    #[serde(rename = "info")]
    Info,
    #[serde(rename = "debug")]
    Debug,
}
impl ::std::fmt::Display for EngineDebugLoggingResultLevel {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Info => f.write_str("info"),
            Self::Debug => f.write_str("debug"),
        }
    }
}
impl ::std::str::FromStr for EngineDebugLoggingResultLevel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "info" => Ok(Self::Info),
            "debug" => Ok(Self::Debug),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EngineDebugLoggingResultLevel {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EngineDebugLoggingResultLevel {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "engine.hello: params."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineHelloParams {
    pub client: ClientKind,
    pub client_version: EngineHelloParamsClientVersion,
    pub protocol: ProtocolRange,
    pub token: EngineHelloParamsToken,
}
#[doc = "`EngineHelloParamsClientVersion`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct EngineHelloParamsClientVersion(::std::string::String);
impl ::std::ops::Deref for EngineHelloParamsClientVersion {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<EngineHelloParamsClientVersion> for ::std::string::String {
    fn from(value: EngineHelloParamsClientVersion) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for EngineHelloParamsClientVersion {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for EngineHelloParamsClientVersion {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EngineHelloParamsClientVersion {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for EngineHelloParamsClientVersion {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        ::std::convert::TryFrom::try_from(::std::string::String::deserialize(deserializer)?)
            .map_err(|e: self::error::ConversionError| {
                <D::Error as ::serde::de::Error>::custom(e.to_string())
            })
    }
}
#[doc = "`EngineHelloParamsToken`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct EngineHelloParamsToken(::std::string::String);
impl ::std::ops::Deref for EngineHelloParamsToken {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<EngineHelloParamsToken> for ::std::string::String {
    fn from(value: EngineHelloParamsToken) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for EngineHelloParamsToken {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for EngineHelloParamsToken {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 256usize {
            return Err("longer than 256 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EngineHelloParamsToken {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for EngineHelloParamsToken {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        ::std::convert::TryFrom::try_from(::std::string::String::deserialize(deserializer)?)
            .map_err(|e: self::error::ConversionError| {
                <D::Error as ::serde::de::Error>::custom(e.to_string())
            })
    }
}
#[doc = "engine.hello: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineHelloResult {
    pub capabilities: ::std::vec::Vec<::std::string::String>,
    pub connection_id: Uuid,
    pub engine_version: ::std::string::String,
    pub protocol: ProtocolVersion,
    pub state: LifecycleState,
}
#[doc = "engine.shutdown: params."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineShutdownParams {
    pub mode: EngineShutdownParamsMode,
}
#[doc = "`EngineShutdownParamsMode`"]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
pub enum EngineShutdownParamsMode {
    #[serde(rename = "drain")]
    Drain,
    #[serde(rename = "cancel")]
    Cancel,
}
impl ::std::fmt::Display for EngineShutdownParamsMode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Drain => f.write_str("drain"),
            Self::Cancel => f.write_str("cancel"),
        }
    }
}
impl ::std::str::FromStr for EngineShutdownParamsMode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "drain" => Ok(Self::Drain),
            "cancel" => Ok(Self::Cancel),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EngineShutdownParamsMode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EngineShutdownParamsMode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "engine.shutdown: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineShutdownResult {
    pub state: LifecycleState,
}
#[doc = "engine.status: params."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EngineStatusParams {}
#[doc = "engine.status: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineStatusResult {
    pub active_jobs: u64,
    pub engine_version: ::std::string::String,
    pub log_level: EngineStatusResultLogLevel,
    pub protocol: ProtocolVersion,
    pub state: LifecycleState,
    pub vault: EngineStatusResultVault,
}
#[doc = "`EngineStatusResultLogLevel`"]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
pub enum EngineStatusResultLogLevel {
    #[serde(rename = "info")]
    Info,
    #[serde(rename = "debug")]
    Debug,
}
impl ::std::fmt::Display for EngineStatusResultLogLevel {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Info => f.write_str("info"),
            Self::Debug => f.write_str("debug"),
        }
    }
}
impl ::std::str::FromStr for EngineStatusResultLogLevel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "info" => Ok(Self::Info),
            "debug" => Ok(Self::Debug),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EngineStatusResultLogLevel {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EngineStatusResultLogLevel {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Vault state (Engine Spec §10.4); missing_values when ready, code and message when unavailable."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineStatusResultVault {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub code: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub missing_values: ::std::option::Option<u64>,
    pub state: EngineStatusResultVaultState,
}
#[doc = "`EngineStatusResultVaultState`"]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
pub enum EngineStatusResultVaultState {
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "unavailable")]
    Unavailable,
}
impl ::std::fmt::Display for EngineStatusResultVaultState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Ready => f.write_str("ready"),
            Self::Unavailable => f.write_str("unavailable"),
        }
    }
}
impl ::std::str::FromStr for EngineStatusResultVaultState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "ready" => Ok(Self::Ready),
            "unavailable" => Ok(Self::Unavailable),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EngineStatusResultVaultState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EngineStatusResultVaultState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "The `error.data` of every failure. Clients ignore fields they don't know."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
pub struct ErrorData {
    #[doc = "Catalogue code, such as ENGINE_STARTING. See KnownErrorCode; new codes may appear in a minor version."]
    pub code: ::std::string::String,
    #[serde(default, skip_serializing_if = "::serde_json::Map::is_empty")]
    pub details: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub engine: ::std::option::Option<ProtocolRange>,
    pub message: ::std::string::String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub state: ::std::option::Option<LifecycleState>,
}
#[doc = "The envelope every event will use."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub data: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub seq: ::std::num::NonZeroU64,
    pub topic: ::std::string::String,
}
#[doc = "32 bytes as 64 lowercase hexadecimal characters."]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
#[serde(transparent)]
pub struct Hash32(pub ::std::string::String);
impl ::std::ops::Deref for Hash32 {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<Hash32> for ::std::string::String {
    fn from(value: Hash32) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for Hash32 {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for Hash32 {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for Hash32 {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "Generated from schemas/ipc/v1 by packages/ipc-types/scripts/generate.mjs. Do not edit."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct IpcV1(pub ::serde_json::Value);
impl ::std::ops::Deref for IpcV1 {
    type Target = ::serde_json::Value;
    fn deref(&self) -> &::serde_json::Value {
        &self.0
    }
}
impl ::std::convert::From<IpcV1> for ::serde_json::Value {
    fn from(value: IpcV1) -> Self {
        value.0
    }
}
impl ::std::convert::From<::serde_json::Value> for IpcV1 {
    fn from(value: ::serde_json::Value) -> Self {
        Self(value)
    }
}
#[doc = "Codes the engine uses in protocol 1.0 so far."]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
pub enum KnownErrorCode {
    #[serde(rename = "AUDIT_EXPORT_FAILED")]
    AuditExportFailed,
    #[serde(rename = "AUTH_INVALID_TOKEN")]
    AuthInvalidToken,
    #[serde(rename = "DB_CORRUPT")]
    DbCorrupt,
    #[serde(rename = "DB_ERROR")]
    DbError,
    #[serde(rename = "DB_MIGRATION_FAILED")]
    DbMigrationFailed,
    #[serde(rename = "DB_SCHEMA_TOO_NEW")]
    DbSchemaTooNew,
    #[serde(rename = "DB_UNAVAILABLE")]
    DbUnavailable,
    #[serde(rename = "ENGINE_DRAINING")]
    EngineDraining,
    #[serde(rename = "ENGINE_INTERNAL")]
    EngineInternal,
    #[serde(rename = "ENGINE_LOG_UNAVAILABLE")]
    EngineLogUnavailable,
    #[serde(rename = "ENGINE_STARTING")]
    EngineStarting,
    #[serde(rename = "ENGINE_STOPPING")]
    EngineStopping,
    #[serde(rename = "PROTOCOL_FRAME_TOO_LARGE")]
    ProtocolFrameTooLarge,
    #[serde(rename = "PROTOCOL_HANDSHAKE_REQUIRED")]
    ProtocolHandshakeRequired,
    #[serde(rename = "PROTOCOL_INCOMPATIBLE")]
    ProtocolIncompatible,
    #[serde(rename = "PROTOCOL_INVALID_PARAMS")]
    ProtocolInvalidParams,
    #[serde(rename = "PROTOCOL_INVALID_REQUEST")]
    ProtocolInvalidRequest,
    #[serde(rename = "PROTOCOL_PARSE_ERROR")]
    ProtocolParseError,
    #[serde(rename = "PROTOCOL_UNKNOWN_METHOD")]
    ProtocolUnknownMethod,
    #[serde(rename = "VAULT_CORRUPT")]
    VaultCorrupt,
    #[serde(rename = "VAULT_DECRYPT_FAILED")]
    VaultDecryptFailed,
    #[serde(rename = "VAULT_KEYCHAIN_UNAVAILABLE")]
    VaultKeychainUnavailable,
    #[serde(rename = "VAULT_NOT_OPENED")]
    VaultNotOpened,
}
impl ::std::fmt::Display for KnownErrorCode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::AuditExportFailed => f.write_str("AUDIT_EXPORT_FAILED"),
            Self::AuthInvalidToken => f.write_str("AUTH_INVALID_TOKEN"),
            Self::DbCorrupt => f.write_str("DB_CORRUPT"),
            Self::DbError => f.write_str("DB_ERROR"),
            Self::DbMigrationFailed => f.write_str("DB_MIGRATION_FAILED"),
            Self::DbSchemaTooNew => f.write_str("DB_SCHEMA_TOO_NEW"),
            Self::DbUnavailable => f.write_str("DB_UNAVAILABLE"),
            Self::EngineDraining => f.write_str("ENGINE_DRAINING"),
            Self::EngineInternal => f.write_str("ENGINE_INTERNAL"),
            Self::EngineLogUnavailable => f.write_str("ENGINE_LOG_UNAVAILABLE"),
            Self::EngineStarting => f.write_str("ENGINE_STARTING"),
            Self::EngineStopping => f.write_str("ENGINE_STOPPING"),
            Self::ProtocolFrameTooLarge => f.write_str("PROTOCOL_FRAME_TOO_LARGE"),
            Self::ProtocolHandshakeRequired => f.write_str("PROTOCOL_HANDSHAKE_REQUIRED"),
            Self::ProtocolIncompatible => f.write_str("PROTOCOL_INCOMPATIBLE"),
            Self::ProtocolInvalidParams => f.write_str("PROTOCOL_INVALID_PARAMS"),
            Self::ProtocolInvalidRequest => f.write_str("PROTOCOL_INVALID_REQUEST"),
            Self::ProtocolParseError => f.write_str("PROTOCOL_PARSE_ERROR"),
            Self::ProtocolUnknownMethod => f.write_str("PROTOCOL_UNKNOWN_METHOD"),
            Self::VaultCorrupt => f.write_str("VAULT_CORRUPT"),
            Self::VaultDecryptFailed => f.write_str("VAULT_DECRYPT_FAILED"),
            Self::VaultKeychainUnavailable => f.write_str("VAULT_KEYCHAIN_UNAVAILABLE"),
            Self::VaultNotOpened => f.write_str("VAULT_NOT_OPENED"),
        }
    }
}
impl ::std::str::FromStr for KnownErrorCode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "AUDIT_EXPORT_FAILED" => Ok(Self::AuditExportFailed),
            "AUTH_INVALID_TOKEN" => Ok(Self::AuthInvalidToken),
            "DB_CORRUPT" => Ok(Self::DbCorrupt),
            "DB_ERROR" => Ok(Self::DbError),
            "DB_MIGRATION_FAILED" => Ok(Self::DbMigrationFailed),
            "DB_SCHEMA_TOO_NEW" => Ok(Self::DbSchemaTooNew),
            "DB_UNAVAILABLE" => Ok(Self::DbUnavailable),
            "ENGINE_DRAINING" => Ok(Self::EngineDraining),
            "ENGINE_INTERNAL" => Ok(Self::EngineInternal),
            "ENGINE_LOG_UNAVAILABLE" => Ok(Self::EngineLogUnavailable),
            "ENGINE_STARTING" => Ok(Self::EngineStarting),
            "ENGINE_STOPPING" => Ok(Self::EngineStopping),
            "PROTOCOL_FRAME_TOO_LARGE" => Ok(Self::ProtocolFrameTooLarge),
            "PROTOCOL_HANDSHAKE_REQUIRED" => Ok(Self::ProtocolHandshakeRequired),
            "PROTOCOL_INCOMPATIBLE" => Ok(Self::ProtocolIncompatible),
            "PROTOCOL_INVALID_PARAMS" => Ok(Self::ProtocolInvalidParams),
            "PROTOCOL_INVALID_REQUEST" => Ok(Self::ProtocolInvalidRequest),
            "PROTOCOL_PARSE_ERROR" => Ok(Self::ProtocolParseError),
            "PROTOCOL_UNKNOWN_METHOD" => Ok(Self::ProtocolUnknownMethod),
            "VAULT_CORRUPT" => Ok(Self::VaultCorrupt),
            "VAULT_DECRYPT_FAILED" => Ok(Self::VaultDecryptFailed),
            "VAULT_KEYCHAIN_UNAVAILABLE" => Ok(Self::VaultKeychainUnavailable),
            "VAULT_NOT_OPENED" => Ok(Self::VaultNotOpened),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for KnownErrorCode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for KnownErrorCode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Engine Spec §3.4."]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
pub enum LifecycleState {
    #[serde(rename = "starting")]
    Starting,
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "draining")]
    Draining,
    #[serde(rename = "stopping")]
    Stopping,
}
impl ::std::fmt::Display for LifecycleState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Starting => f.write_str("starting"),
            Self::Ready => f.write_str("ready"),
            Self::Draining => f.write_str("draining"),
            Self::Stopping => f.write_str("stopping"),
        }
    }
}
impl ::std::str::FromStr for LifecycleState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "starting" => Ok(Self::Starting),
            "ready" => Ok(Self::Ready),
            "draining" => Ok(Self::Draining),
            "stopping" => Ok(Self::Stopping),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for LifecycleState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for LifecycleState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProtocolRange`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProtocolRange {
    pub max: ProtocolVersion,
    pub min: ProtocolVersion,
}
#[doc = "major.minor, e.g. \"1.0\"."]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
#[serde(transparent)]
pub struct ProtocolVersion(pub ::std::string::String);
impl ::std::ops::Deref for ProtocolVersion {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ProtocolVersion> for ::std::string::String {
    fn from(value: ProtocolVersion) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for ProtocolVersion {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for ProtocolVersion {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for ProtocolVersion {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "`RpcError`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RpcError {
    #[doc = "JSON-RPC code: -32700/-32600/-32601/-32602/-32603 or -32000 for VELTRIX errors."]
    pub code: i64,
    pub data: ErrorData,
    pub message: ::std::string::String,
}
#[doc = "UTC time, RFC 3339, e.g. 2026-11-30T09:12:03.104Z."]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
#[serde(transparent)]
pub struct Timestamp(pub ::std::string::String);
impl ::std::ops::Deref for Timestamp {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<Timestamp> for ::std::string::String {
    fn from(value: Timestamp) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for Timestamp {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for Timestamp {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for Timestamp {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "A UUID in lowercase hyphenated form (UUIDv7 for VELTRIX IDs)."]
#[derive(
    :: serde :: Deserialize,
    :: serde :: Serialize,
    Clone,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
)]
#[serde(transparent)]
pub struct Uuid(pub ::std::string::String);
impl ::std::ops::Deref for Uuid {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<Uuid> for ::std::string::String {
    fn from(value: Uuid) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for Uuid {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for Uuid {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for Uuid {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = " Generation of default values for serde."]
pub mod defaults {
    pub(super) fn default_nzu64<T, const V: u64>() -> T
    where
        T: ::std::convert::TryFrom<::std::num::NonZeroU64>,
        <T as ::std::convert::TryFrom<::std::num::NonZeroU64>>::Error: ::std::fmt::Debug,
    {
        T::try_from(::std::num::NonZeroU64::try_from(V).unwrap()).unwrap()
    }
}
#[doc = " Error types."]
pub mod error {
    #[doc = r" Error from a `TryFrom` or `FromStr` implementation."]
    pub struct ConversionError(::std::borrow::Cow<'static, str>);
    impl ::std::error::Error for ConversionError {}
    impl ::std::fmt::Display for ConversionError {
        fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> Result<(), ::std::fmt::Error> {
            ::std::fmt::Display::fmt(&self.0, f)
        }
    }
    impl ::std::fmt::Debug for ConversionError {
        fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> Result<(), ::std::fmt::Error> {
            ::std::fmt::Debug::fmt(&self.0, f)
        }
    }
    impl From<&'static str> for ConversionError {
        fn from(value: &'static str) -> Self {
            Self(value.into())
        }
    }
    impl From<String> for ConversionError {
        fn from(value: String) -> Self {
            Self(value.into())
        }
    }
}
