#![allow(clippy::redundant_closure_call)]
#![allow(clippy::needless_lifetimes)]
#![allow(clippy::match_single_binding)]
#![allow(clippy::clone_on_copy)]

#[doc = "approval.confirm: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ApprovalConfirmInput {
    pub challenge_id: Uuid,
}
#[doc = "approval.confirm: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ApprovalConfirmResult {
    pub confirmation_token: ApprovalConfirmResultConfirmationToken,
    pub expires_at: Timestamp,
}
#[doc = "`ApprovalConfirmResultConfirmationToken`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ApprovalConfirmResultConfirmationToken(::std::string::String);
impl ::std::ops::Deref for ApprovalConfirmResultConfirmationToken {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ApprovalConfirmResultConfirmationToken> for ::std::string::String {
    fn from(value: ApprovalConfirmResultConfirmationToken) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ApprovalConfirmResultConfirmationToken {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ApprovalConfirmResultConfirmationToken {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ApprovalConfirmResultConfirmationToken {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ApprovalConfirmResultConfirmationToken {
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
#[doc = "approval.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ApprovalListInput {}
#[doc = "approval.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ApprovalListResult {
    pub count: u64,
    pub items: ::std::vec::Vec<ApprovalListResultItemsItem>,
}
#[doc = "`ApprovalListResultItemsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ApprovalListResultItemsItem {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub approval_id: ::std::option::Option<::std::string::String>,
    pub commit: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub config_hash: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expires_at: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub instructions: ::std::option::Option<::std::string::String>,
    pub kind: ApprovalListResultItemsItemKind,
    pub project_id: ::std::string::String,
    pub project_name: ::std::string::String,
    #[serde(
        rename = "ref",
        deserialize_with = "::std::option::Option::deserialize"
    )]
    pub ref_: ::std::option::Option<::std::string::String>,
    pub requested_at: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub run_id: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub run_number: ::std::option::Option<i64>,
    pub runs: ::std::vec::Vec<ApprovalListResultItemsItemRunsItem>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub self_approval: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub stage_id: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub stage_name: ::std::option::Option<::std::string::String>,
}
#[doc = "`ApprovalListResultItemsItemKind`"]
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
pub enum ApprovalListResultItemsItemKind {
    #[serde(rename = "pipeline_gate")]
    PipelineGate,
    #[serde(rename = "config_review")]
    ConfigReview,
}
impl ::std::fmt::Display for ApprovalListResultItemsItemKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::PipelineGate => f.write_str("pipeline_gate"),
            Self::ConfigReview => f.write_str("config_review"),
        }
    }
}
impl ::std::str::FromStr for ApprovalListResultItemsItemKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "pipeline_gate" => Ok(Self::PipelineGate),
            "config_review" => Ok(Self::ConfigReview),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ApprovalListResultItemsItemKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ApprovalListResultItemsItemKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ApprovalListResultItemsItemRunsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ApprovalListResultItemsItemRunsItem {
    pub number: i64,
    pub run_id: ::std::string::String,
}
#[doc = "approval.reject: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ApprovalRejectInput {
    pub challenge_id: Uuid,
}
#[doc = "approval.reject: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ApprovalRejectResult {
    pub challenge_id: Uuid,
}
#[doc = "audit.export: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditExportInput {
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
#[doc = "audit.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditListInput {
    #[doc = "Records whose action starts with this, e.g. settings. or deploy.start."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub action: ::std::option::Option<AuditListInputAction>,
    #[doc = "asc only: records after this seq."]
    #[serde(default)]
    pub after_seq: u64,
    #[doc = "desc only: records before this seq."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub before_seq: ::std::option::Option<::std::num::NonZeroU64>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub correlation_id: ::std::option::Option<Uuid>,
    #[doc = "Records at or after this time (UTC, ending in Z)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub from: ::std::option::Option<Timestamp>,
    #[serde(default = "defaults::default_nzu64::<::std::num::NonZeroU64, 100>")]
    pub limit: ::std::num::NonZeroU64,
    #[doc = "asc: oldest first, paged with after_seq. desc: newest first, paged with before_seq."]
    #[serde(default = "defaults::audit_list_input_order")]
    pub order: AuditListInputOrder,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub project_id: ::std::option::Option<Uuid>,
    #[doc = "Records before this time (UTC, ending in Z)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub to: ::std::option::Option<Timestamp>,
}
impl ::std::default::Default for AuditListInput {
    fn default() -> Self {
        Self {
            action: Default::default(),
            after_seq: Default::default(),
            before_seq: Default::default(),
            correlation_id: Default::default(),
            from: Default::default(),
            limit: defaults::default_nzu64::<::std::num::NonZeroU64, 100>(),
            order: defaults::audit_list_input_order(),
            project_id: Default::default(),
            to: Default::default(),
        }
    }
}
#[doc = "Records whose action starts with this, e.g. settings. or deploy.start."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct AuditListInputAction(::std::string::String);
impl ::std::ops::Deref for AuditListInputAction {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<AuditListInputAction> for ::std::string::String {
    fn from(value: AuditListInputAction) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for AuditListInputAction {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for AuditListInputAction {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for AuditListInputAction {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for AuditListInputAction {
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
#[doc = "asc: oldest first, paged with after_seq. desc: newest first, paged with before_seq."]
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
pub enum AuditListInputOrder {
    #[serde(rename = "asc")]
    Asc,
    #[serde(rename = "desc")]
    Desc,
}
impl ::std::fmt::Display for AuditListInputOrder {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Asc => f.write_str("asc"),
            Self::Desc => f.write_str("desc"),
        }
    }
}
impl ::std::str::FromStr for AuditListInputOrder {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "asc" => Ok(Self::Asc),
            "desc" => Ok(Self::Desc),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for AuditListInputOrder {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for AuditListInputOrder {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for AuditListInputOrder {
    fn default() -> Self {
        AuditListInputOrder::Asc
    }
}
#[doc = "audit.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AuditListResult {
    #[doc = "asc: the after_seq for the next page."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_after_seq: ::std::option::Option<i64>,
    #[doc = "desc: the before_seq for the next page."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_before_seq: ::std::option::Option<i64>,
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
#[doc = "audit.verify: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct AuditVerifyInput {}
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
#[doc = "One entry of schemas/ipc/error-catalogue.json (Engine Spec §4.6, UX §11.2)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CatalogueEntry {
    pub explanation_id: ::std::string::String,
    #[doc = "The primary fix."]
    pub fix: ::std::string::String,
    pub retryable: bool,
    pub rpc_code: i64,
    #[doc = "What happened."]
    pub title: ::std::string::String,
    #[doc = "Why, in one sentence."]
    pub why: ::std::string::String,
}
#[doc = "catalogue.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct CatalogueGetInput {}
#[doc = "catalogue.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CatalogueGetResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub head: ::std::option::Option<CatalogueGetResultHead>,
}
#[doc = "`CatalogueGetResultHead`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CatalogueGetResultHead {
    pub expired: bool,
    pub expires_at: Timestamp,
    pub published_at: Timestamp,
    pub sequence: ::std::num::NonZeroU64,
    #[doc = "baseline: shipped with VELTRIX; download: fetched later."]
    pub source: CatalogueGetResultHeadSource,
    #[doc = "YYYY.MM.N"]
    pub version: ::std::string::String,
}
#[doc = "baseline: shipped with VELTRIX; download: fetched later."]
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
pub enum CatalogueGetResultHeadSource {
    #[serde(rename = "baseline")]
    Baseline,
    #[serde(rename = "download")]
    Download,
}
impl ::std::fmt::Display for CatalogueGetResultHeadSource {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Baseline => f.write_str("baseline"),
            Self::Download => f.write_str("download"),
        }
    }
}
impl ::std::str::FromStr for CatalogueGetResultHeadSource {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "baseline" => Ok(Self::Baseline),
            "download" => Ok(Self::Download),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for CatalogueGetResultHeadSource {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for CatalogueGetResultHeadSource {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "changeplan.apply: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanApplyInput {
    pub plan_id: ChangeplanApplyInputPlanId,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub sudo_password: ::std::option::Option<ChangeplanApplyInputSudoPassword>,
}
#[doc = "`ChangeplanApplyInputPlanId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ChangeplanApplyInputPlanId(::std::string::String);
impl ::std::ops::Deref for ChangeplanApplyInputPlanId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ChangeplanApplyInputPlanId> for ::std::string::String {
    fn from(value: ChangeplanApplyInputPlanId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ChangeplanApplyInputPlanId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanApplyInputPlanId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanApplyInputPlanId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ChangeplanApplyInputPlanId {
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
#[doc = "`ChangeplanApplyInputSudoPassword`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ChangeplanApplyInputSudoPassword(::std::string::String);
impl ::std::ops::Deref for ChangeplanApplyInputSudoPassword {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ChangeplanApplyInputSudoPassword> for ::std::string::String {
    fn from(value: ChangeplanApplyInputSudoPassword) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ChangeplanApplyInputSudoPassword {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanApplyInputSudoPassword {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 1024usize {
            return Err("longer than 1024 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanApplyInputSudoPassword {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ChangeplanApplyInputSudoPassword {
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
#[doc = "changeplan.apply: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanApplyResult {
    pub job_id: Uuid,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "changeplan.approve: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanApproveInput {
    pub plan_id: ChangeplanApproveInputPlanId,
}
#[doc = "`ChangeplanApproveInputPlanId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ChangeplanApproveInputPlanId(::std::string::String);
impl ::std::ops::Deref for ChangeplanApproveInputPlanId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ChangeplanApproveInputPlanId> for ::std::string::String {
    fn from(value: ChangeplanApproveInputPlanId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ChangeplanApproveInputPlanId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanApproveInputPlanId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanApproveInputPlanId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ChangeplanApproveInputPlanId {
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
#[doc = "changeplan.approve: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanApproveResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub approval: ::std::option::Option<ChangeplanApproveResultApproval>,
    pub based_on_inspection_hash: ::std::string::String,
    pub plan_hash: ::std::string::String,
    pub plan_id: ::std::string::String,
    pub purpose: ::std::string::String,
    pub server_id: ::std::string::String,
    pub state: ChangeplanApproveResultState,
    pub steps: ::std::vec::Vec<ChangeplanApproveResultStepsItem>,
    pub template: ::std::string::String,
}
#[doc = "`ChangeplanApproveResultApproval`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanApproveResultApproval {
    pub approval_id: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expires_at: ::std::option::Option<::std::string::String>,
    pub state: ::std::string::String,
}
#[doc = "`ChangeplanApproveResultState`"]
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
pub enum ChangeplanApproveResultState {
    #[serde(rename = "draft")]
    Draft,
    #[serde(rename = "proposed")]
    Proposed,
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "applying")]
    Applying,
    #[serde(rename = "applied")]
    Applied,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "rejected")]
    Rejected,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "invalidated")]
    Invalidated,
}
impl ::std::fmt::Display for ChangeplanApproveResultState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Draft => f.write_str("draft"),
            Self::Proposed => f.write_str("proposed"),
            Self::Approved => f.write_str("approved"),
            Self::Applying => f.write_str("applying"),
            Self::Applied => f.write_str("applied"),
            Self::Failed => f.write_str("failed"),
            Self::Rejected => f.write_str("rejected"),
            Self::Expired => f.write_str("expired"),
            Self::Invalidated => f.write_str("invalidated"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanApproveResultState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "draft" => Ok(Self::Draft),
            "proposed" => Ok(Self::Proposed),
            "approved" => Ok(Self::Approved),
            "applying" => Ok(Self::Applying),
            "applied" => Ok(Self::Applied),
            "failed" => Ok(Self::Failed),
            "rejected" => Ok(Self::Rejected),
            "expired" => Ok(Self::Expired),
            "invalidated" => Ok(Self::Invalidated),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanApproveResultState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanApproveResultState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanApproveResultStepsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanApproveResultStepsItem {
    pub action: ::std::string::String,
    pub commands_preview: ::std::vec::Vec<::std::string::String>,
    pub description: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub detail:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub key: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub outcome: ::std::option::Option<ChangeplanApproveResultStepsItemOutcome>,
    pub params: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub privileged: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reverse: ::std::option::Option<::std::string::String>,
    pub risk: ChangeplanApproveResultStepsItemRisk,
    pub seq: i64,
    pub step_id: ::std::string::String,
}
#[doc = "`ChangeplanApproveResultStepsItemOutcome`"]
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
pub enum ChangeplanApproveResultStepsItemOutcome {
    #[serde(rename = "already_satisfied")]
    AlreadySatisfied,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "reversed")]
    Reversed,
}
impl ::std::fmt::Display for ChangeplanApproveResultStepsItemOutcome {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::AlreadySatisfied => f.write_str("already_satisfied"),
            Self::Succeeded => f.write_str("succeeded"),
            Self::Failed => f.write_str("failed"),
            Self::Reversed => f.write_str("reversed"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanApproveResultStepsItemOutcome {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "already_satisfied" => Ok(Self::AlreadySatisfied),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "reversed" => Ok(Self::Reversed),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanApproveResultStepsItemOutcome {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanApproveResultStepsItemOutcome {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanApproveResultStepsItemRisk`"]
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
pub enum ChangeplanApproveResultStepsItemRisk {
    #[serde(rename = "low")]
    Low,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "high")]
    High,
}
impl ::std::fmt::Display for ChangeplanApproveResultStepsItemRisk {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Low => f.write_str("low"),
            Self::Medium => f.write_str("medium"),
            Self::High => f.write_str("high"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanApproveResultStepsItemRisk {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanApproveResultStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanApproveResultStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "changeplan.create: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanCreateInput {
    #[serde(default, skip_serializing_if = "::serde_json::Map::is_empty")]
    pub params: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub server_id: ChangeplanCreateInputServerId,
    pub template: ChangeplanCreateInputTemplate,
}
#[doc = "`ChangeplanCreateInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ChangeplanCreateInputServerId(::std::string::String);
impl ::std::ops::Deref for ChangeplanCreateInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ChangeplanCreateInputServerId> for ::std::string::String {
    fn from(value: ChangeplanCreateInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ChangeplanCreateInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanCreateInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanCreateInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ChangeplanCreateInputServerId {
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
#[doc = "`ChangeplanCreateInputTemplate`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ChangeplanCreateInputTemplate(::std::string::String);
impl ::std::ops::Deref for ChangeplanCreateInputTemplate {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ChangeplanCreateInputTemplate> for ::std::string::String {
    fn from(value: ChangeplanCreateInputTemplate) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ChangeplanCreateInputTemplate {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanCreateInputTemplate {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 63usize {
            return Err("longer than 63 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanCreateInputTemplate {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ChangeplanCreateInputTemplate {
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
#[doc = "changeplan.create: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanCreateResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub approval: ::std::option::Option<ChangeplanCreateResultApproval>,
    pub based_on_inspection_hash: ::std::string::String,
    pub plan_hash: ::std::string::String,
    pub plan_id: ::std::string::String,
    pub purpose: ::std::string::String,
    pub server_id: ::std::string::String,
    pub state: ChangeplanCreateResultState,
    pub steps: ::std::vec::Vec<ChangeplanCreateResultStepsItem>,
    pub template: ::std::string::String,
}
#[doc = "`ChangeplanCreateResultApproval`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanCreateResultApproval {
    pub approval_id: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expires_at: ::std::option::Option<::std::string::String>,
    pub state: ::std::string::String,
}
#[doc = "`ChangeplanCreateResultState`"]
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
pub enum ChangeplanCreateResultState {
    #[serde(rename = "draft")]
    Draft,
    #[serde(rename = "proposed")]
    Proposed,
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "applying")]
    Applying,
    #[serde(rename = "applied")]
    Applied,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "rejected")]
    Rejected,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "invalidated")]
    Invalidated,
}
impl ::std::fmt::Display for ChangeplanCreateResultState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Draft => f.write_str("draft"),
            Self::Proposed => f.write_str("proposed"),
            Self::Approved => f.write_str("approved"),
            Self::Applying => f.write_str("applying"),
            Self::Applied => f.write_str("applied"),
            Self::Failed => f.write_str("failed"),
            Self::Rejected => f.write_str("rejected"),
            Self::Expired => f.write_str("expired"),
            Self::Invalidated => f.write_str("invalidated"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanCreateResultState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "draft" => Ok(Self::Draft),
            "proposed" => Ok(Self::Proposed),
            "approved" => Ok(Self::Approved),
            "applying" => Ok(Self::Applying),
            "applied" => Ok(Self::Applied),
            "failed" => Ok(Self::Failed),
            "rejected" => Ok(Self::Rejected),
            "expired" => Ok(Self::Expired),
            "invalidated" => Ok(Self::Invalidated),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanCreateResultState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanCreateResultState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanCreateResultStepsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanCreateResultStepsItem {
    pub action: ::std::string::String,
    pub commands_preview: ::std::vec::Vec<::std::string::String>,
    pub description: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub detail:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub key: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub outcome: ::std::option::Option<ChangeplanCreateResultStepsItemOutcome>,
    pub params: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub privileged: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reverse: ::std::option::Option<::std::string::String>,
    pub risk: ChangeplanCreateResultStepsItemRisk,
    pub seq: i64,
    pub step_id: ::std::string::String,
}
#[doc = "`ChangeplanCreateResultStepsItemOutcome`"]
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
pub enum ChangeplanCreateResultStepsItemOutcome {
    #[serde(rename = "already_satisfied")]
    AlreadySatisfied,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "reversed")]
    Reversed,
}
impl ::std::fmt::Display for ChangeplanCreateResultStepsItemOutcome {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::AlreadySatisfied => f.write_str("already_satisfied"),
            Self::Succeeded => f.write_str("succeeded"),
            Self::Failed => f.write_str("failed"),
            Self::Reversed => f.write_str("reversed"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanCreateResultStepsItemOutcome {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "already_satisfied" => Ok(Self::AlreadySatisfied),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "reversed" => Ok(Self::Reversed),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanCreateResultStepsItemOutcome {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanCreateResultStepsItemOutcome {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanCreateResultStepsItemRisk`"]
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
pub enum ChangeplanCreateResultStepsItemRisk {
    #[serde(rename = "low")]
    Low,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "high")]
    High,
}
impl ::std::fmt::Display for ChangeplanCreateResultStepsItemRisk {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Low => f.write_str("low"),
            Self::Medium => f.write_str("medium"),
            Self::High => f.write_str("high"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanCreateResultStepsItemRisk {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanCreateResultStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanCreateResultStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "changeplan.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanGetInput {
    pub plan_id: ChangeplanGetInputPlanId,
}
#[doc = "`ChangeplanGetInputPlanId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ChangeplanGetInputPlanId(::std::string::String);
impl ::std::ops::Deref for ChangeplanGetInputPlanId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ChangeplanGetInputPlanId> for ::std::string::String {
    fn from(value: ChangeplanGetInputPlanId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ChangeplanGetInputPlanId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanGetInputPlanId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanGetInputPlanId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ChangeplanGetInputPlanId {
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
#[doc = "changeplan.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanGetResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub approval: ::std::option::Option<ChangeplanGetResultApproval>,
    pub based_on_inspection_hash: ::std::string::String,
    pub plan_hash: ::std::string::String,
    pub plan_id: ::std::string::String,
    pub purpose: ::std::string::String,
    pub server_id: ::std::string::String,
    pub state: ChangeplanGetResultState,
    pub steps: ::std::vec::Vec<ChangeplanGetResultStepsItem>,
    pub template: ::std::string::String,
}
#[doc = "`ChangeplanGetResultApproval`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanGetResultApproval {
    pub approval_id: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expires_at: ::std::option::Option<::std::string::String>,
    pub state: ::std::string::String,
}
#[doc = "`ChangeplanGetResultState`"]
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
pub enum ChangeplanGetResultState {
    #[serde(rename = "draft")]
    Draft,
    #[serde(rename = "proposed")]
    Proposed,
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "applying")]
    Applying,
    #[serde(rename = "applied")]
    Applied,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "rejected")]
    Rejected,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "invalidated")]
    Invalidated,
}
impl ::std::fmt::Display for ChangeplanGetResultState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Draft => f.write_str("draft"),
            Self::Proposed => f.write_str("proposed"),
            Self::Approved => f.write_str("approved"),
            Self::Applying => f.write_str("applying"),
            Self::Applied => f.write_str("applied"),
            Self::Failed => f.write_str("failed"),
            Self::Rejected => f.write_str("rejected"),
            Self::Expired => f.write_str("expired"),
            Self::Invalidated => f.write_str("invalidated"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanGetResultState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "draft" => Ok(Self::Draft),
            "proposed" => Ok(Self::Proposed),
            "approved" => Ok(Self::Approved),
            "applying" => Ok(Self::Applying),
            "applied" => Ok(Self::Applied),
            "failed" => Ok(Self::Failed),
            "rejected" => Ok(Self::Rejected),
            "expired" => Ok(Self::Expired),
            "invalidated" => Ok(Self::Invalidated),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanGetResultState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanGetResultState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanGetResultStepsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanGetResultStepsItem {
    pub action: ::std::string::String,
    pub commands_preview: ::std::vec::Vec<::std::string::String>,
    pub description: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub detail:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub key: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub outcome: ::std::option::Option<ChangeplanGetResultStepsItemOutcome>,
    pub params: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub privileged: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reverse: ::std::option::Option<::std::string::String>,
    pub risk: ChangeplanGetResultStepsItemRisk,
    pub seq: i64,
    pub step_id: ::std::string::String,
}
#[doc = "`ChangeplanGetResultStepsItemOutcome`"]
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
pub enum ChangeplanGetResultStepsItemOutcome {
    #[serde(rename = "already_satisfied")]
    AlreadySatisfied,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "reversed")]
    Reversed,
}
impl ::std::fmt::Display for ChangeplanGetResultStepsItemOutcome {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::AlreadySatisfied => f.write_str("already_satisfied"),
            Self::Succeeded => f.write_str("succeeded"),
            Self::Failed => f.write_str("failed"),
            Self::Reversed => f.write_str("reversed"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanGetResultStepsItemOutcome {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "already_satisfied" => Ok(Self::AlreadySatisfied),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "reversed" => Ok(Self::Reversed),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanGetResultStepsItemOutcome {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanGetResultStepsItemOutcome {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanGetResultStepsItemRisk`"]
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
pub enum ChangeplanGetResultStepsItemRisk {
    #[serde(rename = "low")]
    Low,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "high")]
    High,
}
impl ::std::fmt::Display for ChangeplanGetResultStepsItemRisk {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Low => f.write_str("low"),
            Self::Medium => f.write_str("medium"),
            Self::High => f.write_str("high"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanGetResultStepsItemRisk {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanGetResultStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanGetResultStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "changeplan.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanListInput {
    pub server_id: ChangeplanListInputServerId,
}
#[doc = "`ChangeplanListInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ChangeplanListInputServerId(::std::string::String);
impl ::std::ops::Deref for ChangeplanListInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ChangeplanListInputServerId> for ::std::string::String {
    fn from(value: ChangeplanListInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ChangeplanListInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanListInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanListInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ChangeplanListInputServerId {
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
#[doc = "changeplan.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanListResult {
    pub plans: ::std::vec::Vec<ChangeplanListResultPlansItem>,
}
#[doc = "`ChangeplanListResultPlansItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanListResultPlansItem {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub approval: ::std::option::Option<ChangeplanListResultPlansItemApproval>,
    pub based_on_inspection_hash: ::std::string::String,
    pub plan_hash: ::std::string::String,
    pub plan_id: ::std::string::String,
    pub purpose: ::std::string::String,
    pub server_id: ::std::string::String,
    pub state: ChangeplanListResultPlansItemState,
    pub steps: ::std::vec::Vec<ChangeplanListResultPlansItemStepsItem>,
    pub template: ::std::string::String,
}
#[doc = "`ChangeplanListResultPlansItemApproval`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanListResultPlansItemApproval {
    pub approval_id: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expires_at: ::std::option::Option<::std::string::String>,
    pub state: ::std::string::String,
}
#[doc = "`ChangeplanListResultPlansItemState`"]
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
pub enum ChangeplanListResultPlansItemState {
    #[serde(rename = "draft")]
    Draft,
    #[serde(rename = "proposed")]
    Proposed,
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "applying")]
    Applying,
    #[serde(rename = "applied")]
    Applied,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "rejected")]
    Rejected,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "invalidated")]
    Invalidated,
}
impl ::std::fmt::Display for ChangeplanListResultPlansItemState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Draft => f.write_str("draft"),
            Self::Proposed => f.write_str("proposed"),
            Self::Approved => f.write_str("approved"),
            Self::Applying => f.write_str("applying"),
            Self::Applied => f.write_str("applied"),
            Self::Failed => f.write_str("failed"),
            Self::Rejected => f.write_str("rejected"),
            Self::Expired => f.write_str("expired"),
            Self::Invalidated => f.write_str("invalidated"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanListResultPlansItemState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "draft" => Ok(Self::Draft),
            "proposed" => Ok(Self::Proposed),
            "approved" => Ok(Self::Approved),
            "applying" => Ok(Self::Applying),
            "applied" => Ok(Self::Applied),
            "failed" => Ok(Self::Failed),
            "rejected" => Ok(Self::Rejected),
            "expired" => Ok(Self::Expired),
            "invalidated" => Ok(Self::Invalidated),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanListResultPlansItemState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanListResultPlansItemState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanListResultPlansItemStepsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanListResultPlansItemStepsItem {
    pub action: ::std::string::String,
    pub commands_preview: ::std::vec::Vec<::std::string::String>,
    pub description: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub detail:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub key: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub outcome: ::std::option::Option<ChangeplanListResultPlansItemStepsItemOutcome>,
    pub params: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub privileged: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reverse: ::std::option::Option<::std::string::String>,
    pub risk: ChangeplanListResultPlansItemStepsItemRisk,
    pub seq: i64,
    pub step_id: ::std::string::String,
}
#[doc = "`ChangeplanListResultPlansItemStepsItemOutcome`"]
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
pub enum ChangeplanListResultPlansItemStepsItemOutcome {
    #[serde(rename = "already_satisfied")]
    AlreadySatisfied,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "reversed")]
    Reversed,
}
impl ::std::fmt::Display for ChangeplanListResultPlansItemStepsItemOutcome {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::AlreadySatisfied => f.write_str("already_satisfied"),
            Self::Succeeded => f.write_str("succeeded"),
            Self::Failed => f.write_str("failed"),
            Self::Reversed => f.write_str("reversed"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanListResultPlansItemStepsItemOutcome {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "already_satisfied" => Ok(Self::AlreadySatisfied),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "reversed" => Ok(Self::Reversed),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanListResultPlansItemStepsItemOutcome {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String>
    for ChangeplanListResultPlansItemStepsItemOutcome
{
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanListResultPlansItemStepsItemRisk`"]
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
pub enum ChangeplanListResultPlansItemStepsItemRisk {
    #[serde(rename = "low")]
    Low,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "high")]
    High,
}
impl ::std::fmt::Display for ChangeplanListResultPlansItemStepsItemRisk {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Low => f.write_str("low"),
            Self::Medium => f.write_str("medium"),
            Self::High => f.write_str("high"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanListResultPlansItemStepsItemRisk {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanListResultPlansItemStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanListResultPlansItemStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "changeplan.reject: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanRejectInput {
    pub plan_id: ChangeplanRejectInputPlanId,
}
#[doc = "`ChangeplanRejectInputPlanId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ChangeplanRejectInputPlanId(::std::string::String);
impl ::std::ops::Deref for ChangeplanRejectInputPlanId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ChangeplanRejectInputPlanId> for ::std::string::String {
    fn from(value: ChangeplanRejectInputPlanId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ChangeplanRejectInputPlanId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanRejectInputPlanId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanRejectInputPlanId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ChangeplanRejectInputPlanId {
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
#[doc = "changeplan.reject: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanRejectResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub approval: ::std::option::Option<ChangeplanRejectResultApproval>,
    pub based_on_inspection_hash: ::std::string::String,
    pub plan_hash: ::std::string::String,
    pub plan_id: ::std::string::String,
    pub purpose: ::std::string::String,
    pub server_id: ::std::string::String,
    pub state: ChangeplanRejectResultState,
    pub steps: ::std::vec::Vec<ChangeplanRejectResultStepsItem>,
    pub template: ::std::string::String,
}
#[doc = "`ChangeplanRejectResultApproval`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanRejectResultApproval {
    pub approval_id: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expires_at: ::std::option::Option<::std::string::String>,
    pub state: ::std::string::String,
}
#[doc = "`ChangeplanRejectResultState`"]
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
pub enum ChangeplanRejectResultState {
    #[serde(rename = "draft")]
    Draft,
    #[serde(rename = "proposed")]
    Proposed,
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "applying")]
    Applying,
    #[serde(rename = "applied")]
    Applied,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "rejected")]
    Rejected,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "invalidated")]
    Invalidated,
}
impl ::std::fmt::Display for ChangeplanRejectResultState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Draft => f.write_str("draft"),
            Self::Proposed => f.write_str("proposed"),
            Self::Approved => f.write_str("approved"),
            Self::Applying => f.write_str("applying"),
            Self::Applied => f.write_str("applied"),
            Self::Failed => f.write_str("failed"),
            Self::Rejected => f.write_str("rejected"),
            Self::Expired => f.write_str("expired"),
            Self::Invalidated => f.write_str("invalidated"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanRejectResultState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "draft" => Ok(Self::Draft),
            "proposed" => Ok(Self::Proposed),
            "approved" => Ok(Self::Approved),
            "applying" => Ok(Self::Applying),
            "applied" => Ok(Self::Applied),
            "failed" => Ok(Self::Failed),
            "rejected" => Ok(Self::Rejected),
            "expired" => Ok(Self::Expired),
            "invalidated" => Ok(Self::Invalidated),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanRejectResultState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanRejectResultState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanRejectResultStepsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanRejectResultStepsItem {
    pub action: ::std::string::String,
    pub commands_preview: ::std::vec::Vec<::std::string::String>,
    pub description: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub detail:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub key: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub outcome: ::std::option::Option<ChangeplanRejectResultStepsItemOutcome>,
    pub params: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub privileged: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reverse: ::std::option::Option<::std::string::String>,
    pub risk: ChangeplanRejectResultStepsItemRisk,
    pub seq: i64,
    pub step_id: ::std::string::String,
}
#[doc = "`ChangeplanRejectResultStepsItemOutcome`"]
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
pub enum ChangeplanRejectResultStepsItemOutcome {
    #[serde(rename = "already_satisfied")]
    AlreadySatisfied,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "reversed")]
    Reversed,
}
impl ::std::fmt::Display for ChangeplanRejectResultStepsItemOutcome {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::AlreadySatisfied => f.write_str("already_satisfied"),
            Self::Succeeded => f.write_str("succeeded"),
            Self::Failed => f.write_str("failed"),
            Self::Reversed => f.write_str("reversed"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanRejectResultStepsItemOutcome {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "already_satisfied" => Ok(Self::AlreadySatisfied),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "reversed" => Ok(Self::Reversed),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanRejectResultStepsItemOutcome {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanRejectResultStepsItemOutcome {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ChangeplanRejectResultStepsItemRisk`"]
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
pub enum ChangeplanRejectResultStepsItemRisk {
    #[serde(rename = "low")]
    Low,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "high")]
    High,
}
impl ::std::fmt::Display for ChangeplanRejectResultStepsItemRisk {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Low => f.write_str("low"),
            Self::Medium => f.write_str("medium"),
            Self::High => f.write_str("high"),
        }
    }
}
impl ::std::str::FromStr for ChangeplanRejectResultStepsItemRisk {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanRejectResultStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanRejectResultStepsItemRisk {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "changeplan.templates: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanTemplatesInput {
    pub server_id: ChangeplanTemplatesInputServerId,
}
#[doc = "`ChangeplanTemplatesInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ChangeplanTemplatesInputServerId(::std::string::String);
impl ::std::ops::Deref for ChangeplanTemplatesInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ChangeplanTemplatesInputServerId> for ::std::string::String {
    fn from(value: ChangeplanTemplatesInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ChangeplanTemplatesInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ChangeplanTemplatesInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ChangeplanTemplatesInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ChangeplanTemplatesInputServerId {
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
#[doc = "changeplan.templates: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanTemplatesResult {
    pub inspected: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next: ::std::option::Option<::std::string::String>,
    pub templates: ::std::vec::Vec<ChangeplanTemplatesResultTemplatesItem>,
}
#[doc = "`ChangeplanTemplatesResultTemplatesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ChangeplanTemplatesResultTemplatesItem {
    pub applicable: bool,
    pub done: bool,
    pub name: ::std::string::String,
    pub purpose: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reason: ::std::option::Option<::std::string::String>,
    pub version: ::std::string::String,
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
#[doc = "One compatibility check (Catalogue Spec §15): L1-001…013, a known issue L1-1xx, or a Level 2 step L2-*."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CompatCheck {
    #[doc = "What the check found: files, packages, constraints, log lines."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub evidence: ::std::option::Option<::serde_json::Value>,
    pub explanation_id: ::std::string::String,
    #[doc = "A suggested fix, when there is one."]
    #[serde(default, skip_serializing_if = "::serde_json::Map::is_empty")]
    pub fix: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub id: ::std::string::String,
    pub message: ::std::string::String,
    pub status: CompatStatus,
}
#[doc = "compat.check: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct CompatCheckInput {}
#[doc = "compat.check: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CompatCheckResult {
    pub report: CompatReport,
}
#[doc = "A stored compatibility report (Catalogue Spec §15; E19-04)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CompatReport {
    pub catalogue_version: ::std::string::String,
    pub checks: ::std::vec::Vec<CompatCheck>,
    #[doc = "The commit judged; null when Level 1 judged a folder with uncommitted changes."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub commit: ::std::option::Option<::std::string::String>,
    #[doc = "SHA-256 over project.json, dependencies.json and pipeline.json."]
    pub config_hash: ::std::string::String,
    pub created_at: Timestamp,
    pub id: Uuid,
    #[doc = "The Level 2 job that made it."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub job_id: ::std::option::Option<Uuid>,
    pub level: CompatReportLevel,
    #[doc = "Level 2: what it doesn't prove (§13.3)."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub limits: ::std::vec::Vec<::std::string::String>,
    pub summary: CompatSummary,
    #[doc = "The versions judged: php, node and each service's name."]
    pub targets: ::std::collections::HashMap<::std::string::String, ::std::string::String>,
}
#[doc = "compat.report.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct CompatReportGetInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub level: ::std::option::Option<CompatReportGetInputLevel>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub report_id: ::std::option::Option<Uuid>,
}
#[doc = "`CompatReportGetInputLevel`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct CompatReportGetInputLevel(f64);
impl ::std::ops::Deref for CompatReportGetInputLevel {
    type Target = f64;
    fn deref(&self) -> &f64 {
        &self.0
    }
}
impl ::std::convert::From<CompatReportGetInputLevel> for f64 {
    fn from(value: CompatReportGetInputLevel) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for CompatReportGetInputLevel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<f64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<f64> for CompatReportGetInputLevel {
    type Error = self::error::ConversionError;
    fn try_from(value: f64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_f64, 2_f64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for CompatReportGetInputLevel {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<f64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "compat.report.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CompatReportGetResult {
    pub report: CompatReport,
}
#[doc = "`CompatReportLevel`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct CompatReportLevel(f64);
impl ::std::ops::Deref for CompatReportLevel {
    type Target = f64;
    fn deref(&self) -> &f64 {
        &self.0
    }
}
impl ::std::convert::From<CompatReportLevel> for f64 {
    fn from(value: CompatReportLevel) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for CompatReportLevel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<f64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<f64> for CompatReportLevel {
    type Error = self::error::ConversionError;
    fn try_from(value: f64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_f64, 2_f64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for CompatReportLevel {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<f64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "compat.report.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CompatReportListInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub level: ::std::option::Option<CompatReportListInputLevel>,
    #[serde(default = "defaults::default_nzu64::<::std::num::NonZeroU64, 20>")]
    pub limit: ::std::num::NonZeroU64,
}
impl ::std::default::Default for CompatReportListInput {
    fn default() -> Self {
        Self {
            level: Default::default(),
            limit: defaults::default_nzu64::<::std::num::NonZeroU64, 20>(),
        }
    }
}
#[doc = "`CompatReportListInputLevel`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct CompatReportListInputLevel(f64);
impl ::std::ops::Deref for CompatReportListInputLevel {
    type Target = f64;
    fn deref(&self) -> &f64 {
        &self.0
    }
}
impl ::std::convert::From<CompatReportListInputLevel> for f64 {
    fn from(value: CompatReportListInputLevel) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for CompatReportListInputLevel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<f64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<f64> for CompatReportListInputLevel {
    type Error = self::error::ConversionError;
    fn try_from(value: f64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_f64, 2_f64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for CompatReportListInputLevel {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<f64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "compat.report.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CompatReportListResult {
    pub reports: ::std::vec::Vec<CompatReportSummary>,
}
#[doc = "A stored report without its checks (compat.report.list)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CompatReportSummary {
    pub catalogue_version: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub commit: ::std::option::Option<::std::string::String>,
    pub created_at: Timestamp,
    pub id: Uuid,
    pub level: CompatReportSummaryLevel,
    pub summary: CompatSummary,
    #[doc = "The versions judged: php, node and each service's name."]
    pub targets: ::std::collections::HashMap<::std::string::String, ::std::string::String>,
}
#[doc = "`CompatReportSummaryLevel`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct CompatReportSummaryLevel(f64);
impl ::std::ops::Deref for CompatReportSummaryLevel {
    type Target = f64;
    fn deref(&self) -> &f64 {
        &self.0
    }
}
impl ::std::convert::From<CompatReportSummaryLevel> for f64 {
    fn from(value: CompatReportSummaryLevel) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for CompatReportSummaryLevel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<f64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<f64> for CompatReportSummaryLevel {
    type Error = self::error::ConversionError;
    fn try_from(value: f64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_f64, 2_f64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for CompatReportSummaryLevel {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<f64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "A check's status, as readiness's; not run is never passed (Catalogue Spec §15)."]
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
pub enum CompatStatus {
    #[serde(rename = "passed")]
    Passed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "warning")]
    Warning,
    #[serde(rename = "not_run")]
    NotRun,
    #[serde(rename = "unknown")]
    Unknown,
}
impl ::std::fmt::Display for CompatStatus {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Passed => f.write_str("passed"),
            Self::Failed => f.write_str("failed"),
            Self::Warning => f.write_str("warning"),
            Self::NotRun => f.write_str("not_run"),
            Self::Unknown => f.write_str("unknown"),
        }
    }
}
impl ::std::str::FromStr for CompatStatus {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "passed" => Ok(Self::Passed),
            "failed" => Ok(Self::Failed),
            "warning" => Ok(Self::Warning),
            "not_run" => Ok(Self::NotRun),
            "unknown" => Ok(Self::Unknown),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for CompatStatus {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for CompatStatus {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`CompatSummary`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CompatSummary {
    pub failed: u64,
    pub not_run: u64,
    pub passed: u64,
    pub unknown: u64,
    pub warning: u64,
}
#[doc = "compat.test: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct CompatTestInput {
    #[doc = "The full commit ID to test; HEAD when left out (VALIDATION_SCHEMA when it isn't one)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub commit: ::std::option::Option<CompatTestInputCommit>,
    #[doc = "Run Level 2 even when Level 1 has failures, to see how it fails."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub force: ::std::option::Option<bool>,
    #[doc = "Versions to test instead of the selections: php, node, or a service's name (COMPAT_TARGET_UNKNOWN otherwise, or for a value that isn't a version)."]
    #[serde(default, skip_serializing_if = "::std::collections::HashMap::is_empty")]
    pub targets: ::std::collections::HashMap<::std::string::String, CompatTestInputTargetsValue>,
}
#[doc = "The full commit ID to test; HEAD when left out (VALIDATION_SCHEMA when it isn't one)."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct CompatTestInputCommit(::std::string::String);
impl ::std::ops::Deref for CompatTestInputCommit {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CompatTestInputCommit> for ::std::string::String {
    fn from(value: CompatTestInputCommit) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for CompatTestInputCommit {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for CompatTestInputCommit {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 40usize {
            return Err("shorter than 40 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for CompatTestInputCommit {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for CompatTestInputCommit {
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
#[doc = "`CompatTestInputTargetsValue`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct CompatTestInputTargetsValue(::std::string::String);
impl ::std::ops::Deref for CompatTestInputTargetsValue {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CompatTestInputTargetsValue> for ::std::string::String {
    fn from(value: CompatTestInputTargetsValue) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for CompatTestInputTargetsValue {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for CompatTestInputTargetsValue {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 32usize {
            return Err("longer than 32 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for CompatTestInputTargetsValue {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for CompatTestInputTargetsValue {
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
#[doc = "compat.test: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CompatTestResult {
    pub job_id: Uuid,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "A problem in a configuration file (Config Spec §7)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ConfigFinding {
    pub explanation_id: ::std::string::String,
    pub file: ::std::string::String,
    #[doc = "An unambiguous fix, when there is one."]
    #[serde(default, skip_serializing_if = "::serde_json::Map::is_empty")]
    pub fix: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub message: ::std::string::String,
    #[doc = "RFC 6901 JSON Pointer to the node."]
    pub pointer: ::std::string::String,
    #[doc = "G003, P010, or S:<keyword> for structural problems."]
    pub rule: ::std::string::String,
    pub severity: ConfigFindingSeverity,
}
#[doc = "`ConfigFindingSeverity`"]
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
pub enum ConfigFindingSeverity {
    #[serde(rename = "error")]
    Error,
    #[serde(rename = "warning")]
    Warning,
}
impl ::std::fmt::Display for ConfigFindingSeverity {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Error => f.write_str("error"),
            Self::Warning => f.write_str("warning"),
        }
    }
}
impl ::std::str::FromStr for ConfigFindingSeverity {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "error" => Ok(Self::Error),
            "warning" => Ok(Self::Warning),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ConfigFindingSeverity {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ConfigFindingSeverity {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "dependencies.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct DependenciesGetInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub check: ::std::option::Option<bool>,
}
#[doc = "dependencies.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesGetResult {
    pub catalogue: DependenciesGetResultCatalogue,
    pub proposals: ::std::vec::Vec<DependenciesGetResultProposalsItem>,
    pub runtimes: ::std::vec::Vec<DependenciesGetResultRuntimesItem>,
    pub services: ::std::vec::Vec<DependenciesGetResultServicesItem>,
}
#[doc = "`DependenciesGetResultCatalogue`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesGetResultCatalogue {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub named: ::std::option::Option<::std::string::String>,
    pub named_installed: bool,
    pub newest: ::std::string::String,
}
#[doc = "An update proposal (Catalogue Spec §11.2)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesGetResultProposalsItem {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub from: ::std::option::Option<::std::string::String>,
    #[doc = "catalogue_version, php, node, or the service's name."]
    pub key: ::std::string::String,
    pub kind: DependenciesGetResultProposalsItemKind,
    pub level2_recommended: bool,
    pub reason: ::std::string::String,
    pub to: ::std::string::String,
}
#[doc = "`DependenciesGetResultProposalsItemKind`"]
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
pub enum DependenciesGetResultProposalsItemKind {
    #[serde(rename = "catalogue")]
    Catalogue,
    #[serde(rename = "runtime")]
    Runtime,
    #[serde(rename = "service")]
    Service,
}
impl ::std::fmt::Display for DependenciesGetResultProposalsItemKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Catalogue => f.write_str("catalogue"),
            Self::Runtime => f.write_str("runtime"),
            Self::Service => f.write_str("service"),
        }
    }
}
impl ::std::str::FromStr for DependenciesGetResultProposalsItemKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "catalogue" => Ok(Self::Catalogue),
            "runtime" => Ok(Self::Runtime),
            "service" => Ok(Self::Service),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesGetResultProposalsItemKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesGetResultProposalsItemKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DependenciesGetResultRuntimesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesGetResultRuntimesItem {
    pub choices: ::std::vec::Vec<DependenciesGetResultRuntimesItemChoicesItem>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub constraint: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub constraint_source: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub eol: ::std::option::Option<::std::string::String>,
    pub id: DependenciesGetResultRuntimesItemId,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub in_catalogue: ::std::option::Option<bool>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub latest_patch: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub line: ::std::option::Option<::std::string::String>,
    pub selected: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub status: ::std::option::Option<::std::string::String>,
    pub update_policy: DependenciesGetResultRuntimesItemUpdatePolicy,
}
#[doc = "`DependenciesGetResultRuntimesItemChoicesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesGetResultRuntimesItemChoicesItem {
    #[doc = "The app's constraint allows it."]
    pub allowed: bool,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub eol: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub latest_patch: ::std::option::Option<::std::string::String>,
    pub recommended: bool,
    pub status: ::std::string::String,
    #[doc = "Services: the current version upgrades to it in place."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub upgrade_in_place: ::std::option::Option<bool>,
    pub version: ::std::string::String,
}
#[doc = "`DependenciesGetResultRuntimesItemId`"]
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
pub enum DependenciesGetResultRuntimesItemId {
    #[serde(rename = "php")]
    Php,
    #[serde(rename = "node")]
    Node,
}
impl ::std::fmt::Display for DependenciesGetResultRuntimesItemId {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Php => f.write_str("php"),
            Self::Node => f.write_str("node"),
        }
    }
}
impl ::std::str::FromStr for DependenciesGetResultRuntimesItemId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "php" => Ok(Self::Php),
            "node" => Ok(Self::Node),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesGetResultRuntimesItemId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesGetResultRuntimesItemId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DependenciesGetResultRuntimesItemUpdatePolicy`"]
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
pub enum DependenciesGetResultRuntimesItemUpdatePolicy {
    #[serde(rename = "patch")]
    Patch,
    #[serde(rename = "minor")]
    Minor,
    #[serde(rename = "manual")]
    Manual,
}
impl ::std::fmt::Display for DependenciesGetResultRuntimesItemUpdatePolicy {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Patch => f.write_str("patch"),
            Self::Minor => f.write_str("minor"),
            Self::Manual => f.write_str("manual"),
        }
    }
}
impl ::std::str::FromStr for DependenciesGetResultRuntimesItemUpdatePolicy {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "patch" => Ok(Self::Patch),
            "minor" => Ok(Self::Minor),
            "manual" => Ok(Self::Manual),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesGetResultRuntimesItemUpdatePolicy {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String>
    for DependenciesGetResultRuntimesItemUpdatePolicy
{
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DependenciesGetResultServicesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesGetResultServicesItem {
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub choices: ::std::vec::Vec<DependenciesGetResultServicesItemChoicesItem>,
    pub engine: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub eol: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub in_catalogue: ::std::option::Option<bool>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub latest_patch: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub line: ::std::option::Option<::std::string::String>,
    pub managed: bool,
    pub name: ::std::string::String,
    pub role: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub status: ::std::option::Option<::std::string::String>,
    pub update_policy: DependenciesGetResultServicesItemUpdatePolicy,
    pub version: ::std::string::String,
}
#[doc = "`DependenciesGetResultServicesItemChoicesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesGetResultServicesItemChoicesItem {
    #[doc = "The app's constraint allows it."]
    pub allowed: bool,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub eol: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub latest_patch: ::std::option::Option<::std::string::String>,
    pub recommended: bool,
    pub status: ::std::string::String,
    #[doc = "Services: the current version upgrades to it in place."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub upgrade_in_place: ::std::option::Option<bool>,
    pub version: ::std::string::String,
}
#[doc = "`DependenciesGetResultServicesItemUpdatePolicy`"]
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
pub enum DependenciesGetResultServicesItemUpdatePolicy {
    #[serde(rename = "patch")]
    Patch,
    #[serde(rename = "manual")]
    Manual,
}
impl ::std::fmt::Display for DependenciesGetResultServicesItemUpdatePolicy {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Patch => f.write_str("patch"),
            Self::Manual => f.write_str("manual"),
        }
    }
}
impl ::std::str::FromStr for DependenciesGetResultServicesItemUpdatePolicy {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "patch" => Ok(Self::Patch),
            "manual" => Ok(Self::Manual),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesGetResultServicesItemUpdatePolicy {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String>
    for DependenciesGetResultServicesItemUpdatePolicy
{
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "dependencies.set: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct DependenciesSetInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub catalogue_version: ::std::option::Option<DependenciesSetInputCatalogueVersion>,
    #[doc = "php / node → version."]
    #[serde(default, skip_serializing_if = "::std::collections::HashMap::is_empty")]
    pub runtimes:
        ::std::collections::HashMap<::std::string::String, DependenciesSetInputRuntimesValue>,
    #[doc = "Service name → version."]
    #[serde(default, skip_serializing_if = "::std::collections::HashMap::is_empty")]
    pub services:
        ::std::collections::HashMap<::std::string::String, DependenciesSetInputServicesValue>,
    #[doc = "php / node / a service's name → patch, minor (runtimes) or manual."]
    #[serde(default, skip_serializing_if = "::std::collections::HashMap::is_empty")]
    pub update_policy:
        ::std::collections::HashMap<::std::string::String, DependenciesSetInputUpdatePolicyValue>,
}
#[doc = "`DependenciesSetInputCatalogueVersion`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct DependenciesSetInputCatalogueVersion(::std::string::String);
impl ::std::ops::Deref for DependenciesSetInputCatalogueVersion {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<DependenciesSetInputCatalogueVersion> for ::std::string::String {
    fn from(value: DependenciesSetInputCatalogueVersion) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for DependenciesSetInputCatalogueVersion {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesSetInputCatalogueVersion {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 32usize {
            return Err("longer than 32 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesSetInputCatalogueVersion {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for DependenciesSetInputCatalogueVersion {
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
#[doc = "`DependenciesSetInputRuntimesValue`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct DependenciesSetInputRuntimesValue(::std::string::String);
impl ::std::ops::Deref for DependenciesSetInputRuntimesValue {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<DependenciesSetInputRuntimesValue> for ::std::string::String {
    fn from(value: DependenciesSetInputRuntimesValue) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for DependenciesSetInputRuntimesValue {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesSetInputRuntimesValue {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 32usize {
            return Err("longer than 32 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesSetInputRuntimesValue {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for DependenciesSetInputRuntimesValue {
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
#[doc = "`DependenciesSetInputServicesValue`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct DependenciesSetInputServicesValue(::std::string::String);
impl ::std::ops::Deref for DependenciesSetInputServicesValue {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<DependenciesSetInputServicesValue> for ::std::string::String {
    fn from(value: DependenciesSetInputServicesValue) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for DependenciesSetInputServicesValue {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesSetInputServicesValue {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 32usize {
            return Err("longer than 32 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesSetInputServicesValue {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for DependenciesSetInputServicesValue {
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
#[doc = "`DependenciesSetInputUpdatePolicyValue`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct DependenciesSetInputUpdatePolicyValue(::std::string::String);
impl ::std::ops::Deref for DependenciesSetInputUpdatePolicyValue {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<DependenciesSetInputUpdatePolicyValue> for ::std::string::String {
    fn from(value: DependenciesSetInputUpdatePolicyValue) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for DependenciesSetInputUpdatePolicyValue {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesSetInputUpdatePolicyValue {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 32usize {
            return Err("longer than 32 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesSetInputUpdatePolicyValue {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for DependenciesSetInputUpdatePolicyValue {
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
#[doc = "dependencies.set: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesSetResult {
    pub catalogue_moved: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub catalogue_version: ::std::option::Option<::std::string::String>,
    pub changed: bool,
    pub path: ::std::string::String,
}
#[doc = "deployment.approve: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentApproveInput {
    pub deployment_id: ::std::string::String,
}
#[doc = "deployment.approve: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentApproveResult {
    pub approval_id: ::std::string::String,
    pub decided_at: ::std::string::String,
    pub decision: ::std::string::String,
}
#[doc = "deployment.cancel: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentCancelInput {
    pub deployment_id: ::std::string::String,
}
#[doc = "deployment.cancel: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentCancelResult {
    pub state: JobState,
}
#[doc = "deployment.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentGetInput {
    pub deployment_id: ::std::string::String,
}
#[doc = "deployment.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentGetResult {
    pub deployment: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}
#[doc = "deployment.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct DeploymentListInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub environment: ::std::option::Option<::std::string::String>,
}
#[doc = "deployment.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentListResult {
    pub deployments: ::std::vec::Vec<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
}
#[doc = "deployment.lock.takeover: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentLockTakeoverInput {
    pub deployment_id: ::std::string::String,
}
#[doc = "deployment.lock.takeover: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentLockTakeoverResult {
    pub deployment_id: ::std::string::String,
    pub holder: ::std::string::String,
}
#[doc = "deployment.reject: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentRejectInput {
    pub deployment_id: ::std::string::String,
}
#[doc = "deployment.reject: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentRejectResult {
    pub approval_id: ::std::string::String,
    pub decided_at: ::std::string::String,
    pub decision: ::std::string::String,
}
#[doc = "deployment.start: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentStartInput {
    pub environment: ::std::string::String,
    pub rid: ::std::string::String,
}
#[doc = "deployment.start: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeploymentStartResult {
    pub deployment_id: Uuid,
    pub job_id: Uuid,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "discovery.answers.save: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryAnswersSaveInput {
    #[doc = "Field → its value; null for not needed."]
    pub answers: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    #[doc = "The run answered (discovery.profile.get's run_id)."]
    pub run_id: DiscoveryAnswersSaveInputRunId,
}
#[doc = "The run answered (discovery.profile.get's run_id)."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct DiscoveryAnswersSaveInputRunId(::std::string::String);
impl ::std::ops::Deref for DiscoveryAnswersSaveInputRunId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<DiscoveryAnswersSaveInputRunId> for ::std::string::String {
    fn from(value: DiscoveryAnswersSaveInputRunId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for DiscoveryAnswersSaveInputRunId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryAnswersSaveInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryAnswersSaveInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for DiscoveryAnswersSaveInputRunId {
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
#[doc = "discovery.answers.save: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryAnswersSaveResult {
    pub answered: u64,
    #[doc = "The new profile version, which discovery.profile.get now returns."]
    pub run_id: ::std::string::String,
}
#[doc = "discovery.change.dismiss: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryChangeDismissInput {
    pub evidence_hash: DiscoveryChangeDismissInputEvidenceHash,
    pub field: DiscoveryChangeDismissInputField,
    #[doc = "The proposed value (`to`)."]
    pub value: ::serde_json::Value,
}
#[doc = "`DiscoveryChangeDismissInputEvidenceHash`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct DiscoveryChangeDismissInputEvidenceHash(::std::string::String);
impl ::std::ops::Deref for DiscoveryChangeDismissInputEvidenceHash {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<DiscoveryChangeDismissInputEvidenceHash> for ::std::string::String {
    fn from(value: DiscoveryChangeDismissInputEvidenceHash) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for DiscoveryChangeDismissInputEvidenceHash {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryChangeDismissInputEvidenceHash {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 64usize {
            return Err("shorter than 64 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryChangeDismissInputEvidenceHash {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for DiscoveryChangeDismissInputEvidenceHash {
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
#[doc = "`DiscoveryChangeDismissInputField`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct DiscoveryChangeDismissInputField(::std::string::String);
impl ::std::ops::Deref for DiscoveryChangeDismissInputField {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<DiscoveryChangeDismissInputField> for ::std::string::String {
    fn from(value: DiscoveryChangeDismissInputField) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for DiscoveryChangeDismissInputField {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryChangeDismissInputField {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 300usize {
            return Err("longer than 300 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryChangeDismissInputField {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for DiscoveryChangeDismissInputField {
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
#[doc = "discovery.change.dismiss: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryChangeDismissResult {
    pub dismissed: bool,
}
#[doc = "A proposed profile field (Discovery Spec §7, §17)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryField {
    pub because: ::std::vec::Vec<DiscoveryFieldBecauseItem>,
    pub candidates: ::std::vec::Vec<DiscoveryFieldCandidatesItem>,
    pub confidence: DiscoveryFieldConfidence,
    pub provenance: DiscoveryFieldProvenance,
    pub reasons: ::std::vec::Vec<::std::string::String>,
    pub requires_confirmation: bool,
    #[doc = "null when candidates conflict or nothing decides it."]
    pub value: ::serde_json::Value,
}
#[doc = "`DiscoveryFieldBecauseItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryFieldBecauseItem {
    pub detector: ::std::string::String,
    pub source: DiscoveryFieldBecauseItemSource,
}
#[doc = "`DiscoveryFieldBecauseItemSource`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryFieldBecauseItemSource {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub file: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub line: ::std::option::Option<i64>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub pointer: ::std::option::Option<::std::string::String>,
}
#[doc = "`DiscoveryFieldCandidatesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryFieldCandidatesItem {
    pub because: ::std::vec::Vec<DiscoveryFieldCandidatesItemBecauseItem>,
    pub confidence: DiscoveryFieldCandidatesItemConfidence,
    pub provenance: DiscoveryFieldCandidatesItemProvenance,
    pub value: ::serde_json::Value,
}
#[doc = "`DiscoveryFieldCandidatesItemBecauseItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryFieldCandidatesItemBecauseItem {
    pub detector: ::std::string::String,
    pub source: DiscoveryFieldCandidatesItemBecauseItemSource,
}
#[doc = "`DiscoveryFieldCandidatesItemBecauseItemSource`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryFieldCandidatesItemBecauseItemSource {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub file: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub line: ::std::option::Option<i64>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub pointer: ::std::option::Option<::std::string::String>,
}
#[doc = "`DiscoveryFieldCandidatesItemConfidence`"]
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
pub enum DiscoveryFieldCandidatesItemConfidence {
    #[serde(rename = "high")]
    High,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "low")]
    Low,
}
impl ::std::fmt::Display for DiscoveryFieldCandidatesItemConfidence {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::High => f.write_str("high"),
            Self::Medium => f.write_str("medium"),
            Self::Low => f.write_str("low"),
        }
    }
}
impl ::std::str::FromStr for DiscoveryFieldCandidatesItemConfidence {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "high" => Ok(Self::High),
            "medium" => Ok(Self::Medium),
            "low" => Ok(Self::Low),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryFieldCandidatesItemConfidence {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryFieldCandidatesItemConfidence {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DiscoveryFieldCandidatesItemProvenance`"]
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
pub enum DiscoveryFieldCandidatesItemProvenance {
    #[serde(rename = "detected")]
    Detected,
    #[serde(rename = "inferred")]
    Inferred,
    #[serde(rename = "default")]
    Default,
    #[serde(rename = "user")]
    User,
}
impl ::std::fmt::Display for DiscoveryFieldCandidatesItemProvenance {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Detected => f.write_str("detected"),
            Self::Inferred => f.write_str("inferred"),
            Self::Default => f.write_str("default"),
            Self::User => f.write_str("user"),
        }
    }
}
impl ::std::str::FromStr for DiscoveryFieldCandidatesItemProvenance {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "detected" => Ok(Self::Detected),
            "inferred" => Ok(Self::Inferred),
            "default" => Ok(Self::Default),
            "user" => Ok(Self::User),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryFieldCandidatesItemProvenance {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryFieldCandidatesItemProvenance {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DiscoveryFieldConfidence`"]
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
pub enum DiscoveryFieldConfidence {
    #[serde(rename = "high")]
    High,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "low")]
    Low,
}
impl ::std::fmt::Display for DiscoveryFieldConfidence {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::High => f.write_str("high"),
            Self::Medium => f.write_str("medium"),
            Self::Low => f.write_str("low"),
        }
    }
}
impl ::std::str::FromStr for DiscoveryFieldConfidence {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "high" => Ok(Self::High),
            "medium" => Ok(Self::Medium),
            "low" => Ok(Self::Low),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryFieldConfidence {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryFieldConfidence {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DiscoveryFieldProvenance`"]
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
pub enum DiscoveryFieldProvenance {
    #[serde(rename = "detected")]
    Detected,
    #[serde(rename = "inferred")]
    Inferred,
    #[serde(rename = "default")]
    Default,
    #[serde(rename = "user")]
    User,
}
impl ::std::fmt::Display for DiscoveryFieldProvenance {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Detected => f.write_str("detected"),
            Self::Inferred => f.write_str("inferred"),
            Self::Default => f.write_str("default"),
            Self::User => f.write_str("user"),
        }
    }
}
impl ::std::str::FromStr for DiscoveryFieldProvenance {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "detected" => Ok(Self::Detected),
            "inferred" => Ok(Self::Inferred),
            "default" => Ok(Self::Default),
            "user" => Ok(Self::User),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryFieldProvenance {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryFieldProvenance {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "discovery.profile.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub run_id: ::std::option::Option<Uuid>,
}
#[doc = "discovery.profile.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResult {
    #[doc = "What `changes` compares with: the latest confirmed profile, else the previous run; null for a first run (E14-07)."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub baseline: ::std::option::Option<DiscoveryProfileGetResultBaseline>,
    #[doc = "Proposals as diffs since the baseline (Discovery Spec §16): new, changed, removed, or drift from a confirmed value. Confirmed values are never changed without acceptance. Dismissed ones are left out."]
    pub changes: ::std::vec::Vec<DiscoveryProfileGetResultChangesItem>,
    #[doc = "Proposed changes to the app's own files (Discovery Spec §9.2a): written only after the user confirms, and only if the file still has base_sha256."]
    pub code_changes: ::std::vec::Vec<DiscoveryProfileGetResultCodeChangesItem>,
    #[doc = "Whether the project folder had uncommitted changes."]
    pub dirty: bool,
    #[doc = "How many changes were left out because the user dismissed them on the same evidence."]
    pub dismissed: u64,
    pub fields: ::std::collections::HashMap<::std::string::String, DiscoveryField>,
    #[doc = "The commit, or null if it couldn't be read (see warnings)."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub head: ::std::option::Option<::std::string::String>,
    #[doc = "The file index summary (Discovery Spec §5.3)."]
    pub index: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub inputs: DiscoveryProfileGetResultInputs,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub monorepo: ::std::option::Option<DiscoveryProfileGetResultMonorepo>,
    pub proposal: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub requires_confirmation: ::std::vec::Vec<::std::string::String>,
    pub run_id: ::std::string::String,
    pub skipped: ::std::vec::Vec<DiscoveryProfileGetResultSkippedItem>,
    pub summary: DiscoveryProfileGetResultSummary,
    pub versions: DiscoveryProfileGetResultVersions,
    pub warnings: ::std::vec::Vec<DiscoveryProfileGetResultWarningsItem>,
}
#[doc = "`DiscoveryProfileGetResultBaseline`"]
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
pub enum DiscoveryProfileGetResultBaseline {
    #[serde(rename = "confirmed")]
    Confirmed,
    #[serde(rename = "previous_run")]
    PreviousRun,
}
impl ::std::fmt::Display for DiscoveryProfileGetResultBaseline {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Confirmed => f.write_str("confirmed"),
            Self::PreviousRun => f.write_str("previous_run"),
        }
    }
}
impl ::std::str::FromStr for DiscoveryProfileGetResultBaseline {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "confirmed" => Ok(Self::Confirmed),
            "previous_run" => Ok(Self::PreviousRun),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryProfileGetResultBaseline {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryProfileGetResultBaseline {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DiscoveryProfileGetResultChangesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResultChangesItem {
    pub evidence_hash: ::std::string::String,
    pub field: ::std::string::String,
    pub from: ::serde_json::Value,
    pub kind: DiscoveryProfileGetResultChangesItemKind,
    pub to: ::serde_json::Value,
}
#[doc = "`DiscoveryProfileGetResultChangesItemKind`"]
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
pub enum DiscoveryProfileGetResultChangesItemKind {
    #[serde(rename = "new")]
    New,
    #[serde(rename = "changed")]
    Changed,
    #[serde(rename = "removed")]
    Removed,
    #[serde(rename = "drift")]
    Drift,
}
impl ::std::fmt::Display for DiscoveryProfileGetResultChangesItemKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::New => f.write_str("new"),
            Self::Changed => f.write_str("changed"),
            Self::Removed => f.write_str("removed"),
            Self::Drift => f.write_str("drift"),
        }
    }
}
impl ::std::str::FromStr for DiscoveryProfileGetResultChangesItemKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "new" => Ok(Self::New),
            "changed" => Ok(Self::Changed),
            "removed" => Ok(Self::Removed),
            "drift" => Ok(Self::Drift),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryProfileGetResultChangesItemKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryProfileGetResultChangesItemKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DiscoveryProfileGetResultCodeChangesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResultCodeChangesItem {
    pub base_sha256: ::std::string::String,
    pub content: ::std::string::String,
    pub description: ::std::string::String,
    pub diff: ::std::string::String,
    pub file: ::std::string::String,
    pub id: ::std::string::String,
}
#[doc = "A fingerprint of discovery's input files; opening the project compares it to start a re-run (E14-07)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResultInputs {
    pub fingerprint: ::std::string::String,
}
#[doc = "The monorepo, when the project is its top folder (Discovery Spec §8.4; E14-06): what declares it, its patterns, the app candidates (packages that can run on their own, with the framework found in each) and how many other packages it has. The `project.root` field asks which app this project is."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResultMonorepo {
    pub candidates: ::std::vec::Vec<DiscoveryProfileGetResultMonorepoCandidatesItem>,
    pub other_packages: u64,
    pub patterns: ::std::vec::Vec<::std::string::String>,
    pub tools: ::std::vec::Vec<::std::string::String>,
}
#[doc = "`DiscoveryProfileGetResultMonorepoCandidatesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResultMonorepoCandidatesItem {
    pub framework: ::serde_json::Value,
    pub kind: DiscoveryProfileGetResultMonorepoCandidatesItemKind,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub name: ::std::option::Option<::std::string::String>,
    pub path: ::std::string::String,
    pub runs: ::std::vec::Vec<::std::string::String>,
}
#[doc = "`DiscoveryProfileGetResultMonorepoCandidatesItemKind`"]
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
pub enum DiscoveryProfileGetResultMonorepoCandidatesItemKind {
    #[serde(rename = "node")]
    Node,
    #[serde(rename = "php")]
    Php,
}
impl ::std::fmt::Display for DiscoveryProfileGetResultMonorepoCandidatesItemKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Node => f.write_str("node"),
            Self::Php => f.write_str("php"),
        }
    }
}
impl ::std::str::FromStr for DiscoveryProfileGetResultMonorepoCandidatesItemKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "node" => Ok(Self::Node),
            "php" => Ok(Self::Php),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryProfileGetResultMonorepoCandidatesItemKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String>
    for DiscoveryProfileGetResultMonorepoCandidatesItemKind
{
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DiscoveryProfileGetResultSkippedItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResultSkippedItem {
    pub path: ::std::string::String,
    pub reason: DiscoveryProfileGetResultSkippedItemReason,
}
#[doc = "`DiscoveryProfileGetResultSkippedItemReason`"]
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
pub enum DiscoveryProfileGetResultSkippedItemReason {
    #[serde(rename = "size_limit")]
    SizeLimit,
    #[serde(rename = "link_outside")]
    LinkOutside,
}
impl ::std::fmt::Display for DiscoveryProfileGetResultSkippedItemReason {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::SizeLimit => f.write_str("size_limit"),
            Self::LinkOutside => f.write_str("link_outside"),
        }
    }
}
impl ::std::str::FromStr for DiscoveryProfileGetResultSkippedItemReason {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "size_limit" => Ok(Self::SizeLimit),
            "link_outside" => Ok(Self::LinkOutside),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DiscoveryProfileGetResultSkippedItemReason {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DiscoveryProfileGetResultSkippedItemReason {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DiscoveryProfileGetResultSummary`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResultSummary {
    pub app_type: ::serde_json::Value,
    pub framework: ::serde_json::Value,
    pub framework_version: ::serde_json::Value,
    pub language: ::serde_json::Value,
}
#[doc = "`DiscoveryProfileGetResultVersions`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResultVersions {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub catalogue: ::std::option::Option<::std::string::String>,
    pub engine: ::std::string::String,
    pub packs: ::std::collections::HashMap<::std::string::String, ::std::string::String>,
}
#[doc = "`DiscoveryProfileGetResultWarningsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProfileGetResultWarningsItem {
    pub code: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub detector: ::std::option::Option<::std::string::String>,
    pub explanation_id: ::std::string::String,
    pub message: ::std::string::String,
}
#[doc = "discovery.run: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryRunInput {}
#[doc = "discovery.run: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryRunResult {
    pub job_id: Uuid,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "engine.debug_logging: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineDebugLoggingInput {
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
#[doc = "engine.hello: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineHelloInput {
    pub client: ClientKind,
    pub client_version: EngineHelloInputClientVersion,
    pub protocol: ProtocolRange,
    pub token: EngineHelloInputToken,
}
#[doc = "`EngineHelloInputClientVersion`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct EngineHelloInputClientVersion(::std::string::String);
impl ::std::ops::Deref for EngineHelloInputClientVersion {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<EngineHelloInputClientVersion> for ::std::string::String {
    fn from(value: EngineHelloInputClientVersion) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for EngineHelloInputClientVersion {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for EngineHelloInputClientVersion {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EngineHelloInputClientVersion {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for EngineHelloInputClientVersion {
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
#[doc = "`EngineHelloInputToken`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct EngineHelloInputToken(::std::string::String);
impl ::std::ops::Deref for EngineHelloInputToken {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<EngineHelloInputToken> for ::std::string::String {
    fn from(value: EngineHelloInputToken) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for EngineHelloInputToken {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for EngineHelloInputToken {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 256usize {
            return Err("longer than 256 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EngineHelloInputToken {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for EngineHelloInputToken {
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
#[doc = "engine.shutdown: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineShutdownInput {
    pub mode: EngineShutdownInputMode,
}
#[doc = "`EngineShutdownInputMode`"]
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
pub enum EngineShutdownInputMode {
    #[serde(rename = "drain")]
    Drain,
    #[serde(rename = "cancel")]
    Cancel,
}
impl ::std::fmt::Display for EngineShutdownInputMode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Drain => f.write_str("drain"),
            Self::Cancel => f.write_str("cancel"),
        }
    }
}
impl ::std::str::FromStr for EngineShutdownInputMode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "drain" => Ok(Self::Drain),
            "cancel" => Ok(Self::Cancel),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EngineShutdownInputMode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EngineShutdownInputMode {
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
#[doc = "data of a `state` event on the `engine` topic."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineStateData {
    pub state: LifecycleState,
}
#[doc = "engine.status: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EngineStatusInput {}
#[doc = "engine.status: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EngineStatusResult {
    pub active_jobs: u64,
    pub engine_version: ::std::string::String,
    pub git: GitStatus,
    pub log_level: EngineStatusResultLogLevel,
    pub protocol: ProtocolVersion,
    pub runtime: RuntimeStatus,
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
#[doc = "environment.compare: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentCompareInput {
    pub a: ::std::string::String,
    pub b: ::std::string::String,
}
#[doc = "environment.compare: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentCompareResult {
    pub a: ::std::string::String,
    pub b: ::std::string::String,
    pub missing: ::std::vec::Vec<::std::string::String>,
    pub secrets: ::std::vec::Vec<EnvironmentCompareResultSecretsItem>,
    pub settings: ::std::vec::Vec<EnvironmentCompareResultSettingsItem>,
    pub variables: ::std::vec::Vec<EnvironmentCompareResultVariablesItem>,
}
#[doc = "`EnvironmentCompareResultSecretsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentCompareResultSecretsItem {
    pub a_declared: bool,
    pub a_set: bool,
    pub b_declared: bool,
    pub b_set: bool,
    pub name: ::std::string::String,
    pub required: bool,
}
#[doc = "`EnvironmentCompareResultSettingsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentCompareResultSettingsItem {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub a: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub b: ::std::option::Option<::std::string::String>,
    pub key: ::std::string::String,
}
#[doc = "`EnvironmentCompareResultVariablesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentCompareResultVariablesItem {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub a: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub b: ::std::option::Option<::std::string::String>,
    pub name: ::std::string::String,
}
#[doc = "environment.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentGetInput {
    pub name: ::std::string::String,
}
#[doc = "environment.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentGetResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub defaults:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub environment:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub findings: ::std::vec::Vec<ConfigFinding>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub server: ::std::option::Option<EnvironmentServer>,
    pub state: ::std::string::String,
}
#[doc = "environment.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentListInput {}
#[doc = "environment.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentListResult {
    pub environments: ::std::vec::Vec<EnvironmentListResultEnvironmentsItem>,
}
#[doc = "`EnvironmentListResultEnvironmentsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentListResultEnvironmentsItem {
    pub domains: ::std::vec::Vec<::std::string::String>,
    pub errors: u64,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub kind: ::std::option::Option<::std::string::String>,
    pub local: bool,
    pub name: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reason: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub server: ::std::option::Option<EnvironmentServer>,
    pub state: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub target: ::std::option::Option<::std::string::String>,
}
#[doc = "environment.save: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentSaveInput {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub base: ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub environment: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub name: ::std::string::String,
    #[serde(default)]
    pub overwrite: bool,
}
#[doc = "environment.save: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentSaveResult {
    pub approved_changes: u64,
    pub config_hash: ::std::string::String,
    pub written: ::std::vec::Vec<::std::string::String>,
}
#[doc = "The server an environment's target means on this computer (E27-03)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentServer {
    pub host: ::std::string::String,
    pub how: ::std::string::String,
    pub label: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub ready: ::std::option::Option<bool>,
    pub server_id: ::std::string::String,
}
#[doc = "environment.target.bind: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentTargetBindInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub server_id: ::std::option::Option<EnvironmentTargetBindInputServerId>,
    pub target: ::std::string::String,
}
#[doc = "`EnvironmentTargetBindInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct EnvironmentTargetBindInputServerId(::std::string::String);
impl ::std::ops::Deref for EnvironmentTargetBindInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<EnvironmentTargetBindInputServerId> for ::std::string::String {
    fn from(value: EnvironmentTargetBindInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for EnvironmentTargetBindInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentTargetBindInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentTargetBindInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for EnvironmentTargetBindInputServerId {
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
#[doc = "environment.target.bind: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentTargetBindResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub server: ::std::option::Option<EnvironmentServer>,
    pub target: ::std::string::String,
}
#[doc = "environment.validate: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentValidateInput {
    pub environment: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub name: ::std::string::String,
}
#[doc = "environment.validate: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentValidateResult {
    pub findings: ::std::vec::Vec<ConfigFinding>,
    pub valid: bool,
}
#[doc = "The `error.data` of every failure. Clients ignore fields they don't know."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
pub struct ErrorData {
    #[doc = "Catalogue code, such as ENGINE_STARTING. See KnownErrorCode; new codes may appear in a minor version."]
    pub code: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub correlation_id: ::std::option::Option<Uuid>,
    #[serde(default, skip_serializing_if = "::serde_json::Map::is_empty")]
    pub details: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub engine: ::std::option::Option<ProtocolRange>,
    #[doc = "Key of the catalogue entry with the plain-language explanation and fix."]
    pub explanation_id: ::std::string::String,
    pub message: ::std::string::String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub state: ::std::option::Option<LifecycleState>,
}
#[doc = "params of the `event` notification."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub data: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    #[doc = "This engine run. A new epoch means seq numbers of in-memory topics started again."]
    pub epoch: Uuid,
    #[doc = "Monotonic per topic within an epoch."]
    pub seq: ::std::num::NonZeroU64,
    pub topic: Topic,
    pub ts: Timestamp,
    #[doc = "state, progress, log, log_gap, … On the engine topic also job (data: JobData), recovered, git (data: common.json#/$defs/GitStatus) and runtime (data: common.json#/$defs/RuntimeStatus). On the engine topic also approval (data: approval_id, subject_type, state) when an approval is requested, decided or ends (E24-02). On the engine topic also schedule_missed (data: project_id, pipeline_name, cron, missed, caught_up) when a schedule's moments passed while VELTRIX or the computer was off (E23-04). On a project topic (project/<id>), run (data: run_id, number, state) when one of its runs changes state (E22-01)."]
    #[serde(rename = "type")]
    pub type_: ::std::string::String,
}
#[doc = "events.subscribe: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EventsSubscribeInput {
    pub topics: ::std::vec::Vec<EventsSubscribeInputTopicsItem>,
}
#[doc = "`EventsSubscribeInputTopicsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EventsSubscribeInputTopicsItem {
    #[doc = "Replay events after this seq first."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub after_seq: ::std::option::Option<u64>,
    #[doc = "The epoch after_seq was seen in. If it isn't the engine's current epoch and the topic's seq numbers started again (topics held only in memory), replay starts from this run's first event instead."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub epoch: ::std::option::Option<Uuid>,
    pub topic: Topic,
}
#[doc = "events.subscribe: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EventsSubscribeResult {
    pub epoch: Uuid,
    pub topics: ::std::vec::Vec<EventsSubscribeResultTopicsItem>,
}
#[doc = "`EventsSubscribeResultTopicsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EventsSubscribeResultTopicsItem {
    #[doc = "False if older events weren't available or the replay limit (10,000) was reached: page with logs.read."]
    pub complete: bool,
    pub last_seq: u64,
    #[doc = "Events queued for replay; they follow this result."]
    pub replayed: u64,
    pub topic: Topic,
}
#[doc = "events.unsubscribe: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EventsUnsubscribeInput {
    pub topics: ::std::vec::Vec<Topic>,
}
#[doc = "events.unsubscribe: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EventsUnsubscribeResult {}
#[doc = "generate.apply: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GenerateApplyInput {
    pub run_id: GenerateApplyInputRunId,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub skip_changes: ::std::vec::Vec<::std::string::String>,
}
#[doc = "`GenerateApplyInputRunId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct GenerateApplyInputRunId(::std::string::String);
impl ::std::ops::Deref for GenerateApplyInputRunId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<GenerateApplyInputRunId> for ::std::string::String {
    fn from(value: GenerateApplyInputRunId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for GenerateApplyInputRunId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for GenerateApplyInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GenerateApplyInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for GenerateApplyInputRunId {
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
#[doc = "generate.apply: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GenerateApplyResult {
    pub commit_offer: GenerateApplyResultCommitOffer,
    pub config_hash: ::std::string::String,
    pub skipped: ::std::vec::Vec<GenerateApplyResultSkippedItem>,
    pub written: ::std::vec::Vec<::std::string::String>,
}
#[doc = "Whether the written files can be committed from VELTRIX (E17-04): ready in a trusted repository, untrusted when the repository's Git settings aren't trusted, unavailable when Git can't read it; with the suggested message."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GenerateApplyResultCommitOffer {
    pub message: ::std::string::String,
    pub state: GenerateApplyResultCommitOfferState,
}
#[doc = "`GenerateApplyResultCommitOfferState`"]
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
pub enum GenerateApplyResultCommitOfferState {
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "untrusted")]
    Untrusted,
    #[serde(rename = "unavailable")]
    Unavailable,
}
impl ::std::fmt::Display for GenerateApplyResultCommitOfferState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Ready => f.write_str("ready"),
            Self::Untrusted => f.write_str("untrusted"),
            Self::Unavailable => f.write_str("unavailable"),
        }
    }
}
impl ::std::str::FromStr for GenerateApplyResultCommitOfferState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "ready" => Ok(Self::Ready),
            "untrusted" => Ok(Self::Untrusted),
            "unavailable" => Ok(Self::Unavailable),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GenerateApplyResultCommitOfferState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GenerateApplyResultCommitOfferState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GenerateApplyResultSkippedItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GenerateApplyResultSkippedItem {
    pub path: ::std::string::String,
    pub reason: ::std::string::String,
}
#[doc = "generate.preview: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct GeneratePreviewInput {}
#[doc = "generate.preview: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GeneratePreviewResult {
    pub files: ::std::vec::Vec<GeneratePreviewResultFilesItem>,
    pub findings: ::std::vec::Vec<::std::string::String>,
    #[doc = "Whether nothing stops confirming."]
    pub ready: bool,
    pub run_id: ::std::string::String,
}
#[doc = "`GeneratePreviewResultFilesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GeneratePreviewResultFilesItem {
    #[doc = "For a proposed code change: its ID, for skip_changes."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub change: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub diff: ::std::option::Option<::std::string::String>,
    pub kind: GeneratePreviewResultFilesItemKind,
    pub path: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reason: ::std::option::Option<::std::string::String>,
    pub status: GeneratePreviewResultFilesItemStatus,
}
#[doc = "`GeneratePreviewResultFilesItemKind`"]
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
pub enum GeneratePreviewResultFilesItemKind {
    #[serde(rename = "config")]
    Config,
    #[serde(rename = "generated")]
    Generated,
    #[serde(rename = "code")]
    Code,
}
impl ::std::fmt::Display for GeneratePreviewResultFilesItemKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Config => f.write_str("config"),
            Self::Generated => f.write_str("generated"),
            Self::Code => f.write_str("code"),
        }
    }
}
impl ::std::str::FromStr for GeneratePreviewResultFilesItemKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "config" => Ok(Self::Config),
            "generated" => Ok(Self::Generated),
            "code" => Ok(Self::Code),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GeneratePreviewResultFilesItemKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GeneratePreviewResultFilesItemKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GeneratePreviewResultFilesItemStatus`"]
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
pub enum GeneratePreviewResultFilesItemStatus {
    #[serde(rename = "new")]
    New,
    #[serde(rename = "changed")]
    Changed,
    #[serde(rename = "unchanged")]
    Unchanged,
    #[serde(rename = "waiting")]
    Waiting,
    #[serde(rename = "edited")]
    Edited,
    #[serde(rename = "theirs")]
    Theirs,
    #[serde(rename = "stale")]
    Stale,
}
impl ::std::fmt::Display for GeneratePreviewResultFilesItemStatus {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::New => f.write_str("new"),
            Self::Changed => f.write_str("changed"),
            Self::Unchanged => f.write_str("unchanged"),
            Self::Waiting => f.write_str("waiting"),
            Self::Edited => f.write_str("edited"),
            Self::Theirs => f.write_str("theirs"),
            Self::Stale => f.write_str("stale"),
        }
    }
}
impl ::std::str::FromStr for GeneratePreviewResultFilesItemStatus {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "new" => Ok(Self::New),
            "changed" => Ok(Self::Changed),
            "unchanged" => Ok(Self::Unchanged),
            "waiting" => Ok(Self::Waiting),
            "edited" => Ok(Self::Edited),
            "theirs" => Ok(Self::Theirs),
            "stale" => Ok(Self::Stale),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GeneratePreviewResultFilesItemStatus {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GeneratePreviewResultFilesItemStatus {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "git.commit: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitCommitInput {
    #[doc = "Whether the content was generated by VELTRIX (the trailer is added). False for what the user wrote in an editor."]
    #[serde(default = "defaults::default_bool::<true>")]
    pub generated: bool,
    pub message: GitCommitInputMessage,
    pub paths: ::std::vec::Vec<GitCommitInputPathsItem>,
}
#[doc = "`GitCommitInputMessage`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct GitCommitInputMessage(::std::string::String);
impl ::std::ops::Deref for GitCommitInputMessage {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<GitCommitInputMessage> for ::std::string::String {
    fn from(value: GitCommitInputMessage) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for GitCommitInputMessage {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for GitCommitInputMessage {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 5000usize {
            return Err("longer than 5000 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitCommitInputMessage {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for GitCommitInputMessage {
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
#[doc = "`GitCommitInputPathsItem`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct GitCommitInputPathsItem(::std::string::String);
impl ::std::ops::Deref for GitCommitInputPathsItem {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<GitCommitInputPathsItem> for ::std::string::String {
    fn from(value: GitCommitInputPathsItem) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for GitCommitInputPathsItem {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for GitCommitInputPathsItem {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 1024usize {
            return Err("longer than 1024 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitCommitInputPathsItem {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for GitCommitInputPathsItem {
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
#[doc = "git.commit: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitCommitResult {
    #[doc = "The new commit; null when none of the paths had changes."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub sha: ::std::option::Option<::std::string::String>,
}
#[doc = "git.hooks.install: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitHooksInstallInput {
    pub events: ::std::vec::Vec<GitHooksInstallInputEventsItem>,
}
#[doc = "`GitHooksInstallInputEventsItem`"]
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
pub enum GitHooksInstallInputEventsItem {
    #[serde(rename = "post-commit")]
    PostCommit,
    #[serde(rename = "post-merge")]
    PostMerge,
    #[serde(rename = "pre-push")]
    PrePush,
}
impl ::std::fmt::Display for GitHooksInstallInputEventsItem {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::PostCommit => f.write_str("post-commit"),
            Self::PostMerge => f.write_str("post-merge"),
            Self::PrePush => f.write_str("pre-push"),
        }
    }
}
impl ::std::str::FromStr for GitHooksInstallInputEventsItem {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "post-commit" => Ok(Self::PostCommit),
            "post-merge" => Ok(Self::PostMerge),
            "pre-push" => Ok(Self::PrePush),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksInstallInputEventsItem {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksInstallInputEventsItem {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "git.hooks.install: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitHooksInstallResult {
    pub events: ::std::vec::Vec<GitHooksInstallResultEventsItem>,
    pub hooks_dir: ::std::string::String,
    pub launcher: ::std::string::String,
    #[doc = "Installing needs a trusted repository (hooks run code)."]
    pub trusted: bool,
}
#[doc = "`GitHooksInstallResultEventsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitHooksInstallResultEventsItem {
    pub event: GitHooksInstallResultEventsItemEvent,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub hooks_path: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub manager: ::std::option::Option<GitHooksInstallResultEventsItemManager>,
    pub other_content: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub snippet: ::std::option::Option<::std::string::String>,
    pub state: GitHooksInstallResultEventsItemState,
}
#[doc = "`GitHooksInstallResultEventsItemEvent`"]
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
pub enum GitHooksInstallResultEventsItemEvent {
    #[serde(rename = "post-commit")]
    PostCommit,
    #[serde(rename = "post-merge")]
    PostMerge,
    #[serde(rename = "pre-push")]
    PrePush,
}
impl ::std::fmt::Display for GitHooksInstallResultEventsItemEvent {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::PostCommit => f.write_str("post-commit"),
            Self::PostMerge => f.write_str("post-merge"),
            Self::PrePush => f.write_str("pre-push"),
        }
    }
}
impl ::std::str::FromStr for GitHooksInstallResultEventsItemEvent {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "post-commit" => Ok(Self::PostCommit),
            "post-merge" => Ok(Self::PostMerge),
            "pre-push" => Ok(Self::PrePush),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksInstallResultEventsItemEvent {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksInstallResultEventsItemEvent {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GitHooksInstallResultEventsItemManager`"]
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
pub enum GitHooksInstallResultEventsItemManager {
    #[serde(rename = "husky")]
    Husky,
    #[serde(rename = "lefthook")]
    Lefthook,
    #[serde(rename = "pre-commit")]
    PreCommit,
    #[serde(rename = "hooks_path")]
    HooksPath,
}
impl ::std::fmt::Display for GitHooksInstallResultEventsItemManager {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Husky => f.write_str("husky"),
            Self::Lefthook => f.write_str("lefthook"),
            Self::PreCommit => f.write_str("pre-commit"),
            Self::HooksPath => f.write_str("hooks_path"),
        }
    }
}
impl ::std::str::FromStr for GitHooksInstallResultEventsItemManager {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "husky" => Ok(Self::Husky),
            "lefthook" => Ok(Self::Lefthook),
            "pre-commit" => Ok(Self::PreCommit),
            "hooks_path" => Ok(Self::HooksPath),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksInstallResultEventsItemManager {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksInstallResultEventsItemManager {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GitHooksInstallResultEventsItemState`"]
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
pub enum GitHooksInstallResultEventsItemState {
    #[serde(rename = "installed")]
    Installed,
    #[serde(rename = "not_installed")]
    NotInstalled,
    #[serde(rename = "managed")]
    Managed,
    #[serde(rename = "disabled")]
    Disabled,
}
impl ::std::fmt::Display for GitHooksInstallResultEventsItemState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Installed => f.write_str("installed"),
            Self::NotInstalled => f.write_str("not_installed"),
            Self::Managed => f.write_str("managed"),
            Self::Disabled => f.write_str("disabled"),
        }
    }
}
impl ::std::str::FromStr for GitHooksInstallResultEventsItemState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "installed" => Ok(Self::Installed),
            "not_installed" => Ok(Self::NotInstalled),
            "managed" => Ok(Self::Managed),
            "disabled" => Ok(Self::Disabled),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksInstallResultEventsItemState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksInstallResultEventsItemState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "git.hooks.remove: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitHooksRemoveInput {
    pub events: ::std::vec::Vec<GitHooksRemoveInputEventsItem>,
}
#[doc = "`GitHooksRemoveInputEventsItem`"]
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
pub enum GitHooksRemoveInputEventsItem {
    #[serde(rename = "post-commit")]
    PostCommit,
    #[serde(rename = "post-merge")]
    PostMerge,
    #[serde(rename = "pre-push")]
    PrePush,
}
impl ::std::fmt::Display for GitHooksRemoveInputEventsItem {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::PostCommit => f.write_str("post-commit"),
            Self::PostMerge => f.write_str("post-merge"),
            Self::PrePush => f.write_str("pre-push"),
        }
    }
}
impl ::std::str::FromStr for GitHooksRemoveInputEventsItem {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "post-commit" => Ok(Self::PostCommit),
            "post-merge" => Ok(Self::PostMerge),
            "pre-push" => Ok(Self::PrePush),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksRemoveInputEventsItem {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksRemoveInputEventsItem {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "git.hooks.remove: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitHooksRemoveResult {
    pub events: ::std::vec::Vec<GitHooksRemoveResultEventsItem>,
    pub hooks_dir: ::std::string::String,
    pub launcher: ::std::string::String,
    #[doc = "Installing needs a trusted repository (hooks run code)."]
    pub trusted: bool,
}
#[doc = "`GitHooksRemoveResultEventsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitHooksRemoveResultEventsItem {
    pub event: GitHooksRemoveResultEventsItemEvent,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub hooks_path: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub manager: ::std::option::Option<GitHooksRemoveResultEventsItemManager>,
    pub other_content: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub snippet: ::std::option::Option<::std::string::String>,
    pub state: GitHooksRemoveResultEventsItemState,
}
#[doc = "`GitHooksRemoveResultEventsItemEvent`"]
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
pub enum GitHooksRemoveResultEventsItemEvent {
    #[serde(rename = "post-commit")]
    PostCommit,
    #[serde(rename = "post-merge")]
    PostMerge,
    #[serde(rename = "pre-push")]
    PrePush,
}
impl ::std::fmt::Display for GitHooksRemoveResultEventsItemEvent {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::PostCommit => f.write_str("post-commit"),
            Self::PostMerge => f.write_str("post-merge"),
            Self::PrePush => f.write_str("pre-push"),
        }
    }
}
impl ::std::str::FromStr for GitHooksRemoveResultEventsItemEvent {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "post-commit" => Ok(Self::PostCommit),
            "post-merge" => Ok(Self::PostMerge),
            "pre-push" => Ok(Self::PrePush),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksRemoveResultEventsItemEvent {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksRemoveResultEventsItemEvent {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GitHooksRemoveResultEventsItemManager`"]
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
pub enum GitHooksRemoveResultEventsItemManager {
    #[serde(rename = "husky")]
    Husky,
    #[serde(rename = "lefthook")]
    Lefthook,
    #[serde(rename = "pre-commit")]
    PreCommit,
    #[serde(rename = "hooks_path")]
    HooksPath,
}
impl ::std::fmt::Display for GitHooksRemoveResultEventsItemManager {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Husky => f.write_str("husky"),
            Self::Lefthook => f.write_str("lefthook"),
            Self::PreCommit => f.write_str("pre-commit"),
            Self::HooksPath => f.write_str("hooks_path"),
        }
    }
}
impl ::std::str::FromStr for GitHooksRemoveResultEventsItemManager {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "husky" => Ok(Self::Husky),
            "lefthook" => Ok(Self::Lefthook),
            "pre-commit" => Ok(Self::PreCommit),
            "hooks_path" => Ok(Self::HooksPath),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksRemoveResultEventsItemManager {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksRemoveResultEventsItemManager {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GitHooksRemoveResultEventsItemState`"]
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
pub enum GitHooksRemoveResultEventsItemState {
    #[serde(rename = "installed")]
    Installed,
    #[serde(rename = "not_installed")]
    NotInstalled,
    #[serde(rename = "managed")]
    Managed,
    #[serde(rename = "disabled")]
    Disabled,
}
impl ::std::fmt::Display for GitHooksRemoveResultEventsItemState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Installed => f.write_str("installed"),
            Self::NotInstalled => f.write_str("not_installed"),
            Self::Managed => f.write_str("managed"),
            Self::Disabled => f.write_str("disabled"),
        }
    }
}
impl ::std::str::FromStr for GitHooksRemoveResultEventsItemState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "installed" => Ok(Self::Installed),
            "not_installed" => Ok(Self::NotInstalled),
            "managed" => Ok(Self::Managed),
            "disabled" => Ok(Self::Disabled),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksRemoveResultEventsItemState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksRemoveResultEventsItemState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "git.hooks.status: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct GitHooksStatusInput {}
#[doc = "git.hooks.status: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitHooksStatusResult {
    pub events: ::std::vec::Vec<GitHooksStatusResultEventsItem>,
    pub hooks_dir: ::std::string::String,
    pub launcher: ::std::string::String,
    #[doc = "Installing needs a trusted repository (hooks run code)."]
    pub trusted: bool,
}
#[doc = "`GitHooksStatusResultEventsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitHooksStatusResultEventsItem {
    pub event: GitHooksStatusResultEventsItemEvent,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub hooks_path: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub manager: ::std::option::Option<GitHooksStatusResultEventsItemManager>,
    pub other_content: bool,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub snippet: ::std::option::Option<::std::string::String>,
    pub state: GitHooksStatusResultEventsItemState,
}
#[doc = "`GitHooksStatusResultEventsItemEvent`"]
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
pub enum GitHooksStatusResultEventsItemEvent {
    #[serde(rename = "post-commit")]
    PostCommit,
    #[serde(rename = "post-merge")]
    PostMerge,
    #[serde(rename = "pre-push")]
    PrePush,
}
impl ::std::fmt::Display for GitHooksStatusResultEventsItemEvent {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::PostCommit => f.write_str("post-commit"),
            Self::PostMerge => f.write_str("post-merge"),
            Self::PrePush => f.write_str("pre-push"),
        }
    }
}
impl ::std::str::FromStr for GitHooksStatusResultEventsItemEvent {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "post-commit" => Ok(Self::PostCommit),
            "post-merge" => Ok(Self::PostMerge),
            "pre-push" => Ok(Self::PrePush),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksStatusResultEventsItemEvent {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksStatusResultEventsItemEvent {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GitHooksStatusResultEventsItemManager`"]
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
pub enum GitHooksStatusResultEventsItemManager {
    #[serde(rename = "husky")]
    Husky,
    #[serde(rename = "lefthook")]
    Lefthook,
    #[serde(rename = "pre-commit")]
    PreCommit,
    #[serde(rename = "hooks_path")]
    HooksPath,
}
impl ::std::fmt::Display for GitHooksStatusResultEventsItemManager {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Husky => f.write_str("husky"),
            Self::Lefthook => f.write_str("lefthook"),
            Self::PreCommit => f.write_str("pre-commit"),
            Self::HooksPath => f.write_str("hooks_path"),
        }
    }
}
impl ::std::str::FromStr for GitHooksStatusResultEventsItemManager {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "husky" => Ok(Self::Husky),
            "lefthook" => Ok(Self::Lefthook),
            "pre-commit" => Ok(Self::PreCommit),
            "hooks_path" => Ok(Self::HooksPath),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksStatusResultEventsItemManager {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksStatusResultEventsItemManager {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GitHooksStatusResultEventsItemState`"]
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
pub enum GitHooksStatusResultEventsItemState {
    #[serde(rename = "installed")]
    Installed,
    #[serde(rename = "not_installed")]
    NotInstalled,
    #[serde(rename = "managed")]
    Managed,
    #[serde(rename = "disabled")]
    Disabled,
}
impl ::std::fmt::Display for GitHooksStatusResultEventsItemState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Installed => f.write_str("installed"),
            Self::NotInstalled => f.write_str("not_installed"),
            Self::Managed => f.write_str("managed"),
            Self::Disabled => f.write_str("disabled"),
        }
    }
}
impl ::std::str::FromStr for GitHooksStatusResultEventsItemState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "installed" => Ok(Self::Installed),
            "not_installed" => Ok(Self::NotInstalled),
            "managed" => Ok(Self::Managed),
            "disabled" => Ok(Self::Disabled),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitHooksStatusResultEventsItemState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitHooksStatusResultEventsItemState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Git detection (Engine Spec §10.1): the `git` field of engine.status and the data of the `git` event on the `engine` topic. \"checking\" until start-up detection finishes. When unavailable, code is GIT_NOT_INSTALLED or GIT_TOO_OLD and guidance lists ways to install or update Git on this OS, most usual first. Never includes a path."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct GitStatus {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub code: ::std::option::Option<GitStatusCode>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub guidance: ::std::vec::Vec<GitStatusGuidanceItem>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    pub state: GitStatusState,
    #[doc = "The Git version found (ready, or GIT_TOO_OLD)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub version: ::std::option::Option<::std::string::String>,
}
#[doc = "`GitStatusCode`"]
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
pub enum GitStatusCode {
    #[serde(rename = "GIT_NOT_INSTALLED")]
    GitNotInstalled,
    #[serde(rename = "GIT_TOO_OLD")]
    GitTooOld,
}
impl ::std::fmt::Display for GitStatusCode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::GitNotInstalled => f.write_str("GIT_NOT_INSTALLED"),
            Self::GitTooOld => f.write_str("GIT_TOO_OLD"),
        }
    }
}
impl ::std::str::FromStr for GitStatusCode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "GIT_NOT_INSTALLED" => Ok(Self::GitNotInstalled),
            "GIT_TOO_OLD" => Ok(Self::GitTooOld),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitStatusCode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitStatusCode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GitStatusGuidanceItem`"]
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
pub enum GitStatusGuidanceItem {
    #[serde(rename = "xcode_command_line_tools")]
    XcodeCommandLineTools,
    #[serde(rename = "homebrew")]
    Homebrew,
    #[serde(rename = "git_for_windows")]
    GitForWindows,
    #[serde(rename = "winget")]
    Winget,
    #[serde(rename = "package_manager")]
    PackageManager,
}
impl ::std::fmt::Display for GitStatusGuidanceItem {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::XcodeCommandLineTools => f.write_str("xcode_command_line_tools"),
            Self::Homebrew => f.write_str("homebrew"),
            Self::GitForWindows => f.write_str("git_for_windows"),
            Self::Winget => f.write_str("winget"),
            Self::PackageManager => f.write_str("package_manager"),
        }
    }
}
impl ::std::str::FromStr for GitStatusGuidanceItem {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "xcode_command_line_tools" => Ok(Self::XcodeCommandLineTools),
            "homebrew" => Ok(Self::Homebrew),
            "git_for_windows" => Ok(Self::GitForWindows),
            "winget" => Ok(Self::Winget),
            "package_manager" => Ok(Self::PackageManager),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitStatusGuidanceItem {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitStatusGuidanceItem {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`GitStatusState`"]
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
pub enum GitStatusState {
    #[serde(rename = "checking")]
    Checking,
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "unavailable")]
    Unavailable,
}
impl ::std::fmt::Display for GitStatusState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Checking => f.write_str("checking"),
            Self::Ready => f.write_str("ready"),
            Self::Unavailable => f.write_str("unavailable"),
        }
    }
}
impl ::std::str::FromStr for GitStatusState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "checking" => Ok(Self::Checking),
            "ready" => Ok(Self::Ready),
            "unavailable" => Ok(Self::Unavailable),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for GitStatusState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for GitStatusState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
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
#[doc = "A job record (Engine Spec §6.1)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub attempt: ::std::num::NonZeroU64,
    pub correlation_id: Uuid,
    pub created_at: Timestamp,
    #[doc = "The RpcError-shaped error, once failed."]
    pub error: ::serde_json::Value,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub finished_at: ::std::option::Option<Timestamp>,
    pub job_id: Uuid,
    pub kind: ::std::string::String,
    #[doc = "1 + the retries declared (§6.3)."]
    pub max_attempts: ::std::num::NonZeroU64,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub parent_id: ::std::option::Option<Uuid>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub project_id: ::std::option::Option<Uuid>,
    #[doc = "The job's result, once succeeded."]
    pub result: ::serde_json::Value,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub started_at: ::std::option::Option<Timestamp>,
    pub state: JobState,
    #[doc = "When the current attempt runs out of time (§6.3)."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub timeout_at: ::std::option::Option<Timestamp>,
}
#[doc = "job.cancel: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct JobCancelInput {
    pub job_id: Uuid,
}
#[doc = "job.cancel: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct JobCancelResult {
    pub state: JobState,
}
#[doc = "data of a `job` event on the `engine` topic: a job was created (from null) or changed state. Sent for every job transition so clients see new and finished jobs without subscribing to job/<id>; not replayed after a restart (use job.list)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct JobData {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub from: ::std::option::Option<JobState>,
    pub job_id: Uuid,
    pub kind: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub parent_id: ::std::option::Option<Uuid>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub project_id: ::std::option::Option<Uuid>,
    pub state: JobState,
}
#[doc = "job.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct JobGetInput {
    pub job_id: Uuid,
}
#[doc = "job.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct JobGetResult {
    pub job: Job,
}
#[doc = "job.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct JobListInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub before_job_id: ::std::option::Option<Uuid>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub kind: ::std::option::Option<JobListInputKind>,
    #[serde(default = "defaults::default_nzu64::<::std::num::NonZeroU64, 50>")]
    pub limit: ::std::num::NonZeroU64,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub project_id: ::std::option::Option<Uuid>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub states: ::std::vec::Vec<JobState>,
}
impl ::std::default::Default for JobListInput {
    fn default() -> Self {
        Self {
            before_job_id: Default::default(),
            kind: Default::default(),
            limit: defaults::default_nzu64::<::std::num::NonZeroU64, 50>(),
            project_id: Default::default(),
            states: Default::default(),
        }
    }
}
#[doc = "`JobListInputKind`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct JobListInputKind(::std::string::String);
impl ::std::ops::Deref for JobListInputKind {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<JobListInputKind> for ::std::string::String {
    fn from(value: JobListInputKind) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for JobListInputKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for JobListInputKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for JobListInputKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for JobListInputKind {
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
#[doc = "job.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct JobListResult {
    pub jobs: ::std::vec::Vec<Job>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_before_job_id: ::std::option::Option<Uuid>,
}
#[doc = "job.resume: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct JobResumeInput {
    pub job_id: Uuid,
}
#[doc = "job.resume: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct JobResumeResult {
    pub state: JobState,
}
#[doc = "Job state (Engine Spec §7.2)."]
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
pub enum JobState {
    #[serde(rename = "queued")]
    Queued,
    #[serde(rename = "preparing")]
    Preparing,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "waiting_approval")]
    WaitingApproval,
    #[serde(rename = "cancelling")]
    Cancelling,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "timed_out")]
    TimedOut,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "skipped")]
    Skipped,
    #[serde(rename = "interrupted")]
    Interrupted,
}
impl ::std::fmt::Display for JobState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Queued => f.write_str("queued"),
            Self::Preparing => f.write_str("preparing"),
            Self::Running => f.write_str("running"),
            Self::WaitingApproval => f.write_str("waiting_approval"),
            Self::Cancelling => f.write_str("cancelling"),
            Self::Succeeded => f.write_str("succeeded"),
            Self::Failed => f.write_str("failed"),
            Self::TimedOut => f.write_str("timed_out"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Skipped => f.write_str("skipped"),
            Self::Interrupted => f.write_str("interrupted"),
        }
    }
}
impl ::std::str::FromStr for JobState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "queued" => Ok(Self::Queued),
            "preparing" => Ok(Self::Preparing),
            "running" => Ok(Self::Running),
            "waiting_approval" => Ok(Self::WaitingApproval),
            "cancelling" => Ok(Self::Cancelling),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "timed_out" => Ok(Self::TimedOut),
            "cancelled" => Ok(Self::Cancelled),
            "skipped" => Ok(Self::Skipped),
            "interrupted" => Ok(Self::Interrupted),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for JobState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for JobState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Every code in schemas/ipc/error-catalogue.json. New codes may appear in a minor version."]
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
    #[serde(rename = "APPROVAL_ALREADY_DECIDED")]
    ApprovalAlreadyDecided,
    #[serde(rename = "APPROVAL_EXPIRED")]
    ApprovalExpired,
    #[serde(rename = "APPROVAL_INVALIDATED")]
    ApprovalInvalidated,
    #[serde(rename = "APPROVAL_NOT_APPROVED")]
    ApprovalNotApproved,
    #[serde(rename = "APPROVAL_NOT_FOUND")]
    ApprovalNotFound,
    #[serde(rename = "AUDIT_EXPORT_FAILED")]
    AuditExportFailed,
    #[serde(rename = "AUTH_CLIENT_NOT_ALLOWED")]
    AuthClientNotAllowed,
    #[serde(rename = "AUTH_INVALID_TOKEN")]
    AuthInvalidToken,
    #[serde(rename = "AUTH_PEER_MISMATCH")]
    AuthPeerMismatch,
    #[serde(rename = "CACHE_IN_USE")]
    CacheInUse,
    #[serde(rename = "CATALOGUE_INVALID")]
    CatalogueInvalid,
    #[serde(rename = "CATALOGUE_IO")]
    CatalogueIo,
    #[serde(rename = "CATALOGUE_ROLLBACK")]
    CatalogueRollback,
    #[serde(rename = "CATALOGUE_TOO_NEW")]
    CatalogueTooNew,
    #[serde(rename = "CATALOGUE_UNTRUSTED")]
    CatalogueUntrusted,
    #[serde(rename = "CHANGE_PLAN_INVALIDATED")]
    ChangePlanInvalidated,
    #[serde(rename = "CHANGE_PLAN_NOT_APPLICABLE")]
    ChangePlanNotApplicable,
    #[serde(rename = "CHANGE_PLAN_NOT_APPROVED")]
    ChangePlanNotApproved,
    #[serde(rename = "CHANGE_PLAN_NOT_FOUND")]
    ChangePlanNotFound,
    #[serde(rename = "CHANGE_PLAN_NOT_PROPOSED")]
    ChangePlanNotProposed,
    #[serde(rename = "CHANGE_PLAN_PARAM_INVALID")]
    ChangePlanParamInvalid,
    #[serde(rename = "CHANGE_PLAN_TEMPLATE_UNKNOWN")]
    ChangePlanTemplateUnknown,
    #[serde(rename = "COMPAT_NOT_CONFIGURED")]
    CompatNotConfigured,
    #[serde(rename = "COMPAT_NO_CATALOGUE")]
    CompatNoCatalogue,
    #[serde(rename = "COMPAT_REPORT_NOT_FOUND")]
    CompatReportNotFound,
    #[serde(rename = "COMPAT_TARGET_UNKNOWN")]
    CompatTargetUnknown,
    #[serde(rename = "COMPAT_VERSION_INVALID")]
    CompatVersionInvalid,
    #[serde(rename = "CONFIRM_COOLDOWN")]
    ConfirmCooldown,
    #[serde(rename = "CONFIRM_DECLINED")]
    ConfirmDeclined,
    #[serde(rename = "CONFIRM_EXPIRED")]
    ConfirmExpired,
    #[serde(rename = "CONFIRM_MISMATCH")]
    ConfirmMismatch,
    #[serde(rename = "CONFIRM_PENDING")]
    ConfirmPending,
    #[serde(rename = "CONFIRM_REQUIRED")]
    ConfirmRequired,
    #[serde(rename = "DB_BUSY")]
    DbBusy,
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
    #[serde(rename = "DEPLOY_APPROVAL_EXPIRED")]
    DeployApprovalExpired,
    #[serde(rename = "DEPLOY_DIGEST_MISMATCH")]
    DeployDigestMismatch,
    #[serde(rename = "DEPLOY_ENVIRONMENT_BUSY")]
    DeployEnvironmentBusy,
    #[serde(rename = "DEPLOY_FILES_INVALID")]
    DeployFilesInvalid,
    #[serde(rename = "DEPLOY_HEALTH_FAILED")]
    DeployHealthFailed,
    #[serde(rename = "DEPLOY_METHOD_NOT_READY")]
    DeployMethodNotReady,
    #[serde(rename = "DEPLOY_NOT_AWAITING_APPROVAL")]
    DeployNotAwaitingApproval,
    #[serde(rename = "DEPLOY_NOT_AWAITING_TAKEOVER")]
    DeployNotAwaitingTakeover,
    #[serde(rename = "DEPLOY_NOT_FOUND")]
    DeployNotFound,
    #[serde(rename = "DEPLOY_POLICY_BLOCKED")]
    DeployPolicyBlocked,
    #[serde(rename = "DEPLOY_RECOVERY_FAILED")]
    DeployRecoveryFailed,
    #[serde(rename = "DEPLOY_REJECTED")]
    DeployRejected,
    #[serde(rename = "DEPLOY_RELEASE_RUNNING")]
    DeployReleaseRunning,
    #[serde(rename = "DEPLOY_SERVER_NOT_READY")]
    DeployServerNotReady,
    #[serde(rename = "DEPLOY_SERVICE_UNHEALTHY")]
    DeployServiceUnhealthy,
    #[serde(rename = "DISCOVERY_ANSWERS_INCOMPLETE")]
    DiscoveryAnswersIncomplete,
    #[serde(rename = "DISCOVERY_BUN_UNSUPPORTED")]
    DiscoveryBunUnsupported,
    #[serde(rename = "DISCOVERY_CSRF_RENAMED")]
    DiscoveryCsrfRenamed,
    #[serde(rename = "DISCOVERY_NEXT_STANDALONE_MISSING")]
    DiscoveryNextStandaloneMissing,
    #[serde(rename = "DISCOVERY_NOTE")]
    DiscoveryNote,
    #[serde(rename = "DISCOVERY_NOT_RUN")]
    DiscoveryNotRun,
    #[serde(rename = "DISCOVERY_NO_GIT")]
    DiscoveryNoGit,
    #[serde(rename = "DISCOVERY_NO_LOCKFILE")]
    DiscoveryNoLockfile,
    #[serde(rename = "DISCOVERY_OCTANE_UNSUPPORTED")]
    DiscoveryOctaneUnsupported,
    #[serde(rename = "DISCOVERY_PARTIAL")]
    DiscoveryPartial,
    #[serde(rename = "DISCOVERY_RESULT_CHANGED")]
    DiscoveryResultChanged,
    #[serde(rename = "DISCOVERY_TRUST_PROXIES_MISSING")]
    DiscoveryTrustProxiesMissing,
    #[serde(rename = "DISCOVERY_UNSUPPORTED")]
    DiscoveryUnsupported,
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
    #[serde(rename = "ENGINE_UNAVAILABLE")]
    EngineUnavailable,
    #[serde(rename = "ENVIRONMENT_TARGET_UNBOUND")]
    EnvironmentTargetUnbound,
    #[serde(rename = "GIT_AUTH_FAILED")]
    GitAuthFailed,
    #[serde(rename = "GIT_CONFIG_CHANGED")]
    GitConfigChanged,
    #[serde(rename = "GIT_CONFLICT")]
    GitConflict,
    #[serde(rename = "GIT_FAILED")]
    GitFailed,
    #[serde(rename = "GIT_IDENTITY_MISSING")]
    GitIdentityMissing,
    #[serde(rename = "GIT_INVALID_PATH")]
    GitInvalidPath,
    #[serde(rename = "GIT_INVALID_REF")]
    GitInvalidRef,
    #[serde(rename = "GIT_NOT_A_REPOSITORY")]
    GitNotARepository,
    #[serde(rename = "GIT_NOT_INSTALLED")]
    GitNotInstalled,
    #[serde(rename = "GIT_REPO_UNTRUSTED")]
    GitRepoUntrusted,
    #[serde(rename = "GIT_TOO_OLD")]
    GitTooOld,
    #[serde(rename = "JOB_ARCHIVE_FAILED")]
    JobArchiveFailed,
    #[serde(rename = "JOB_ARCHIVE_REFUSED")]
    JobArchiveRefused,
    #[serde(rename = "JOB_CANCELLED")]
    JobCancelled,
    #[serde(rename = "JOB_LOG_UNAVAILABLE")]
    JobLogUnavailable,
    #[serde(rename = "JOB_NOT_FOUND")]
    JobNotFound,
    #[serde(rename = "JOB_TIMEOUT")]
    JobTimeout,
    #[serde(rename = "LINK_NOT_ALLOWED")]
    LinkNotAllowed,
    #[serde(rename = "LINK_OPEN_FAILED")]
    LinkOpenFailed,
    #[serde(rename = "LOCK_HELD")]
    LockHeld,
    #[serde(rename = "LOCK_LOST")]
    LockLost,
    #[serde(rename = "LOCK_STALE")]
    LockStale,
    #[serde(rename = "PIPELINE_GATE_EXPIRED")]
    PipelineGateExpired,
    #[serde(rename = "PIPELINE_GATE_NOT_WAITING")]
    PipelineGateNotWaiting,
    #[serde(rename = "PIPELINE_GATE_REJECTED")]
    PipelineGateRejected,
    #[serde(rename = "PIPELINE_GATE_SELF_APPROVAL")]
    PipelineGateSelfApproval,
    #[serde(rename = "PIPELINE_RERUN_NOTHING_FAILED")]
    PipelineRerunNothingFailed,
    #[serde(rename = "PIPELINE_RUN_ACTIVE")]
    PipelineRunActive,
    #[serde(rename = "PIPELINE_RUN_FAILED")]
    PipelineRunFailed,
    #[serde(rename = "PIPELINE_RUN_NOT_FOUND")]
    PipelineRunNotFound,
    #[serde(rename = "PIPELINE_STEP_FAILED")]
    PipelineStepFailed,
    #[serde(rename = "PROJECT_ARCHIVED")]
    ProjectArchived,
    #[serde(rename = "PROJECT_BUSY")]
    ProjectBusy,
    #[serde(rename = "PROJECT_EXISTS")]
    ProjectExists,
    #[serde(rename = "PROJECT_FOLDER_NOT_FOUND")]
    ProjectFolderNotFound,
    #[serde(rename = "PROJECT_HAS_HISTORY")]
    ProjectHasHistory,
    #[serde(rename = "PROJECT_NAME_MISMATCH")]
    ProjectNameMismatch,
    #[serde(rename = "PROJECT_NOT_ARCHIVED")]
    ProjectNotArchived,
    #[serde(rename = "PROJECT_NOT_FOUND")]
    ProjectNotFound,
    #[serde(rename = "PROJECT_NOT_IN_REPOSITORY")]
    ProjectNotInRepository,
    #[serde(rename = "PROJECT_WORKSPACE_ARCHIVED")]
    ProjectWorkspaceArchived,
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
    #[serde(rename = "RELEASE_NOT_FOUND")]
    ReleaseNotFound,
    #[serde(rename = "RELEASE_SBOM_UNAVAILABLE")]
    ReleaseSbomUnavailable,
    #[serde(rename = "REMOTE_ACTION_FAILED")]
    RemoteActionFailed,
    #[serde(rename = "REMOTE_ACTION_INVALID")]
    RemoteActionInvalid,
    #[serde(rename = "REMOTE_ACTION_NOT_APPROVED")]
    RemoteActionNotApproved,
    #[serde(rename = "REMOTE_ACTION_UNKNOWN")]
    RemoteActionUnknown,
    #[serde(rename = "RUNTIME_API_TOO_OLD")]
    RuntimeApiTooOld,
    #[serde(rename = "RUNTIME_BUILD_FAILED")]
    RuntimeBuildFailed,
    #[serde(rename = "RUNTIME_CAPABILITY_MISSING")]
    RuntimeCapabilityMissing,
    #[serde(rename = "RUNTIME_DNS_LEAK")]
    RuntimeDnsLeak,
    #[serde(rename = "RUNTIME_ENDPOINT_UNSUPPORTED")]
    RuntimeEndpointUnsupported,
    #[serde(rename = "RUNTIME_IMAGE_DIGEST_MISMATCH")]
    RuntimeImageDigestMismatch,
    #[serde(rename = "RUNTIME_IMAGE_PULL_FAILED")]
    RuntimeImagePullFailed,
    #[serde(rename = "RUNTIME_IMAGE_SAVE_FAILED")]
    RuntimeImageSaveFailed,
    #[serde(rename = "RUNTIME_NOT_FOUND")]
    RuntimeNotFound,
    #[serde(rename = "RUNTIME_PROFILE_REFUSED")]
    RuntimeProfileRefused,
    #[serde(rename = "RUNTIME_SERVICE_UNHEALTHY")]
    RuntimeServiceUnhealthy,
    #[serde(rename = "SERVER_IN_USE")]
    ServerInUse,
    #[serde(rename = "SERVER_KEY_EXISTS")]
    ServerKeyExists,
    #[serde(rename = "SERVER_KEY_MISSING")]
    ServerKeyMissing,
    #[serde(rename = "SERVER_LABEL_TAKEN")]
    ServerLabelTaken,
    #[serde(rename = "SERVER_NOT_FOUND")]
    ServerNotFound,
    #[serde(rename = "SERVER_NOT_INSPECTED")]
    ServerNotInspected,
    #[serde(rename = "SERVER_NO_LOGIN_USER")]
    ServerNoLoginUser,
    #[serde(rename = "SSH_AUTH_FAILED")]
    SshAuthFailed,
    #[serde(rename = "SSH_HOSTKEY_CHANGED")]
    SshHostkeyChanged,
    #[serde(rename = "SSH_HOSTKEY_MISMATCH")]
    SshHostkeyMismatch,
    #[serde(rename = "SSH_HOSTKEY_UNKNOWN")]
    SshHostkeyUnknown,
    #[serde(rename = "SSH_KEY_PASSPHRASE")]
    SshKeyPassphrase,
    #[serde(rename = "SSH_KEY_REFUSED")]
    SshKeyRefused,
    #[serde(rename = "SSH_PERMISSION_DENIED")]
    SshPermissionDenied,
    #[serde(rename = "SSH_UNREACHABLE")]
    SshUnreachable,
    #[serde(rename = "STATE_INTERRUPTED")]
    StateInterrupted,
    #[serde(rename = "STATE_INVALID_TRANSITION")]
    StateInvalidTransition,
    #[serde(rename = "TRANSFER_CHECKSUM_MISMATCH")]
    TransferChecksumMismatch,
    #[serde(rename = "TRANSFER_DISK_SPACE")]
    TransferDiskSpace,
    #[serde(rename = "TRANSFER_IMAGE_MISMATCH")]
    TransferImageMismatch,
    #[serde(rename = "TRANSFER_PLATFORM_MISMATCH")]
    TransferPlatformMismatch,
    #[serde(rename = "TRANSFER_STALLED")]
    TransferStalled,
    #[serde(rename = "TRANSFER_UNSUPPORTED")]
    TransferUnsupported,
    #[serde(rename = "UPDATE_FAILED")]
    UpdateFailed,
    #[serde(rename = "UPDATE_NONE")]
    UpdateNone,
    #[serde(rename = "UPDATE_NOT_CONFIGURED")]
    UpdateNotConfigured,
    #[serde(rename = "VALIDATION_CONFIG_DRIFT")]
    ValidationConfigDrift,
    #[serde(rename = "VALIDATION_CONFIG_INVALID")]
    ValidationConfigInvalid,
    #[serde(rename = "VALIDATION_PIPELINE")]
    ValidationPipeline,
    #[serde(rename = "VALIDATION_SCHEMA")]
    ValidationSchema,
    #[serde(rename = "VAULT_CORRUPT")]
    VaultCorrupt,
    #[serde(rename = "VAULT_DECRYPT_FAILED")]
    VaultDecryptFailed,
    #[serde(rename = "VAULT_KEYCHAIN_UNAVAILABLE")]
    VaultKeychainUnavailable,
    #[serde(rename = "VAULT_LOCKED")]
    VaultLocked,
    #[serde(rename = "VAULT_NOT_OPENED")]
    VaultNotOpened,
    #[serde(rename = "VAULT_SECRET_MISSING")]
    VaultSecretMissing,
    #[serde(rename = "WORKSPACE_LAST")]
    WorkspaceLast,
    #[serde(rename = "WORKSPACE_NAME_TAKEN")]
    WorkspaceNameTaken,
    #[serde(rename = "WORKSPACE_NOT_EMPTY")]
    WorkspaceNotEmpty,
    #[serde(rename = "WORKSPACE_NOT_FOUND")]
    WorkspaceNotFound,
}
impl ::std::fmt::Display for KnownErrorCode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::ApprovalAlreadyDecided => f.write_str("APPROVAL_ALREADY_DECIDED"),
            Self::ApprovalExpired => f.write_str("APPROVAL_EXPIRED"),
            Self::ApprovalInvalidated => f.write_str("APPROVAL_INVALIDATED"),
            Self::ApprovalNotApproved => f.write_str("APPROVAL_NOT_APPROVED"),
            Self::ApprovalNotFound => f.write_str("APPROVAL_NOT_FOUND"),
            Self::AuditExportFailed => f.write_str("AUDIT_EXPORT_FAILED"),
            Self::AuthClientNotAllowed => f.write_str("AUTH_CLIENT_NOT_ALLOWED"),
            Self::AuthInvalidToken => f.write_str("AUTH_INVALID_TOKEN"),
            Self::AuthPeerMismatch => f.write_str("AUTH_PEER_MISMATCH"),
            Self::CacheInUse => f.write_str("CACHE_IN_USE"),
            Self::CatalogueInvalid => f.write_str("CATALOGUE_INVALID"),
            Self::CatalogueIo => f.write_str("CATALOGUE_IO"),
            Self::CatalogueRollback => f.write_str("CATALOGUE_ROLLBACK"),
            Self::CatalogueTooNew => f.write_str("CATALOGUE_TOO_NEW"),
            Self::CatalogueUntrusted => f.write_str("CATALOGUE_UNTRUSTED"),
            Self::ChangePlanInvalidated => f.write_str("CHANGE_PLAN_INVALIDATED"),
            Self::ChangePlanNotApplicable => f.write_str("CHANGE_PLAN_NOT_APPLICABLE"),
            Self::ChangePlanNotApproved => f.write_str("CHANGE_PLAN_NOT_APPROVED"),
            Self::ChangePlanNotFound => f.write_str("CHANGE_PLAN_NOT_FOUND"),
            Self::ChangePlanNotProposed => f.write_str("CHANGE_PLAN_NOT_PROPOSED"),
            Self::ChangePlanParamInvalid => f.write_str("CHANGE_PLAN_PARAM_INVALID"),
            Self::ChangePlanTemplateUnknown => f.write_str("CHANGE_PLAN_TEMPLATE_UNKNOWN"),
            Self::CompatNotConfigured => f.write_str("COMPAT_NOT_CONFIGURED"),
            Self::CompatNoCatalogue => f.write_str("COMPAT_NO_CATALOGUE"),
            Self::CompatReportNotFound => f.write_str("COMPAT_REPORT_NOT_FOUND"),
            Self::CompatTargetUnknown => f.write_str("COMPAT_TARGET_UNKNOWN"),
            Self::CompatVersionInvalid => f.write_str("COMPAT_VERSION_INVALID"),
            Self::ConfirmCooldown => f.write_str("CONFIRM_COOLDOWN"),
            Self::ConfirmDeclined => f.write_str("CONFIRM_DECLINED"),
            Self::ConfirmExpired => f.write_str("CONFIRM_EXPIRED"),
            Self::ConfirmMismatch => f.write_str("CONFIRM_MISMATCH"),
            Self::ConfirmPending => f.write_str("CONFIRM_PENDING"),
            Self::ConfirmRequired => f.write_str("CONFIRM_REQUIRED"),
            Self::DbBusy => f.write_str("DB_BUSY"),
            Self::DbCorrupt => f.write_str("DB_CORRUPT"),
            Self::DbError => f.write_str("DB_ERROR"),
            Self::DbMigrationFailed => f.write_str("DB_MIGRATION_FAILED"),
            Self::DbSchemaTooNew => f.write_str("DB_SCHEMA_TOO_NEW"),
            Self::DbUnavailable => f.write_str("DB_UNAVAILABLE"),
            Self::DeployApprovalExpired => f.write_str("DEPLOY_APPROVAL_EXPIRED"),
            Self::DeployDigestMismatch => f.write_str("DEPLOY_DIGEST_MISMATCH"),
            Self::DeployEnvironmentBusy => f.write_str("DEPLOY_ENVIRONMENT_BUSY"),
            Self::DeployFilesInvalid => f.write_str("DEPLOY_FILES_INVALID"),
            Self::DeployHealthFailed => f.write_str("DEPLOY_HEALTH_FAILED"),
            Self::DeployMethodNotReady => f.write_str("DEPLOY_METHOD_NOT_READY"),
            Self::DeployNotAwaitingApproval => f.write_str("DEPLOY_NOT_AWAITING_APPROVAL"),
            Self::DeployNotAwaitingTakeover => f.write_str("DEPLOY_NOT_AWAITING_TAKEOVER"),
            Self::DeployNotFound => f.write_str("DEPLOY_NOT_FOUND"),
            Self::DeployPolicyBlocked => f.write_str("DEPLOY_POLICY_BLOCKED"),
            Self::DeployRecoveryFailed => f.write_str("DEPLOY_RECOVERY_FAILED"),
            Self::DeployRejected => f.write_str("DEPLOY_REJECTED"),
            Self::DeployReleaseRunning => f.write_str("DEPLOY_RELEASE_RUNNING"),
            Self::DeployServerNotReady => f.write_str("DEPLOY_SERVER_NOT_READY"),
            Self::DeployServiceUnhealthy => f.write_str("DEPLOY_SERVICE_UNHEALTHY"),
            Self::DiscoveryAnswersIncomplete => f.write_str("DISCOVERY_ANSWERS_INCOMPLETE"),
            Self::DiscoveryBunUnsupported => f.write_str("DISCOVERY_BUN_UNSUPPORTED"),
            Self::DiscoveryCsrfRenamed => f.write_str("DISCOVERY_CSRF_RENAMED"),
            Self::DiscoveryNextStandaloneMissing => {
                f.write_str("DISCOVERY_NEXT_STANDALONE_MISSING")
            }
            Self::DiscoveryNote => f.write_str("DISCOVERY_NOTE"),
            Self::DiscoveryNotRun => f.write_str("DISCOVERY_NOT_RUN"),
            Self::DiscoveryNoGit => f.write_str("DISCOVERY_NO_GIT"),
            Self::DiscoveryNoLockfile => f.write_str("DISCOVERY_NO_LOCKFILE"),
            Self::DiscoveryOctaneUnsupported => f.write_str("DISCOVERY_OCTANE_UNSUPPORTED"),
            Self::DiscoveryPartial => f.write_str("DISCOVERY_PARTIAL"),
            Self::DiscoveryResultChanged => f.write_str("DISCOVERY_RESULT_CHANGED"),
            Self::DiscoveryTrustProxiesMissing => f.write_str("DISCOVERY_TRUST_PROXIES_MISSING"),
            Self::DiscoveryUnsupported => f.write_str("DISCOVERY_UNSUPPORTED"),
            Self::EngineDraining => f.write_str("ENGINE_DRAINING"),
            Self::EngineInternal => f.write_str("ENGINE_INTERNAL"),
            Self::EngineLogUnavailable => f.write_str("ENGINE_LOG_UNAVAILABLE"),
            Self::EngineStarting => f.write_str("ENGINE_STARTING"),
            Self::EngineStopping => f.write_str("ENGINE_STOPPING"),
            Self::EngineUnavailable => f.write_str("ENGINE_UNAVAILABLE"),
            Self::EnvironmentTargetUnbound => f.write_str("ENVIRONMENT_TARGET_UNBOUND"),
            Self::GitAuthFailed => f.write_str("GIT_AUTH_FAILED"),
            Self::GitConfigChanged => f.write_str("GIT_CONFIG_CHANGED"),
            Self::GitConflict => f.write_str("GIT_CONFLICT"),
            Self::GitFailed => f.write_str("GIT_FAILED"),
            Self::GitIdentityMissing => f.write_str("GIT_IDENTITY_MISSING"),
            Self::GitInvalidPath => f.write_str("GIT_INVALID_PATH"),
            Self::GitInvalidRef => f.write_str("GIT_INVALID_REF"),
            Self::GitNotARepository => f.write_str("GIT_NOT_A_REPOSITORY"),
            Self::GitNotInstalled => f.write_str("GIT_NOT_INSTALLED"),
            Self::GitRepoUntrusted => f.write_str("GIT_REPO_UNTRUSTED"),
            Self::GitTooOld => f.write_str("GIT_TOO_OLD"),
            Self::JobArchiveFailed => f.write_str("JOB_ARCHIVE_FAILED"),
            Self::JobArchiveRefused => f.write_str("JOB_ARCHIVE_REFUSED"),
            Self::JobCancelled => f.write_str("JOB_CANCELLED"),
            Self::JobLogUnavailable => f.write_str("JOB_LOG_UNAVAILABLE"),
            Self::JobNotFound => f.write_str("JOB_NOT_FOUND"),
            Self::JobTimeout => f.write_str("JOB_TIMEOUT"),
            Self::LinkNotAllowed => f.write_str("LINK_NOT_ALLOWED"),
            Self::LinkOpenFailed => f.write_str("LINK_OPEN_FAILED"),
            Self::LockHeld => f.write_str("LOCK_HELD"),
            Self::LockLost => f.write_str("LOCK_LOST"),
            Self::LockStale => f.write_str("LOCK_STALE"),
            Self::PipelineGateExpired => f.write_str("PIPELINE_GATE_EXPIRED"),
            Self::PipelineGateNotWaiting => f.write_str("PIPELINE_GATE_NOT_WAITING"),
            Self::PipelineGateRejected => f.write_str("PIPELINE_GATE_REJECTED"),
            Self::PipelineGateSelfApproval => f.write_str("PIPELINE_GATE_SELF_APPROVAL"),
            Self::PipelineRerunNothingFailed => f.write_str("PIPELINE_RERUN_NOTHING_FAILED"),
            Self::PipelineRunActive => f.write_str("PIPELINE_RUN_ACTIVE"),
            Self::PipelineRunFailed => f.write_str("PIPELINE_RUN_FAILED"),
            Self::PipelineRunNotFound => f.write_str("PIPELINE_RUN_NOT_FOUND"),
            Self::PipelineStepFailed => f.write_str("PIPELINE_STEP_FAILED"),
            Self::ProjectArchived => f.write_str("PROJECT_ARCHIVED"),
            Self::ProjectBusy => f.write_str("PROJECT_BUSY"),
            Self::ProjectExists => f.write_str("PROJECT_EXISTS"),
            Self::ProjectFolderNotFound => f.write_str("PROJECT_FOLDER_NOT_FOUND"),
            Self::ProjectHasHistory => f.write_str("PROJECT_HAS_HISTORY"),
            Self::ProjectNameMismatch => f.write_str("PROJECT_NAME_MISMATCH"),
            Self::ProjectNotArchived => f.write_str("PROJECT_NOT_ARCHIVED"),
            Self::ProjectNotFound => f.write_str("PROJECT_NOT_FOUND"),
            Self::ProjectNotInRepository => f.write_str("PROJECT_NOT_IN_REPOSITORY"),
            Self::ProjectWorkspaceArchived => f.write_str("PROJECT_WORKSPACE_ARCHIVED"),
            Self::ProtocolFrameTooLarge => f.write_str("PROTOCOL_FRAME_TOO_LARGE"),
            Self::ProtocolHandshakeRequired => f.write_str("PROTOCOL_HANDSHAKE_REQUIRED"),
            Self::ProtocolIncompatible => f.write_str("PROTOCOL_INCOMPATIBLE"),
            Self::ProtocolInvalidParams => f.write_str("PROTOCOL_INVALID_PARAMS"),
            Self::ProtocolInvalidRequest => f.write_str("PROTOCOL_INVALID_REQUEST"),
            Self::ProtocolParseError => f.write_str("PROTOCOL_PARSE_ERROR"),
            Self::ProtocolUnknownMethod => f.write_str("PROTOCOL_UNKNOWN_METHOD"),
            Self::ReleaseNotFound => f.write_str("RELEASE_NOT_FOUND"),
            Self::ReleaseSbomUnavailable => f.write_str("RELEASE_SBOM_UNAVAILABLE"),
            Self::RemoteActionFailed => f.write_str("REMOTE_ACTION_FAILED"),
            Self::RemoteActionInvalid => f.write_str("REMOTE_ACTION_INVALID"),
            Self::RemoteActionNotApproved => f.write_str("REMOTE_ACTION_NOT_APPROVED"),
            Self::RemoteActionUnknown => f.write_str("REMOTE_ACTION_UNKNOWN"),
            Self::RuntimeApiTooOld => f.write_str("RUNTIME_API_TOO_OLD"),
            Self::RuntimeBuildFailed => f.write_str("RUNTIME_BUILD_FAILED"),
            Self::RuntimeCapabilityMissing => f.write_str("RUNTIME_CAPABILITY_MISSING"),
            Self::RuntimeDnsLeak => f.write_str("RUNTIME_DNS_LEAK"),
            Self::RuntimeEndpointUnsupported => f.write_str("RUNTIME_ENDPOINT_UNSUPPORTED"),
            Self::RuntimeImageDigestMismatch => f.write_str("RUNTIME_IMAGE_DIGEST_MISMATCH"),
            Self::RuntimeImagePullFailed => f.write_str("RUNTIME_IMAGE_PULL_FAILED"),
            Self::RuntimeImageSaveFailed => f.write_str("RUNTIME_IMAGE_SAVE_FAILED"),
            Self::RuntimeNotFound => f.write_str("RUNTIME_NOT_FOUND"),
            Self::RuntimeProfileRefused => f.write_str("RUNTIME_PROFILE_REFUSED"),
            Self::RuntimeServiceUnhealthy => f.write_str("RUNTIME_SERVICE_UNHEALTHY"),
            Self::ServerInUse => f.write_str("SERVER_IN_USE"),
            Self::ServerKeyExists => f.write_str("SERVER_KEY_EXISTS"),
            Self::ServerKeyMissing => f.write_str("SERVER_KEY_MISSING"),
            Self::ServerLabelTaken => f.write_str("SERVER_LABEL_TAKEN"),
            Self::ServerNotFound => f.write_str("SERVER_NOT_FOUND"),
            Self::ServerNotInspected => f.write_str("SERVER_NOT_INSPECTED"),
            Self::ServerNoLoginUser => f.write_str("SERVER_NO_LOGIN_USER"),
            Self::SshAuthFailed => f.write_str("SSH_AUTH_FAILED"),
            Self::SshHostkeyChanged => f.write_str("SSH_HOSTKEY_CHANGED"),
            Self::SshHostkeyMismatch => f.write_str("SSH_HOSTKEY_MISMATCH"),
            Self::SshHostkeyUnknown => f.write_str("SSH_HOSTKEY_UNKNOWN"),
            Self::SshKeyPassphrase => f.write_str("SSH_KEY_PASSPHRASE"),
            Self::SshKeyRefused => f.write_str("SSH_KEY_REFUSED"),
            Self::SshPermissionDenied => f.write_str("SSH_PERMISSION_DENIED"),
            Self::SshUnreachable => f.write_str("SSH_UNREACHABLE"),
            Self::StateInterrupted => f.write_str("STATE_INTERRUPTED"),
            Self::StateInvalidTransition => f.write_str("STATE_INVALID_TRANSITION"),
            Self::TransferChecksumMismatch => f.write_str("TRANSFER_CHECKSUM_MISMATCH"),
            Self::TransferDiskSpace => f.write_str("TRANSFER_DISK_SPACE"),
            Self::TransferImageMismatch => f.write_str("TRANSFER_IMAGE_MISMATCH"),
            Self::TransferPlatformMismatch => f.write_str("TRANSFER_PLATFORM_MISMATCH"),
            Self::TransferStalled => f.write_str("TRANSFER_STALLED"),
            Self::TransferUnsupported => f.write_str("TRANSFER_UNSUPPORTED"),
            Self::UpdateFailed => f.write_str("UPDATE_FAILED"),
            Self::UpdateNone => f.write_str("UPDATE_NONE"),
            Self::UpdateNotConfigured => f.write_str("UPDATE_NOT_CONFIGURED"),
            Self::ValidationConfigDrift => f.write_str("VALIDATION_CONFIG_DRIFT"),
            Self::ValidationConfigInvalid => f.write_str("VALIDATION_CONFIG_INVALID"),
            Self::ValidationPipeline => f.write_str("VALIDATION_PIPELINE"),
            Self::ValidationSchema => f.write_str("VALIDATION_SCHEMA"),
            Self::VaultCorrupt => f.write_str("VAULT_CORRUPT"),
            Self::VaultDecryptFailed => f.write_str("VAULT_DECRYPT_FAILED"),
            Self::VaultKeychainUnavailable => f.write_str("VAULT_KEYCHAIN_UNAVAILABLE"),
            Self::VaultLocked => f.write_str("VAULT_LOCKED"),
            Self::VaultNotOpened => f.write_str("VAULT_NOT_OPENED"),
            Self::VaultSecretMissing => f.write_str("VAULT_SECRET_MISSING"),
            Self::WorkspaceLast => f.write_str("WORKSPACE_LAST"),
            Self::WorkspaceNameTaken => f.write_str("WORKSPACE_NAME_TAKEN"),
            Self::WorkspaceNotEmpty => f.write_str("WORKSPACE_NOT_EMPTY"),
            Self::WorkspaceNotFound => f.write_str("WORKSPACE_NOT_FOUND"),
        }
    }
}
impl ::std::str::FromStr for KnownErrorCode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "APPROVAL_ALREADY_DECIDED" => Ok(Self::ApprovalAlreadyDecided),
            "APPROVAL_EXPIRED" => Ok(Self::ApprovalExpired),
            "APPROVAL_INVALIDATED" => Ok(Self::ApprovalInvalidated),
            "APPROVAL_NOT_APPROVED" => Ok(Self::ApprovalNotApproved),
            "APPROVAL_NOT_FOUND" => Ok(Self::ApprovalNotFound),
            "AUDIT_EXPORT_FAILED" => Ok(Self::AuditExportFailed),
            "AUTH_CLIENT_NOT_ALLOWED" => Ok(Self::AuthClientNotAllowed),
            "AUTH_INVALID_TOKEN" => Ok(Self::AuthInvalidToken),
            "AUTH_PEER_MISMATCH" => Ok(Self::AuthPeerMismatch),
            "CACHE_IN_USE" => Ok(Self::CacheInUse),
            "CATALOGUE_INVALID" => Ok(Self::CatalogueInvalid),
            "CATALOGUE_IO" => Ok(Self::CatalogueIo),
            "CATALOGUE_ROLLBACK" => Ok(Self::CatalogueRollback),
            "CATALOGUE_TOO_NEW" => Ok(Self::CatalogueTooNew),
            "CATALOGUE_UNTRUSTED" => Ok(Self::CatalogueUntrusted),
            "CHANGE_PLAN_INVALIDATED" => Ok(Self::ChangePlanInvalidated),
            "CHANGE_PLAN_NOT_APPLICABLE" => Ok(Self::ChangePlanNotApplicable),
            "CHANGE_PLAN_NOT_APPROVED" => Ok(Self::ChangePlanNotApproved),
            "CHANGE_PLAN_NOT_FOUND" => Ok(Self::ChangePlanNotFound),
            "CHANGE_PLAN_NOT_PROPOSED" => Ok(Self::ChangePlanNotProposed),
            "CHANGE_PLAN_PARAM_INVALID" => Ok(Self::ChangePlanParamInvalid),
            "CHANGE_PLAN_TEMPLATE_UNKNOWN" => Ok(Self::ChangePlanTemplateUnknown),
            "COMPAT_NOT_CONFIGURED" => Ok(Self::CompatNotConfigured),
            "COMPAT_NO_CATALOGUE" => Ok(Self::CompatNoCatalogue),
            "COMPAT_REPORT_NOT_FOUND" => Ok(Self::CompatReportNotFound),
            "COMPAT_TARGET_UNKNOWN" => Ok(Self::CompatTargetUnknown),
            "COMPAT_VERSION_INVALID" => Ok(Self::CompatVersionInvalid),
            "CONFIRM_COOLDOWN" => Ok(Self::ConfirmCooldown),
            "CONFIRM_DECLINED" => Ok(Self::ConfirmDeclined),
            "CONFIRM_EXPIRED" => Ok(Self::ConfirmExpired),
            "CONFIRM_MISMATCH" => Ok(Self::ConfirmMismatch),
            "CONFIRM_PENDING" => Ok(Self::ConfirmPending),
            "CONFIRM_REQUIRED" => Ok(Self::ConfirmRequired),
            "DB_BUSY" => Ok(Self::DbBusy),
            "DB_CORRUPT" => Ok(Self::DbCorrupt),
            "DB_ERROR" => Ok(Self::DbError),
            "DB_MIGRATION_FAILED" => Ok(Self::DbMigrationFailed),
            "DB_SCHEMA_TOO_NEW" => Ok(Self::DbSchemaTooNew),
            "DB_UNAVAILABLE" => Ok(Self::DbUnavailable),
            "DEPLOY_APPROVAL_EXPIRED" => Ok(Self::DeployApprovalExpired),
            "DEPLOY_DIGEST_MISMATCH" => Ok(Self::DeployDigestMismatch),
            "DEPLOY_ENVIRONMENT_BUSY" => Ok(Self::DeployEnvironmentBusy),
            "DEPLOY_FILES_INVALID" => Ok(Self::DeployFilesInvalid),
            "DEPLOY_HEALTH_FAILED" => Ok(Self::DeployHealthFailed),
            "DEPLOY_METHOD_NOT_READY" => Ok(Self::DeployMethodNotReady),
            "DEPLOY_NOT_AWAITING_APPROVAL" => Ok(Self::DeployNotAwaitingApproval),
            "DEPLOY_NOT_AWAITING_TAKEOVER" => Ok(Self::DeployNotAwaitingTakeover),
            "DEPLOY_NOT_FOUND" => Ok(Self::DeployNotFound),
            "DEPLOY_POLICY_BLOCKED" => Ok(Self::DeployPolicyBlocked),
            "DEPLOY_RECOVERY_FAILED" => Ok(Self::DeployRecoveryFailed),
            "DEPLOY_REJECTED" => Ok(Self::DeployRejected),
            "DEPLOY_RELEASE_RUNNING" => Ok(Self::DeployReleaseRunning),
            "DEPLOY_SERVER_NOT_READY" => Ok(Self::DeployServerNotReady),
            "DEPLOY_SERVICE_UNHEALTHY" => Ok(Self::DeployServiceUnhealthy),
            "DISCOVERY_ANSWERS_INCOMPLETE" => Ok(Self::DiscoveryAnswersIncomplete),
            "DISCOVERY_BUN_UNSUPPORTED" => Ok(Self::DiscoveryBunUnsupported),
            "DISCOVERY_CSRF_RENAMED" => Ok(Self::DiscoveryCsrfRenamed),
            "DISCOVERY_NEXT_STANDALONE_MISSING" => Ok(Self::DiscoveryNextStandaloneMissing),
            "DISCOVERY_NOTE" => Ok(Self::DiscoveryNote),
            "DISCOVERY_NOT_RUN" => Ok(Self::DiscoveryNotRun),
            "DISCOVERY_NO_GIT" => Ok(Self::DiscoveryNoGit),
            "DISCOVERY_NO_LOCKFILE" => Ok(Self::DiscoveryNoLockfile),
            "DISCOVERY_OCTANE_UNSUPPORTED" => Ok(Self::DiscoveryOctaneUnsupported),
            "DISCOVERY_PARTIAL" => Ok(Self::DiscoveryPartial),
            "DISCOVERY_RESULT_CHANGED" => Ok(Self::DiscoveryResultChanged),
            "DISCOVERY_TRUST_PROXIES_MISSING" => Ok(Self::DiscoveryTrustProxiesMissing),
            "DISCOVERY_UNSUPPORTED" => Ok(Self::DiscoveryUnsupported),
            "ENGINE_DRAINING" => Ok(Self::EngineDraining),
            "ENGINE_INTERNAL" => Ok(Self::EngineInternal),
            "ENGINE_LOG_UNAVAILABLE" => Ok(Self::EngineLogUnavailable),
            "ENGINE_STARTING" => Ok(Self::EngineStarting),
            "ENGINE_STOPPING" => Ok(Self::EngineStopping),
            "ENGINE_UNAVAILABLE" => Ok(Self::EngineUnavailable),
            "ENVIRONMENT_TARGET_UNBOUND" => Ok(Self::EnvironmentTargetUnbound),
            "GIT_AUTH_FAILED" => Ok(Self::GitAuthFailed),
            "GIT_CONFIG_CHANGED" => Ok(Self::GitConfigChanged),
            "GIT_CONFLICT" => Ok(Self::GitConflict),
            "GIT_FAILED" => Ok(Self::GitFailed),
            "GIT_IDENTITY_MISSING" => Ok(Self::GitIdentityMissing),
            "GIT_INVALID_PATH" => Ok(Self::GitInvalidPath),
            "GIT_INVALID_REF" => Ok(Self::GitInvalidRef),
            "GIT_NOT_A_REPOSITORY" => Ok(Self::GitNotARepository),
            "GIT_NOT_INSTALLED" => Ok(Self::GitNotInstalled),
            "GIT_REPO_UNTRUSTED" => Ok(Self::GitRepoUntrusted),
            "GIT_TOO_OLD" => Ok(Self::GitTooOld),
            "JOB_ARCHIVE_FAILED" => Ok(Self::JobArchiveFailed),
            "JOB_ARCHIVE_REFUSED" => Ok(Self::JobArchiveRefused),
            "JOB_CANCELLED" => Ok(Self::JobCancelled),
            "JOB_LOG_UNAVAILABLE" => Ok(Self::JobLogUnavailable),
            "JOB_NOT_FOUND" => Ok(Self::JobNotFound),
            "JOB_TIMEOUT" => Ok(Self::JobTimeout),
            "LINK_NOT_ALLOWED" => Ok(Self::LinkNotAllowed),
            "LINK_OPEN_FAILED" => Ok(Self::LinkOpenFailed),
            "LOCK_HELD" => Ok(Self::LockHeld),
            "LOCK_LOST" => Ok(Self::LockLost),
            "LOCK_STALE" => Ok(Self::LockStale),
            "PIPELINE_GATE_EXPIRED" => Ok(Self::PipelineGateExpired),
            "PIPELINE_GATE_NOT_WAITING" => Ok(Self::PipelineGateNotWaiting),
            "PIPELINE_GATE_REJECTED" => Ok(Self::PipelineGateRejected),
            "PIPELINE_GATE_SELF_APPROVAL" => Ok(Self::PipelineGateSelfApproval),
            "PIPELINE_RERUN_NOTHING_FAILED" => Ok(Self::PipelineRerunNothingFailed),
            "PIPELINE_RUN_ACTIVE" => Ok(Self::PipelineRunActive),
            "PIPELINE_RUN_FAILED" => Ok(Self::PipelineRunFailed),
            "PIPELINE_RUN_NOT_FOUND" => Ok(Self::PipelineRunNotFound),
            "PIPELINE_STEP_FAILED" => Ok(Self::PipelineStepFailed),
            "PROJECT_ARCHIVED" => Ok(Self::ProjectArchived),
            "PROJECT_BUSY" => Ok(Self::ProjectBusy),
            "PROJECT_EXISTS" => Ok(Self::ProjectExists),
            "PROJECT_FOLDER_NOT_FOUND" => Ok(Self::ProjectFolderNotFound),
            "PROJECT_HAS_HISTORY" => Ok(Self::ProjectHasHistory),
            "PROJECT_NAME_MISMATCH" => Ok(Self::ProjectNameMismatch),
            "PROJECT_NOT_ARCHIVED" => Ok(Self::ProjectNotArchived),
            "PROJECT_NOT_FOUND" => Ok(Self::ProjectNotFound),
            "PROJECT_NOT_IN_REPOSITORY" => Ok(Self::ProjectNotInRepository),
            "PROJECT_WORKSPACE_ARCHIVED" => Ok(Self::ProjectWorkspaceArchived),
            "PROTOCOL_FRAME_TOO_LARGE" => Ok(Self::ProtocolFrameTooLarge),
            "PROTOCOL_HANDSHAKE_REQUIRED" => Ok(Self::ProtocolHandshakeRequired),
            "PROTOCOL_INCOMPATIBLE" => Ok(Self::ProtocolIncompatible),
            "PROTOCOL_INVALID_PARAMS" => Ok(Self::ProtocolInvalidParams),
            "PROTOCOL_INVALID_REQUEST" => Ok(Self::ProtocolInvalidRequest),
            "PROTOCOL_PARSE_ERROR" => Ok(Self::ProtocolParseError),
            "PROTOCOL_UNKNOWN_METHOD" => Ok(Self::ProtocolUnknownMethod),
            "RELEASE_NOT_FOUND" => Ok(Self::ReleaseNotFound),
            "RELEASE_SBOM_UNAVAILABLE" => Ok(Self::ReleaseSbomUnavailable),
            "REMOTE_ACTION_FAILED" => Ok(Self::RemoteActionFailed),
            "REMOTE_ACTION_INVALID" => Ok(Self::RemoteActionInvalid),
            "REMOTE_ACTION_NOT_APPROVED" => Ok(Self::RemoteActionNotApproved),
            "REMOTE_ACTION_UNKNOWN" => Ok(Self::RemoteActionUnknown),
            "RUNTIME_API_TOO_OLD" => Ok(Self::RuntimeApiTooOld),
            "RUNTIME_BUILD_FAILED" => Ok(Self::RuntimeBuildFailed),
            "RUNTIME_CAPABILITY_MISSING" => Ok(Self::RuntimeCapabilityMissing),
            "RUNTIME_DNS_LEAK" => Ok(Self::RuntimeDnsLeak),
            "RUNTIME_ENDPOINT_UNSUPPORTED" => Ok(Self::RuntimeEndpointUnsupported),
            "RUNTIME_IMAGE_DIGEST_MISMATCH" => Ok(Self::RuntimeImageDigestMismatch),
            "RUNTIME_IMAGE_PULL_FAILED" => Ok(Self::RuntimeImagePullFailed),
            "RUNTIME_IMAGE_SAVE_FAILED" => Ok(Self::RuntimeImageSaveFailed),
            "RUNTIME_NOT_FOUND" => Ok(Self::RuntimeNotFound),
            "RUNTIME_PROFILE_REFUSED" => Ok(Self::RuntimeProfileRefused),
            "RUNTIME_SERVICE_UNHEALTHY" => Ok(Self::RuntimeServiceUnhealthy),
            "SERVER_IN_USE" => Ok(Self::ServerInUse),
            "SERVER_KEY_EXISTS" => Ok(Self::ServerKeyExists),
            "SERVER_KEY_MISSING" => Ok(Self::ServerKeyMissing),
            "SERVER_LABEL_TAKEN" => Ok(Self::ServerLabelTaken),
            "SERVER_NOT_FOUND" => Ok(Self::ServerNotFound),
            "SERVER_NOT_INSPECTED" => Ok(Self::ServerNotInspected),
            "SERVER_NO_LOGIN_USER" => Ok(Self::ServerNoLoginUser),
            "SSH_AUTH_FAILED" => Ok(Self::SshAuthFailed),
            "SSH_HOSTKEY_CHANGED" => Ok(Self::SshHostkeyChanged),
            "SSH_HOSTKEY_MISMATCH" => Ok(Self::SshHostkeyMismatch),
            "SSH_HOSTKEY_UNKNOWN" => Ok(Self::SshHostkeyUnknown),
            "SSH_KEY_PASSPHRASE" => Ok(Self::SshKeyPassphrase),
            "SSH_KEY_REFUSED" => Ok(Self::SshKeyRefused),
            "SSH_PERMISSION_DENIED" => Ok(Self::SshPermissionDenied),
            "SSH_UNREACHABLE" => Ok(Self::SshUnreachable),
            "STATE_INTERRUPTED" => Ok(Self::StateInterrupted),
            "STATE_INVALID_TRANSITION" => Ok(Self::StateInvalidTransition),
            "TRANSFER_CHECKSUM_MISMATCH" => Ok(Self::TransferChecksumMismatch),
            "TRANSFER_DISK_SPACE" => Ok(Self::TransferDiskSpace),
            "TRANSFER_IMAGE_MISMATCH" => Ok(Self::TransferImageMismatch),
            "TRANSFER_PLATFORM_MISMATCH" => Ok(Self::TransferPlatformMismatch),
            "TRANSFER_STALLED" => Ok(Self::TransferStalled),
            "TRANSFER_UNSUPPORTED" => Ok(Self::TransferUnsupported),
            "UPDATE_FAILED" => Ok(Self::UpdateFailed),
            "UPDATE_NONE" => Ok(Self::UpdateNone),
            "UPDATE_NOT_CONFIGURED" => Ok(Self::UpdateNotConfigured),
            "VALIDATION_CONFIG_DRIFT" => Ok(Self::ValidationConfigDrift),
            "VALIDATION_CONFIG_INVALID" => Ok(Self::ValidationConfigInvalid),
            "VALIDATION_PIPELINE" => Ok(Self::ValidationPipeline),
            "VALIDATION_SCHEMA" => Ok(Self::ValidationSchema),
            "VAULT_CORRUPT" => Ok(Self::VaultCorrupt),
            "VAULT_DECRYPT_FAILED" => Ok(Self::VaultDecryptFailed),
            "VAULT_KEYCHAIN_UNAVAILABLE" => Ok(Self::VaultKeychainUnavailable),
            "VAULT_LOCKED" => Ok(Self::VaultLocked),
            "VAULT_NOT_OPENED" => Ok(Self::VaultNotOpened),
            "VAULT_SECRET_MISSING" => Ok(Self::VaultSecretMissing),
            "WORKSPACE_LAST" => Ok(Self::WorkspaceLast),
            "WORKSPACE_NAME_TAKEN" => Ok(Self::WorkspaceNameTaken),
            "WORKSPACE_NOT_EMPTY" => Ok(Self::WorkspaceNotEmpty),
            "WORKSPACE_NOT_FOUND" => Ok(Self::WorkspaceNotFound),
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
#[doc = "data of a `log` event: lines batched every 50 ms or 200 lines."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct LogData {
    pub lines: ::std::vec::Vec<LogLine>,
}
#[doc = "data of a `log_gap` event: log events dropped because the client fell behind; read them with logs.read."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct LogGapData {
    pub from_seq: ::std::num::NonZeroU64,
    pub to_seq: ::std::num::NonZeroU64,
}
#[doc = "One line of job output (Engine Spec §9.3), masked (§12.2) and cut at 16 KiB."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct LogLine {
    pub line: LogLineLine,
    #[doc = "The step that wrote it, if any."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub step: ::std::option::Option<::std::string::String>,
    pub stream: LogLineStream,
    pub ts: Timestamp,
}
#[doc = "`LogLineLine`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct LogLineLine(::std::string::String);
impl ::std::ops::Deref for LogLineLine {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<LogLineLine> for ::std::string::String {
    fn from(value: LogLineLine) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for LogLineLine {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for LogLineLine {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 16500usize {
            return Err("longer than 16500 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for LogLineLine {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for LogLineLine {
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
#[doc = "`LogLineStream`"]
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
pub enum LogLineStream {
    #[serde(rename = "stdout")]
    Stdout,
    #[serde(rename = "stderr")]
    Stderr,
    #[serde(rename = "system")]
    System,
}
impl ::std::fmt::Display for LogLineStream {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Stdout => f.write_str("stdout"),
            Self::Stderr => f.write_str("stderr"),
            Self::System => f.write_str("system"),
        }
    }
}
impl ::std::str::FromStr for LogLineStream {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "stdout" => Ok(Self::Stdout),
            "stderr" => Ok(Self::Stderr),
            "system" => Ok(Self::System),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for LogLineStream {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for LogLineStream {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "A stored log line: a LogLine with its event seq."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct LogRecord {
    pub line: LogRecordLine,
    #[doc = "The seq of the log event that carried the line on job/<id>."]
    pub seq: ::std::num::NonZeroU64,
    #[doc = "The step that wrote it, if any."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub step: ::std::option::Option<::std::string::String>,
    pub stream: LogRecordStream,
    pub ts: Timestamp,
}
#[doc = "`LogRecordLine`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct LogRecordLine(::std::string::String);
impl ::std::ops::Deref for LogRecordLine {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<LogRecordLine> for ::std::string::String {
    fn from(value: LogRecordLine) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for LogRecordLine {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for LogRecordLine {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 16500usize {
            return Err("longer than 16500 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for LogRecordLine {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for LogRecordLine {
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
#[doc = "`LogRecordStream`"]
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
pub enum LogRecordStream {
    #[serde(rename = "stdout")]
    Stdout,
    #[serde(rename = "stderr")]
    Stderr,
    #[serde(rename = "system")]
    System,
}
impl ::std::fmt::Display for LogRecordStream {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Stdout => f.write_str("stdout"),
            Self::Stderr => f.write_str("stderr"),
            Self::System => f.write_str("system"),
        }
    }
}
impl ::std::str::FromStr for LogRecordStream {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "stdout" => Ok(Self::Stdout),
            "stderr" => Ok(Self::Stderr),
            "system" => Ok(Self::System),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for LogRecordStream {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for LogRecordStream {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "data of a `log_truncated` event on job/<id>: the job reached its log cap (200 MB); later output is dropped (Engine Spec §9.3)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct LogTruncatedData {
    pub limit_bytes: ::std::num::NonZeroU64,
}
#[doc = "logs.export: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct LogsExportInput {
    pub job_id: Uuid,
    #[doc = "Absolute path of a new file; never overwritten."]
    pub path: ::std::string::String,
}
#[doc = "logs.export: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct LogsExportResult {
    pub lines: u64,
    pub path: ::std::string::String,
    #[doc = "Output past the job's log cap had been dropped."]
    pub truncated: bool,
}
#[doc = "logs.read: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct LogsReadInput {
    #[serde(default = "defaults::default_nzu64::<::std::num::NonZeroU64, 1>")]
    pub from_seq: ::std::num::NonZeroU64,
    pub job_id: Uuid,
    #[serde(default = "defaults::default_nzu64::<::std::num::NonZeroU64, 1000>")]
    pub limit: ::std::num::NonZeroU64,
}
#[doc = "logs.read: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct LogsReadResult {
    pub lines: ::std::vec::Vec<LogRecord>,
    #[doc = "from_seq for the next page; null when this is the end so far."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_seq: ::std::option::Option<::std::num::NonZeroU64>,
    #[doc = "Output past the 200 MB cap was dropped."]
    pub truncated: bool,
}
#[doc = "Permission class, fixed per operation (Engine Spec §4.11, §4.12)."]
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
pub enum OperationClass {
    #[serde(rename = "read")]
    Read,
    #[serde(rename = "local-exec")]
    LocalExec,
    #[serde(rename = "repo-write")]
    RepoWrite,
    #[serde(rename = "secret-write")]
    SecretWrite,
    #[serde(rename = "remote-read")]
    RemoteRead,
    #[serde(rename = "remote-change")]
    RemoteChange,
    #[serde(rename = "high-risk")]
    HighRisk,
}
impl ::std::fmt::Display for OperationClass {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Read => f.write_str("read"),
            Self::LocalExec => f.write_str("local-exec"),
            Self::RepoWrite => f.write_str("repo-write"),
            Self::SecretWrite => f.write_str("secret-write"),
            Self::RemoteRead => f.write_str("remote-read"),
            Self::RemoteChange => f.write_str("remote-change"),
            Self::HighRisk => f.write_str("high-risk"),
        }
    }
}
impl ::std::str::FromStr for OperationClass {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "read" => Ok(Self::Read),
            "local-exec" => Ok(Self::LocalExec),
            "repo-write" => Ok(Self::RepoWrite),
            "secret-write" => Ok(Self::SecretWrite),
            "remote-read" => Ok(Self::RemoteRead),
            "remote-change" => Ok(Self::RemoteChange),
            "high-risk" => Ok(Self::HighRisk),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for OperationClass {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for OperationClass {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "pipeline.gate.approve: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineGateApproveInput {
    #[doc = "The run, from pipeline.gate.list or pipeline.run.start."]
    pub run_id: PipelineGateApproveInputRunId,
    #[doc = "The manual_approval stage's id."]
    pub stage_id: PipelineGateApproveInputStageId,
}
#[doc = "The run, from pipeline.gate.list or pipeline.run.start."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineGateApproveInputRunId(::std::string::String);
impl ::std::ops::Deref for PipelineGateApproveInputRunId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineGateApproveInputRunId> for ::std::string::String {
    fn from(value: PipelineGateApproveInputRunId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineGateApproveInputRunId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateApproveInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateApproveInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineGateApproveInputRunId {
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
#[doc = "The manual_approval stage's id."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineGateApproveInputStageId(::std::string::String);
impl ::std::ops::Deref for PipelineGateApproveInputStageId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineGateApproveInputStageId> for ::std::string::String {
    fn from(value: PipelineGateApproveInputStageId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineGateApproveInputStageId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateApproveInputStageId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateApproveInputStageId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineGateApproveInputStageId {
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
#[doc = "pipeline.gate.approve: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineGateApproveResult {
    pub approval_id: PipelineGateApproveResultApprovalId,
    pub decided_at: ::std::string::String,
    pub decision: PipelineGateApproveResultDecision,
}
#[doc = "`PipelineGateApproveResultApprovalId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineGateApproveResultApprovalId(::std::string::String);
impl ::std::ops::Deref for PipelineGateApproveResultApprovalId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineGateApproveResultApprovalId> for ::std::string::String {
    fn from(value: PipelineGateApproveResultApprovalId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineGateApproveResultApprovalId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateApproveResultApprovalId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateApproveResultApprovalId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineGateApproveResultApprovalId {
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
#[doc = "`PipelineGateApproveResultDecision`"]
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
pub enum PipelineGateApproveResultDecision {
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "rejected")]
    Rejected,
}
impl ::std::fmt::Display for PipelineGateApproveResultDecision {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Approved => f.write_str("approved"),
            Self::Rejected => f.write_str("rejected"),
        }
    }
}
impl ::std::str::FromStr for PipelineGateApproveResultDecision {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "approved" => Ok(Self::Approved),
            "rejected" => Ok(Self::Rejected),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateApproveResultDecision {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateApproveResultDecision {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "pipeline.gate.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineGateListInput {}
#[doc = "pipeline.gate.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineGateListResult {
    pub gates: ::std::vec::Vec<PipelineGateListResultGatesItem>,
}
#[doc = "`PipelineGateListResultGatesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineGateListResultGatesItem {
    pub approval_id: PipelineGateListResultGatesItemApprovalId,
    pub commit: ::std::string::String,
    #[doc = "24 hours after the request; undecided by then, the gate fails (PIPELINE_GATE_EXPIRED)."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expires_at: ::std::option::Option<::std::string::String>,
    pub gate_job_id: PipelineGateListResultGatesItemGateJobId,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub instructions: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "ref",
        deserialize_with = "::std::option::Option::deserialize"
    )]
    pub ref_: ::std::option::Option<::std::string::String>,
    pub requested_at: ::std::string::String,
    pub run_id: PipelineGateListResultGatesItemRunId,
    pub run_number: ::std::num::NonZeroU64,
    pub self_approval: PipelineGateListResultGatesItemSelfApproval,
    pub stage_id: ::std::string::String,
    pub stage_name: ::std::string::String,
}
#[doc = "`PipelineGateListResultGatesItemApprovalId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineGateListResultGatesItemApprovalId(::std::string::String);
impl ::std::ops::Deref for PipelineGateListResultGatesItemApprovalId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineGateListResultGatesItemApprovalId> for ::std::string::String {
    fn from(value: PipelineGateListResultGatesItemApprovalId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineGateListResultGatesItemApprovalId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateListResultGatesItemApprovalId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateListResultGatesItemApprovalId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineGateListResultGatesItemApprovalId {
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
#[doc = "`PipelineGateListResultGatesItemGateJobId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineGateListResultGatesItemGateJobId(::std::string::String);
impl ::std::ops::Deref for PipelineGateListResultGatesItemGateJobId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineGateListResultGatesItemGateJobId> for ::std::string::String {
    fn from(value: PipelineGateListResultGatesItemGateJobId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineGateListResultGatesItemGateJobId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateListResultGatesItemGateJobId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateListResultGatesItemGateJobId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineGateListResultGatesItemGateJobId {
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
#[doc = "`PipelineGateListResultGatesItemRunId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineGateListResultGatesItemRunId(::std::string::String);
impl ::std::ops::Deref for PipelineGateListResultGatesItemRunId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineGateListResultGatesItemRunId> for ::std::string::String {
    fn from(value: PipelineGateListResultGatesItemRunId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineGateListResultGatesItemRunId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateListResultGatesItemRunId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateListResultGatesItemRunId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineGateListResultGatesItemRunId {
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
#[doc = "`PipelineGateListResultGatesItemSelfApproval`"]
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
pub enum PipelineGateListResultGatesItemSelfApproval {
    #[serde(rename = "allowed")]
    Allowed,
    #[serde(rename = "allowed_when_solo")]
    AllowedWhenSolo,
    #[serde(rename = "forbidden")]
    Forbidden,
}
impl ::std::fmt::Display for PipelineGateListResultGatesItemSelfApproval {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Allowed => f.write_str("allowed"),
            Self::AllowedWhenSolo => f.write_str("allowed_when_solo"),
            Self::Forbidden => f.write_str("forbidden"),
        }
    }
}
impl ::std::str::FromStr for PipelineGateListResultGatesItemSelfApproval {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "allowed" => Ok(Self::Allowed),
            "allowed_when_solo" => Ok(Self::AllowedWhenSolo),
            "forbidden" => Ok(Self::Forbidden),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateListResultGatesItemSelfApproval {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String>
    for PipelineGateListResultGatesItemSelfApproval
{
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "pipeline.gate.reject: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineGateRejectInput {
    #[doc = "The run, from pipeline.gate.list or pipeline.run.start."]
    pub run_id: PipelineGateRejectInputRunId,
    #[doc = "The manual_approval stage's id."]
    pub stage_id: PipelineGateRejectInputStageId,
}
#[doc = "The run, from pipeline.gate.list or pipeline.run.start."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineGateRejectInputRunId(::std::string::String);
impl ::std::ops::Deref for PipelineGateRejectInputRunId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineGateRejectInputRunId> for ::std::string::String {
    fn from(value: PipelineGateRejectInputRunId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineGateRejectInputRunId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateRejectInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateRejectInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineGateRejectInputRunId {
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
#[doc = "The manual_approval stage's id."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineGateRejectInputStageId(::std::string::String);
impl ::std::ops::Deref for PipelineGateRejectInputStageId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineGateRejectInputStageId> for ::std::string::String {
    fn from(value: PipelineGateRejectInputStageId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineGateRejectInputStageId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateRejectInputStageId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateRejectInputStageId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineGateRejectInputStageId {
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
#[doc = "pipeline.gate.reject: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineGateRejectResult {
    pub approval_id: PipelineGateRejectResultApprovalId,
    pub decided_at: ::std::string::String,
    pub decision: PipelineGateRejectResultDecision,
}
#[doc = "`PipelineGateRejectResultApprovalId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineGateRejectResultApprovalId(::std::string::String);
impl ::std::ops::Deref for PipelineGateRejectResultApprovalId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineGateRejectResultApprovalId> for ::std::string::String {
    fn from(value: PipelineGateRejectResultApprovalId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineGateRejectResultApprovalId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateRejectResultApprovalId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateRejectResultApprovalId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineGateRejectResultApprovalId {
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
#[doc = "`PipelineGateRejectResultDecision`"]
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
pub enum PipelineGateRejectResultDecision {
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "rejected")]
    Rejected,
}
impl ::std::fmt::Display for PipelineGateRejectResultDecision {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Approved => f.write_str("approved"),
            Self::Rejected => f.write_str("rejected"),
        }
    }
}
impl ::std::str::FromStr for PipelineGateRejectResultDecision {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "approved" => Ok(Self::Approved),
            "rejected" => Ok(Self::Rejected),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGateRejectResultDecision {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGateRejectResultDecision {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "pipeline.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineGetInput {}
#[doc = "pipeline.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineGetResult {
    pub findings: ::std::vec::Vec<ConfigFinding>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub layout: ::std::option::Option<PipelineGetResultLayout>,
    #[doc = "Why the layout file was ignored; null when it was used or is absent."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub layout_note: ::std::option::Option<PipelineGetResultLayoutNote>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub pipeline:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub state: PipelineGetResultState,
}
#[doc = "`PipelineGetResultLayout`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineGetResultLayout {
    pub nodes:
        ::std::collections::HashMap<::std::string::String, PipelineGetResultLayoutNodesValue>,
}
#[doc = "`PipelineGetResultLayoutNodesValue`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineGetResultLayoutNodesValue {
    pub x: f64,
    pub y: f64,
}
#[doc = "`PipelineGetResultLayoutNote`"]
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
pub enum PipelineGetResultLayoutNote {
    #[serde(rename = "unreadable")]
    Unreadable,
    #[serde(rename = "not_json")]
    NotJson,
    #[serde(rename = "unknown_version")]
    UnknownVersion,
    #[serde(rename = "invalid")]
    Invalid,
}
impl ::std::fmt::Display for PipelineGetResultLayoutNote {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Unreadable => f.write_str("unreadable"),
            Self::NotJson => f.write_str("not_json"),
            Self::UnknownVersion => f.write_str("unknown_version"),
            Self::Invalid => f.write_str("invalid"),
        }
    }
}
impl ::std::str::FromStr for PipelineGetResultLayoutNote {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "unreadable" => Ok(Self::Unreadable),
            "not_json" => Ok(Self::NotJson),
            "unknown_version" => Ok(Self::UnknownVersion),
            "invalid" => Ok(Self::Invalid),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGetResultLayoutNote {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGetResultLayoutNote {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineGetResultState`"]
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
pub enum PipelineGetResultState {
    #[serde(rename = "present")]
    Present,
    #[serde(rename = "missing")]
    Missing,
    #[serde(rename = "unreadable")]
    Unreadable,
}
impl ::std::fmt::Display for PipelineGetResultState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Present => f.write_str("present"),
            Self::Missing => f.write_str("missing"),
            Self::Unreadable => f.write_str("unreadable"),
        }
    }
}
impl ::std::str::FromStr for PipelineGetResultState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "present" => Ok(Self::Present),
            "missing" => Ok(Self::Missing),
            "unreadable" => Ok(Self::Unreadable),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineGetResultState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineGetResultState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "pipeline.plan: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelinePlanInput {
    #[serde(rename = "ref", skip_serializing_if = "::std::option::Option::is_none")]
    pub ref_: ::std::option::Option<PipelinePlanInputRef>,
    #[doc = "How the run would start (default manual)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub trigger: ::std::option::Option<PipelinePlanInputTrigger>,
}
#[doc = "`PipelinePlanInputRef`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelinePlanInputRef(::std::string::String);
impl ::std::ops::Deref for PipelinePlanInputRef {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelinePlanInputRef> for ::std::string::String {
    fn from(value: PipelinePlanInputRef) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelinePlanInputRef {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelinePlanInputRef {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 255usize {
            return Err("longer than 255 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelinePlanInputRef {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelinePlanInputRef {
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
#[doc = "How the run would start (default manual)."]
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
pub enum PipelinePlanInputTrigger {
    #[serde(rename = "manual")]
    Manual,
    #[serde(rename = "git_poll")]
    GitPoll,
    #[serde(rename = "git_hook")]
    GitHook,
    #[serde(rename = "schedule")]
    Schedule,
}
impl ::std::fmt::Display for PipelinePlanInputTrigger {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Manual => f.write_str("manual"),
            Self::GitPoll => f.write_str("git_poll"),
            Self::GitHook => f.write_str("git_hook"),
            Self::Schedule => f.write_str("schedule"),
        }
    }
}
impl ::std::str::FromStr for PipelinePlanInputTrigger {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "manual" => Ok(Self::Manual),
            "git_poll" => Ok(Self::GitPoll),
            "git_hook" => Ok(Self::GitHook),
            "schedule" => Ok(Self::Schedule),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelinePlanInputTrigger {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelinePlanInputTrigger {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "pipeline.plan: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelinePlanResult {
    #[doc = "The branch the commit was named by, or HEAD's; null otherwise."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub branch: ::std::option::Option<::std::string::String>,
    pub commit: ::std::string::String,
    #[doc = "What a run started while another is active does (Config Spec §5.4)."]
    pub concurrency: PipelinePlanResultConcurrency,
    pub config_hash: ::std::string::String,
    pub findings: ::std::vec::Vec<ConfigFinding>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub gate: ::std::option::Option<PipelinePlanResultGate>,
    pub layers: ::std::vec::Vec<::std::vec::Vec<::std::string::String>>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub pipeline_name: ::std::option::Option<::std::string::String>,
    pub stages: ::std::vec::Vec<PipelinePlanResultStagesItem>,
    pub trigger: ::std::string::String,
    pub valid: bool,
}
#[doc = "What a run started while another is active does (Config Spec §5.4)."]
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
pub enum PipelinePlanResultConcurrency {
    #[serde(rename = "queue")]
    Queue,
    #[serde(rename = "cancel_previous")]
    CancelPrevious,
    #[serde(rename = "skip")]
    Skip,
}
impl ::std::fmt::Display for PipelinePlanResultConcurrency {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Queue => f.write_str("queue"),
            Self::CancelPrevious => f.write_str("cancel_previous"),
            Self::Skip => f.write_str("skip"),
        }
    }
}
impl ::std::str::FromStr for PipelinePlanResultConcurrency {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "queue" => Ok(Self::Queue),
            "cancel_previous" => Ok(Self::CancelPrevious),
            "skip" => Ok(Self::Skip),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelinePlanResultConcurrency {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelinePlanResultConcurrency {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelinePlanResultGate`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelinePlanResultGate {
    pub changes: ::std::vec::Vec<SensitiveChange>,
    pub first: bool,
    pub needed: bool,
}
#[doc = "`PipelinePlanResultStagesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelinePlanResultStagesItem {
    pub allow_failure: bool,
    pub decision: PipelinePlanResultStagesItemDecision,
    #[doc = "Conditions decided when the run gets there (E20-02)."]
    pub deferred: ::std::vec::Vec<PipelinePlanResultStagesItemDeferredItem>,
    pub depends_on: ::std::vec::Vec<::std::string::String>,
    pub id: ::std::string::String,
    #[doc = "0 for stages with no dependencies; one more than the deepest dependency otherwise."]
    pub layer: u64,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[doc = "Why a stage is skipped: the when.branches or when.events it didn't meet."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reason: ::std::option::Option<::std::string::String>,
    #[serde(rename = "type")]
    pub type_: ::std::string::String,
}
#[doc = "`PipelinePlanResultStagesItemDecision`"]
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
pub enum PipelinePlanResultStagesItemDecision {
    #[serde(rename = "planned")]
    Planned,
    #[serde(rename = "skipped")]
    Skipped,
}
impl ::std::fmt::Display for PipelinePlanResultStagesItemDecision {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Planned => f.write_str("planned"),
            Self::Skipped => f.write_str("skipped"),
        }
    }
}
impl ::std::str::FromStr for PipelinePlanResultStagesItemDecision {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "planned" => Ok(Self::Planned),
            "skipped" => Ok(Self::Skipped),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelinePlanResultStagesItemDecision {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelinePlanResultStagesItemDecision {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelinePlanResultStagesItemDeferredItem`"]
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
pub enum PipelinePlanResultStagesItemDeferredItem {
    #[serde(rename = "status")]
    Status,
    #[serde(rename = "paths_changed")]
    PathsChanged,
}
impl ::std::fmt::Display for PipelinePlanResultStagesItemDeferredItem {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Status => f.write_str("status"),
            Self::PathsChanged => f.write_str("paths_changed"),
        }
    }
}
impl ::std::str::FromStr for PipelinePlanResultStagesItemDeferredItem {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "status" => Ok(Self::Status),
            "paths_changed" => Ok(Self::PathsChanged),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelinePlanResultStagesItemDeferredItem {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelinePlanResultStagesItemDeferredItem {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "pipeline.run.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub number: ::std::option::Option<::std::num::NonZeroU64>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub run_id: ::std::option::Option<PipelineRunGetInputRunId>,
}
#[doc = "`PipelineRunGetInputRunId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineRunGetInputRunId(::std::string::String);
impl ::std::ops::Deref for PipelineRunGetInputRunId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineRunGetInputRunId> for ::std::string::String {
    fn from(value: PipelineRunGetInputRunId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineRunGetInputRunId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRunGetInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineRunGetInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineRunGetInputRunId {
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
#[doc = "pipeline.run.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub pipeline:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub run: PipelineRunGetResultRun,
    pub stages: ::std::vec::Vec<PipelineRunGetResultStagesItem>,
    pub tests: PipelineRunGetResultTests,
}
#[doc = "`PipelineRunGetResultRun`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetResultRun {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub branch: ::std::option::Option<::std::string::String>,
    pub commit: ::std::string::String,
    pub config_hash: ::std::string::String,
    pub created_at: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub finished_at: ::std::option::Option<::std::string::String>,
    #[doc = "Why it failed, in words."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub message: ::std::option::Option<::std::string::String>,
    pub number: i64,
    pub pipeline_name: ::std::string::String,
    #[doc = "Why it's in its state: config_review or pipeline_gate while held, the error code when failed."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reason: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub release: ::std::option::Option<PipelineRunGetResultRunRelease>,
    #[doc = "The run this one re-runs (E22-05)."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub rerun_of: ::std::option::Option<PipelineRunGetResultRunRerunOf>,
    pub run_id: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub started_at: ::std::option::Option<::std::string::String>,
    pub state: ::std::string::String,
    pub trigger: ::std::string::String,
}
#[doc = "`PipelineRunGetResultRunRelease`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetResultRunRelease {
    pub digest: ::std::string::String,
    pub platform: ::std::string::String,
    pub release_id: ::std::string::String,
    pub rid: ::std::string::String,
    pub smoke_test: ::std::string::String,
}
#[doc = "`PipelineRunGetResultRunRerunOf`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetResultRunRerunOf {
    pub number: i64,
    #[doc = "The stages it ran (re-run of failed stages); null when all ran."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub only: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    pub run_id: ::std::string::String,
}
#[doc = "`PipelineRunGetResultStagesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetResultStagesItem {
    pub depends_on: ::std::vec::Vec<::serde_json::Value>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub exit_code: ::std::option::Option<i64>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub finished_at: ::std::option::Option<::std::string::String>,
    pub id: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub job_id: ::std::option::Option<::std::string::String>,
    pub name: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub reason: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub started_at: ::std::option::Option<::std::string::String>,
    #[doc = "The step's state (job states), skipped, not_run, or pending for one not started yet. reused: not run in a re-run of failed stages, it passed in the run re-run (E22-05)."]
    pub state: ::std::string::String,
    #[doc = "The test reports' one-line summary, when there were reports (E20-05)."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub summary: ::std::option::Option<::std::string::String>,
    #[serde(rename = "type")]
    pub type_: ::serde_json::Value,
}
#[doc = "The run's test reports, and the previous finished run's on the same branch, for comparing (E22-04)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetResultTests {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub previous: ::std::option::Option<PipelineRunGetResultTestsPrevious>,
    pub reports: ::std::vec::Vec<PipelineRunGetResultTestsReportsItem>,
}
#[doc = "`PipelineRunGetResultTestsPrevious`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetResultTestsPrevious {
    pub number: i64,
    pub reports: ::std::vec::Vec<PipelineRunGetResultTestsPreviousReportsItem>,
    pub run_id: ::std::string::String,
    pub state: ::std::string::String,
}
#[doc = "`PipelineRunGetResultTestsPreviousReportsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetResultTestsPreviousReportsItem {
    pub kind: PipelineRunGetResultTestsPreviousReportsItemKind,
    pub stage_id: ::std::string::String,
    #[doc = "As the step parsed it (E20-05): JUnit counts, duration, assertions and up to 50 failed tests {name, class, kind, message}; or coverage lines and branches with their percentages. Both with file and text."]
    pub summary: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}
#[doc = "`PipelineRunGetResultTestsPreviousReportsItemKind`"]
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
pub enum PipelineRunGetResultTestsPreviousReportsItemKind {
    #[serde(rename = "junit")]
    Junit,
    #[serde(rename = "coverage")]
    Coverage,
}
impl ::std::fmt::Display for PipelineRunGetResultTestsPreviousReportsItemKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Junit => f.write_str("junit"),
            Self::Coverage => f.write_str("coverage"),
        }
    }
}
impl ::std::str::FromStr for PipelineRunGetResultTestsPreviousReportsItemKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "junit" => Ok(Self::Junit),
            "coverage" => Ok(Self::Coverage),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRunGetResultTestsPreviousReportsItemKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String>
    for PipelineRunGetResultTestsPreviousReportsItemKind
{
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineRunGetResultTestsReportsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunGetResultTestsReportsItem {
    pub kind: PipelineRunGetResultTestsReportsItemKind,
    pub stage_id: ::std::string::String,
    #[doc = "As the step parsed it (E20-05): JUnit counts, duration, assertions and up to 50 failed tests {name, class, kind, message}; or coverage lines and branches with their percentages. Both with file and text."]
    pub summary: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}
#[doc = "`PipelineRunGetResultTestsReportsItemKind`"]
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
pub enum PipelineRunGetResultTestsReportsItemKind {
    #[serde(rename = "junit")]
    Junit,
    #[serde(rename = "coverage")]
    Coverage,
}
impl ::std::fmt::Display for PipelineRunGetResultTestsReportsItemKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Junit => f.write_str("junit"),
            Self::Coverage => f.write_str("coverage"),
        }
    }
}
impl ::std::str::FromStr for PipelineRunGetResultTestsReportsItemKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "junit" => Ok(Self::Junit),
            "coverage" => Ok(Self::Coverage),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRunGetResultTestsReportsItemKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineRunGetResultTestsReportsItemKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "pipeline.run.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunListInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub before: ::std::option::Option<::std::num::NonZeroU64>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub branch: ::std::option::Option<PipelineRunListInputBranch>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub limit: ::std::option::Option<::std::num::NonZeroU64>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub states: ::std::vec::Vec<PipelineRunListInputStatesItem>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub trigger: ::std::option::Option<PipelineRunListInputTrigger>,
}
#[doc = "`PipelineRunListInputBranch`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineRunListInputBranch(::std::string::String);
impl ::std::ops::Deref for PipelineRunListInputBranch {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineRunListInputBranch> for ::std::string::String {
    fn from(value: PipelineRunListInputBranch) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineRunListInputBranch {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRunListInputBranch {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 255usize {
            return Err("longer than 255 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineRunListInputBranch {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineRunListInputBranch {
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
#[doc = "`PipelineRunListInputStatesItem`"]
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
pub enum PipelineRunListInputStatesItem {
    #[serde(rename = "queued")]
    Queued,
    #[serde(rename = "preparing")]
    Preparing,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "waiting_approval")]
    WaitingApproval,
    #[serde(rename = "cancelling")]
    Cancelling,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "interrupted")]
    Interrupted,
}
impl ::std::fmt::Display for PipelineRunListInputStatesItem {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Queued => f.write_str("queued"),
            Self::Preparing => f.write_str("preparing"),
            Self::Running => f.write_str("running"),
            Self::WaitingApproval => f.write_str("waiting_approval"),
            Self::Cancelling => f.write_str("cancelling"),
            Self::Succeeded => f.write_str("succeeded"),
            Self::Failed => f.write_str("failed"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Interrupted => f.write_str("interrupted"),
        }
    }
}
impl ::std::str::FromStr for PipelineRunListInputStatesItem {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "queued" => Ok(Self::Queued),
            "preparing" => Ok(Self::Preparing),
            "running" => Ok(Self::Running),
            "waiting_approval" => Ok(Self::WaitingApproval),
            "cancelling" => Ok(Self::Cancelling),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            "interrupted" => Ok(Self::Interrupted),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRunListInputStatesItem {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineRunListInputStatesItem {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineRunListInputTrigger`"]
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
pub enum PipelineRunListInputTrigger {
    #[serde(rename = "manual")]
    Manual,
    #[serde(rename = "git_poll")]
    GitPoll,
    #[serde(rename = "git_hook")]
    GitHook,
    #[serde(rename = "schedule")]
    Schedule,
    #[serde(rename = "rerun")]
    Rerun,
}
impl ::std::fmt::Display for PipelineRunListInputTrigger {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Manual => f.write_str("manual"),
            Self::GitPoll => f.write_str("git_poll"),
            Self::GitHook => f.write_str("git_hook"),
            Self::Schedule => f.write_str("schedule"),
            Self::Rerun => f.write_str("rerun"),
        }
    }
}
impl ::std::str::FromStr for PipelineRunListInputTrigger {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "manual" => Ok(Self::Manual),
            "git_poll" => Ok(Self::GitPoll),
            "git_hook" => Ok(Self::GitHook),
            "schedule" => Ok(Self::Schedule),
            "rerun" => Ok(Self::Rerun),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRunListInputTrigger {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineRunListInputTrigger {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "pipeline.run.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunListResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_before: ::std::option::Option<i64>,
    pub runs: ::std::vec::Vec<PipelineRunListResultRunsItem>,
}
#[doc = "`PipelineRunListResultRunsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunListResultRunsItem {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub branch: ::std::option::Option<::std::string::String>,
    pub commit: ::std::string::String,
    pub created_at: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub finished_at: ::std::option::Option<::std::string::String>,
    pub number: ::std::num::NonZeroU64,
    pub pipeline_name: ::std::string::String,
    #[doc = "The release ID (rid) the run produced, if any."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub release: ::std::option::Option<::std::string::String>,
    pub run_id: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub started_at: ::std::option::Option<::std::string::String>,
    pub state: ::std::string::String,
    pub trigger: ::std::string::String,
}
#[doc = "pipeline.run.rerun: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunRerunInput {
    #[serde(default)]
    pub only_failed: bool,
    pub run_id: PipelineRunRerunInputRunId,
}
#[doc = "`PipelineRunRerunInputRunId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineRunRerunInputRunId(::std::string::String);
impl ::std::ops::Deref for PipelineRunRerunInputRunId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineRunRerunInputRunId> for ::std::string::String {
    fn from(value: PipelineRunRerunInputRunId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineRunRerunInputRunId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRunRerunInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineRunRerunInputRunId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineRunRerunInputRunId {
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
#[doc = "pipeline.run.rerun: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunRerunResult {
    #[doc = "The run that made this one skip."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub active_run: ::std::option::Option<Uuid>,
    #[doc = "Runs cancelled by cancel_previous."]
    pub cancelled: ::std::vec::Vec<PipelineRunRerunResultCancelledItem>,
    pub job_id: Uuid,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub number: ::std::option::Option<::std::num::NonZeroU64>,
    #[doc = "null when skipped."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub run_id: ::std::option::Option<Uuid>,
    pub skipped: bool,
    #[doc = "The stages the re-run runs; null when it runs them all."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub stages: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "`PipelineRunRerunResultCancelledItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunRerunResultCancelledItem {
    pub number: i64,
    pub run_id: Uuid,
}
#[doc = "pipeline.run.start: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunStartInput {
    #[serde(rename = "ref", skip_serializing_if = "::std::option::Option::is_none")]
    pub ref_: ::std::option::Option<PipelineRunStartInputRef>,
}
#[doc = "`PipelineRunStartInputRef`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct PipelineRunStartInputRef(::std::string::String);
impl ::std::ops::Deref for PipelineRunStartInputRef {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<PipelineRunStartInputRef> for ::std::string::String {
    fn from(value: PipelineRunStartInputRef) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineRunStartInputRef {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRunStartInputRef {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 255usize {
            return Err("longer than 255 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineRunStartInputRef {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineRunStartInputRef {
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
#[doc = "pipeline.run.start: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunStartResult {
    #[doc = "The run that made this one skip."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub active_run: ::std::option::Option<Uuid>,
    #[doc = "Runs cancelled by cancel_previous."]
    pub cancelled: ::std::vec::Vec<PipelineRunStartResultCancelledItem>,
    pub job_id: Uuid,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub number: ::std::option::Option<::std::num::NonZeroU64>,
    #[doc = "null when skipped."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub run_id: ::std::option::Option<Uuid>,
    pub skipped: bool,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "`PipelineRunStartResultCancelledItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunStartResultCancelledItem {
    pub number: i64,
    pub run_id: Uuid,
}
#[doc = "pipeline.save: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineSaveInput {
    #[doc = "pipeline.json as the draft started from it (pipeline.get), or null."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub base: ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[doc = "Node positions for .veltrix/ui/pipeline.layout.json; omitted or null leaves it as it is."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub layout: ::std::option::Option<PipelineSaveInputLayout>,
    #[doc = "Save even though pipeline.json changed on disk since base."]
    #[serde(default)]
    pub overwrite: bool,
    #[doc = "The draft pipeline.json, parsed."]
    pub pipeline: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}
#[doc = "`PipelineSaveInputLayout`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineSaveInputLayout {
    pub nodes:
        ::std::collections::HashMap<::std::string::String, PipelineSaveInputLayoutNodesValue>,
}
#[doc = "`PipelineSaveInputLayoutNodesValue`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineSaveInputLayoutNodesValue {
    pub x: f64,
    pub y: f64,
}
#[doc = "pipeline.save: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineSaveResult {
    #[doc = "How many sensitive changes were confirmed and approved."]
    pub approved_changes: u64,
    pub config_hash: ::std::string::String,
    #[doc = "The files written, relative to the project's folder (none when nothing changed)."]
    pub written: ::std::vec::Vec<::std::string::String>,
}
#[doc = "pipeline.validate: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineValidateInput {
    #[doc = "The draft pipeline.json, parsed."]
    pub pipeline: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}
#[doc = "pipeline.validate: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineValidateResult {
    pub findings: ::std::vec::Vec<ConfigFinding>,
    #[doc = "No errors (warnings may remain)."]
    pub valid: bool,
}
#[doc = "A project (FR-01; E11-02): a folder in a Git repository, in a workspace."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Project {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub archived_at: ::std::option::Option<Timestamp>,
    pub created_at: Timestamp,
    #[doc = "Its environments, oldest first; empty until it has some."]
    pub environments: ::std::vec::Vec<ProjectEnvironmentsItem>,
    #[doc = "The repository's trust as last recorded: untrusted while it waits for a decision or was declined (reduced trust)."]
    pub git_trust: ProjectGitTrust,
    pub name: ::std::string::String,
    #[doc = "The project's folder (absolute)."]
    pub path: ::std::string::String,
    pub project_id: Uuid,
    #[doc = "The repository's top folder (absolute, canonical)."]
    pub repository: ::std::string::String,
    #[doc = "The folder relative to the repository's top folder, with / between names; . when it is the top folder."]
    pub root: ::std::string::String,
    #[doc = "Lowercase letters, digits and hyphens; unique among projects."]
    pub slug: ::std::string::String,
    pub stack: ProjectStack,
    pub status: ProjectStatus,
    pub workspace_id: Uuid,
}
#[doc = "project.add: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectAddInput {
    #[doc = "Run git init in the folder when it isn't in a repository."]
    #[serde(default)]
    pub init_git: bool,
    #[doc = "Shown as written, without leading or trailing spaces; the folder's name when left out."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<ProjectAddInputName>,
    #[doc = "Absolute path of the folder."]
    pub path: ProjectAddInputPath,
    pub workspace_id: Uuid,
}
#[doc = "Shown as written, without leading or trailing spaces; the folder's name when left out."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ProjectAddInputName(::std::string::String);
impl ::std::ops::Deref for ProjectAddInputName {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ProjectAddInputName> for ::std::string::String {
    fn from(value: ProjectAddInputName) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ProjectAddInputName {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ProjectAddInputName {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 100usize {
            return Err("longer than 100 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectAddInputName {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ProjectAddInputName {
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
#[doc = "Absolute path of the folder."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ProjectAddInputPath(::std::string::String);
impl ::std::ops::Deref for ProjectAddInputPath {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ProjectAddInputPath> for ::std::string::String {
    fn from(value: ProjectAddInputPath) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ProjectAddInputPath {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ProjectAddInputPath {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 4096usize {
            return Err("longer than 4096 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectAddInputPath {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ProjectAddInputPath {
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
#[doc = "project.add: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectAddResult {
    pub project: Project,
    pub trust: ProjectAddResultTrust,
}
#[doc = "The repository's trust, as repository.inspect answers it."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectAddResultTrust {
    #[doc = "A decision exists, but for an earlier configuration."]
    pub changed: bool,
    #[doc = "SHA-256 of the executable keys and values; null when there are none."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub config_hash: ::std::option::Option<ProjectAddResultTrustConfigHash>,
    pub keys: ::std::vec::Vec<ProjectAddResultTrustKeysItem>,
    #[doc = "The top folder, canonical."]
    pub repository: ::std::string::String,
    #[doc = "none_needed: no executable keys; trusted / declined: decided for this hash; undecided: ask the user."]
    pub trust: ProjectAddResultTrustTrust,
}
#[doc = "SHA-256, lowercase hex."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ProjectAddResultTrustConfigHash(::std::string::String);
impl ::std::ops::Deref for ProjectAddResultTrustConfigHash {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ProjectAddResultTrustConfigHash> for ::std::string::String {
    fn from(value: ProjectAddResultTrustConfigHash) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ProjectAddResultTrustConfigHash {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ProjectAddResultTrustConfigHash {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 64usize {
            return Err("shorter than 64 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectAddResultTrustConfigHash {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ProjectAddResultTrustConfigHash {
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
#[doc = "`ProjectAddResultTrustKeysItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectAddResultTrustKeysItem {
    pub key: ::std::string::String,
    pub origin: ::std::string::String,
    pub scope: ProjectAddResultTrustKeysItemScope,
    pub value: ::std::string::String,
}
#[doc = "`ProjectAddResultTrustKeysItemScope`"]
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
pub enum ProjectAddResultTrustKeysItemScope {
    #[serde(rename = "local")]
    Local,
    #[serde(rename = "worktree")]
    Worktree,
}
impl ::std::fmt::Display for ProjectAddResultTrustKeysItemScope {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Local => f.write_str("local"),
            Self::Worktree => f.write_str("worktree"),
        }
    }
}
impl ::std::str::FromStr for ProjectAddResultTrustKeysItemScope {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "local" => Ok(Self::Local),
            "worktree" => Ok(Self::Worktree),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectAddResultTrustKeysItemScope {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectAddResultTrustKeysItemScope {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "none_needed: no executable keys; trusted / declined: decided for this hash; undecided: ask the user."]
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
pub enum ProjectAddResultTrustTrust {
    #[serde(rename = "none_needed")]
    NoneNeeded,
    #[serde(rename = "trusted")]
    Trusted,
    #[serde(rename = "declined")]
    Declined,
    #[serde(rename = "undecided")]
    Undecided,
}
impl ::std::fmt::Display for ProjectAddResultTrustTrust {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::NoneNeeded => f.write_str("none_needed"),
            Self::Trusted => f.write_str("trusted"),
            Self::Declined => f.write_str("declined"),
            Self::Undecided => f.write_str("undecided"),
        }
    }
}
impl ::std::str::FromStr for ProjectAddResultTrustTrust {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none_needed" => Ok(Self::NoneNeeded),
            "trusted" => Ok(Self::Trusted),
            "declined" => Ok(Self::Declined),
            "undecided" => Ok(Self::Undecided),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectAddResultTrustTrust {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectAddResultTrustTrust {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "project.archive: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectArchiveInput {}
#[doc = "project.archive: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectArchiveResult {
    pub project: Project,
}
#[doc = "project.caches.clear: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectCachesClearInput {}
#[doc = "project.caches.clear: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectCachesClearResult {
    #[doc = "Derived job images removed."]
    pub images: u64,
    #[doc = "Cache volumes removed."]
    pub volumes: u64,
}
#[doc = "project.config.approve: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfigApproveInput {
    #[doc = "SHA-256, lowercase hex, from project.config.review."]
    pub config_hash: ProjectConfigApproveInputConfigHash,
}
#[doc = "SHA-256, lowercase hex, from project.config.review."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ProjectConfigApproveInputConfigHash(::std::string::String);
impl ::std::ops::Deref for ProjectConfigApproveInputConfigHash {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ProjectConfigApproveInputConfigHash> for ::std::string::String {
    fn from(value: ProjectConfigApproveInputConfigHash) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ProjectConfigApproveInputConfigHash {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ProjectConfigApproveInputConfigHash {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 64usize {
            return Err("shorter than 64 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectConfigApproveInputConfigHash {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ProjectConfigApproveInputConfigHash {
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
#[doc = "project.config.approve: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfigApproveResult {
    pub approved_hash: ::std::string::String,
    #[doc = "How many sensitive changes were approved."]
    pub changes: u64,
}
#[doc = "project.config.review: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfigReviewInput {}
#[doc = "project.config.review: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfigReviewResult {
    #[doc = "The last approved configuration hash; null before the first approval."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub approved_hash: ::std::option::Option<::std::string::String>,
    pub changes: ::std::vec::Vec<SensitiveChange>,
    #[doc = "The configuration under review: 64 lowercase hex digits (Config Spec §3.8)."]
    pub config_hash: ::std::string::String,
    #[doc = "No approval yet: compared with an empty configuration, so every sensitive part is listed."]
    pub first: bool,
}
#[doc = "project.delete: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectDeleteInput {
    #[doc = "The project's name, typed by the user to confirm."]
    pub confirm_name: ProjectDeleteInputConfirmName,
}
#[doc = "The project's name, typed by the user to confirm."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ProjectDeleteInputConfirmName(::std::string::String);
impl ::std::ops::Deref for ProjectDeleteInputConfirmName {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ProjectDeleteInputConfirmName> for ::std::string::String {
    fn from(value: ProjectDeleteInputConfirmName) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ProjectDeleteInputConfirmName {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ProjectDeleteInputConfirmName {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 100usize {
            return Err("longer than 100 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectDeleteInputConfirmName {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ProjectDeleteInputConfirmName {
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
#[doc = "project.delete: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectDeleteResult {
    #[doc = "Build caches were cleared (false when no container runtime was running)."]
    pub caches_cleared: bool,
    pub name: ::std::string::String,
    pub project_id: ProjectDeleteResultProjectId,
    #[doc = "Rows removed, by kind (runs, jobs, discovery_results, ...); kinds with none are left out."]
    pub removed: ::std::collections::HashMap<::std::string::String, u64>,
    #[doc = "The repository's record and trust decision were forgotten too: no other project uses it."]
    pub repository_forgotten: bool,
}
#[doc = "`ProjectDeleteResultProjectId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ProjectDeleteResultProjectId(::std::string::String);
impl ::std::ops::Deref for ProjectDeleteResultProjectId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ProjectDeleteResultProjectId> for ::std::string::String {
    fn from(value: ProjectDeleteResultProjectId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ProjectDeleteResultProjectId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ProjectDeleteResultProjectId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectDeleteResultProjectId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ProjectDeleteResultProjectId {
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
#[doc = "`ProjectEnvironmentsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectEnvironmentsItem {
    pub kind: ProjectEnvironmentsItemKind,
    pub name: ::std::string::String,
}
#[doc = "`ProjectEnvironmentsItemKind`"]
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
pub enum ProjectEnvironmentsItemKind {
    #[serde(rename = "local")]
    Local,
    #[serde(rename = "development")]
    Development,
    #[serde(rename = "testing")]
    Testing,
    #[serde(rename = "staging")]
    Staging,
    #[serde(rename = "production")]
    Production,
}
impl ::std::fmt::Display for ProjectEnvironmentsItemKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Local => f.write_str("local"),
            Self::Development => f.write_str("development"),
            Self::Testing => f.write_str("testing"),
            Self::Staging => f.write_str("staging"),
            Self::Production => f.write_str("production"),
        }
    }
}
impl ::std::str::FromStr for ProjectEnvironmentsItemKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "local" => Ok(Self::Local),
            "development" => Ok(Self::Development),
            "testing" => Ok(Self::Testing),
            "staging" => Ok(Self::Staging),
            "production" => Ok(Self::Production),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectEnvironmentsItemKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectEnvironmentsItemKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "project.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectGetInput {}
#[doc = "project.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectGetResult {
    #[doc = "The project's .veltrix/ folder, checked as it is on disk at each call (E13-05; owner decisions 2026-12-09): every file except ui/, committed or not. Edits made outside VELTRIX are seen here; errors block runs until fixed."]
    pub config: ProjectGetResultConfig,
    pub discovery: ProjectGetResultDiscovery,
    pub git: ProjectGetResultGit,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_action: ::std::option::Option<ProjectGetResultNextAction>,
    pub project: Project,
}
#[doc = "The project's .veltrix/ folder, checked as it is on disk at each call (E13-05; owner decisions 2026-12-09): every file except ui/, committed or not. Edits made outside VELTRIX are seen here; errors block runs until fixed."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged, deny_unknown_fields)]
pub enum ProjectGetResultConfig {
    Variant0 {
        #[doc = "No .veltrix/ folder yet."]
        state: ProjectGetResultConfigVariant0State,
    },
    Variant1 {
        errors: u64,
        findings: ::std::vec::Vec<ConfigFinding>,
        #[doc = "The configuration hash (Config Spec §3.8); null if the folder couldn't be read."]
        #[serde(deserialize_with = "::std::option::Option::deserialize")]
        hash: ::std::option::Option<::std::string::String>,
        #[doc = "Rules that weren't run, because what they need (the catalogue, for example) isn't available."]
        not_checked: ::std::vec::Vec<ProjectGetResultConfigVariant1NotCheckedItem>,
        #[doc = "Against the last approved configuration (E13-06); null when the files can't all be read."]
        #[serde(deserialize_with = "::std::option::Option::deserialize")]
        review: ::std::option::Option<ProjectGetResultConfigVariant1Review>,
        #[doc = "invalid: at least one error; runs are blocked."]
        state: ProjectGetResultConfigVariant1State,
        warnings: u64,
    },
}
#[doc = "No .veltrix/ folder yet."]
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
pub enum ProjectGetResultConfigVariant0State {
    #[serde(rename = "missing")]
    Missing,
}
impl ::std::fmt::Display for ProjectGetResultConfigVariant0State {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Missing => f.write_str("missing"),
        }
    }
}
impl ::std::str::FromStr for ProjectGetResultConfigVariant0State {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "missing" => Ok(Self::Missing),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectGetResultConfigVariant0State {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectGetResultConfigVariant0State {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectGetResultConfigVariant1NotCheckedItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectGetResultConfigVariant1NotCheckedItem {
    pub reason: ::std::string::String,
    pub rule: ::std::string::String,
}
#[doc = "`ProjectGetResultConfigVariant1Review`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectGetResultConfigVariant1Review {
    pub changes: u64,
    pub first: bool,
    #[doc = "Sensitive changes wait for approval: runs that use this configuration are held."]
    pub needed: bool,
}
#[doc = "invalid: at least one error; runs are blocked."]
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
pub enum ProjectGetResultConfigVariant1State {
    #[serde(rename = "valid")]
    Valid,
    #[serde(rename = "invalid")]
    Invalid,
}
impl ::std::fmt::Display for ProjectGetResultConfigVariant1State {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Valid => f.write_str("valid"),
            Self::Invalid => f.write_str("invalid"),
        }
    }
}
impl ::std::str::FromStr for ProjectGetResultConfigVariant1State {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "valid" => Ok(Self::Valid),
            "invalid" => Ok(Self::Invalid),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectGetResultConfigVariant1State {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectGetResultConfigVariant1State {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Where discovery stands (E14-07; owner decision 2026-12-10): none (never run), current, running, rerunning (its input files changed since the last run, so a run was started; job_id is it), or stale (changed, but no run could start)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectGetResultDiscovery {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub job_id: ::std::option::Option<Uuid>,
    pub state: ProjectGetResultDiscoveryState,
}
#[doc = "`ProjectGetResultDiscoveryState`"]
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
pub enum ProjectGetResultDiscoveryState {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "current")]
    Current,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "rerunning")]
    Rerunning,
    #[serde(rename = "stale")]
    Stale,
}
impl ::std::fmt::Display for ProjectGetResultDiscoveryState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::None => f.write_str("none"),
            Self::Current => f.write_str("current"),
            Self::Running => f.write_str("running"),
            Self::Rerunning => f.write_str("rerunning"),
            Self::Stale => f.write_str("stale"),
        }
    }
}
impl ::std::str::FromStr for ProjectGetResultDiscoveryState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none" => Ok(Self::None),
            "current" => Ok(Self::Current),
            "running" => Ok(Self::Running),
            "rerunning" => Ok(Self::Rerunning),
            "stale" => Ok(Self::Stale),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectGetResultDiscoveryState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectGetResultDiscoveryState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectGetResultGit`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(tag = "state", deny_unknown_fields)]
pub enum ProjectGetResultGit {
    #[doc = "Read with the trust the repository has now."]
    #[serde(rename = "ready")]
    Ready {
        ahead: u64,
        behind: u64,
        #[doc = "The current branch; null when HEAD is detached."]
        #[serde(deserialize_with = "::std::option::Option::deserialize")]
        branch: ::std::option::Option<::std::string::String>,
        #[doc = "Changed, unmerged and untracked paths in the project's folder."]
        changes: u64,
        #[doc = "The newest commit that touches the project's folder; null before the first commit."]
        #[serde(deserialize_with = "::std::option::Option::deserialize")]
        commit: ::std::option::Option<ProjectGetResultGitCommit>,
        #[serde(deserialize_with = "::std::option::Option::deserialize")]
        upstream: ::std::option::Option<::std::string::String>,
    },
    #[doc = "Git couldn't read the repository (not installed, folder moved…)."]
    #[serde(rename = "unavailable")]
    Unavailable {
        code: ::std::string::String,
        message: ::std::string::String,
    },
}
#[doc = "`ProjectGetResultGitCommit`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectGetResultGitCommit {
    pub author: ::std::string::String,
    #[doc = "The author date, strict ISO 8601."]
    pub committed_at: ::std::string::String,
    pub sha: ::std::string::String,
    pub subject: ::std::string::String,
}
#[doc = "The one suggested next step (UX P1)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectGetResultNextAction {
    #[doc = "false when the story that does it isn't built yet: say what's next without a button."]
    pub available: bool,
    #[doc = "review_trust: the repository's Git settings wait for a trust decision. analyse: discovery hasn't analysed it. review_discovery: discovery's latest result has questions to answer (E17-01). write_files: the answers are saved; the files wait to be previewed and written (E17-03)."]
    pub id: ProjectGetResultNextActionId,
}
#[doc = "review_trust: the repository's Git settings wait for a trust decision. analyse: discovery hasn't analysed it. review_discovery: discovery's latest result has questions to answer (E17-01). write_files: the answers are saved; the files wait to be previewed and written (E17-03)."]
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
pub enum ProjectGetResultNextActionId {
    #[serde(rename = "review_trust")]
    ReviewTrust,
    #[serde(rename = "analyse")]
    Analyse,
    #[serde(rename = "review_discovery")]
    ReviewDiscovery,
    #[serde(rename = "write_files")]
    WriteFiles,
}
impl ::std::fmt::Display for ProjectGetResultNextActionId {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::ReviewTrust => f.write_str("review_trust"),
            Self::Analyse => f.write_str("analyse"),
            Self::ReviewDiscovery => f.write_str("review_discovery"),
            Self::WriteFiles => f.write_str("write_files"),
        }
    }
}
impl ::std::str::FromStr for ProjectGetResultNextActionId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "review_trust" => Ok(Self::ReviewTrust),
            "analyse" => Ok(Self::Analyse),
            "review_discovery" => Ok(Self::ReviewDiscovery),
            "write_files" => Ok(Self::WriteFiles),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectGetResultNextActionId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectGetResultNextActionId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "The repository's trust as last recorded: untrusted while it waits for a decision or was declined (reduced trust)."]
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
pub enum ProjectGitTrust {
    #[serde(rename = "none_needed")]
    NoneNeeded,
    #[serde(rename = "trusted")]
    Trusted,
    #[serde(rename = "untrusted")]
    Untrusted,
}
impl ::std::fmt::Display for ProjectGitTrust {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::NoneNeeded => f.write_str("none_needed"),
            Self::Trusted => f.write_str("trusted"),
            Self::Untrusted => f.write_str("untrusted"),
        }
    }
}
impl ::std::str::FromStr for ProjectGitTrust {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none_needed" => Ok(Self::NoneNeeded),
            "trusted" => Ok(Self::Trusted),
            "untrusted" => Ok(Self::Untrusted),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectGitTrust {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectGitTrust {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "project.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectListInput {
    #[doc = "Also archived projects, after the active ones."]
    #[serde(default)]
    pub include_archived: bool,
    #[doc = "Only this workspace's projects; all when left out."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub workspace_id: ::std::option::Option<Uuid>,
}
#[doc = "project.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectListResult {
    pub projects: ::std::vec::Vec<Project>,
}
#[doc = "project.move: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectMoveInput {
    pub workspace_id: Uuid,
}
#[doc = "project.move: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectMoveResult {
    pub project: Project,
}
#[doc = "project.rename: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectRenameInput {
    #[doc = "Shown as written, without leading or trailing spaces."]
    pub name: ProjectRenameInputName,
}
#[doc = "Shown as written, without leading or trailing spaces."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ProjectRenameInputName(::std::string::String);
impl ::std::ops::Deref for ProjectRenameInputName {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ProjectRenameInputName> for ::std::string::String {
    fn from(value: ProjectRenameInputName) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ProjectRenameInputName {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ProjectRenameInputName {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 100usize {
            return Err("longer than 100 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectRenameInputName {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ProjectRenameInputName {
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
#[doc = "project.rename: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectRenameResult {
    pub project: Project,
}
#[doc = "project.restore: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectRestoreInput {}
#[doc = "project.restore: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectRestoreResult {
    pub project: Project,
}
#[doc = "project.root.set: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectRootSetInput {
    pub root: ProjectRootSetInputRoot,
}
#[doc = "`ProjectRootSetInputRoot`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ProjectRootSetInputRoot(::std::string::String);
impl ::std::ops::Deref for ProjectRootSetInputRoot {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ProjectRootSetInputRoot> for ::std::string::String {
    fn from(value: ProjectRootSetInputRoot) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ProjectRootSetInputRoot {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ProjectRootSetInputRoot {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 1024usize {
            return Err("longer than 1024 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectRootSetInputRoot {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ProjectRootSetInputRoot {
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
#[doc = "project.root.set: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectRootSetResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub discovery: ::std::option::Option<ProjectRootSetResultDiscovery>,
    pub project: Project,
}
#[doc = "`ProjectRootSetResultDiscovery`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectRootSetResultDiscovery {
    pub job_id: Uuid,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "A project's own settings (FR-15 rule 3; E09-07), stored in the project's scope. Each overrides the global setting of the same name; null follows the global one."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectSettings {
    #[doc = "Guided or advanced for this project, or null to follow the global mode. Switching never changes configuration."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub mode: ::std::option::Option<ProjectSettingsMode>,
}
#[doc = "`ProjectSettingsMode`"]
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
pub enum ProjectSettingsMode {
    #[serde(rename = "guided")]
    Guided,
    #[serde(rename = "advanced")]
    Advanced,
}
impl ::std::fmt::Display for ProjectSettingsMode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Guided => f.write_str("guided"),
            Self::Advanced => f.write_str("advanced"),
        }
    }
}
impl ::std::str::FromStr for ProjectSettingsMode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "guided" => Ok(Self::Guided),
            "advanced" => Ok(Self::Advanced),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectSettingsMode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectSettingsMode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "What discovery found (E14); null until then."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectStack {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub app_type: ::std::option::Option<ProjectStackAppType>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub framework: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub language: ::std::option::Option<ProjectStackLanguage>,
}
#[doc = "`ProjectStackAppType`"]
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
pub enum ProjectStackAppType {
    #[serde(rename = "server")]
    Server,
    #[serde(rename = "ssr")]
    Ssr,
    #[serde(rename = "static")]
    Static,
}
impl ::std::fmt::Display for ProjectStackAppType {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Server => f.write_str("server"),
            Self::Ssr => f.write_str("ssr"),
            Self::Static => f.write_str("static"),
        }
    }
}
impl ::std::str::FromStr for ProjectStackAppType {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "server" => Ok(Self::Server),
            "ssr" => Ok(Self::Ssr),
            "static" => Ok(Self::Static),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectStackAppType {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectStackAppType {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectStackLanguage`"]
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
pub enum ProjectStackLanguage {
    #[serde(rename = "php")]
    Php,
    #[serde(rename = "node")]
    Node,
}
impl ::std::fmt::Display for ProjectStackLanguage {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Php => f.write_str("php"),
            Self::Node => f.write_str("node"),
        }
    }
}
impl ::std::str::FromStr for ProjectStackLanguage {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "php" => Ok(Self::Php),
            "node" => Ok(Self::Node),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectStackLanguage {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectStackLanguage {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectStatus`"]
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
pub enum ProjectStatus {
    #[serde(rename = "active")]
    Active,
    #[serde(rename = "archived")]
    Archived,
}
impl ::std::fmt::Display for ProjectStatus {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Active => f.write_str("active"),
            Self::Archived => f.write_str("archived"),
        }
    }
}
impl ::std::str::FromStr for ProjectStatus {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "active" => Ok(Self::Active),
            "archived" => Ok(Self::Archived),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectStatus {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectStatus {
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
#[doc = "data of a `recovered` event on the `engine` topic: what restart recovery did (Engine Spec §8.3). Sent once at start-up when there was anything to recover; the jobs stay findable with job.list."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RecoveredData {
    pub failed_change_plans: ::std::vec::Vec<Uuid>,
    pub interrupted_jobs: ::std::vec::Vec<Uuid>,
    pub interrupted_runs: ::std::vec::Vec<Uuid>,
    pub requeued: u64,
    #[doc = "Queued jobs whose kind has no runner: left queued."]
    pub unscheduled: ::std::vec::Vec<Uuid>,
}
#[doc = "release.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReleaseGetInput {
    pub rid: ::std::string::String,
}
#[doc = "release.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReleaseGetResult {
    pub release: ReleaseGetResultRelease,
}
#[doc = "`ReleaseGetResultRelease`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReleaseGetResultRelease {
    pub author: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub branch: ::std::option::Option<::std::string::String>,
    pub catalogue_version: ::std::string::String,
    pub commit_sha: ::std::string::String,
    pub commits_since_previous: ::std::vec::Vec<::serde_json::Value>,
    pub config_hash: ::std::string::String,
    pub created_at: ::std::string::String,
    pub dependencies: ::std::vec::Vec<::serde_json::Value>,
    pub dependencies_hash: ::std::string::String,
    pub deployments: ::std::vec::Vec<::serde_json::Value>,
    pub digest: ::std::string::String,
    pub digest_kind: ::std::string::String,
    pub live: ::std::vec::Vec<::std::string::String>,
    pub platform: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub previous:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub registry_digest: ::std::option::Option<::std::string::String>,
    pub release_id: ::std::string::String,
    pub resolved_images: ::serde_json::Value,
    pub rid: ::std::string::String,
    pub run_id: ::std::string::String,
    pub run_number: i64,
    pub run_state: ::std::string::String,
    pub sbom: bool,
    pub smoke_test: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub subject: ::std::option::Option<::std::string::String>,
    pub tests: ::std::vec::Vec<::serde_json::Value>,
}
#[doc = "release.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ReleaseListInput {}
#[doc = "release.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReleaseListResult {
    pub releases: ::std::vec::Vec<ReleaseListResultReleasesItem>,
}
#[doc = "`ReleaseListResultReleasesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReleaseListResultReleasesItem {
    pub author: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub branch: ::std::option::Option<::std::string::String>,
    pub catalogue_version: ::std::string::String,
    pub commit_sha: ::std::string::String,
    pub config_hash: ::std::string::String,
    pub created_at: ::std::string::String,
    pub dependencies_hash: ::std::string::String,
    pub digest: ::std::string::String,
    pub digest_kind: ::std::string::String,
    pub live: ::std::vec::Vec<::std::string::String>,
    pub platform: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub registry_digest: ::std::option::Option<::std::string::String>,
    pub release_id: ::std::string::String,
    pub resolved_images: ::serde_json::Value,
    pub rid: ::std::string::String,
    pub run_id: ::std::string::String,
    pub run_number: i64,
    pub run_state: ::std::string::String,
    pub sbom: bool,
    pub smoke_test: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub subject: ::std::option::Option<::std::string::String>,
}
#[doc = "release.sbom.export: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReleaseSbomExportInput {
    pub path: ::std::string::String,
    pub rid: ::std::string::String,
}
#[doc = "release.sbom.export: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReleaseSbomExportResult {
    pub bytes: u64,
    pub path: ::std::string::String,
}
#[doc = "release.transfer: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReleaseTransferInput {
    pub environment: ::std::string::String,
    pub rid: ::std::string::String,
}
#[doc = "release.transfer: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReleaseTransferResult {
    pub app_root: ::std::string::String,
    pub job_id: Uuid,
    pub server: EnvironmentServer,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "repository.inspect: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RepositoryInspectInput {
    #[doc = "Absolute path of the repository's top folder."]
    pub path: RepositoryInspectInputPath,
}
#[doc = "Absolute path of the repository's top folder."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct RepositoryInspectInputPath(::std::string::String);
impl ::std::ops::Deref for RepositoryInspectInputPath {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<RepositoryInspectInputPath> for ::std::string::String {
    fn from(value: RepositoryInspectInputPath) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for RepositoryInspectInputPath {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for RepositoryInspectInputPath {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 4096usize {
            return Err("longer than 4096 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RepositoryInspectInputPath {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for RepositoryInspectInputPath {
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
#[doc = "repository.inspect: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RepositoryInspectResult {
    #[doc = "A decision exists, but for an earlier configuration."]
    pub changed: bool,
    #[doc = "SHA-256 of the executable keys and values; null when there are none."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub config_hash: ::std::option::Option<RepositoryInspectResultConfigHash>,
    pub keys: ::std::vec::Vec<RepositoryInspectResultKeysItem>,
    #[doc = "The top folder, canonical."]
    pub repository: ::std::string::String,
    #[doc = "none_needed: no executable keys; trusted / declined: decided for this hash; undecided: ask the user."]
    pub trust: RepositoryInspectResultTrust,
}
#[doc = "SHA-256, lowercase hex."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct RepositoryInspectResultConfigHash(::std::string::String);
impl ::std::ops::Deref for RepositoryInspectResultConfigHash {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<RepositoryInspectResultConfigHash> for ::std::string::String {
    fn from(value: RepositoryInspectResultConfigHash) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for RepositoryInspectResultConfigHash {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for RepositoryInspectResultConfigHash {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 64usize {
            return Err("shorter than 64 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RepositoryInspectResultConfigHash {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for RepositoryInspectResultConfigHash {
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
#[doc = "`RepositoryInspectResultKeysItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RepositoryInspectResultKeysItem {
    pub key: ::std::string::String,
    pub origin: ::std::string::String,
    pub scope: RepositoryInspectResultKeysItemScope,
    pub value: ::std::string::String,
}
#[doc = "`RepositoryInspectResultKeysItemScope`"]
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
pub enum RepositoryInspectResultKeysItemScope {
    #[serde(rename = "local")]
    Local,
    #[serde(rename = "worktree")]
    Worktree,
}
impl ::std::fmt::Display for RepositoryInspectResultKeysItemScope {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Local => f.write_str("local"),
            Self::Worktree => f.write_str("worktree"),
        }
    }
}
impl ::std::str::FromStr for RepositoryInspectResultKeysItemScope {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "local" => Ok(Self::Local),
            "worktree" => Ok(Self::Worktree),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RepositoryInspectResultKeysItemScope {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RepositoryInspectResultKeysItemScope {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "none_needed: no executable keys; trusted / declined: decided for this hash; undecided: ask the user."]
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
pub enum RepositoryInspectResultTrust {
    #[serde(rename = "none_needed")]
    NoneNeeded,
    #[serde(rename = "trusted")]
    Trusted,
    #[serde(rename = "declined")]
    Declined,
    #[serde(rename = "undecided")]
    Undecided,
}
impl ::std::fmt::Display for RepositoryInspectResultTrust {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::NoneNeeded => f.write_str("none_needed"),
            Self::Trusted => f.write_str("trusted"),
            Self::Declined => f.write_str("declined"),
            Self::Undecided => f.write_str("undecided"),
        }
    }
}
impl ::std::str::FromStr for RepositoryInspectResultTrust {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none_needed" => Ok(Self::NoneNeeded),
            "trusted" => Ok(Self::Trusted),
            "declined" => Ok(Self::Declined),
            "undecided" => Ok(Self::Undecided),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RepositoryInspectResultTrust {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RepositoryInspectResultTrust {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "repository.trust: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RepositoryTrustInput {
    #[doc = "SHA-256, lowercase hex."]
    pub config_hash: RepositoryTrustInputConfigHash,
    pub decision: RepositoryTrustInputDecision,
    #[doc = "Absolute path of the repository's top folder."]
    pub path: RepositoryTrustInputPath,
}
#[doc = "SHA-256, lowercase hex."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct RepositoryTrustInputConfigHash(::std::string::String);
impl ::std::ops::Deref for RepositoryTrustInputConfigHash {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<RepositoryTrustInputConfigHash> for ::std::string::String {
    fn from(value: RepositoryTrustInputConfigHash) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for RepositoryTrustInputConfigHash {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for RepositoryTrustInputConfigHash {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        if value.chars().count() < 64usize {
            return Err("shorter than 64 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RepositoryTrustInputConfigHash {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for RepositoryTrustInputConfigHash {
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
#[doc = "`RepositoryTrustInputDecision`"]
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
pub enum RepositoryTrustInputDecision {
    #[serde(rename = "trust")]
    Trust,
    #[serde(rename = "decline")]
    Decline,
}
impl ::std::fmt::Display for RepositoryTrustInputDecision {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Trust => f.write_str("trust"),
            Self::Decline => f.write_str("decline"),
        }
    }
}
impl ::std::str::FromStr for RepositoryTrustInputDecision {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "trust" => Ok(Self::Trust),
            "decline" => Ok(Self::Decline),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RepositoryTrustInputDecision {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RepositoryTrustInputDecision {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Absolute path of the repository's top folder."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct RepositoryTrustInputPath(::std::string::String);
impl ::std::ops::Deref for RepositoryTrustInputPath {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<RepositoryTrustInputPath> for ::std::string::String {
    fn from(value: RepositoryTrustInputPath) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for RepositoryTrustInputPath {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for RepositoryTrustInputPath {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 4096usize {
            return Err("longer than 4096 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RepositoryTrustInputPath {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for RepositoryTrustInputPath {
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
#[doc = "repository.trust: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RepositoryTrustResult {
    pub repository: ::std::string::String,
    pub trust: RepositoryTrustResultTrust,
}
#[doc = "`RepositoryTrustResultTrust`"]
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
pub enum RepositoryTrustResultTrust {
    #[serde(rename = "trusted")]
    Trusted,
    #[serde(rename = "declined")]
    Declined,
}
impl ::std::fmt::Display for RepositoryTrustResultTrust {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Trusted => f.write_str("trusted"),
            Self::Declined => f.write_str("declined"),
        }
    }
}
impl ::std::str::FromStr for RepositoryTrustResultTrust {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "trusted" => Ok(Self::Trusted),
            "declined" => Ok(Self::Declined),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RepositoryTrustResultTrust {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RepositoryTrustResultTrust {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "params.meta (Engine Spec §4.4). operation_id is required for every operation that isn't class read; idempotency_key for idempotent ones; confirmation_token when repeating a call after approval.confirm (§4.11)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct RequestMeta {
    #[doc = "The single-use token from approval.confirm, sent when the call that returned CONFIRM_REQUIRED is repeated."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub confirmation_token: ::std::option::Option<RequestMetaConfirmationToken>,
    #[doc = "Defaults to operation_id."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub correlation_id: ::std::option::Option<Uuid>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub idempotency_key: ::std::option::Option<RequestMetaIdempotencyKey>,
    #[doc = "Generated by the client; becomes the job ID of long-running operations."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub operation_id: ::std::option::Option<Uuid>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub project_id: ::std::option::Option<Uuid>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub timeout_ms: ::std::option::Option<::std::num::NonZeroU64>,
}
#[doc = "The single-use token from approval.confirm, sent when the call that returned CONFIRM_REQUIRED is repeated."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct RequestMetaConfirmationToken(::std::string::String);
impl ::std::ops::Deref for RequestMetaConfirmationToken {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<RequestMetaConfirmationToken> for ::std::string::String {
    fn from(value: RequestMetaConfirmationToken) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for RequestMetaConfirmationToken {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for RequestMetaConfirmationToken {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 128usize {
            return Err("longer than 128 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RequestMetaConfirmationToken {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for RequestMetaConfirmationToken {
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
#[doc = "`RequestMetaIdempotencyKey`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct RequestMetaIdempotencyKey(::std::string::String);
impl ::std::ops::Deref for RequestMetaIdempotencyKey {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<RequestMetaIdempotencyKey> for ::std::string::String {
    fn from(value: RequestMetaIdempotencyKey) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for RequestMetaIdempotencyKey {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for RequestMetaIdempotencyKey {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 128usize {
            return Err("longer than 128 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RequestMetaIdempotencyKey {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for RequestMetaIdempotencyKey {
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
#[doc = "`RpcError`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RpcError {
    #[doc = "JSON-RPC code: -32700/-32600/-32601/-32602/-32603 or -32000 for VELTRIX errors."]
    pub code: i64,
    pub data: ErrorData,
    pub message: ::std::string::String,
}
#[doc = "One item of the runtime capability check (Engine Spec §10.2). \"not_run\" is never \"passed\"."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeCapability {
    pub detail: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub guidance: ::std::option::Option<RuntimeCapabilityGuidance>,
    pub id: RuntimeCapabilityId,
    #[doc = "yes; no; tests: test steps need it; cross_target: needed when a target server's architecture differs; info: informational."]
    pub required: RuntimeCapabilityRequired,
    pub status: RuntimeCapabilityStatus,
}
#[doc = "`RuntimeCapabilityGuidance`"]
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
pub enum RuntimeCapabilityGuidance {
    #[serde(rename = "update_runtime")]
    UpdateRuntime,
    #[serde(rename = "check_network")]
    CheckNetwork,
    #[serde(rename = "enable_cgroups")]
    EnableCgroups,
    #[serde(rename = "share_data_folder")]
    ShareDataFolder,
    #[serde(rename = "dns_fallback")]
    DnsFallback,
    #[serde(rename = "install_cli")]
    InstallCli,
    #[serde(rename = "install_buildx")]
    InstallBuildx,
    #[serde(rename = "enable_emulation")]
    EnableEmulation,
}
impl ::std::fmt::Display for RuntimeCapabilityGuidance {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::UpdateRuntime => f.write_str("update_runtime"),
            Self::CheckNetwork => f.write_str("check_network"),
            Self::EnableCgroups => f.write_str("enable_cgroups"),
            Self::ShareDataFolder => f.write_str("share_data_folder"),
            Self::DnsFallback => f.write_str("dns_fallback"),
            Self::InstallCli => f.write_str("install_cli"),
            Self::InstallBuildx => f.write_str("install_buildx"),
            Self::EnableEmulation => f.write_str("enable_emulation"),
        }
    }
}
impl ::std::str::FromStr for RuntimeCapabilityGuidance {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "update_runtime" => Ok(Self::UpdateRuntime),
            "check_network" => Ok(Self::CheckNetwork),
            "enable_cgroups" => Ok(Self::EnableCgroups),
            "share_data_folder" => Ok(Self::ShareDataFolder),
            "dns_fallback" => Ok(Self::DnsFallback),
            "install_cli" => Ok(Self::InstallCli),
            "install_buildx" => Ok(Self::InstallBuildx),
            "enable_emulation" => Ok(Self::EnableEmulation),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeCapabilityGuidance {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeCapabilityGuidance {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`RuntimeCapabilityId`"]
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
pub enum RuntimeCapabilityId {
    #[serde(rename = "api_version")]
    ApiVersion,
    #[serde(rename = "architecture")]
    Architecture,
    #[serde(rename = "image_pull")]
    ImagePull,
    #[serde(rename = "networks_internal")]
    NetworksInternal,
    #[serde(rename = "volumes")]
    Volumes,
    #[serde(rename = "resource_limits")]
    ResourceLimits,
    #[serde(rename = "bind_mount")]
    BindMount,
    #[serde(rename = "dns_isolation")]
    DnsIsolation,
    #[serde(rename = "save_load")]
    SaveLoad,
    #[serde(rename = "build")]
    Build,
    #[serde(rename = "buildkit")]
    Buildkit,
    #[serde(rename = "cross_platform")]
    CrossPlatform,
}
impl ::std::fmt::Display for RuntimeCapabilityId {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::ApiVersion => f.write_str("api_version"),
            Self::Architecture => f.write_str("architecture"),
            Self::ImagePull => f.write_str("image_pull"),
            Self::NetworksInternal => f.write_str("networks_internal"),
            Self::Volumes => f.write_str("volumes"),
            Self::ResourceLimits => f.write_str("resource_limits"),
            Self::BindMount => f.write_str("bind_mount"),
            Self::DnsIsolation => f.write_str("dns_isolation"),
            Self::SaveLoad => f.write_str("save_load"),
            Self::Build => f.write_str("build"),
            Self::Buildkit => f.write_str("buildkit"),
            Self::CrossPlatform => f.write_str("cross_platform"),
        }
    }
}
impl ::std::str::FromStr for RuntimeCapabilityId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "api_version" => Ok(Self::ApiVersion),
            "architecture" => Ok(Self::Architecture),
            "image_pull" => Ok(Self::ImagePull),
            "networks_internal" => Ok(Self::NetworksInternal),
            "volumes" => Ok(Self::Volumes),
            "resource_limits" => Ok(Self::ResourceLimits),
            "bind_mount" => Ok(Self::BindMount),
            "dns_isolation" => Ok(Self::DnsIsolation),
            "save_load" => Ok(Self::SaveLoad),
            "build" => Ok(Self::Build),
            "buildkit" => Ok(Self::Buildkit),
            "cross_platform" => Ok(Self::CrossPlatform),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeCapabilityId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeCapabilityId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "yes; no; tests: test steps need it; cross_target: needed when a target server's architecture differs; info: informational."]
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
pub enum RuntimeCapabilityRequired {
    #[serde(rename = "yes")]
    Yes,
    #[serde(rename = "no")]
    No,
    #[serde(rename = "tests")]
    Tests,
    #[serde(rename = "cross_target")]
    CrossTarget,
    #[serde(rename = "info")]
    Info,
}
impl ::std::fmt::Display for RuntimeCapabilityRequired {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Yes => f.write_str("yes"),
            Self::No => f.write_str("no"),
            Self::Tests => f.write_str("tests"),
            Self::CrossTarget => f.write_str("cross_target"),
            Self::Info => f.write_str("info"),
        }
    }
}
impl ::std::str::FromStr for RuntimeCapabilityRequired {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "yes" => Ok(Self::Yes),
            "no" => Ok(Self::No),
            "tests" => Ok(Self::Tests),
            "cross_target" => Ok(Self::CrossTarget),
            "info" => Ok(Self::Info),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeCapabilityRequired {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeCapabilityRequired {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`RuntimeCapabilityStatus`"]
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
pub enum RuntimeCapabilityStatus {
    #[serde(rename = "passed")]
    Passed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "not_run")]
    NotRun,
    #[serde(rename = "info")]
    Info,
}
impl ::std::fmt::Display for RuntimeCapabilityStatus {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Passed => f.write_str("passed"),
            Self::Failed => f.write_str("failed"),
            Self::NotRun => f.write_str("not_run"),
            Self::Info => f.write_str("info"),
        }
    }
}
impl ::std::str::FromStr for RuntimeCapabilityStatus {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "passed" => Ok(Self::Passed),
            "failed" => Ok(Self::Failed),
            "not_run" => Ok(Self::NotRun),
            "info" => Ok(Self::Info),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeCapabilityStatus {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeCapabilityStatus {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "runtime.check: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct RuntimeCheckInput {}
#[doc = "runtime.check: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeCheckResult {
    pub job_id: Uuid,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "runtime.detect: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct RuntimeDetectInput {}
#[doc = "runtime.detect: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeDetectResult {
    pub candidates: ::std::vec::Vec<RuntimeDetectResultCandidatesItem>,
    #[doc = "The cached capability check of the runtime in use; null until one has run."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub capabilities: ::std::option::Option<RuntimeReport>,
    #[doc = "The endpoint in use."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub endpoint: ::std::option::Option<::std::string::String>,
    pub runtime: RuntimeStatus,
    #[doc = "The endpoint chosen in Settings; null for automatic detection."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub selected_endpoint: ::std::option::Option<::std::string::String>,
}
#[doc = "`RuntimeDetectResultCandidatesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeDetectResultCandidatesItem {
    pub endpoint: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub info: ::std::option::Option<RuntimeInfo>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[doc = "DOCKER_HOST, context:<name>, a product name, or selected."]
    pub source: ::std::string::String,
    pub status: RuntimeDetectResultCandidatesItemStatus,
}
#[doc = "`RuntimeDetectResultCandidatesItemStatus`"]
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
pub enum RuntimeDetectResultCandidatesItemStatus {
    #[serde(rename = "available")]
    Available,
    #[serde(rename = "too_old")]
    TooOld,
    #[serde(rename = "unreachable")]
    Unreachable,
    #[serde(rename = "missing")]
    Missing,
    #[serde(rename = "unsupported")]
    Unsupported,
}
impl ::std::fmt::Display for RuntimeDetectResultCandidatesItemStatus {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Available => f.write_str("available"),
            Self::TooOld => f.write_str("too_old"),
            Self::Unreachable => f.write_str("unreachable"),
            Self::Missing => f.write_str("missing"),
            Self::Unsupported => f.write_str("unsupported"),
        }
    }
}
impl ::std::str::FromStr for RuntimeDetectResultCandidatesItemStatus {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "available" => Ok(Self::Available),
            "too_old" => Ok(Self::TooOld),
            "unreachable" => Ok(Self::Unreachable),
            "missing" => Ok(Self::Missing),
            "unsupported" => Ok(Self::Unsupported),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeDetectResultCandidatesItemStatus {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeDetectResultCandidatesItemStatus {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "runtime.guide: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct RuntimeGuideInput {}
#[doc = "runtime.guide: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeGuideResult {
    pub explanation: ::std::string::String,
    #[doc = "One per failed capability with guidance, with steps for the product in use."]
    pub fixes: ::std::vec::Vec<RuntimeGuideResultFixesItem>,
    #[doc = "Licence terms of the runtime in use, when they can require payment (Docker Desktop, OrbStack)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub licence_note: ::std::option::Option<::std::string::String>,
    #[doc = "Runtimes to install on this OS, free and open-source first."]
    pub options: ::std::vec::Vec<RuntimeGuideResultOptionsItem>,
    #[doc = "The runtime in use, or the one that is too old; null when none answers."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub runtime: ::std::option::Option<RuntimeGuideResultRuntime>,
    pub state: RuntimeGuideResultState,
    pub title: ::std::string::String,
}
#[doc = "`RuntimeGuideResultFixesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeGuideResultFixesItem {
    pub capability: ::std::string::String,
    pub detail: ::std::string::String,
    pub guidance: ::std::string::String,
    pub required: ::std::string::String,
    pub steps: ::std::vec::Vec<::std::string::String>,
    pub title: ::std::string::String,
}
#[doc = "`RuntimeGuideResultOptionsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeGuideResultOptionsItem {
    pub id: ::std::string::String,
    pub install: ::std::string::String,
    pub licence: RuntimeGuideResultOptionsItemLicence,
    pub licence_note: ::std::string::String,
    pub name: ::std::string::String,
    pub url: ::std::string::String,
}
#[doc = "`RuntimeGuideResultOptionsItemLicence`"]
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
pub enum RuntimeGuideResultOptionsItemLicence {
    #[serde(rename = "open_source")]
    OpenSource,
    #[serde(rename = "free_personal")]
    FreePersonal,
    #[serde(rename = "paid_for_larger_organisations")]
    PaidForLargerOrganisations,
}
impl ::std::fmt::Display for RuntimeGuideResultOptionsItemLicence {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::OpenSource => f.write_str("open_source"),
            Self::FreePersonal => f.write_str("free_personal"),
            Self::PaidForLargerOrganisations => f.write_str("paid_for_larger_organisations"),
        }
    }
}
impl ::std::str::FromStr for RuntimeGuideResultOptionsItemLicence {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "open_source" => Ok(Self::OpenSource),
            "free_personal" => Ok(Self::FreePersonal),
            "paid_for_larger_organisations" => Ok(Self::PaidForLargerOrganisations),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeGuideResultOptionsItemLicence {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeGuideResultOptionsItemLicence {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "The runtime in use, or the one that is too old; null when none answers."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeGuideResultRuntime {
    pub product: ::std::string::String,
    #[doc = "Where it was found: a product name, DOCKER_HOST, context:<name> or selected."]
    pub source: ::std::string::String,
    pub version: ::std::string::String,
}
#[doc = "`RuntimeGuideResultState`"]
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
pub enum RuntimeGuideResultState {
    #[serde(rename = "missing")]
    Missing,
    #[serde(rename = "too_old")]
    TooOld,
    #[serde(rename = "unchecked")]
    Unchecked,
    #[serde(rename = "unusable")]
    Unusable,
    #[serde(rename = "ready")]
    Ready,
}
impl ::std::fmt::Display for RuntimeGuideResultState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Missing => f.write_str("missing"),
            Self::TooOld => f.write_str("too_old"),
            Self::Unchecked => f.write_str("unchecked"),
            Self::Unusable => f.write_str("unusable"),
            Self::Ready => f.write_str("ready"),
        }
    }
}
impl ::std::str::FromStr for RuntimeGuideResultState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "missing" => Ok(Self::Missing),
            "too_old" => Ok(Self::TooOld),
            "unchecked" => Ok(Self::Unchecked),
            "unusable" => Ok(Self::Unusable),
            "ready" => Ok(Self::Ready),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeGuideResultState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeGuideResultState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "What a container runtime reports about itself (/version)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeInfo {
    pub api_version: ::std::string::String,
    pub arch: ::std::string::String,
    pub os: ::std::string::String,
    pub product: ::std::string::String,
    pub version: ::std::string::String,
}
#[doc = "A runtime capability check (Engine Spec §10.2): the job result of runtime.check, cached per runtime product, version and API version."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeReport {
    pub capabilities: ::std::vec::Vec<RuntimeCapability>,
    pub checked_at: Timestamp,
    pub runtime: RuntimeReportRuntime,
    #[doc = "Every required (\"yes\") capability passed."]
    pub usable: bool,
}
#[doc = "`RuntimeReportRuntime`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeReportRuntime {
    pub api_version: ::std::string::String,
    pub product: ::std::string::String,
    pub version: ::std::string::String,
}
#[doc = "runtime.select: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeSelectInput {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub endpoint: ::std::option::Option<RuntimeSelectInputEndpoint>,
}
#[doc = "`RuntimeSelectInputEndpoint`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct RuntimeSelectInputEndpoint(::std::string::String);
impl ::std::ops::Deref for RuntimeSelectInputEndpoint {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<RuntimeSelectInputEndpoint> for ::std::string::String {
    fn from(value: RuntimeSelectInputEndpoint) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for RuntimeSelectInputEndpoint {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeSelectInputEndpoint {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 4096usize {
            return Err("longer than 4096 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeSelectInputEndpoint {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for RuntimeSelectInputEndpoint {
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
#[doc = "runtime.select: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeSelectResult {
    pub candidates: ::std::vec::Vec<RuntimeSelectResultCandidatesItem>,
    #[doc = "The cached capability check of the runtime in use; null until one has run."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub capabilities: ::std::option::Option<RuntimeReport>,
    #[doc = "The endpoint in use."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub endpoint: ::std::option::Option<::std::string::String>,
    pub runtime: RuntimeStatus,
    #[doc = "The endpoint chosen in Settings; null for automatic detection."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub selected_endpoint: ::std::option::Option<::std::string::String>,
}
#[doc = "`RuntimeSelectResultCandidatesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeSelectResultCandidatesItem {
    pub endpoint: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub info: ::std::option::Option<RuntimeInfo>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[doc = "DOCKER_HOST, context:<name>, a product name, or selected."]
    pub source: ::std::string::String,
    pub status: RuntimeSelectResultCandidatesItemStatus,
}
#[doc = "`RuntimeSelectResultCandidatesItemStatus`"]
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
pub enum RuntimeSelectResultCandidatesItemStatus {
    #[serde(rename = "available")]
    Available,
    #[serde(rename = "too_old")]
    TooOld,
    #[serde(rename = "unreachable")]
    Unreachable,
    #[serde(rename = "missing")]
    Missing,
    #[serde(rename = "unsupported")]
    Unsupported,
}
impl ::std::fmt::Display for RuntimeSelectResultCandidatesItemStatus {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Available => f.write_str("available"),
            Self::TooOld => f.write_str("too_old"),
            Self::Unreachable => f.write_str("unreachable"),
            Self::Missing => f.write_str("missing"),
            Self::Unsupported => f.write_str("unsupported"),
        }
    }
}
impl ::std::str::FromStr for RuntimeSelectResultCandidatesItemStatus {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "available" => Ok(Self::Available),
            "too_old" => Ok(Self::TooOld),
            "unreachable" => Ok(Self::Unreachable),
            "missing" => Ok(Self::Missing),
            "unsupported" => Ok(Self::Unsupported),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeSelectResultCandidatesItemStatus {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeSelectResultCandidatesItemStatus {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Container runtime detection (Engine Spec §10.2): the `runtime` field of engine.status and the data of the `runtime` event on the `engine` topic. \"checking\" until start-up detection finishes; ready with what the runtime reports and whether it was detected or chosen in Settings; unavailable with RUNTIME_NOT_FOUND, or RUNTIME_API_TOO_OLD when the runtime found speaks an API older than 1.41. Never includes a path."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct RuntimeStatus {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub api_version: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub arch: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub code: ::std::option::Option<RuntimeStatusCode>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub os: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub product: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub source: ::std::option::Option<RuntimeStatusSource>,
    pub state: RuntimeStatusState,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub version: ::std::option::Option<::std::string::String>,
}
#[doc = "`RuntimeStatusCode`"]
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
pub enum RuntimeStatusCode {
    #[serde(rename = "RUNTIME_NOT_FOUND")]
    RuntimeNotFound,
    #[serde(rename = "RUNTIME_API_TOO_OLD")]
    RuntimeApiTooOld,
}
impl ::std::fmt::Display for RuntimeStatusCode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::RuntimeNotFound => f.write_str("RUNTIME_NOT_FOUND"),
            Self::RuntimeApiTooOld => f.write_str("RUNTIME_API_TOO_OLD"),
        }
    }
}
impl ::std::str::FromStr for RuntimeStatusCode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "RUNTIME_NOT_FOUND" => Ok(Self::RuntimeNotFound),
            "RUNTIME_API_TOO_OLD" => Ok(Self::RuntimeApiTooOld),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeStatusCode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeStatusCode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`RuntimeStatusSource`"]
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
pub enum RuntimeStatusSource {
    #[serde(rename = "detected")]
    Detected,
    #[serde(rename = "selected")]
    Selected,
}
impl ::std::fmt::Display for RuntimeStatusSource {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Detected => f.write_str("detected"),
            Self::Selected => f.write_str("selected"),
        }
    }
}
impl ::std::str::FromStr for RuntimeStatusSource {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "detected" => Ok(Self::Detected),
            "selected" => Ok(Self::Selected),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeStatusSource {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeStatusSource {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`RuntimeStatusState`"]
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
pub enum RuntimeStatusState {
    #[serde(rename = "checking")]
    Checking,
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "unavailable")]
    Unavailable,
}
impl ::std::fmt::Display for RuntimeStatusState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Checking => f.write_str("checking"),
            Self::Ready => f.write_str("ready"),
            Self::Unavailable => f.write_str("unavailable"),
        }
    }
}
impl ::std::str::FromStr for RuntimeStatusState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "checking" => Ok(Self::Checking),
            "ready" => Ok(Self::Ready),
            "unavailable" => Ok(Self::Unavailable),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for RuntimeStatusState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for RuntimeStatusState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "secret.delete: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SecretDeleteInput {
    #[doc = "The environment, for scope environment."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub environment: ::std::option::Option<SecretDeleteInputEnvironment>,
    pub name: ::std::string::String,
    pub scope: SecretDeleteInputScope,
}
#[doc = "The environment, for scope environment."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct SecretDeleteInputEnvironment(::std::string::String);
impl ::std::ops::Deref for SecretDeleteInputEnvironment {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<SecretDeleteInputEnvironment> for ::std::string::String {
    fn from(value: SecretDeleteInputEnvironment) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for SecretDeleteInputEnvironment {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for SecretDeleteInputEnvironment {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 63usize {
            return Err("longer than 63 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SecretDeleteInputEnvironment {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for SecretDeleteInputEnvironment {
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
#[doc = "`SecretDeleteInputScope`"]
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
pub enum SecretDeleteInputScope {
    #[serde(rename = "pipeline")]
    Pipeline,
    #[serde(rename = "environment")]
    Environment,
}
impl ::std::fmt::Display for SecretDeleteInputScope {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Pipeline => f.write_str("pipeline"),
            Self::Environment => f.write_str("environment"),
        }
    }
}
impl ::std::str::FromStr for SecretDeleteInputScope {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "pipeline" => Ok(Self::Pipeline),
            "environment" => Ok(Self::Environment),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SecretDeleteInputScope {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SecretDeleteInputScope {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for SecretDeleteInputScope {
    fn default() -> Self {
        SecretDeleteInputScope::Pipeline
    }
}
#[doc = "secret.delete: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SecretDeleteResult {
    pub deleted: bool,
    pub name: ::std::string::String,
}
#[doc = "secret.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SecretListInput {
    #[doc = "The environment, for scope environment."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub environment: ::std::option::Option<SecretListInputEnvironment>,
    pub scope: SecretListInputScope,
}
#[doc = "The environment, for scope environment."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct SecretListInputEnvironment(::std::string::String);
impl ::std::ops::Deref for SecretListInputEnvironment {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<SecretListInputEnvironment> for ::std::string::String {
    fn from(value: SecretListInputEnvironment) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for SecretListInputEnvironment {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for SecretListInputEnvironment {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 63usize {
            return Err("longer than 63 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SecretListInputEnvironment {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for SecretListInputEnvironment {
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
#[doc = "`SecretListInputScope`"]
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
pub enum SecretListInputScope {
    #[serde(rename = "pipeline")]
    Pipeline,
    #[serde(rename = "environment")]
    Environment,
}
impl ::std::fmt::Display for SecretListInputScope {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Pipeline => f.write_str("pipeline"),
            Self::Environment => f.write_str("environment"),
        }
    }
}
impl ::std::str::FromStr for SecretListInputScope {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "pipeline" => Ok(Self::Pipeline),
            "environment" => Ok(Self::Environment),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SecretListInputScope {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SecretListInputScope {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for SecretListInputScope {
    fn default() -> Self {
        SecretListInputScope::Pipeline
    }
}
#[doc = "secret.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SecretListResult {
    pub secrets: ::std::vec::Vec<SecretListResultSecretsItem>,
}
#[doc = "`SecretListResultSecretsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SecretListResultSecretsItem {
    pub created_at: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub description: ::std::option::Option<::std::string::String>,
    pub name: ::std::string::String,
    pub updated_at: ::std::string::String,
    pub version: ::std::num::NonZeroU64,
}
#[doc = "secret.set: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SecretSetInput {
    #[doc = "The environment, for scope environment."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub environment: ::std::option::Option<SecretSetInputEnvironment>,
    #[serde(default)]
    pub generate: bool,
    pub name: ::std::string::String,
    pub scope: SecretSetInputScope,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub value: ::std::option::Option<::std::string::String>,
}
#[doc = "The environment, for scope environment."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct SecretSetInputEnvironment(::std::string::String);
impl ::std::ops::Deref for SecretSetInputEnvironment {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<SecretSetInputEnvironment> for ::std::string::String {
    fn from(value: SecretSetInputEnvironment) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for SecretSetInputEnvironment {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for SecretSetInputEnvironment {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 63usize {
            return Err("longer than 63 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SecretSetInputEnvironment {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for SecretSetInputEnvironment {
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
#[doc = "`SecretSetInputScope`"]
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
pub enum SecretSetInputScope {
    #[serde(rename = "pipeline")]
    Pipeline,
    #[serde(rename = "environment")]
    Environment,
}
impl ::std::fmt::Display for SecretSetInputScope {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Pipeline => f.write_str("pipeline"),
            Self::Environment => f.write_str("environment"),
        }
    }
}
impl ::std::str::FromStr for SecretSetInputScope {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "pipeline" => Ok(Self::Pipeline),
            "environment" => Ok(Self::Environment),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SecretSetInputScope {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SecretSetInputScope {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for SecretSetInputScope {
    fn default() -> Self {
        SecretSetInputScope::Pipeline
    }
}
#[doc = "secret.set: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SecretSetResult {
    pub generated: bool,
    pub name: ::std::string::String,
    pub replaced: bool,
    pub version: u64,
}
#[doc = "A security-sensitive configuration change (Engine Spec §6.5)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SensitiveChange {
    pub file: ::std::string::String,
    pub kind: SensitiveChangeKind,
    pub message: ::std::string::String,
    #[doc = "RFC 6901 JSON Pointer in the new configuration."]
    pub pointer: ::std::string::String,
}
#[doc = "`SensitiveChangeKind`"]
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
pub enum SensitiveChangeKind {
    #[serde(rename = "stage_secret_added")]
    StageSecretAdded,
    #[serde(rename = "secret_exposure_widened")]
    SecretExposureWidened,
    #[serde(rename = "egress_with_secrets")]
    EgressWithSecrets,
    #[serde(rename = "image_outside_catalogue")]
    ImageOutsideCatalogue,
    #[serde(rename = "commands_with_egress")]
    CommandsWithEgress,
    #[serde(rename = "environment_target")]
    EnvironmentTarget,
    #[serde(rename = "environment_promote_from")]
    EnvironmentPromoteFrom,
    #[serde(rename = "environment_domains")]
    EnvironmentDomains,
    #[serde(rename = "production_policy_relaxed")]
    ProductionPolicyRelaxed,
    #[serde(rename = "pipeline_secret_added")]
    PipelineSecretAdded,
    #[serde(rename = "secret_scan_ignore_added")]
    SecretScanIgnoreAdded,
}
impl ::std::fmt::Display for SensitiveChangeKind {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::StageSecretAdded => f.write_str("stage_secret_added"),
            Self::SecretExposureWidened => f.write_str("secret_exposure_widened"),
            Self::EgressWithSecrets => f.write_str("egress_with_secrets"),
            Self::ImageOutsideCatalogue => f.write_str("image_outside_catalogue"),
            Self::CommandsWithEgress => f.write_str("commands_with_egress"),
            Self::EnvironmentTarget => f.write_str("environment_target"),
            Self::EnvironmentPromoteFrom => f.write_str("environment_promote_from"),
            Self::EnvironmentDomains => f.write_str("environment_domains"),
            Self::ProductionPolicyRelaxed => f.write_str("production_policy_relaxed"),
            Self::PipelineSecretAdded => f.write_str("pipeline_secret_added"),
            Self::SecretScanIgnoreAdded => f.write_str("secret_scan_ignore_added"),
        }
    }
}
impl ::std::str::FromStr for SensitiveChangeKind {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "stage_secret_added" => Ok(Self::StageSecretAdded),
            "secret_exposure_widened" => Ok(Self::SecretExposureWidened),
            "egress_with_secrets" => Ok(Self::EgressWithSecrets),
            "image_outside_catalogue" => Ok(Self::ImageOutsideCatalogue),
            "commands_with_egress" => Ok(Self::CommandsWithEgress),
            "environment_target" => Ok(Self::EnvironmentTarget),
            "environment_promote_from" => Ok(Self::EnvironmentPromoteFrom),
            "environment_domains" => Ok(Self::EnvironmentDomains),
            "production_policy_relaxed" => Ok(Self::ProductionPolicyRelaxed),
            "pipeline_secret_added" => Ok(Self::PipelineSecretAdded),
            "secret_scan_ignore_added" => Ok(Self::SecretScanIgnoreAdded),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SensitiveChangeKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SensitiveChangeKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "server.add: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerAddInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub expected_fingerprint: ::std::option::Option<ServerAddInputExpectedFingerprint>,
    pub host: ServerAddInputHost,
    pub label: ServerAddInputLabel,
    pub login_user: ServerAddInputLoginUser,
    #[serde(default = "defaults::default_nzu64::<::std::num::NonZeroU64, 22>")]
    pub port: ::std::num::NonZeroU64,
}
#[doc = "`ServerAddInputExpectedFingerprint`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerAddInputExpectedFingerprint(::std::string::String);
impl ::std::ops::Deref for ServerAddInputExpectedFingerprint {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerAddInputExpectedFingerprint> for ::std::string::String {
    fn from(value: ServerAddInputExpectedFingerprint) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerAddInputExpectedFingerprint {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerAddInputExpectedFingerprint {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 100usize {
            return Err("longer than 100 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerAddInputExpectedFingerprint {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerAddInputExpectedFingerprint {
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
#[doc = "`ServerAddInputHost`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerAddInputHost(::std::string::String);
impl ::std::ops::Deref for ServerAddInputHost {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerAddInputHost> for ::std::string::String {
    fn from(value: ServerAddInputHost) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerAddInputHost {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerAddInputHost {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 253usize {
            return Err("longer than 253 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerAddInputHost {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerAddInputHost {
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
#[doc = "`ServerAddInputLabel`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerAddInputLabel(::std::string::String);
impl ::std::ops::Deref for ServerAddInputLabel {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerAddInputLabel> for ::std::string::String {
    fn from(value: ServerAddInputLabel) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerAddInputLabel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerAddInputLabel {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 63usize {
            return Err("longer than 63 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerAddInputLabel {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerAddInputLabel {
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
#[doc = "`ServerAddInputLoginUser`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerAddInputLoginUser(::std::string::String);
impl ::std::ops::Deref for ServerAddInputLoginUser {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerAddInputLoginUser> for ::std::string::String {
    fn from(value: ServerAddInputLoginUser) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerAddInputLoginUser {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerAddInputLoginUser {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 32usize {
            return Err("longer than 32 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerAddInputLoginUser {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerAddInputLoginUser {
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
#[doc = "server.add: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerAddResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub arch: ::std::option::Option<ServerAddResultArch>,
    pub created_at: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expected_fingerprint: ::std::option::Option<::std::string::String>,
    pub host: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub host_key: ::std::option::Option<ServerAddResultHostKey>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub key: ::std::option::Option<ServerAddResultKey>,
    pub label: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub login_user: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub os_id: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub os_version: ::std::option::Option<::std::string::String>,
    pub port: i64,
    pub server_id: ::std::string::String,
}
#[doc = "`ServerAddResultArch`"]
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
pub enum ServerAddResultArch {
    #[serde(rename = "x86_64")]
    X8664,
    #[serde(rename = "arm64")]
    Arm64,
}
impl ::std::fmt::Display for ServerAddResultArch {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::X8664 => f.write_str("x86_64"),
            Self::Arm64 => f.write_str("arm64"),
        }
    }
}
impl ::std::str::FromStr for ServerAddResultArch {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "x86_64" => Ok(Self::X8664),
            "arm64" => Ok(Self::Arm64),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ServerAddResultArch {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerAddResultArch {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ServerAddResultHostKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerAddResultHostKey {
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    pub trusted_at: ::std::string::String,
}
#[doc = "`ServerAddResultKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerAddResultKey {
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub public_key: ::std::option::Option<::std::string::String>,
}
#[doc = "server.check: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerCheckInput {
    pub server_id: ServerCheckInputServerId,
}
#[doc = "`ServerCheckInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerCheckInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerCheckInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerCheckInputServerId> for ::std::string::String {
    fn from(value: ServerCheckInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerCheckInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerCheckInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerCheckInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerCheckInputServerId {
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
#[doc = "server.check: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerCheckResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub arch: ::std::option::Option<ServerCheckResultArch>,
    pub kex: ::std::string::String,
    pub machine: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub os_id: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub os_name: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub os_version: ::std::option::Option<::std::string::String>,
    pub server: ServerCheckResultServer,
}
#[doc = "`ServerCheckResultArch`"]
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
pub enum ServerCheckResultArch {
    #[serde(rename = "x86_64")]
    X8664,
    #[serde(rename = "arm64")]
    Arm64,
}
impl ::std::fmt::Display for ServerCheckResultArch {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::X8664 => f.write_str("x86_64"),
            Self::Arm64 => f.write_str("arm64"),
        }
    }
}
impl ::std::str::FromStr for ServerCheckResultArch {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "x86_64" => Ok(Self::X8664),
            "arm64" => Ok(Self::Arm64),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ServerCheckResultArch {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerCheckResultArch {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ServerCheckResultServer`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerCheckResultServer {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub arch: ::std::option::Option<ServerCheckResultServerArch>,
    pub created_at: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expected_fingerprint: ::std::option::Option<::std::string::String>,
    pub host: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub host_key: ::std::option::Option<ServerCheckResultServerHostKey>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub key: ::std::option::Option<ServerCheckResultServerKey>,
    pub label: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub login_user: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub os_id: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub os_version: ::std::option::Option<::std::string::String>,
    pub port: i64,
    pub server_id: ::std::string::String,
}
#[doc = "`ServerCheckResultServerArch`"]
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
pub enum ServerCheckResultServerArch {
    #[serde(rename = "x86_64")]
    X8664,
    #[serde(rename = "arm64")]
    Arm64,
}
impl ::std::fmt::Display for ServerCheckResultServerArch {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::X8664 => f.write_str("x86_64"),
            Self::Arm64 => f.write_str("arm64"),
        }
    }
}
impl ::std::str::FromStr for ServerCheckResultServerArch {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "x86_64" => Ok(Self::X8664),
            "arm64" => Ok(Self::Arm64),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ServerCheckResultServerArch {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerCheckResultServerArch {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ServerCheckResultServerHostKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerCheckResultServerHostKey {
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    pub trusted_at: ::std::string::String,
}
#[doc = "`ServerCheckResultServerKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerCheckResultServerKey {
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub public_key: ::std::option::Option<::std::string::String>,
}
#[doc = "server.hostkey.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyListInput {
    pub server_id: ServerHostkeyListInputServerId,
}
#[doc = "`ServerHostkeyListInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerHostkeyListInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerHostkeyListInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerHostkeyListInputServerId> for ::std::string::String {
    fn from(value: ServerHostkeyListInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerHostkeyListInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerHostkeyListInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerHostkeyListInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerHostkeyListInputServerId {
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
#[doc = "server.hostkey.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyListResult {
    pub keys: ::std::vec::Vec<ServerHostkeyListResultKeysItem>,
}
#[doc = "`ServerHostkeyListResultKeysItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyListResultKeysItem {
    pub current: bool,
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub superseded_at: ::std::option::Option<::std::string::String>,
    pub trusted_at: ::std::string::String,
}
#[doc = "server.hostkey.probe: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyProbeInput {
    pub server_id: ServerHostkeyProbeInputServerId,
}
#[doc = "`ServerHostkeyProbeInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerHostkeyProbeInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerHostkeyProbeInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerHostkeyProbeInputServerId> for ::std::string::String {
    fn from(value: ServerHostkeyProbeInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerHostkeyProbeInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerHostkeyProbeInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerHostkeyProbeInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerHostkeyProbeInputServerId {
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
#[doc = "server.hostkey.probe: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyProbeResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expected_fingerprint: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub pinned: ::std::option::Option<ServerHostkeyProbeResultPinned>,
    pub presented: ServerHostkeyProbeResultPresented,
    pub shared_with: ::std::vec::Vec<ServerHostkeyProbeResultSharedWithItem>,
    pub state: ServerHostkeyProbeResultState,
}
#[doc = "`ServerHostkeyProbeResultPinned`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyProbeResultPinned {
    pub current: bool,
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub superseded_at: ::std::option::Option<::std::string::String>,
    pub trusted_at: ::std::string::String,
}
#[doc = "`ServerHostkeyProbeResultPresented`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyProbeResultPresented {
    pub algorithm: ::std::string::String,
    pub fingerprint: ::std::string::String,
    pub host_key_algorithm: ::std::string::String,
    pub key_type: ::std::string::String,
}
#[doc = "`ServerHostkeyProbeResultSharedWithItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyProbeResultSharedWithItem {
    pub label: ::std::string::String,
    pub server_id: ::std::string::String,
}
#[doc = "`ServerHostkeyProbeResultState`"]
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
pub enum ServerHostkeyProbeResultState {
    #[serde(rename = "pinned")]
    Pinned,
    #[serde(rename = "unknown")]
    Unknown,
    #[serde(rename = "changed")]
    Changed,
    #[serde(rename = "pinned_from_expected")]
    PinnedFromExpected,
}
impl ::std::fmt::Display for ServerHostkeyProbeResultState {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Pinned => f.write_str("pinned"),
            Self::Unknown => f.write_str("unknown"),
            Self::Changed => f.write_str("changed"),
            Self::PinnedFromExpected => f.write_str("pinned_from_expected"),
        }
    }
}
impl ::std::str::FromStr for ServerHostkeyProbeResultState {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "pinned" => Ok(Self::Pinned),
            "unknown" => Ok(Self::Unknown),
            "changed" => Ok(Self::Changed),
            "pinned_from_expected" => Ok(Self::PinnedFromExpected),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ServerHostkeyProbeResultState {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerHostkeyProbeResultState {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "server.hostkey.trust: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyTrustInput {
    #[doc = "The fingerprint the user is trusting (from server.hostkey.probe); refused if the server now presents another."]
    pub fingerprint: ServerHostkeyTrustInputFingerprint,
    pub server_id: ServerHostkeyTrustInputServerId,
}
#[doc = "The fingerprint the user is trusting (from server.hostkey.probe); refused if the server now presents another."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerHostkeyTrustInputFingerprint(::std::string::String);
impl ::std::ops::Deref for ServerHostkeyTrustInputFingerprint {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerHostkeyTrustInputFingerprint> for ::std::string::String {
    fn from(value: ServerHostkeyTrustInputFingerprint) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerHostkeyTrustInputFingerprint {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerHostkeyTrustInputFingerprint {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 100usize {
            return Err("longer than 100 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerHostkeyTrustInputFingerprint {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerHostkeyTrustInputFingerprint {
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
#[doc = "`ServerHostkeyTrustInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerHostkeyTrustInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerHostkeyTrustInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerHostkeyTrustInputServerId> for ::std::string::String {
    fn from(value: ServerHostkeyTrustInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerHostkeyTrustInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerHostkeyTrustInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerHostkeyTrustInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerHostkeyTrustInputServerId {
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
#[doc = "server.hostkey.trust: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyTrustResult {
    pub key: ServerHostkeyTrustResultKey,
}
#[doc = "`ServerHostkeyTrustResultKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerHostkeyTrustResultKey {
    pub current: bool,
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub superseded_at: ::std::option::Option<::std::string::String>,
    pub trusted_at: ::std::string::String,
}
#[doc = "server.inspect: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerInspectInput {
    pub server_id: ServerInspectInputServerId,
}
#[doc = "`ServerInspectInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerInspectInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerInspectInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerInspectInputServerId> for ::std::string::String {
    fn from(value: ServerInspectInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerInspectInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerInspectInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerInspectInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerInspectInputServerId {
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
#[doc = "server.inspect: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerInspectResult {
    pub job_id: Uuid,
    pub state: JobState,
    pub stream: ::std::string::String,
}
#[doc = "server.inspection.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerInspectionGetInput {
    pub server_id: ServerInspectionGetInputServerId,
}
#[doc = "`ServerInspectionGetInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerInspectionGetInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerInspectionGetInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerInspectionGetInputServerId> for ::std::string::String {
    fn from(value: ServerInspectionGetInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerInspectionGetInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerInspectionGetInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerInspectionGetInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerInspectionGetInputServerId {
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
#[doc = "server.inspection.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerInspectionGetResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub report: ::std::option::Option<ServerInspectionGetResultReport>,
}
#[doc = "`ServerInspectionGetResultReport`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerInspectionGetResultReport {
    pub created_at: ::std::string::String,
    pub facts: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub inspection_hash: ::std::string::String,
    pub report_id: ::std::string::String,
    pub verdicts: ::std::vec::Vec<ServerInspectionGetResultReportVerdictsItem>,
}
#[doc = "`ServerInspectionGetResultReportVerdictsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerInspectionGetResultReportVerdictsItem {
    pub detail: ::std::string::String,
    pub id: ::std::string::String,
    pub verdict: ServerInspectionGetResultReportVerdictsItemVerdict,
}
#[doc = "`ServerInspectionGetResultReportVerdictsItemVerdict`"]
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
pub enum ServerInspectionGetResultReportVerdictsItemVerdict {
    #[serde(rename = "passed")]
    Passed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "warning")]
    Warning,
    #[serde(rename = "unknown")]
    Unknown,
}
impl ::std::fmt::Display for ServerInspectionGetResultReportVerdictsItemVerdict {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Passed => f.write_str("passed"),
            Self::Failed => f.write_str("failed"),
            Self::Warning => f.write_str("warning"),
            Self::Unknown => f.write_str("unknown"),
        }
    }
}
impl ::std::str::FromStr for ServerInspectionGetResultReportVerdictsItemVerdict {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "passed" => Ok(Self::Passed),
            "failed" => Ok(Self::Failed),
            "warning" => Ok(Self::Warning),
            "unknown" => Ok(Self::Unknown),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ServerInspectionGetResultReportVerdictsItemVerdict {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String>
    for ServerInspectionGetResultReportVerdictsItemVerdict
{
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "server.key.generate: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyGenerateInput {
    #[serde(default)]
    pub replace: bool,
    pub server_id: ServerKeyGenerateInputServerId,
}
#[doc = "`ServerKeyGenerateInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerKeyGenerateInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerKeyGenerateInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerKeyGenerateInputServerId> for ::std::string::String {
    fn from(value: ServerKeyGenerateInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerKeyGenerateInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerKeyGenerateInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerKeyGenerateInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerKeyGenerateInputServerId {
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
#[doc = "server.key.generate: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyGenerateResult {
    pub key: ServerKeyGenerateResultKey,
}
#[doc = "`ServerKeyGenerateResultKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyGenerateResultKey {
    pub credential_id: ::std::string::String,
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    pub public_key: ::std::string::String,
}
#[doc = "server.key.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyGetInput {
    pub server_id: ServerKeyGetInputServerId,
}
#[doc = "`ServerKeyGetInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerKeyGetInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerKeyGetInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerKeyGetInputServerId> for ::std::string::String {
    fn from(value: ServerKeyGetInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerKeyGetInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerKeyGetInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerKeyGetInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerKeyGetInputServerId {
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
#[doc = "server.key.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyGetResult {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub key: ::std::option::Option<ServerKeyGetResultKey>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub login_user: ::std::option::Option<::std::string::String>,
}
#[doc = "`ServerKeyGetResultKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyGetResultKey {
    pub credential_id: ::std::string::String,
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    pub public_key: ::std::string::String,
}
#[doc = "server.key.import: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyImportInput {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub passphrase: ::std::option::Option<ServerKeyImportInputPassphrase>,
    pub private_key: ServerKeyImportInputPrivateKey,
    #[serde(default)]
    pub replace: bool,
    pub server_id: ServerKeyImportInputServerId,
}
#[doc = "`ServerKeyImportInputPassphrase`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerKeyImportInputPassphrase(::std::string::String);
impl ::std::ops::Deref for ServerKeyImportInputPassphrase {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerKeyImportInputPassphrase> for ::std::string::String {
    fn from(value: ServerKeyImportInputPassphrase) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerKeyImportInputPassphrase {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerKeyImportInputPassphrase {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 1024usize {
            return Err("longer than 1024 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerKeyImportInputPassphrase {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerKeyImportInputPassphrase {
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
#[doc = "`ServerKeyImportInputPrivateKey`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerKeyImportInputPrivateKey(::std::string::String);
impl ::std::ops::Deref for ServerKeyImportInputPrivateKey {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerKeyImportInputPrivateKey> for ::std::string::String {
    fn from(value: ServerKeyImportInputPrivateKey) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerKeyImportInputPrivateKey {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerKeyImportInputPrivateKey {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 65536usize {
            return Err("longer than 65536 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerKeyImportInputPrivateKey {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerKeyImportInputPrivateKey {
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
#[doc = "`ServerKeyImportInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerKeyImportInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerKeyImportInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerKeyImportInputServerId> for ::std::string::String {
    fn from(value: ServerKeyImportInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerKeyImportInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerKeyImportInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerKeyImportInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerKeyImportInputServerId {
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
#[doc = "server.key.import: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyImportResult {
    pub key: ServerKeyImportResultKey,
}
#[doc = "`ServerKeyImportResultKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyImportResultKey {
    pub credential_id: ::std::string::String,
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    pub public_key: ::std::string::String,
}
#[doc = "server.key.install: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyInstallInput {
    pub password: ServerKeyInstallInputPassword,
    pub server_id: ServerKeyInstallInputServerId,
}
#[doc = "`ServerKeyInstallInputPassword`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerKeyInstallInputPassword(::std::string::String);
impl ::std::ops::Deref for ServerKeyInstallInputPassword {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerKeyInstallInputPassword> for ::std::string::String {
    fn from(value: ServerKeyInstallInputPassword) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerKeyInstallInputPassword {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerKeyInstallInputPassword {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 1024usize {
            return Err("longer than 1024 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerKeyInstallInputPassword {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerKeyInstallInputPassword {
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
#[doc = "`ServerKeyInstallInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerKeyInstallInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerKeyInstallInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerKeyInstallInputServerId> for ::std::string::String {
    fn from(value: ServerKeyInstallInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerKeyInstallInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerKeyInstallInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerKeyInstallInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerKeyInstallInputServerId {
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
#[doc = "server.key.install: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerKeyInstallResult {
    pub already_present: bool,
    pub installed: bool,
    pub user: ::std::string::String,
    pub verified: bool,
}
#[doc = "server.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ServerListInput {}
#[doc = "server.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerListResult {
    pub servers: ::std::vec::Vec<ServerListResultServersItem>,
}
#[doc = "`ServerListResultServersItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerListResultServersItem {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub arch: ::std::option::Option<ServerListResultServersItemArch>,
    pub created_at: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub expected_fingerprint: ::std::option::Option<::std::string::String>,
    pub host: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub host_key: ::std::option::Option<ServerListResultServersItemHostKey>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub key: ::std::option::Option<ServerListResultServersItemKey>,
    pub label: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub login_user: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub os_id: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub os_version: ::std::option::Option<::std::string::String>,
    pub port: i64,
    pub server_id: ::std::string::String,
}
#[doc = "`ServerListResultServersItemArch`"]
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
pub enum ServerListResultServersItemArch {
    #[serde(rename = "x86_64")]
    X8664,
    #[serde(rename = "arm64")]
    Arm64,
}
impl ::std::fmt::Display for ServerListResultServersItemArch {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::X8664 => f.write_str("x86_64"),
            Self::Arm64 => f.write_str("arm64"),
        }
    }
}
impl ::std::str::FromStr for ServerListResultServersItemArch {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "x86_64" => Ok(Self::X8664),
            "arm64" => Ok(Self::Arm64),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ServerListResultServersItemArch {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerListResultServersItemArch {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ServerListResultServersItemHostKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerListResultServersItemHostKey {
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    pub trusted_at: ::std::string::String,
}
#[doc = "`ServerListResultServersItemKey`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerListResultServersItemKey {
    pub fingerprint: ::std::string::String,
    pub key_type: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub public_key: ::std::option::Option<::std::string::String>,
}
#[doc = "server.remove: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerRemoveInput {
    pub server_id: ServerRemoveInputServerId,
}
#[doc = "`ServerRemoveInputServerId`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct ServerRemoveInputServerId(::std::string::String);
impl ::std::ops::Deref for ServerRemoveInputServerId {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<ServerRemoveInputServerId> for ::std::string::String {
    fn from(value: ServerRemoveInputServerId) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ServerRemoveInputServerId {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for ServerRemoveInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 36usize {
            return Err("longer than 36 characters".into());
        }
        if value.chars().count() < 36usize {
            return Err("shorter than 36 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ServerRemoveInputServerId {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for ServerRemoveInputServerId {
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
#[doc = "server.remove: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServerRemoveResult {
    pub removed: bool,
}
#[doc = "App settings in the global scope (Engine Spec §4.12; E09-05, E09-06). settings.get returns every key, with its default when it was never set."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[doc = "The workspace the app shows (E11-01); null or an archived or unknown one means the first active workspace."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub current_workspace: ::std::option::Option<Uuid>,
    #[doc = "Device authentication for high-risk confirmations where supported (SR-07; default true). Read-only here: settings.security.set changes it, with device authentication."]
    pub device_auth: bool,
    #[doc = "Container steps running at once across all projects (Engine Spec §6.2). null: half the logical CPUs, at least 1 (default)."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub limit_container_steps: ::std::option::Option<::std::num::NonZeroU64>,
    #[doc = "Discovery runs at once (default 2)."]
    pub limit_discovery: ::std::num::NonZeroU64,
    #[doc = "Git network operations at once (default 4)."]
    pub limit_git_network: ::std::num::NonZeroU64,
    #[doc = "Pipeline runs at once per project (default 1)."]
    pub limit_pipeline_runs: ::std::num::NonZeroU64,
    #[doc = "SSH connections at once per server (default 2)."]
    pub limit_ssh_per_server: ::std::num::NonZeroU64,
    #[doc = "Guided or advanced mode (UX §7). Guided for new installs; switching never changes configuration."]
    pub mode: SettingsMode,
    #[doc = "The user finished onboarding (UX S-01). False until then, so the app opens onboarding."]
    pub onboarding_completed: bool,
    #[doc = "Anonymous usage telemetry (NFR-16). Opt-in: false until the user turns it on."]
    pub telemetry: bool,
    #[doc = "Light or dark appearance, or the system's (default)."]
    pub theme: SettingsTheme,
    #[doc = "Which releases to offer: stable, or beta (which also gets stable ones). Stable unless chosen (E10-04)."]
    pub update_channel: SettingsUpdateChannel,
    #[doc = "Check for updates at start-up and daily, and offer to install them (FR-26; E10-04). On unless turned off."]
    pub updates_enabled: bool,
}
#[doc = "The settings to change, at least one; keys left out keep their value. Security settings aren't here (settings.security.set)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct SettingsChange {
    #[doc = "The workspace the app shows (E11-01); null or an archived or unknown one means the first active workspace."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub current_workspace: ::std::option::Option<Uuid>,
    #[doc = "Container steps running at once across all projects (Engine Spec §6.2). null: half the logical CPUs, at least 1 (default)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub limit_container_steps: ::std::option::Option<::std::num::NonZeroU64>,
    #[doc = "Discovery runs at once (default 2)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub limit_discovery: ::std::option::Option<::std::num::NonZeroU64>,
    #[doc = "Git network operations at once (default 4)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub limit_git_network: ::std::option::Option<::std::num::NonZeroU64>,
    #[doc = "Pipeline runs at once per project (default 1)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub limit_pipeline_runs: ::std::option::Option<::std::num::NonZeroU64>,
    #[doc = "SSH connections at once per server (default 2)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub limit_ssh_per_server: ::std::option::Option<::std::num::NonZeroU64>,
    #[doc = "Guided or advanced mode (UX §7). Guided for new installs; switching never changes configuration."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<SettingsChangeMode>,
    #[doc = "The user finished onboarding (UX S-01). False until then, so the app opens onboarding."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub onboarding_completed: ::std::option::Option<bool>,
    #[doc = "Anonymous usage telemetry (NFR-16). Opt-in: false until the user turns it on."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub telemetry: ::std::option::Option<bool>,
    #[doc = "Light or dark appearance, or the system's (default)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub theme: ::std::option::Option<SettingsChangeTheme>,
    #[doc = "Which releases to offer: stable, or beta (which also gets stable ones). Stable unless chosen (E10-04)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub update_channel: ::std::option::Option<SettingsChangeUpdateChannel>,
    #[doc = "Check for updates at start-up and daily, and offer to install them (FR-26; E10-04). On unless turned off."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub updates_enabled: ::std::option::Option<bool>,
}
#[doc = "Guided or advanced mode (UX §7). Guided for new installs; switching never changes configuration."]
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
pub enum SettingsChangeMode {
    #[serde(rename = "guided")]
    Guided,
    #[serde(rename = "advanced")]
    Advanced,
}
impl ::std::fmt::Display for SettingsChangeMode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Guided => f.write_str("guided"),
            Self::Advanced => f.write_str("advanced"),
        }
    }
}
impl ::std::str::FromStr for SettingsChangeMode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "guided" => Ok(Self::Guided),
            "advanced" => Ok(Self::Advanced),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SettingsChangeMode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SettingsChangeMode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Light or dark appearance, or the system's (default)."]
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
pub enum SettingsChangeTheme {
    #[serde(rename = "system")]
    System,
    #[serde(rename = "light")]
    Light,
    #[serde(rename = "dark")]
    Dark,
}
impl ::std::fmt::Display for SettingsChangeTheme {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::System => f.write_str("system"),
            Self::Light => f.write_str("light"),
            Self::Dark => f.write_str("dark"),
        }
    }
}
impl ::std::str::FromStr for SettingsChangeTheme {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "system" => Ok(Self::System),
            "light" => Ok(Self::Light),
            "dark" => Ok(Self::Dark),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SettingsChangeTheme {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SettingsChangeTheme {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Which releases to offer: stable, or beta (which also gets stable ones). Stable unless chosen (E10-04)."]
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
pub enum SettingsChangeUpdateChannel {
    #[serde(rename = "stable")]
    Stable,
    #[serde(rename = "beta")]
    Beta,
}
impl ::std::fmt::Display for SettingsChangeUpdateChannel {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Stable => f.write_str("stable"),
            Self::Beta => f.write_str("beta"),
        }
    }
}
impl ::std::str::FromStr for SettingsChangeUpdateChannel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "stable" => Ok(Self::Stable),
            "beta" => Ok(Self::Beta),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SettingsChangeUpdateChannel {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SettingsChangeUpdateChannel {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "settings.get: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct SettingsGetInput {}
#[doc = "settings.get: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SettingsGetResult {
    #[doc = "Only when meta.project_id names a project."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub project: ::std::option::Option<ProjectSettings>,
    pub settings: Settings,
}
#[doc = "Guided or advanced mode (UX §7). Guided for new installs; switching never changes configuration."]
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
pub enum SettingsMode {
    #[serde(rename = "guided")]
    Guided,
    #[serde(rename = "advanced")]
    Advanced,
}
impl ::std::fmt::Display for SettingsMode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Guided => f.write_str("guided"),
            Self::Advanced => f.write_str("advanced"),
        }
    }
}
impl ::std::str::FromStr for SettingsMode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "guided" => Ok(Self::Guided),
            "advanced" => Ok(Self::Advanced),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SettingsMode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SettingsMode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "settings.project.set: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SettingsProjectSetInput {
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub mode: ::std::option::Option<SettingsProjectSetInputMode>,
}
#[doc = "`SettingsProjectSetInputMode`"]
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
pub enum SettingsProjectSetInputMode {
    #[serde(rename = "guided")]
    Guided,
    #[serde(rename = "advanced")]
    Advanced,
}
impl ::std::fmt::Display for SettingsProjectSetInputMode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Guided => f.write_str("guided"),
            Self::Advanced => f.write_str("advanced"),
        }
    }
}
impl ::std::str::FromStr for SettingsProjectSetInputMode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "guided" => Ok(Self::Guided),
            "advanced" => Ok(Self::Advanced),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SettingsProjectSetInputMode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SettingsProjectSetInputMode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "settings.project.set: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SettingsProjectSetResult {
    pub project: ProjectSettings,
}
#[doc = "settings.security.set: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SettingsSecuritySetInput {
    pub device_auth: bool,
}
#[doc = "settings.security.set: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SettingsSecuritySetResult {
    pub settings: Settings,
}
#[doc = "settings.set: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SettingsSetInput {
    pub values: SettingsChange,
}
#[doc = "settings.set: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct SettingsSetResult {
    pub settings: Settings,
}
#[doc = "Light or dark appearance, or the system's (default)."]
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
pub enum SettingsTheme {
    #[serde(rename = "system")]
    System,
    #[serde(rename = "light")]
    Light,
    #[serde(rename = "dark")]
    Dark,
}
impl ::std::fmt::Display for SettingsTheme {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::System => f.write_str("system"),
            Self::Light => f.write_str("light"),
            Self::Dark => f.write_str("dark"),
        }
    }
}
impl ::std::str::FromStr for SettingsTheme {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "system" => Ok(Self::System),
            "light" => Ok(Self::Light),
            "dark" => Ok(Self::Dark),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SettingsTheme {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SettingsTheme {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Which releases to offer: stable, or beta (which also gets stable ones). Stable unless chosen (E10-04)."]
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
pub enum SettingsUpdateChannel {
    #[serde(rename = "stable")]
    Stable,
    #[serde(rename = "beta")]
    Beta,
}
impl ::std::fmt::Display for SettingsUpdateChannel {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Stable => f.write_str("stable"),
            Self::Beta => f.write_str("beta"),
        }
    }
}
impl ::std::str::FromStr for SettingsUpdateChannel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "stable" => Ok(Self::Stable),
            "beta" => Ok(Self::Beta),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for SettingsUpdateChannel {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for SettingsUpdateChannel {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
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
#[doc = "engine, or job/<id>, run/<id>, deployment/<id>, project/<id> (UUIDs)."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct Topic(::std::string::String);
impl ::std::ops::Deref for Topic {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<Topic> for ::std::string::String {
    fn from(value: Topic) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for Topic {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for Topic {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 64usize {
            return Err("longer than 64 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for Topic {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for Topic {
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
#[doc = "trigger.check: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct TriggerCheckInput {}
#[doc = "trigger.check: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerCheckResult {
    pub project_id: ::std::string::String,
    #[doc = "The project's schedules (E23-04): the next moment, the last run started, and the runs missed in all while VELTRIX or the computer was off."]
    pub schedules: ::std::vec::Vec<TriggerCheckResultSchedulesItem>,
    pub triggers: ::std::vec::Vec<TriggerCheckResultTriggersItem>,
}
#[doc = "`TriggerCheckResultSchedulesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerCheckResultSchedulesItem {
    pub catch_up: bool,
    pub cron: ::std::string::String,
    pub key: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub last_run_at: ::std::option::Option<::std::string::String>,
    pub missed: u64,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_run_at: ::std::option::Option<::std::string::String>,
    #[serde(rename = "ref")]
    pub ref_: ::std::string::String,
}
#[doc = "`TriggerCheckResultTriggersItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerCheckResultTriggersItem {
    pub branches: ::std::vec::Vec<::std::string::String>,
    pub failures: u64,
    pub interval_seconds: i64,
    pub key: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub last_checked_at: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub last_error: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_check_at: ::std::option::Option<::std::string::String>,
    pub remote: ::std::string::String,
    pub seen: ::std::vec::Vec<TriggerCheckResultTriggersItemSeenItem>,
}
#[doc = "`TriggerCheckResultTriggersItemSeenItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerCheckResultTriggersItemSeenItem {
    pub branch: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub commit: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub last_run_at: ::std::option::Option<::std::string::String>,
}
#[doc = "trigger.fire: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerFireInput {
    pub event: TriggerFireInputEvent,
    pub repo: TriggerFireInputRepo,
}
#[doc = "`TriggerFireInputEvent`"]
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
pub enum TriggerFireInputEvent {
    #[serde(rename = "post-commit")]
    PostCommit,
    #[serde(rename = "post-merge")]
    PostMerge,
    #[serde(rename = "pre-push")]
    PrePush,
}
impl ::std::fmt::Display for TriggerFireInputEvent {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::PostCommit => f.write_str("post-commit"),
            Self::PostMerge => f.write_str("post-merge"),
            Self::PrePush => f.write_str("pre-push"),
        }
    }
}
impl ::std::str::FromStr for TriggerFireInputEvent {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "post-commit" => Ok(Self::PostCommit),
            "post-merge" => Ok(Self::PostMerge),
            "pre-push" => Ok(Self::PrePush),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for TriggerFireInputEvent {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for TriggerFireInputEvent {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`TriggerFireInputRepo`"]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct TriggerFireInputRepo(::std::string::String);
impl ::std::ops::Deref for TriggerFireInputRepo {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<TriggerFireInputRepo> for ::std::string::String {
    fn from(value: TriggerFireInputRepo) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for TriggerFireInputRepo {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for TriggerFireInputRepo {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 4096usize {
            return Err("longer than 4096 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for TriggerFireInputRepo {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for TriggerFireInputRepo {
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
#[doc = "trigger.fire: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerFireResult {
    pub reason: TriggerFireResultReason,
    #[doc = "The runs started (one per project in the repository whose trigger matched)."]
    pub runs: ::std::vec::Vec<TriggerFireResultRunsItem>,
    pub started: bool,
}
#[doc = "`TriggerFireResultReason`"]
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
pub enum TriggerFireResultReason {
    #[serde(rename = "started")]
    Started,
    #[serde(rename = "skipped")]
    Skipped,
    #[serde(rename = "not_a_project")]
    NotAProject,
    #[serde(rename = "no_matching_trigger")]
    NoMatchingTrigger,
    #[serde(rename = "generated_commit")]
    GeneratedCommit,
    #[serde(rename = "detached_head")]
    DetachedHead,
    #[serde(rename = "invalid_config")]
    InvalidConfig,
}
impl ::std::fmt::Display for TriggerFireResultReason {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Started => f.write_str("started"),
            Self::Skipped => f.write_str("skipped"),
            Self::NotAProject => f.write_str("not_a_project"),
            Self::NoMatchingTrigger => f.write_str("no_matching_trigger"),
            Self::GeneratedCommit => f.write_str("generated_commit"),
            Self::DetachedHead => f.write_str("detached_head"),
            Self::InvalidConfig => f.write_str("invalid_config"),
        }
    }
}
impl ::std::str::FromStr for TriggerFireResultReason {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "started" => Ok(Self::Started),
            "skipped" => Ok(Self::Skipped),
            "not_a_project" => Ok(Self::NotAProject),
            "no_matching_trigger" => Ok(Self::NoMatchingTrigger),
            "generated_commit" => Ok(Self::GeneratedCommit),
            "detached_head" => Ok(Self::DetachedHead),
            "invalid_config" => Ok(Self::InvalidConfig),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for TriggerFireResultReason {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for TriggerFireResultReason {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`TriggerFireResultRunsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerFireResultRunsItem {
    pub number: i64,
    pub project_id: ::std::string::String,
    pub run_id: ::std::string::String,
}
#[doc = "trigger.status: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct TriggerStatusInput {}
#[doc = "trigger.status: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerStatusResult {
    pub project_id: ::std::string::String,
    #[doc = "The project's schedules (E23-04): the next moment, the last run started, and the runs missed in all while VELTRIX or the computer was off."]
    pub schedules: ::std::vec::Vec<TriggerStatusResultSchedulesItem>,
    pub triggers: ::std::vec::Vec<TriggerStatusResultTriggersItem>,
}
#[doc = "`TriggerStatusResultSchedulesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerStatusResultSchedulesItem {
    pub catch_up: bool,
    pub cron: ::std::string::String,
    pub key: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub last_run_at: ::std::option::Option<::std::string::String>,
    pub missed: u64,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_run_at: ::std::option::Option<::std::string::String>,
    #[serde(rename = "ref")]
    pub ref_: ::std::string::String,
}
#[doc = "`TriggerStatusResultTriggersItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerStatusResultTriggersItem {
    pub branches: ::std::vec::Vec<::std::string::String>,
    pub failures: u64,
    pub interval_seconds: i64,
    pub key: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub last_checked_at: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub last_error: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub next_check_at: ::std::option::Option<::std::string::String>,
    pub remote: ::std::string::String,
    pub seen: ::std::vec::Vec<TriggerStatusResultTriggersItemSeenItem>,
}
#[doc = "`TriggerStatusResultTriggersItemSeenItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TriggerStatusResultTriggersItemSeenItem {
    pub branch: ::std::string::String,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub commit: ::std::option::Option<::std::string::String>,
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub last_run_at: ::std::option::Option<::std::string::String>,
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
#[doc = "A workspace (FR-01; E11-01): a named group of projects."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    #[doc = "Its projects that aren't archived."]
    pub active_projects: u64,
    #[doc = "When it was archived; null while active."]
    #[serde(deserialize_with = "::std::option::Option::deserialize")]
    pub archived_at: ::std::option::Option<Timestamp>,
    pub created_at: Timestamp,
    pub name: ::std::string::String,
    pub workspace_id: Uuid,
}
#[doc = "workspace.archive: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceArchiveInput {
    pub workspace_id: Uuid,
}
#[doc = "workspace.archive: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceArchiveResult {
    pub workspace: Workspace,
}
#[doc = "workspace.create: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceCreateInput {
    #[doc = "Shown as written, without leading or trailing spaces; unique among active workspaces, ignoring case."]
    pub name: WorkspaceCreateInputName,
}
#[doc = "Shown as written, without leading or trailing spaces; unique among active workspaces, ignoring case."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct WorkspaceCreateInputName(::std::string::String);
impl ::std::ops::Deref for WorkspaceCreateInputName {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<WorkspaceCreateInputName> for ::std::string::String {
    fn from(value: WorkspaceCreateInputName) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for WorkspaceCreateInputName {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for WorkspaceCreateInputName {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 100usize {
            return Err("longer than 100 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for WorkspaceCreateInputName {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for WorkspaceCreateInputName {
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
#[doc = "workspace.create: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceCreateResult {
    pub workspace: Workspace,
}
#[doc = "workspace.list: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceListInput {
    #[serde(default)]
    pub include_archived: bool,
}
#[doc = "workspace.list: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceListResult {
    pub workspaces: ::std::vec::Vec<Workspace>,
}
#[doc = "workspace.rename: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceRenameInput {
    #[doc = "Shown as written, without leading or trailing spaces; unique among active workspaces, ignoring case."]
    pub name: WorkspaceRenameInputName,
    pub workspace_id: Uuid,
}
#[doc = "Shown as written, without leading or trailing spaces; unique among active workspaces, ignoring case."]
#[derive(:: serde :: Serialize, Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[serde(transparent)]
pub struct WorkspaceRenameInputName(::std::string::String);
impl ::std::ops::Deref for WorkspaceRenameInputName {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<WorkspaceRenameInputName> for ::std::string::String {
    fn from(value: WorkspaceRenameInputName) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for WorkspaceRenameInputName {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value)
    }
}
impl ::std::convert::TryFrom<&str> for WorkspaceRenameInputName {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        if value.chars().count() > 100usize {
            return Err("longer than 100 characters".into());
        }
        if value.chars().count() < 1usize {
            return Err("shorter than 1 characters".into());
        }
        Ok(Self(value.to_string()))
    }
}
impl ::std::convert::TryFrom<::std::string::String> for WorkspaceRenameInputName {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        ::std::convert::TryFrom::try_from(value.as_str())
    }
}
impl<'de> ::serde::Deserialize<'de> for WorkspaceRenameInputName {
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
#[doc = "workspace.rename: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceRenameResult {
    pub workspace: Workspace,
}
#[doc = "workspace.restore: input."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceRestoreInput {
    pub workspace_id: Uuid,
}
#[doc = "workspace.restore: result."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceRestoreResult {
    pub workspace: Workspace,
}
#[doc = " Generation of default values for serde."]
pub mod defaults {
    pub(super) fn default_bool<const V: bool>() -> bool {
        V
    }
    pub(super) fn default_nzu64<T, const V: u64>() -> T
    where
        T: ::std::convert::TryFrom<::std::num::NonZeroU64>,
        <T as ::std::convert::TryFrom<::std::num::NonZeroU64>>::Error: ::std::fmt::Debug,
    {
        T::try_from(::std::num::NonZeroU64::try_from(V).unwrap()).unwrap()
    }
    pub(super) fn audit_list_input_order() -> super::AuditListInputOrder {
        super::AuditListInputOrder::Asc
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
