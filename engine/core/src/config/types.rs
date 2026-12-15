#![allow(clippy::redundant_closure_call)]
#![allow(clippy::needless_lifetimes)]
#![allow(clippy::match_single_binding)]
#![allow(clippy::clone_on_copy)]

#[doc = "A command as an argument list. Not run through a shell."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct CommonArgv(pub ::std::vec::Vec<::std::string::String>);
impl ::std::ops::Deref for CommonArgv {
    type Target = ::std::vec::Vec<::std::string::String>;
    fn deref(&self) -> &::std::vec::Vec<::std::string::String> {
        &self.0
    }
}
impl ::std::convert::From<CommonArgv> for ::std::vec::Vec<::std::string::String> {
    fn from(value: CommonArgv) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::vec::Vec<::std::string::String>> for CommonArgv {
    fn from(value: ::std::vec::Vec<::std::string::String>) -> Self {
        Self(value)
    }
}
#[doc = "`CommonDescription`"]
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
pub struct CommonDescription(pub ::std::string::String);
impl ::std::ops::Deref for CommonDescription {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonDescription> for ::std::string::String {
    fn from(value: CommonDescription) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonDescription {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonDescription {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonDescription {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "Duration such as 30s, 5m, 1h or 1h30m."]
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
pub struct CommonDuration(pub ::std::string::String);
impl ::std::ops::Deref for CommonDuration {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonDuration> for ::std::string::String {
    fn from(value: CommonDuration) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonDuration {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonDuration {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonDuration {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "Environment variable or secret name."]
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
pub struct CommonEnvVarName(pub ::std::string::String);
impl ::std::ops::Deref for CommonEnvVarName {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonEnvVarName> for ::std::string::String {
    fn from(value: CommonEnvVarName) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonEnvVarName {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonEnvVarName {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonEnvVarName {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "An exact version known to the catalogue, e.g. 8.4, 22, 8.4.2."]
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
pub struct CommonExactVersion(pub ::std::string::String);
impl ::std::ops::Deref for CommonExactVersion {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonExactVersion> for ::std::string::String {
    fn from(value: CommonExactVersion) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonExactVersion {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonExactVersion {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonExactVersion {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "Glob such as src/** or *.php, relative to the project root."]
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
pub struct CommonGlobPattern(pub ::std::string::String);
impl ::std::ops::Deref for CommonGlobPattern {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonGlobPattern> for ::std::string::String {
    fn from(value: CommonGlobPattern) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonGlobPattern {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonGlobPattern {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonGlobPattern {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "HTTP health check for a web process."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct CommonHealthCheck {
    #[serde(default = "defaults::common_health_check_expected_status")]
    pub expected_status: ::std::vec::Vec<i64>,
    #[serde(default = "defaults::common_health_check_interval")]
    pub interval: CommonDuration,
    #[serde(default = "defaults::common_health_check_path")]
    pub path: ::std::string::String,
    #[serde(default = "defaults::default_u64::<i64, 12>")]
    pub retries: i64,
    #[serde(default = "defaults::common_health_check_start_period")]
    pub start_period: CommonDuration,
    #[serde(default = "defaults::common_health_check_timeout")]
    pub timeout: CommonDuration,
}
impl ::std::default::Default for CommonHealthCheck {
    fn default() -> Self {
        Self {
            expected_status: defaults::common_health_check_expected_status(),
            interval: defaults::common_health_check_interval(),
            path: defaults::common_health_check_path(),
            retries: defaults::default_u64::<i64, 12>(),
            start_period: defaults::common_health_check_start_period(),
            timeout: defaults::common_health_check_timeout(),
        }
    }
}
#[doc = "Lower-case identifier: stage IDs, process names, service names, environment names, target names."]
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
pub struct CommonIdentifier(pub ::std::string::String);
impl ::std::ops::Deref for CommonIdentifier {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonIdentifier> for ::std::string::String {
    fn from(value: CommonIdentifier) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonIdentifier {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonIdentifier {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonIdentifier {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "A catalogue image (catalogue:<id>), or an image reference. Production releases require catalogue images or digest-pinned references (semantic rule P020)."]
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
pub struct CommonImageRef(pub ::std::string::String);
impl ::std::ops::Deref for CommonImageRef {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonImageRef> for ::std::string::String {
    fn from(value: CommonImageRef) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonImageRef {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonImageRef {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonImageRef {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "Path relative to the project root, using forward slashes. Must not escape the project (semantic rule G001)."]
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
pub struct CommonRelativePath(pub ::std::string::String);
impl ::std::ops::Deref for CommonRelativePath {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonRelativePath> for ::std::string::String {
    fn from(value: CommonRelativePath) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonRelativePath {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonRelativePath {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonRelativePath {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "Optional link to the published schema, for editor autocompletion. Ignored by the engine."]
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
pub struct CommonSchemaRef(pub ::std::string::String);
impl ::std::ops::Deref for CommonSchemaRef {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonSchemaRef> for ::std::string::String {
    fn from(value: CommonSchemaRef) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonSchemaRef {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonSchemaRef {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonSchemaRef {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "Version of the schema this file follows. Integer, increases by one for every schema change (see the schemas specification §4)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct CommonSchemaVersion(pub i64);
impl ::std::ops::Deref for CommonSchemaVersion {
    type Target = i64;
    fn deref(&self) -> &i64 {
        &self.0
    }
}
impl ::std::convert::From<CommonSchemaVersion> for i64 {
    fn from(value: CommonSchemaVersion) -> Self {
        value.0
    }
}
impl ::std::convert::From<i64> for CommonSchemaVersion {
    fn from(value: i64) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonSchemaVersion {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonSchemaVersion {
    type Err = <i64 as ::std::str::FromStr>::Err;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.parse()?))
    }
}
#[doc = "A command run with /bin/sh -ec inside the job container."]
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
pub struct CommonShellCommand(pub ::std::string::String);
impl ::std::ops::Deref for CommonShellCommand {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonShellCommand> for ::std::string::String {
    fn from(value: CommonShellCommand) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonShellCommand {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonShellCommand {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonShellCommand {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "A version constraint in the ecosystem's own syntax (Composer or npm semver), e.g. ^8.3, >=20 <23, 8.4.*"]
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
pub struct CommonVersionConstraint(pub ::std::string::String);
impl ::std::ops::Deref for CommonVersionConstraint {
    type Target = ::std::string::String;
    fn deref(&self) -> &::std::string::String {
        &self.0
    }
}
impl ::std::convert::From<CommonVersionConstraint> for ::std::string::String {
    fn from(value: CommonVersionConstraint) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::string::String> for CommonVersionConstraint {
    fn from(value: ::std::string::String) -> Self {
        Self(value)
    }
}
impl ::std::fmt::Display for CommonVersionConstraint {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        self.0.fmt(f)
    }
}
impl ::std::str::FromStr for CommonVersionConstraint {
    type Err = ::std::convert::Infallible;
    fn from_str(value: &str) -> ::std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_string()))
    }
}
#[doc = "Runtimes, extensions and backing services the app needs, resolved against a catalogue version (PRD §13.4)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Dependencies {
    #[doc = "The catalogue bundle these selections were resolved against, e.g. 2026.11.1."]
    pub catalogue_version: ::std::string::String,
    #[doc = "PHP extensions required beyond the catalogue image's defaults, e.g. from composer.json ext-* requirements."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub php_extensions: ::std::vec::Vec<::std::string::String>,
    pub runtimes: DependenciesRuntimes,
    #[serde(
        rename = "$schema",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub schema: ::std::option::Option<CommonSchemaRef>,
    pub schema_version: DependenciesSchemaVersion,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub services: ::std::vec::Vec<DependenciesService>,
}
#[doc = "`DependenciesRuntime`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesRuntime {
    #[doc = "What the app declares (composer.json require.php, package.json engines.node, .nvmrc)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub constraint: ::std::option::Option<CommonVersionConstraint>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub constraint_source: ::std::option::Option<CommonRelativePath>,
    #[doc = "The version VELTRIX builds and deploys with. Must satisfy the constraint (semantic rule D001)."]
    pub selected: CommonExactVersion,
    #[doc = "patch: follow patch releases from catalogue updates automatically; minor: also offer minor updates; manual: never change without the user."]
    #[serde(default = "defaults::dependencies_runtime_update_policy")]
    pub update_policy: DependenciesRuntimeUpdatePolicy,
}
#[doc = "patch: follow patch releases from catalogue updates automatically; minor: also offer minor updates; manual: never change without the user."]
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
pub enum DependenciesRuntimeUpdatePolicy {
    #[serde(rename = "patch")]
    Patch,
    #[serde(rename = "minor")]
    Minor,
    #[serde(rename = "manual")]
    Manual,
}
impl ::std::fmt::Display for DependenciesRuntimeUpdatePolicy {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Patch => f.write_str("patch"),
            Self::Minor => f.write_str("minor"),
            Self::Manual => f.write_str("manual"),
        }
    }
}
impl ::std::str::FromStr for DependenciesRuntimeUpdatePolicy {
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
impl ::std::convert::TryFrom<&str> for DependenciesRuntimeUpdatePolicy {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesRuntimeUpdatePolicy {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for DependenciesRuntimeUpdatePolicy {
    fn default() -> Self {
        DependenciesRuntimeUpdatePolicy::Patch
    }
}
#[doc = "`DependenciesRuntimes`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct DependenciesRuntimes {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub node: ::std::option::Option<DependenciesRuntime>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub php: ::std::option::Option<DependenciesRuntime>,
}
#[doc = "`DependenciesSchemaVersion`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct DependenciesSchemaVersion(i64);
impl ::std::ops::Deref for DependenciesSchemaVersion {
    type Target = i64;
    fn deref(&self) -> &i64 {
        &self.0
    }
}
impl ::std::convert::From<DependenciesSchemaVersion> for i64 {
    fn from(value: DependenciesSchemaVersion) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for DependenciesSchemaVersion {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<i64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<i64> for DependenciesSchemaVersion {
    type Error = self::error::ConversionError;
    fn try_from(value: i64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_i64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for DependenciesSchemaVersion {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<i64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "`DependenciesService`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct DependenciesService {
    pub engine: DependenciesServiceEngine,
    #[doc = "true: VELTRIX runs it as a container next to the app. false: an existing service the user registers per environment (connection details are environment secrets)."]
    #[serde(default = "defaults::default_bool::<true>")]
    pub managed: bool,
    #[doc = "Service name, also its host name inside the app network (e.g. mysql, redis)."]
    pub name: CommonIdentifier,
    pub role: DependenciesServiceRole,
    #[serde(default = "defaults::dependencies_service_update_policy")]
    pub update_policy: DependenciesServiceUpdatePolicy,
    pub version: CommonExactVersion,
}
#[doc = "`DependenciesServiceEngine`"]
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
pub enum DependenciesServiceEngine {
    #[serde(rename = "mysql")]
    Mysql,
    #[serde(rename = "mariadb")]
    Mariadb,
    #[serde(rename = "postgresql")]
    Postgresql,
    #[serde(rename = "redis")]
    Redis,
    #[serde(rename = "sqlite")]
    Sqlite,
}
impl ::std::fmt::Display for DependenciesServiceEngine {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Mysql => f.write_str("mysql"),
            Self::Mariadb => f.write_str("mariadb"),
            Self::Postgresql => f.write_str("postgresql"),
            Self::Redis => f.write_str("redis"),
            Self::Sqlite => f.write_str("sqlite"),
        }
    }
}
impl ::std::str::FromStr for DependenciesServiceEngine {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "mysql" => Ok(Self::Mysql),
            "mariadb" => Ok(Self::Mariadb),
            "postgresql" => Ok(Self::Postgresql),
            "redis" => Ok(Self::Redis),
            "sqlite" => Ok(Self::Sqlite),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesServiceEngine {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesServiceEngine {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DependenciesServiceRole`"]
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
pub enum DependenciesServiceRole {
    #[serde(rename = "primary_database")]
    PrimaryDatabase,
    #[serde(rename = "database")]
    Database,
    #[serde(rename = "cache")]
    Cache,
    #[serde(rename = "queue")]
    Queue,
    #[serde(rename = "session")]
    Session,
}
impl ::std::fmt::Display for DependenciesServiceRole {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::PrimaryDatabase => f.write_str("primary_database"),
            Self::Database => f.write_str("database"),
            Self::Cache => f.write_str("cache"),
            Self::Queue => f.write_str("queue"),
            Self::Session => f.write_str("session"),
        }
    }
}
impl ::std::str::FromStr for DependenciesServiceRole {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "primary_database" => Ok(Self::PrimaryDatabase),
            "database" => Ok(Self::Database),
            "cache" => Ok(Self::Cache),
            "queue" => Ok(Self::Queue),
            "session" => Ok(Self::Session),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesServiceRole {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesServiceRole {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`DependenciesServiceUpdatePolicy`"]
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
pub enum DependenciesServiceUpdatePolicy {
    #[serde(rename = "patch")]
    Patch,
    #[serde(rename = "manual")]
    Manual,
}
impl ::std::fmt::Display for DependenciesServiceUpdatePolicy {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Patch => f.write_str("patch"),
            Self::Manual => f.write_str("manual"),
        }
    }
}
impl ::std::str::FromStr for DependenciesServiceUpdatePolicy {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "patch" => Ok(Self::Patch),
            "manual" => Ok(Self::Manual),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for DependenciesServiceUpdatePolicy {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for DependenciesServiceUpdatePolicy {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for DependenciesServiceUpdatePolicy {
    fn default() -> Self {
        DependenciesServiceUpdatePolicy::Manual
    }
}
#[doc = "One deployment environment (FR-07, FR-16, FR-20, FR-21). Non-secret values, secret NAMES and a deploy-target NAME only. Never server addresses, credentials or secret values (PRD §13.8 rule 5)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub deploy: EnvironmentDeploy,
    #[doc = "Public domain names of the app in this environment. Allowed: these describe the app, not a server."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub domains: ::std::vec::Vec<EnvironmentDomain>,
    #[doc = "Sets the default policies (schemas specification §6.4)."]
    pub kind: EnvironmentKind,
    #[doc = "Must equal the file name without .json (semantic rule E001)."]
    pub name: CommonIdentifier,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub policies: ::std::option::Option<EnvironmentPolicies>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub processes: ::std::option::Option<EnvironmentProcesses>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub proxy: ::std::option::Option<EnvironmentProxy>,
    #[serde(
        rename = "$schema",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub schema: ::std::option::Option<CommonSchemaRef>,
    pub schema_version: EnvironmentSchemaVersion,
    #[doc = "Names of secrets whose values live in the vault for this environment."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub secrets: ::std::vec::Vec<EnvironmentSecretDeclaration>,
    #[doc = "Per-environment settings for services in dependencies.json."]
    #[serde(default, skip_serializing_if = "::std::collections::HashMap::is_empty")]
    pub services: ::std::collections::HashMap<::std::string::String, EnvironmentServicesValue>,
    #[doc = "Name of a registered server in the engine database, or \"local\" for this computer. Resolved per machine; never an address."]
    pub target: CommonIdentifier,
    #[doc = "Non-secret environment variables. A name must not also appear in secrets (semantic rule E003)."]
    #[serde(default, skip_serializing_if = "::std::collections::HashMap::is_empty")]
    pub variables: ::std::collections::HashMap<::std::string::String, EnvironmentVariablesValue>,
}
#[doc = "`EnvironmentBackupPolicy`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentBackupPolicy {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub before_migrations: ::std::option::Option<bool>,
    #[serde(default = "defaults::default_u64::<i64, 7>")]
    pub keep: i64,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub offsite: ::std::option::Option<EnvironmentBackupPolicyOffsite>,
    #[serde(default = "defaults::environment_backup_policy_verify")]
    pub verify: EnvironmentBackupPolicyVerify,
}
impl ::std::default::Default for EnvironmentBackupPolicy {
    fn default() -> Self {
        Self {
            before_migrations: Default::default(),
            keep: defaults::default_u64::<i64, 7>(),
            offsite: Default::default(),
            verify: defaults::environment_backup_policy_verify(),
        }
    }
}
#[doc = "Optional copy to S3-compatible storage. Credentials are secrets referenced by name."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentBackupPolicyOffsite {
    pub bucket: ::std::string::String,
    pub credentials_secret: CommonEnvVarName,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub endpoint_secret: ::std::option::Option<CommonEnvVarName>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub prefix: ::std::option::Option<::std::string::String>,
}
#[doc = "`EnvironmentBackupPolicyVerify`"]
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
pub enum EnvironmentBackupPolicyVerify {
    #[serde(rename = "basic")]
    Basic,
    #[serde(rename = "test_restore")]
    TestRestore,
}
impl ::std::fmt::Display for EnvironmentBackupPolicyVerify {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Basic => f.write_str("basic"),
            Self::TestRestore => f.write_str("test_restore"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentBackupPolicyVerify {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "basic" => Ok(Self::Basic),
            "test_restore" => Ok(Self::TestRestore),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentBackupPolicyVerify {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentBackupPolicyVerify {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for EnvironmentBackupPolicyVerify {
    fn default() -> Self {
        EnvironmentBackupPolicyVerify::Basic
    }
}
#[doc = "What a readiness result does to the deployment."]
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
pub enum EnvironmentCheckPolicy {
    #[serde(rename = "block")]
    Block,
    #[serde(rename = "warn")]
    Warn,
    #[serde(rename = "ignore")]
    Ignore,
}
impl ::std::fmt::Display for EnvironmentCheckPolicy {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Block => f.write_str("block"),
            Self::Warn => f.write_str("warn"),
            Self::Ignore => f.write_str("ignore"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentCheckPolicy {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "block" => Ok(Self::Block),
            "warn" => Ok(Self::Warn),
            "ignore" => Ok(Self::Ignore),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentCheckPolicy {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentCheckPolicy {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`EnvironmentDeploy`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentDeploy {
    #[doc = "Absolute path on the server. Default /srv/veltrix/<slug>/<environment> (compose, static) or /var/www/<slug> (release_directory)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub app_root: ::std::option::Option<::std::string::String>,
    #[serde(default = "defaults::default_u64::<i64, 5>")]
    pub keep_releases: i64,
    #[doc = "compose: Docker Compose by digest (primary). release_directory: Laravel without containers. static: archive served by Caddy."]
    pub method: EnvironmentDeployMethod,
    #[doc = "Only releases already deployed successfully to this environment may be deployed here, by the same digest (ADR-019)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub promote_from: ::std::option::Option<CommonIdentifier>,
}
#[doc = "compose: Docker Compose by digest (primary). release_directory: Laravel without containers. static: archive served by Caddy."]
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
pub enum EnvironmentDeployMethod {
    #[serde(rename = "compose")]
    Compose,
    #[serde(rename = "release_directory")]
    ReleaseDirectory,
    #[serde(rename = "static")]
    Static,
}
impl ::std::fmt::Display for EnvironmentDeployMethod {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Compose => f.write_str("compose"),
            Self::ReleaseDirectory => f.write_str("release_directory"),
            Self::Static => f.write_str("static"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentDeployMethod {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "compose" => Ok(Self::Compose),
            "release_directory" => Ok(Self::ReleaseDirectory),
            "static" => Ok(Self::Static),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentDeployMethod {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentDeployMethod {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`EnvironmentDomain`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentDomain {
    pub host: ::std::string::String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default = "defaults::default_bool::<true>")]
    pub redirect_to_primary: bool,
}
#[doc = "Sets the default policies (schemas specification §6.4)."]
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
pub enum EnvironmentKind {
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
impl ::std::fmt::Display for EnvironmentKind {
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
impl ::std::str::FromStr for EnvironmentKind {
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
impl ::std::convert::TryFrom<&str> for EnvironmentKind {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentKind {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Readiness and approval policies (FR-16). Omitted values take the defaults for the environment kind."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentPolicies {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub approval_expires: ::std::option::Option<CommonDuration>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub audit_not_run: ::std::option::Option<EnvironmentCheckPolicy>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub destructive_migrations: ::std::option::Option<EnvironmentPoliciesDestructiveMigrations>,
    #[doc = "What to do when activation needs a short restart (no zero-downtime switch)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub downtime_restart: ::std::option::Option<EnvironmentPoliciesDowntimeRestart>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub key_drift: ::std::option::Option<EnvironmentCheckPolicy>,
    #[doc = "Compare variable and secret NAMES with this environment and apply key_drift (Scenario K)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub key_drift_against: ::std::option::Option<CommonIdentifier>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub missing_secrets: ::std::option::Option<EnvironmentCheckPolicy>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub require_approval: ::std::option::Option<bool>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub tests_failed: ::std::option::Option<EnvironmentCheckPolicy>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub tests_not_run: ::std::option::Option<EnvironmentCheckPolicy>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub unknown_risk_migrations: ::std::option::Option<EnvironmentPoliciesUnknownRiskMigrations>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub unpinned_images: ::std::option::Option<EnvironmentCheckPolicy>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub vulnerabilities: ::std::option::Option<EnvironmentPoliciesVulnerabilities>,
}
#[doc = "`EnvironmentPoliciesDestructiveMigrations`"]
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
pub enum EnvironmentPoliciesDestructiveMigrations {
    #[serde(rename = "block")]
    Block,
    #[serde(rename = "require_approval_and_backup")]
    RequireApprovalAndBackup,
    #[serde(rename = "warn")]
    Warn,
}
impl ::std::fmt::Display for EnvironmentPoliciesDestructiveMigrations {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Block => f.write_str("block"),
            Self::RequireApprovalAndBackup => f.write_str("require_approval_and_backup"),
            Self::Warn => f.write_str("warn"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentPoliciesDestructiveMigrations {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "block" => Ok(Self::Block),
            "require_approval_and_backup" => Ok(Self::RequireApprovalAndBackup),
            "warn" => Ok(Self::Warn),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentPoliciesDestructiveMigrations {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentPoliciesDestructiveMigrations {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "What to do when activation needs a short restart (no zero-downtime switch)."]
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
pub enum EnvironmentPoliciesDowntimeRestart {
    #[serde(rename = "require_approval")]
    RequireApproval,
    #[serde(rename = "warn")]
    Warn,
    #[serde(rename = "ignore")]
    Ignore,
}
impl ::std::fmt::Display for EnvironmentPoliciesDowntimeRestart {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::RequireApproval => f.write_str("require_approval"),
            Self::Warn => f.write_str("warn"),
            Self::Ignore => f.write_str("ignore"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentPoliciesDowntimeRestart {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "require_approval" => Ok(Self::RequireApproval),
            "warn" => Ok(Self::Warn),
            "ignore" => Ok(Self::Ignore),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentPoliciesDowntimeRestart {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentPoliciesDowntimeRestart {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`EnvironmentPoliciesUnknownRiskMigrations`"]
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
pub enum EnvironmentPoliciesUnknownRiskMigrations {
    #[serde(rename = "require_approval")]
    RequireApproval,
    #[serde(rename = "warn")]
    Warn,
}
impl ::std::fmt::Display for EnvironmentPoliciesUnknownRiskMigrations {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::RequireApproval => f.write_str("require_approval"),
            Self::Warn => f.write_str("warn"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentPoliciesUnknownRiskMigrations {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "require_approval" => Ok(Self::RequireApproval),
            "warn" => Ok(Self::Warn),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentPoliciesUnknownRiskMigrations {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentPoliciesUnknownRiskMigrations {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`EnvironmentPoliciesVulnerabilities`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentPoliciesVulnerabilities {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub block_at: ::std::option::Option<EnvironmentPoliciesVulnerabilitiesBlockAt>,
}
#[doc = "`EnvironmentPoliciesVulnerabilitiesBlockAt`"]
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
pub enum EnvironmentPoliciesVulnerabilitiesBlockAt {
    #[serde(rename = "critical")]
    Critical,
    #[serde(rename = "high")]
    High,
    #[serde(rename = "moderate")]
    Moderate,
    #[serde(rename = "low")]
    Low,
    #[serde(rename = "never")]
    Never,
}
impl ::std::fmt::Display for EnvironmentPoliciesVulnerabilitiesBlockAt {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Critical => f.write_str("critical"),
            Self::High => f.write_str("high"),
            Self::Moderate => f.write_str("moderate"),
            Self::Low => f.write_str("low"),
            Self::Never => f.write_str("never"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentPoliciesVulnerabilitiesBlockAt {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "critical" => Ok(Self::Critical),
            "high" => Ok(Self::High),
            "moderate" => Ok(Self::Moderate),
            "low" => Ok(Self::Low),
            "never" => Ok(Self::Never),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentPoliciesVulnerabilitiesBlockAt {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentPoliciesVulnerabilitiesBlockAt {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Per-environment overrides of project.json processes."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentProcesses {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub health_check: ::std::option::Option<CommonHealthCheck>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub resources: ::std::option::Option<EnvironmentProcessesResources>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub scheduler: ::std::option::Option<EnvironmentProcessesScheduler>,
    #[serde(default, skip_serializing_if = "::std::collections::HashMap::is_empty")]
    pub workers:
        ::std::collections::HashMap<::std::string::String, EnvironmentProcessesWorkersValue>,
}
#[doc = "`EnvironmentProcessesResources`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentProcessesResources {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub cpus: ::std::option::Option<f64>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub memory_mb: ::std::option::Option<i64>,
}
#[doc = "`EnvironmentProcessesScheduler`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentProcessesScheduler {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
}
#[doc = "`EnvironmentProcessesWorkersValue`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentProcessesWorkersValue {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub count: ::std::option::Option<i64>,
}
#[doc = "`EnvironmentProxy`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentProxy {
    #[doc = "Secret name holding the ACME account e-mail address, if one is used."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub acme_email_secret: ::std::option::Option<CommonEnvVarName>,
    #[serde(default = "defaults::environment_proxy_engine")]
    pub engine: EnvironmentProxyEngine,
    #[doc = "acme_http01 (MVP). acme_dns01 is R2. none for local or internal environments only (semantic rule E010)."]
    #[serde(default = "defaults::environment_proxy_tls")]
    pub tls: EnvironmentProxyTls,
}
impl ::std::default::Default for EnvironmentProxy {
    fn default() -> Self {
        Self {
            acme_email_secret: Default::default(),
            engine: defaults::environment_proxy_engine(),
            tls: defaults::environment_proxy_tls(),
        }
    }
}
#[doc = "`EnvironmentProxyEngine`"]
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
pub enum EnvironmentProxyEngine {
    #[serde(rename = "caddy")]
    Caddy,
    #[serde(rename = "nginx")]
    Nginx,
}
impl ::std::fmt::Display for EnvironmentProxyEngine {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Caddy => f.write_str("caddy"),
            Self::Nginx => f.write_str("nginx"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentProxyEngine {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "caddy" => Ok(Self::Caddy),
            "nginx" => Ok(Self::Nginx),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentProxyEngine {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentProxyEngine {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for EnvironmentProxyEngine {
    fn default() -> Self {
        EnvironmentProxyEngine::Caddy
    }
}
#[doc = "acme_http01 (MVP). acme_dns01 is R2. none for local or internal environments only (semantic rule E010)."]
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
pub enum EnvironmentProxyTls {
    #[serde(rename = "acme_http01")]
    AcmeHttp01,
    #[serde(rename = "none")]
    None,
}
impl ::std::fmt::Display for EnvironmentProxyTls {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::AcmeHttp01 => f.write_str("acme_http01"),
            Self::None => f.write_str("none"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentProxyTls {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "acme_http01" => Ok(Self::AcmeHttp01),
            "none" => Ok(Self::None),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentProxyTls {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentProxyTls {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for EnvironmentProxyTls {
    fn default() -> Self {
        EnvironmentProxyTls::AcmeHttp01
    }
}
#[doc = "`EnvironmentSchemaVersion`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct EnvironmentSchemaVersion(i64);
impl ::std::ops::Deref for EnvironmentSchemaVersion {
    type Target = i64;
    fn deref(&self) -> &i64 {
        &self.0
    }
}
impl ::std::convert::From<EnvironmentSchemaVersion> for i64 {
    fn from(value: EnvironmentSchemaVersion) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for EnvironmentSchemaVersion {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<i64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<i64> for EnvironmentSchemaVersion {
    type Error = self::error::ConversionError;
    fn try_from(value: i64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_i64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for EnvironmentSchemaVersion {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<i64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "`EnvironmentSecretDeclaration`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentSecretDeclaration {
    #[doc = "env: environment variable in the app's .env. file: a file mounted at /run/secrets/<NAME>."]
    #[serde(rename = "as", default = "defaults::environment_secret_declaration_as")]
    pub as_: EnvironmentSecretDeclarationAs,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    pub name: CommonEnvVarName,
    #[doc = "A required secret without a value in the vault fails readiness."]
    #[serde(default = "defaults::default_bool::<true>")]
    pub required: bool,
}
#[doc = "env: environment variable in the app's .env. file: a file mounted at /run/secrets/<NAME>."]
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
pub enum EnvironmentSecretDeclarationAs {
    #[serde(rename = "env")]
    Env,
    #[serde(rename = "file")]
    File,
}
impl ::std::fmt::Display for EnvironmentSecretDeclarationAs {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Env => f.write_str("env"),
            Self::File => f.write_str("file"),
        }
    }
}
impl ::std::str::FromStr for EnvironmentSecretDeclarationAs {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "env" => Ok(Self::Env),
            "file" => Ok(Self::File),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for EnvironmentSecretDeclarationAs {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for EnvironmentSecretDeclarationAs {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for EnvironmentSecretDeclarationAs {
    fn default() -> Self {
        EnvironmentSecretDeclarationAs::Env
    }
}
#[doc = "`EnvironmentServicesValue`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentServicesValue {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub backup: ::std::option::Option<EnvironmentBackupPolicy>,
    #[doc = "For unmanaged services: name of the secret holding the connection URL."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub connection_secret: ::std::option::Option<CommonEnvVarName>,
}
#[doc = "`EnvironmentVariablesValue`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged)]
pub enum EnvironmentVariablesValue {
    Boolean(bool),
    Number(f64),
    String(::std::string::String),
}
impl ::std::fmt::Display for EnvironmentVariablesValue {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::Boolean(x) => x.fmt(f),
            Self::Number(x) => x.fmt(f),
            Self::String(x) => x.fmt(f),
        }
    }
}
impl ::std::convert::From<bool> for EnvironmentVariablesValue {
    fn from(value: bool) -> Self {
        Self::Boolean(value)
    }
}
impl ::std::convert::From<f64> for EnvironmentVariablesValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}
#[doc = "Pipeline definition (PRD §15). Read from the commit being built. Stages form a DAG through depends_on. Unknown fields are rejected."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Pipeline {
    #[doc = "What happens when a run is triggered while another run of this pipeline is active."]
    #[serde(default = "defaults::pipeline_concurrency")]
    pub concurrency: PipelineConcurrency,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub defaults: ::std::option::Option<PipelineDefaults>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    pub name: ::std::string::String,
    #[serde(
        rename = "$schema",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub schema: ::std::option::Option<CommonSchemaRef>,
    pub schema_version: PipelineSchemaVersion,
    #[doc = "Pipeline-scoped secrets (vault scope: project pipeline, not an environment). Stages may only use secrets declared here (semantic rule P010)."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub secrets: ::std::vec::Vec<PipelineSecretsItem>,
    pub stages: ::std::vec::Vec<PipelineStage>,
    #[doc = "Default: manual only."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub triggers: ::std::vec::Vec<PipelineTrigger>,
}
#[doc = "`PipelineApprovalStage`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineApprovalStage {
    #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
    #[serde(default)]
    pub allow_failure: bool,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub approval: ::std::option::Option<PipelineApprovalStageApproval>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub depends_on: ::std::vec::Vec<CommonIdentifier>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    pub id: CommonIdentifier,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub timeout: ::std::option::Option<CommonDuration>,
    #[serde(rename = "type")]
    pub type_: PipelineApprovalStageType,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub when: ::std::option::Option<PipelineWhen>,
}
#[doc = "`PipelineApprovalStageApproval`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineApprovalStageApproval {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub instructions: ::std::option::Option<CommonDescription>,
    #[serde(default = "defaults::default_u64::<i64, 1>")]
    pub required: i64,
    #[doc = "allowed_when_solo: the person who started the run may approve only when they are the project's only member (always true in the MVP)."]
    #[serde(default = "defaults::pipeline_approval_stage_approval_self_approval")]
    pub self_approval: PipelineApprovalStageApprovalSelfApproval,
}
impl ::std::default::Default for PipelineApprovalStageApproval {
    fn default() -> Self {
        Self {
            instructions: Default::default(),
            required: defaults::default_u64::<i64, 1>(),
            self_approval: defaults::pipeline_approval_stage_approval_self_approval(),
        }
    }
}
#[doc = "allowed_when_solo: the person who started the run may approve only when they are the project's only member (always true in the MVP)."]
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
pub enum PipelineApprovalStageApprovalSelfApproval {
    #[serde(rename = "allowed")]
    Allowed,
    #[serde(rename = "allowed_when_solo")]
    AllowedWhenSolo,
    #[serde(rename = "forbidden")]
    Forbidden,
}
impl ::std::fmt::Display for PipelineApprovalStageApprovalSelfApproval {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Allowed => f.write_str("allowed"),
            Self::AllowedWhenSolo => f.write_str("allowed_when_solo"),
            Self::Forbidden => f.write_str("forbidden"),
        }
    }
}
impl ::std::str::FromStr for PipelineApprovalStageApprovalSelfApproval {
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
impl ::std::convert::TryFrom<&str> for PipelineApprovalStageApprovalSelfApproval {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineApprovalStageApprovalSelfApproval {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for PipelineApprovalStageApprovalSelfApproval {
    fn default() -> Self {
        PipelineApprovalStageApprovalSelfApproval::AllowedWhenSolo
    }
}
#[doc = "`PipelineApprovalStageType`"]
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
pub enum PipelineApprovalStageType {
    #[serde(rename = "manual_approval")]
    ManualApproval,
}
impl ::std::fmt::Display for PipelineApprovalStageType {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::ManualApproval => f.write_str("manual_approval"),
        }
    }
}
impl ::std::str::FromStr for PipelineApprovalStageType {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "manual_approval" => Ok(Self::ManualApproval),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineApprovalStageType {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineApprovalStageType {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineArtifacts`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineArtifacts {
    #[doc = "Artefacts from upstream stages, by name. The producing stage must be an ancestor (semantic rule P008)."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub consumes: ::std::vec::Vec<::std::string::String>,
    #[doc = "Named artefacts this stage outputs. \"workspace\" means the worktree state after the stage. Others are paths."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub produces: ::std::vec::Vec<PipelineArtifactsProducesItem>,
}
#[doc = "`PipelineArtifactsProducesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged, deny_unknown_fields)]
pub enum PipelineArtifactsProducesItem {
    Variant0(PipelineArtifactsProducesItemVariant0),
    Variant1 {
        name: CommonIdentifier,
        path: CommonRelativePath,
    },
}
impl ::std::convert::From<PipelineArtifactsProducesItemVariant0> for PipelineArtifactsProducesItem {
    fn from(value: PipelineArtifactsProducesItemVariant0) -> Self {
        Self::Variant0(value)
    }
}
#[doc = "`PipelineArtifactsProducesItemVariant0`"]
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
pub enum PipelineArtifactsProducesItemVariant0 {
    #[serde(rename = "workspace")]
    Workspace,
}
impl ::std::fmt::Display for PipelineArtifactsProducesItemVariant0 {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Workspace => f.write_str("workspace"),
        }
    }
}
impl ::std::str::FromStr for PipelineArtifactsProducesItemVariant0 {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "workspace" => Ok(Self::Workspace),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineArtifactsProducesItemVariant0 {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineArtifactsProducesItemVariant0 {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Branch names or globs (main, release/*)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct PipelineBranchList(pub ::std::vec::Vec<::std::string::String>);
impl ::std::ops::Deref for PipelineBranchList {
    type Target = ::std::vec::Vec<::std::string::String>;
    fn deref(&self) -> &::std::vec::Vec<::std::string::String> {
        &self.0
    }
}
impl ::std::convert::From<PipelineBranchList> for ::std::vec::Vec<::std::string::String> {
    fn from(value: PipelineBranchList) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::vec::Vec<::std::string::String>> for PipelineBranchList {
    fn from(value: ::std::vec::Vec<::std::string::String>) -> Self {
        Self(value)
    }
}
#[doc = "`PipelineCommandStage`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineCommandStage {
    #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
    #[serde(default)]
    pub allow_failure: bool,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub artifacts: ::std::option::Option<PipelineArtifacts>,
    #[doc = "Directories persisted between runs in per-project cache volumes (e.g. vendor, node_modules)."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub cache: ::std::vec::Vec<CommonRelativePath>,
    pub commands: ::std::vec::Vec<CommonShellCommand>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub depends_on: ::std::vec::Vec<CommonIdentifier>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub env: ::std::option::Option<PipelineEnvMap>,
    pub id: CommonIdentifier,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub image: ::std::option::Option<CommonImageRef>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[doc = "none, internal (service containers only) or egress (internet). Defaults per stage type: Engine Service Specification §11.2."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub network: ::std::option::Option<PipelineCommandStageNetwork>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub reports: ::std::option::Option<PipelineReports>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub resources: ::std::option::Option<PipelineResources>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<PipelineRetry>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub runner: ::std::option::Option<PipelineRunner>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub secrets: ::std::vec::Vec<PipelineStageSecret>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub services: ::std::vec::Vec<PipelineServiceContainer>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub timeout: ::std::option::Option<CommonDuration>,
    #[serde(rename = "type")]
    pub type_: PipelineCommandStageType,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub when: ::std::option::Option<PipelineWhen>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub workdir: ::std::option::Option<CommonRelativePath>,
}
#[doc = "none, internal (service containers only) or egress (internet). Defaults per stage type: Engine Service Specification §11.2."]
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
pub enum PipelineCommandStageNetwork {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "internal")]
    Internal,
    #[serde(rename = "egress")]
    Egress,
}
impl ::std::fmt::Display for PipelineCommandStageNetwork {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::None => f.write_str("none"),
            Self::Internal => f.write_str("internal"),
            Self::Egress => f.write_str("egress"),
        }
    }
}
impl ::std::str::FromStr for PipelineCommandStageNetwork {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none" => Ok(Self::None),
            "internal" => Ok(Self::Internal),
            "egress" => Ok(Self::Egress),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineCommandStageNetwork {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineCommandStageNetwork {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineCommandStageType`"]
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
pub enum PipelineCommandStageType {
    #[serde(rename = "dependency_install")]
    DependencyInstall,
    #[serde(rename = "static_analysis")]
    StaticAnalysis,
    #[serde(rename = "test")]
    Test,
    #[serde(rename = "vulnerability_audit")]
    VulnerabilityAudit,
    #[serde(rename = "custom")]
    Custom,
}
impl ::std::fmt::Display for PipelineCommandStageType {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::DependencyInstall => f.write_str("dependency_install"),
            Self::StaticAnalysis => f.write_str("static_analysis"),
            Self::Test => f.write_str("test"),
            Self::VulnerabilityAudit => f.write_str("vulnerability_audit"),
            Self::Custom => f.write_str("custom"),
        }
    }
}
impl ::std::str::FromStr for PipelineCommandStageType {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "dependency_install" => Ok(Self::DependencyInstall),
            "static_analysis" => Ok(Self::StaticAnalysis),
            "test" => Ok(Self::Test),
            "vulnerability_audit" => Ok(Self::VulnerabilityAudit),
            "custom" => Ok(Self::Custom),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineCommandStageType {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineCommandStageType {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineCompatibilityStage`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineCompatibilityStage {
    #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
    #[serde(default)]
    pub allow_failure: bool,
    #[doc = "Level 2 only: test commands. Defaults to the pack's test command."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub commands: ::std::vec::Vec<CommonShellCommand>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub depends_on: ::std::vec::Vec<CommonIdentifier>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    pub id: CommonIdentifier,
    pub level: PipelineCompatibilityStageLevel,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub resources: ::std::option::Option<PipelineResources>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<PipelineRetry>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub targets: ::std::option::Option<PipelineCompatibilityStageTargets>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub timeout: ::std::option::Option<CommonDuration>,
    #[serde(rename = "type")]
    pub type_: PipelineCompatibilityStageType,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub when: ::std::option::Option<PipelineWhen>,
}
#[doc = "`PipelineCompatibilityStageLevel`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct PipelineCompatibilityStageLevel(f64);
impl ::std::ops::Deref for PipelineCompatibilityStageLevel {
    type Target = f64;
    fn deref(&self) -> &f64 {
        &self.0
    }
}
impl ::std::convert::From<PipelineCompatibilityStageLevel> for f64 {
    fn from(value: PipelineCompatibilityStageLevel) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineCompatibilityStageLevel {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<f64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<f64> for PipelineCompatibilityStageLevel {
    type Error = self::error::ConversionError;
    fn try_from(value: f64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_f64, 2_f64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineCompatibilityStageLevel {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<f64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "Versions to test against instead of dependencies.json selections, e.g. {\"php\": \"8.5\"}."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineCompatibilityStageTargets {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub node: ::std::option::Option<CommonExactVersion>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub php: ::std::option::Option<CommonExactVersion>,
}
#[doc = "`PipelineCompatibilityStageType`"]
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
pub enum PipelineCompatibilityStageType {
    #[serde(rename = "compatibility_check")]
    CompatibilityCheck,
}
impl ::std::fmt::Display for PipelineCompatibilityStageType {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::CompatibilityCheck => f.write_str("compatibility_check"),
        }
    }
}
impl ::std::str::FromStr for PipelineCompatibilityStageType {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "compatibility_check" => Ok(Self::CompatibilityCheck),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineCompatibilityStageType {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineCompatibilityStageType {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "What happens when a run is triggered while another run of this pipeline is active."]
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
pub enum PipelineConcurrency {
    #[serde(rename = "queue")]
    Queue,
    #[serde(rename = "cancel_previous")]
    CancelPrevious,
    #[serde(rename = "skip")]
    Skip,
}
impl ::std::fmt::Display for PipelineConcurrency {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Queue => f.write_str("queue"),
            Self::CancelPrevious => f.write_str("cancel_previous"),
            Self::Skip => f.write_str("skip"),
        }
    }
}
impl ::std::str::FromStr for PipelineConcurrency {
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
impl ::std::convert::TryFrom<&str> for PipelineConcurrency {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineConcurrency {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for PipelineConcurrency {
    fn default() -> Self {
        PipelineConcurrency::Queue
    }
}
#[doc = "Fields shared by stages that run commands in a container."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
pub struct PipelineContainerStageBase {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub artifacts: ::std::option::Option<PipelineArtifacts>,
    #[doc = "Directories persisted between runs in per-project cache volumes (e.g. vendor, node_modules)."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub cache: ::std::vec::Vec<CommonRelativePath>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub commands: ::std::vec::Vec<CommonShellCommand>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub env: ::std::option::Option<PipelineEnvMap>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub image: ::std::option::Option<CommonImageRef>,
    #[doc = "none, internal (service containers only) or egress (internet). Defaults per stage type: Engine Service Specification §11.2."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub network: ::std::option::Option<PipelineContainerStageBaseNetwork>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub reports: ::std::option::Option<PipelineReports>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub resources: ::std::option::Option<PipelineResources>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<PipelineRetry>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub runner: ::std::option::Option<PipelineRunner>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub secrets: ::std::vec::Vec<PipelineStageSecret>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub services: ::std::vec::Vec<PipelineServiceContainer>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub workdir: ::std::option::Option<CommonRelativePath>,
}
#[doc = "none, internal (service containers only) or egress (internet). Defaults per stage type: Engine Service Specification §11.2."]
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
pub enum PipelineContainerStageBaseNetwork {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "internal")]
    Internal,
    #[serde(rename = "egress")]
    Egress,
}
impl ::std::fmt::Display for PipelineContainerStageBaseNetwork {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::None => f.write_str("none"),
            Self::Internal => f.write_str("internal"),
            Self::Egress => f.write_str("egress"),
        }
    }
}
impl ::std::str::FromStr for PipelineContainerStageBaseNetwork {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none" => Ok(Self::None),
            "internal" => Ok(Self::Internal),
            "egress" => Ok(Self::Egress),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineContainerStageBaseNetwork {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineContainerStageBaseNetwork {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Values applied to every stage that doesn't set its own."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineDefaults {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub image: ::std::option::Option<CommonImageRef>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub resources: ::std::option::Option<PipelineResources>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub runner: ::std::option::Option<PipelineRunner>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub timeout: ::std::option::Option<CommonDuration>,
}
#[doc = "`PipelineDeploymentStage`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineDeploymentStage {
    #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
    #[serde(default)]
    pub allow_failure: bool,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub depends_on: ::std::vec::Vec<CommonIdentifier>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    #[doc = "Name of a file in .veltrix/environments/ (semantic rule P012)."]
    pub environment: CommonIdentifier,
    pub id: CommonIdentifier,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[doc = "The image_build or static_build stage whose output is deployed. Required only if more than one ancestor builds (semantic rule P013)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub release_from: ::std::option::Option<CommonIdentifier>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub timeout: ::std::option::Option<CommonDuration>,
    #[serde(rename = "type")]
    pub type_: PipelineDeploymentStageType,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub when: ::std::option::Option<PipelineWhen>,
}
#[doc = "`PipelineDeploymentStageType`"]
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
pub enum PipelineDeploymentStageType {
    #[serde(rename = "deployment")]
    Deployment,
}
impl ::std::fmt::Display for PipelineDeploymentStageType {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Deployment => f.write_str("deployment"),
        }
    }
}
impl ::std::str::FromStr for PipelineDeploymentStageType {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "deployment" => Ok(Self::Deployment),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineDeploymentStageType {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineDeploymentStageType {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineEnvMap`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct PipelineEnvMap(
    pub ::std::collections::HashMap<::std::string::String, PipelineEnvMapValue>,
);
impl ::std::ops::Deref for PipelineEnvMap {
    type Target = ::std::collections::HashMap<::std::string::String, PipelineEnvMapValue>;
    fn deref(&self) -> &::std::collections::HashMap<::std::string::String, PipelineEnvMapValue> {
        &self.0
    }
}
impl ::std::convert::From<PipelineEnvMap>
    for ::std::collections::HashMap<::std::string::String, PipelineEnvMapValue>
{
    fn from(value: PipelineEnvMap) -> Self {
        value.0
    }
}
impl ::std::convert::From<::std::collections::HashMap<::std::string::String, PipelineEnvMapValue>>
    for PipelineEnvMap
{
    fn from(
        value: ::std::collections::HashMap<::std::string::String, PipelineEnvMapValue>,
    ) -> Self {
        Self(value)
    }
}
#[doc = "`PipelineEnvMapValue`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged)]
pub enum PipelineEnvMapValue {
    Boolean(bool),
    Number(f64),
    String(::std::string::String),
}
impl ::std::fmt::Display for PipelineEnvMapValue {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::Boolean(x) => x.fmt(f),
            Self::Number(x) => x.fmt(f),
            Self::String(x) => x.fmt(f),
        }
    }
}
impl ::std::convert::From<bool> for PipelineEnvMapValue {
    fn from(value: bool) -> Self {
        Self::Boolean(value)
    }
}
impl ::std::convert::From<f64> for PipelineEnvMapValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}
#[doc = "`PipelineImageBuildStage`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineImageBuildStage {
    #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
    #[serde(default)]
    pub allow_failure: bool,
    #[doc = "Pipeline secrets exposed as BuildKit secret mounts. Never build args (PRD §17.3)."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub build_secrets: ::std::vec::Vec<CommonEnvVarName>,
    #[serde(default = "defaults::pipeline_image_build_stage_context")]
    pub context: CommonRelativePath,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub depends_on: ::std::vec::Vec<CommonIdentifier>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    #[doc = "Default: project.json build.dockerfile."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub dockerfile: ::std::option::Option<PipelineImageBuildStageDockerfile>,
    pub id: CommonIdentifier,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub resources: ::std::option::Option<PipelineResources>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<PipelineRetry>,
    #[serde(default = "defaults::default_bool::<true>")]
    pub sbom: bool,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub target: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub timeout: ::std::option::Option<CommonDuration>,
    #[serde(rename = "type")]
    pub type_: PipelineImageBuildStageType,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub when: ::std::option::Option<PipelineWhen>,
}
#[doc = "Default: project.json build.dockerfile."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged)]
pub enum PipelineImageBuildStageDockerfile {
    Variant0(PipelineImageBuildStageDockerfileVariant0),
    Variant1(CommonRelativePath),
}
impl ::std::fmt::Display for PipelineImageBuildStageDockerfile {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::Variant0(x) => x.fmt(f),
            Self::Variant1(x) => x.fmt(f),
        }
    }
}
impl ::std::convert::From<PipelineImageBuildStageDockerfileVariant0>
    for PipelineImageBuildStageDockerfile
{
    fn from(value: PipelineImageBuildStageDockerfileVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<CommonRelativePath> for PipelineImageBuildStageDockerfile {
    fn from(value: CommonRelativePath) -> Self {
        Self::Variant1(value)
    }
}
#[doc = "`PipelineImageBuildStageDockerfileVariant0`"]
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
pub enum PipelineImageBuildStageDockerfileVariant0 {
    #[serde(rename = "generated")]
    Generated,
}
impl ::std::fmt::Display for PipelineImageBuildStageDockerfileVariant0 {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Generated => f.write_str("generated"),
        }
    }
}
impl ::std::str::FromStr for PipelineImageBuildStageDockerfileVariant0 {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "generated" => Ok(Self::Generated),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineImageBuildStageDockerfileVariant0 {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineImageBuildStageDockerfileVariant0 {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineImageBuildStageType`"]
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
pub enum PipelineImageBuildStageType {
    #[serde(rename = "image_build")]
    ImageBuild,
}
impl ::std::fmt::Display for PipelineImageBuildStageType {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::ImageBuild => f.write_str("image_build"),
        }
    }
}
impl ::std::str::FromStr for PipelineImageBuildStageType {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "image_build" => Ok(Self::ImageBuild),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineImageBuildStageType {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineImageBuildStageType {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineReports`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineReports {
    #[doc = "JSON output of composer, npm, pnpm or Yarn audit, for the vulnerability findings and the readiness check (E18-08). A missing or unreadable report means the audit didn't run."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub audit: ::std::vec::Vec<CommonGlobPattern>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub coverage: ::std::vec::Vec<CommonGlobPattern>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub junit: ::std::vec::Vec<CommonGlobPattern>,
}
#[doc = "`PipelineResources`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineResources {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub cpus: ::std::option::Option<f64>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub memory_mb: ::std::option::Option<i64>,
}
#[doc = "`PipelineRetry`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineRetry {
    pub max: i64,
    #[doc = "failure: any non-zero exit. infrastructure: only engine/runtime errors marked retryable (image pull, network)."]
    #[serde(default = "defaults::pipeline_retry_on")]
    pub on: PipelineRetryOn,
}
#[doc = "failure: any non-zero exit. infrastructure: only engine/runtime errors marked retryable (image pull, network)."]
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
pub enum PipelineRetryOn {
    #[serde(rename = "failure")]
    Failure,
    #[serde(rename = "infrastructure")]
    Infrastructure,
}
impl ::std::fmt::Display for PipelineRetryOn {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Failure => f.write_str("failure"),
            Self::Infrastructure => f.write_str("infrastructure"),
        }
    }
}
impl ::std::str::FromStr for PipelineRetryOn {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "failure" => Ok(Self::Failure),
            "infrastructure" => Ok(Self::Infrastructure),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRetryOn {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineRetryOn {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for PipelineRetryOn {
    fn default() -> Self {
        PipelineRetryOn::Infrastructure
    }
}
#[doc = "local in v1. remote is R2 and needs schema_version 2."]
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
pub enum PipelineRunner {
    #[serde(rename = "local")]
    Local,
}
impl ::std::fmt::Display for PipelineRunner {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Local => f.write_str("local"),
        }
    }
}
impl ::std::str::FromStr for PipelineRunner {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "local" => Ok(Self::Local),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineRunner {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineRunner {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineSchemaVersion`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct PipelineSchemaVersion(i64);
impl ::std::ops::Deref for PipelineSchemaVersion {
    type Target = i64;
    fn deref(&self) -> &i64 {
        &self.0
    }
}
impl ::std::convert::From<PipelineSchemaVersion> for i64 {
    fn from(value: PipelineSchemaVersion) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineSchemaVersion {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<i64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<i64> for PipelineSchemaVersion {
    type Error = self::error::ConversionError;
    fn try_from(value: i64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_i64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineSchemaVersion {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<i64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "`PipelineSecretsItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineSecretsItem {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    pub name: CommonEnvVarName,
}
#[doc = "`PipelineServiceContainer`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineServiceContainer {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub env: ::std::option::Option<PipelineEnvMap>,
    pub image: CommonImageRef,
    #[doc = "Also the host name the stage uses to reach it."]
    pub name: CommonIdentifier,
}
#[doc = "`PipelineStage`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged, deny_unknown_fields)]
pub enum PipelineStage {
    Variant0(PipelineCommandStage),
    Variant1 {
        #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
        #[serde(default)]
        allow_failure: bool,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        artifacts: ::std::option::Option<PipelineArtifacts>,
        #[doc = "Directories persisted between runs in per-project cache volumes (e.g. vendor, node_modules)."]
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        cache: ::std::vec::Vec<CommonRelativePath>,
        commands: ::std::vec::Vec<CommonShellCommand>,
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        depends_on: ::std::vec::Vec<CommonIdentifier>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<CommonDescription>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        env: ::std::option::Option<PipelineEnvMap>,
        id: CommonIdentifier,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        image: ::std::option::Option<CommonImageRef>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        name: ::std::option::Option<::std::string::String>,
        #[doc = "none, internal (service containers only) or egress (internet). Defaults per stage type: Engine Service Specification §11.2."]
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        network: ::std::option::Option<PipelineStageVariant1Network>,
        output: CommonRelativePath,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        reports: ::std::option::Option<PipelineReports>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        resources: ::std::option::Option<PipelineResources>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        retry: ::std::option::Option<PipelineRetry>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        runner: ::std::option::Option<PipelineRunner>,
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        secrets: ::std::vec::Vec<PipelineStageSecret>,
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        services: ::std::vec::Vec<PipelineServiceContainer>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        timeout: ::std::option::Option<CommonDuration>,
        #[serde(rename = "type")]
        type_: PipelineStageVariant1Type,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        when: ::std::option::Option<PipelineWhen>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        workdir: ::std::option::Option<CommonRelativePath>,
    },
    Variant2 {
        #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
        #[serde(default)]
        allow_failure: bool,
        #[doc = "Level 2 only: test commands. Defaults to the pack's test command."]
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        commands: ::std::vec::Vec<CommonShellCommand>,
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        depends_on: ::std::vec::Vec<CommonIdentifier>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<CommonDescription>,
        id: CommonIdentifier,
        level: PipelineStageVariant2Level,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        name: ::std::option::Option<::std::string::String>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        resources: ::std::option::Option<PipelineResources>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        retry: ::std::option::Option<PipelineRetry>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        targets: ::std::option::Option<PipelineStageVariant2Targets>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        timeout: ::std::option::Option<CommonDuration>,
        #[serde(rename = "type")]
        type_: PipelineStageVariant2Type,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        when: ::std::option::Option<PipelineWhen>,
    },
    Variant3 {
        #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
        #[serde(default)]
        allow_failure: bool,
        #[doc = "Pipeline secrets exposed as BuildKit secret mounts. Never build args (PRD §17.3)."]
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        build_secrets: ::std::vec::Vec<CommonEnvVarName>,
        #[serde(default = "defaults::pipeline_stage_variant3_context")]
        context: CommonRelativePath,
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        depends_on: ::std::vec::Vec<CommonIdentifier>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<CommonDescription>,
        #[doc = "Default: project.json build.dockerfile."]
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        dockerfile: ::std::option::Option<PipelineStageVariant3Dockerfile>,
        id: CommonIdentifier,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        name: ::std::option::Option<::std::string::String>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        resources: ::std::option::Option<PipelineResources>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        retry: ::std::option::Option<PipelineRetry>,
        #[serde(default = "defaults::default_bool::<true>")]
        sbom: bool,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        target: ::std::option::Option<::std::string::String>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        timeout: ::std::option::Option<CommonDuration>,
        #[serde(rename = "type")]
        type_: PipelineStageVariant3Type,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        when: ::std::option::Option<PipelineWhen>,
    },
    Variant4 {
        #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
        #[serde(default)]
        allow_failure: bool,
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        depends_on: ::std::vec::Vec<CommonIdentifier>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<CommonDescription>,
        #[doc = "Name of a file in .veltrix/environments/ (semantic rule P012)."]
        environment: CommonIdentifier,
        id: CommonIdentifier,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        name: ::std::option::Option<::std::string::String>,
        #[doc = "The image_build or static_build stage whose output is deployed. Required only if more than one ancestor builds (semantic rule P013)."]
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        release_from: ::std::option::Option<CommonIdentifier>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        timeout: ::std::option::Option<CommonDuration>,
        #[serde(rename = "type")]
        type_: PipelineStageVariant4Type,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        when: ::std::option::Option<PipelineWhen>,
    },
    Variant5 {
        #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
        #[serde(default)]
        allow_failure: bool,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        approval: ::std::option::Option<PipelineStageVariant5Approval>,
        #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
        depends_on: ::std::vec::Vec<CommonIdentifier>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<CommonDescription>,
        id: CommonIdentifier,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        name: ::std::option::Option<::std::string::String>,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        timeout: ::std::option::Option<CommonDuration>,
        #[serde(rename = "type")]
        type_: PipelineStageVariant5Type,
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        when: ::std::option::Option<PipelineWhen>,
    },
}
impl ::std::convert::From<PipelineCommandStage> for PipelineStage {
    fn from(value: PipelineCommandStage) -> Self {
        Self::Variant0(value)
    }
}
#[doc = "`PipelineStageBase`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
pub struct PipelineStageBase {
    #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
    #[serde(default)]
    pub allow_failure: bool,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub depends_on: ::std::vec::Vec<CommonIdentifier>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    pub id: CommonIdentifier,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub timeout: ::std::option::Option<CommonDuration>,
    #[serde(rename = "type")]
    pub type_: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub when: ::std::option::Option<PipelineWhen>,
}
#[doc = "A secret name, or an object to mount it as a file."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged, deny_unknown_fields)]
pub enum PipelineStageSecret {
    CommonEnvVarName(CommonEnvVarName),
    Object {
        #[serde(rename = "as", default = "defaults::pipeline_stage_secret_object_as")]
        as_: PipelineStageSecretObjectAs,
        name: CommonEnvVarName,
    },
}
impl ::std::convert::From<CommonEnvVarName> for PipelineStageSecret {
    fn from(value: CommonEnvVarName) -> Self {
        Self::CommonEnvVarName(value)
    }
}
#[doc = "`PipelineStageSecretObjectAs`"]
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
pub enum PipelineStageSecretObjectAs {
    #[serde(rename = "env")]
    Env,
    #[serde(rename = "file")]
    File,
}
impl ::std::fmt::Display for PipelineStageSecretObjectAs {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Env => f.write_str("env"),
            Self::File => f.write_str("file"),
        }
    }
}
impl ::std::str::FromStr for PipelineStageSecretObjectAs {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "env" => Ok(Self::Env),
            "file" => Ok(Self::File),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStageSecretObjectAs {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStageSecretObjectAs {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for PipelineStageSecretObjectAs {
    fn default() -> Self {
        PipelineStageSecretObjectAs::Env
    }
}
#[doc = "none, internal (service containers only) or egress (internet). Defaults per stage type: Engine Service Specification §11.2."]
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
pub enum PipelineStageVariant1Network {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "internal")]
    Internal,
    #[serde(rename = "egress")]
    Egress,
}
impl ::std::fmt::Display for PipelineStageVariant1Network {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::None => f.write_str("none"),
            Self::Internal => f.write_str("internal"),
            Self::Egress => f.write_str("egress"),
        }
    }
}
impl ::std::str::FromStr for PipelineStageVariant1Network {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none" => Ok(Self::None),
            "internal" => Ok(Self::Internal),
            "egress" => Ok(Self::Egress),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStageVariant1Network {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStageVariant1Network {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineStageVariant1Type`"]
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
pub enum PipelineStageVariant1Type {
    #[serde(rename = "static_build")]
    StaticBuild,
}
impl ::std::fmt::Display for PipelineStageVariant1Type {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::StaticBuild => f.write_str("static_build"),
        }
    }
}
impl ::std::str::FromStr for PipelineStageVariant1Type {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "static_build" => Ok(Self::StaticBuild),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStageVariant1Type {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStageVariant1Type {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineStageVariant2Level`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct PipelineStageVariant2Level(f64);
impl ::std::ops::Deref for PipelineStageVariant2Level {
    type Target = f64;
    fn deref(&self) -> &f64 {
        &self.0
    }
}
impl ::std::convert::From<PipelineStageVariant2Level> for f64 {
    fn from(value: PipelineStageVariant2Level) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for PipelineStageVariant2Level {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<f64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<f64> for PipelineStageVariant2Level {
    type Error = self::error::ConversionError;
    fn try_from(value: f64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_f64, 2_f64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for PipelineStageVariant2Level {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<f64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "Versions to test against instead of dependencies.json selections, e.g. {\"php\": \"8.5\"}."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct PipelineStageVariant2Targets {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub node: ::std::option::Option<CommonExactVersion>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub php: ::std::option::Option<CommonExactVersion>,
}
#[doc = "`PipelineStageVariant2Type`"]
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
pub enum PipelineStageVariant2Type {
    #[serde(rename = "compatibility_check")]
    CompatibilityCheck,
}
impl ::std::fmt::Display for PipelineStageVariant2Type {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::CompatibilityCheck => f.write_str("compatibility_check"),
        }
    }
}
impl ::std::str::FromStr for PipelineStageVariant2Type {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "compatibility_check" => Ok(Self::CompatibilityCheck),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStageVariant2Type {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStageVariant2Type {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Default: project.json build.dockerfile."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged)]
pub enum PipelineStageVariant3Dockerfile {
    Variant0(PipelineStageVariant3DockerfileVariant0),
    Variant1(CommonRelativePath),
}
impl ::std::fmt::Display for PipelineStageVariant3Dockerfile {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::Variant0(x) => x.fmt(f),
            Self::Variant1(x) => x.fmt(f),
        }
    }
}
impl ::std::convert::From<PipelineStageVariant3DockerfileVariant0>
    for PipelineStageVariant3Dockerfile
{
    fn from(value: PipelineStageVariant3DockerfileVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<CommonRelativePath> for PipelineStageVariant3Dockerfile {
    fn from(value: CommonRelativePath) -> Self {
        Self::Variant1(value)
    }
}
#[doc = "`PipelineStageVariant3DockerfileVariant0`"]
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
pub enum PipelineStageVariant3DockerfileVariant0 {
    #[serde(rename = "generated")]
    Generated,
}
impl ::std::fmt::Display for PipelineStageVariant3DockerfileVariant0 {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Generated => f.write_str("generated"),
        }
    }
}
impl ::std::str::FromStr for PipelineStageVariant3DockerfileVariant0 {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "generated" => Ok(Self::Generated),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStageVariant3DockerfileVariant0 {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStageVariant3DockerfileVariant0 {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineStageVariant3Type`"]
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
pub enum PipelineStageVariant3Type {
    #[serde(rename = "image_build")]
    ImageBuild,
}
impl ::std::fmt::Display for PipelineStageVariant3Type {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::ImageBuild => f.write_str("image_build"),
        }
    }
}
impl ::std::str::FromStr for PipelineStageVariant3Type {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "image_build" => Ok(Self::ImageBuild),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStageVariant3Type {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStageVariant3Type {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineStageVariant4Type`"]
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
pub enum PipelineStageVariant4Type {
    #[serde(rename = "deployment")]
    Deployment,
}
impl ::std::fmt::Display for PipelineStageVariant4Type {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Deployment => f.write_str("deployment"),
        }
    }
}
impl ::std::str::FromStr for PipelineStageVariant4Type {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "deployment" => Ok(Self::Deployment),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStageVariant4Type {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStageVariant4Type {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineStageVariant5Approval`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineStageVariant5Approval {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub instructions: ::std::option::Option<CommonDescription>,
    #[serde(default = "defaults::default_u64::<i64, 1>")]
    pub required: i64,
    #[doc = "allowed_when_solo: the person who started the run may approve only when they are the project's only member (always true in the MVP)."]
    #[serde(default = "defaults::pipeline_stage_variant5_approval_self_approval")]
    pub self_approval: PipelineStageVariant5ApprovalSelfApproval,
}
impl ::std::default::Default for PipelineStageVariant5Approval {
    fn default() -> Self {
        Self {
            instructions: Default::default(),
            required: defaults::default_u64::<i64, 1>(),
            self_approval: defaults::pipeline_stage_variant5_approval_self_approval(),
        }
    }
}
#[doc = "allowed_when_solo: the person who started the run may approve only when they are the project's only member (always true in the MVP)."]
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
pub enum PipelineStageVariant5ApprovalSelfApproval {
    #[serde(rename = "allowed")]
    Allowed,
    #[serde(rename = "allowed_when_solo")]
    AllowedWhenSolo,
    #[serde(rename = "forbidden")]
    Forbidden,
}
impl ::std::fmt::Display for PipelineStageVariant5ApprovalSelfApproval {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Allowed => f.write_str("allowed"),
            Self::AllowedWhenSolo => f.write_str("allowed_when_solo"),
            Self::Forbidden => f.write_str("forbidden"),
        }
    }
}
impl ::std::str::FromStr for PipelineStageVariant5ApprovalSelfApproval {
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
impl ::std::convert::TryFrom<&str> for PipelineStageVariant5ApprovalSelfApproval {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStageVariant5ApprovalSelfApproval {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for PipelineStageVariant5ApprovalSelfApproval {
    fn default() -> Self {
        PipelineStageVariant5ApprovalSelfApproval::AllowedWhenSolo
    }
}
#[doc = "`PipelineStageVariant5Type`"]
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
pub enum PipelineStageVariant5Type {
    #[serde(rename = "manual_approval")]
    ManualApproval,
}
impl ::std::fmt::Display for PipelineStageVariant5Type {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::ManualApproval => f.write_str("manual_approval"),
        }
    }
}
impl ::std::str::FromStr for PipelineStageVariant5Type {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "manual_approval" => Ok(Self::ManualApproval),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStageVariant5Type {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStageVariant5Type {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Builds a static site or SPA and records the output as a digest-verified archive (FR-27)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineStaticBuildStage {
    #[doc = "The run continues and can still succeed if this stage fails. Readiness records it as Warning, never Passed."]
    #[serde(default)]
    pub allow_failure: bool,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub artifacts: ::std::option::Option<PipelineArtifacts>,
    #[doc = "Directories persisted between runs in per-project cache volumes (e.g. vendor, node_modules)."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub cache: ::std::vec::Vec<CommonRelativePath>,
    pub commands: ::std::vec::Vec<CommonShellCommand>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub depends_on: ::std::vec::Vec<CommonIdentifier>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub env: ::std::option::Option<PipelineEnvMap>,
    pub id: CommonIdentifier,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub image: ::std::option::Option<CommonImageRef>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
    #[doc = "none, internal (service containers only) or egress (internet). Defaults per stage type: Engine Service Specification §11.2."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub network: ::std::option::Option<PipelineStaticBuildStageNetwork>,
    pub output: CommonRelativePath,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub reports: ::std::option::Option<PipelineReports>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub resources: ::std::option::Option<PipelineResources>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub retry: ::std::option::Option<PipelineRetry>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub runner: ::std::option::Option<PipelineRunner>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub secrets: ::std::vec::Vec<PipelineStageSecret>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub services: ::std::vec::Vec<PipelineServiceContainer>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub timeout: ::std::option::Option<CommonDuration>,
    #[serde(rename = "type")]
    pub type_: PipelineStaticBuildStageType,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub when: ::std::option::Option<PipelineWhen>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub workdir: ::std::option::Option<CommonRelativePath>,
}
#[doc = "none, internal (service containers only) or egress (internet). Defaults per stage type: Engine Service Specification §11.2."]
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
pub enum PipelineStaticBuildStageNetwork {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "internal")]
    Internal,
    #[serde(rename = "egress")]
    Egress,
}
impl ::std::fmt::Display for PipelineStaticBuildStageNetwork {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::None => f.write_str("none"),
            Self::Internal => f.write_str("internal"),
            Self::Egress => f.write_str("egress"),
        }
    }
}
impl ::std::str::FromStr for PipelineStaticBuildStageNetwork {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none" => Ok(Self::None),
            "internal" => Ok(Self::Internal),
            "egress" => Ok(Self::Egress),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStaticBuildStageNetwork {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStaticBuildStageNetwork {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineStaticBuildStageType`"]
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
pub enum PipelineStaticBuildStageType {
    #[serde(rename = "static_build")]
    StaticBuild,
}
impl ::std::fmt::Display for PipelineStaticBuildStageType {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::StaticBuild => f.write_str("static_build"),
        }
    }
}
impl ::std::str::FromStr for PipelineStaticBuildStageType {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "static_build" => Ok(Self::StaticBuild),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineStaticBuildStageType {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineStaticBuildStageType {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineTrigger`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged, deny_unknown_fields)]
pub enum PipelineTrigger {
    Variant0 {
        #[serde(rename = "type")]
        type_: PipelineTriggerVariant0Type,
    },
    Variant1 {
        branches: PipelineBranchList,
        #[serde(default = "defaults::pipeline_trigger_variant1_interval")]
        interval: CommonDuration,
        #[serde(default = "defaults::pipeline_trigger_variant1_remote")]
        remote: ::std::string::String,
        #[serde(rename = "type")]
        type_: PipelineTriggerVariant1Type,
    },
    Variant2 {
        #[serde(skip_serializing_if = "::std::option::Option::is_none")]
        branches: ::std::option::Option<PipelineBranchList>,
        events: ::std::vec::Vec<PipelineTriggerVariant2EventsItem>,
        #[serde(rename = "type")]
        type_: PipelineTriggerVariant2Type,
    },
    Variant3 {
        #[serde(default = "defaults::pipeline_trigger_variant3_catch_up")]
        catch_up: PipelineTriggerVariant3CatchUp,
        #[doc = "Five-field cron expression in local time. Best effort: fires only while the computer and engine are running (FR-23)."]
        cron: ::std::string::String,
        #[serde(rename = "ref", default = "defaults::pipeline_trigger_variant3_ref")]
        ref_: ::std::string::String,
        #[serde(rename = "type")]
        type_: PipelineTriggerVariant3Type,
    },
}
#[doc = "`PipelineTriggerVariant0Type`"]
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
pub enum PipelineTriggerVariant0Type {
    #[serde(rename = "manual")]
    Manual,
}
impl ::std::fmt::Display for PipelineTriggerVariant0Type {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Manual => f.write_str("manual"),
        }
    }
}
impl ::std::str::FromStr for PipelineTriggerVariant0Type {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "manual" => Ok(Self::Manual),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineTriggerVariant0Type {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineTriggerVariant0Type {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineTriggerVariant1Type`"]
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
pub enum PipelineTriggerVariant1Type {
    #[serde(rename = "git_poll")]
    GitPoll,
}
impl ::std::fmt::Display for PipelineTriggerVariant1Type {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::GitPoll => f.write_str("git_poll"),
        }
    }
}
impl ::std::str::FromStr for PipelineTriggerVariant1Type {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "git_poll" => Ok(Self::GitPoll),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineTriggerVariant1Type {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineTriggerVariant1Type {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineTriggerVariant2EventsItem`"]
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
pub enum PipelineTriggerVariant2EventsItem {
    #[serde(rename = "post-commit")]
    PostCommit,
    #[serde(rename = "post-merge")]
    PostMerge,
    #[serde(rename = "pre-push")]
    PrePush,
}
impl ::std::fmt::Display for PipelineTriggerVariant2EventsItem {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::PostCommit => f.write_str("post-commit"),
            Self::PostMerge => f.write_str("post-merge"),
            Self::PrePush => f.write_str("pre-push"),
        }
    }
}
impl ::std::str::FromStr for PipelineTriggerVariant2EventsItem {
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
impl ::std::convert::TryFrom<&str> for PipelineTriggerVariant2EventsItem {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineTriggerVariant2EventsItem {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineTriggerVariant2Type`"]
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
pub enum PipelineTriggerVariant2Type {
    #[serde(rename = "git_hook")]
    GitHook,
}
impl ::std::fmt::Display for PipelineTriggerVariant2Type {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::GitHook => f.write_str("git_hook"),
        }
    }
}
impl ::std::str::FromStr for PipelineTriggerVariant2Type {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "git_hook" => Ok(Self::GitHook),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineTriggerVariant2Type {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineTriggerVariant2Type {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`PipelineTriggerVariant3CatchUp`"]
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
pub enum PipelineTriggerVariant3CatchUp {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "once")]
    Once,
}
impl ::std::fmt::Display for PipelineTriggerVariant3CatchUp {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::None => f.write_str("none"),
            Self::Once => f.write_str("once"),
        }
    }
}
impl ::std::str::FromStr for PipelineTriggerVariant3CatchUp {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none" => Ok(Self::None),
            "once" => Ok(Self::Once),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineTriggerVariant3CatchUp {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineTriggerVariant3CatchUp {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for PipelineTriggerVariant3CatchUp {
    fn default() -> Self {
        PipelineTriggerVariant3CatchUp::None
    }
}
#[doc = "`PipelineTriggerVariant3Type`"]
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
pub enum PipelineTriggerVariant3Type {
    #[serde(rename = "schedule")]
    Schedule,
}
impl ::std::fmt::Display for PipelineTriggerVariant3Type {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Schedule => f.write_str("schedule"),
        }
    }
}
impl ::std::str::FromStr for PipelineTriggerVariant3Type {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "schedule" => Ok(Self::Schedule),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineTriggerVariant3Type {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineTriggerVariant3Type {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Conditions. All given conditions must hold. Structured, not an expression language, so the visual editor can always show it."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PipelineWhen {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub branches: ::std::option::Option<PipelineBranchList>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub events: ::std::vec::Vec<PipelineWhenEventsItem>,
    #[doc = "Run only if a file matching one of these globs changed compared with the last successful run of this stage."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub paths_changed: ::std::vec::Vec<CommonGlobPattern>,
    #[doc = "on_success (default): all dependencies succeeded. on_failure: at least one failed. always: regardless."]
    #[serde(default = "defaults::pipeline_when_status")]
    pub status: PipelineWhenStatus,
}
impl ::std::default::Default for PipelineWhen {
    fn default() -> Self {
        Self {
            branches: Default::default(),
            events: Default::default(),
            paths_changed: Default::default(),
            status: defaults::pipeline_when_status(),
        }
    }
}
#[doc = "`PipelineWhenEventsItem`"]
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
pub enum PipelineWhenEventsItem {
    #[serde(rename = "manual")]
    Manual,
    #[serde(rename = "git_poll")]
    GitPoll,
    #[serde(rename = "git_hook")]
    GitHook,
    #[serde(rename = "schedule")]
    Schedule,
}
impl ::std::fmt::Display for PipelineWhenEventsItem {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Manual => f.write_str("manual"),
            Self::GitPoll => f.write_str("git_poll"),
            Self::GitHook => f.write_str("git_hook"),
            Self::Schedule => f.write_str("schedule"),
        }
    }
}
impl ::std::str::FromStr for PipelineWhenEventsItem {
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
impl ::std::convert::TryFrom<&str> for PipelineWhenEventsItem {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineWhenEventsItem {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "on_success (default): all dependencies succeeded. on_failure: at least one failed. always: regardless."]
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
pub enum PipelineWhenStatus {
    #[serde(rename = "on_success")]
    OnSuccess,
    #[serde(rename = "on_failure")]
    OnFailure,
    #[serde(rename = "always")]
    Always,
}
impl ::std::fmt::Display for PipelineWhenStatus {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::OnSuccess => f.write_str("on_success"),
            Self::OnFailure => f.write_str("on_failure"),
            Self::Always => f.write_str("always"),
        }
    }
}
impl ::std::str::FromStr for PipelineWhenStatus {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "on_success" => Ok(Self::OnSuccess),
            "on_failure" => Ok(Self::OnFailure),
            "always" => Ok(Self::Always),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for PipelineWhenStatus {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for PipelineWhenStatus {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for PipelineWhenStatus {
    fn default() -> Self {
        PipelineWhenStatus::OnSuccess
    }
}
#[doc = "The confirmed application profile and process model (PRD §13.3, FR-22, FR-27). Values only; detection provenance lives in the engine database."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub app: ProjectApp,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub build: ::std::option::Option<ProjectBuild>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub migrations: ::std::option::Option<ProjectMigrations>,
    #[doc = "Display name of the project."]
    pub name: ::std::string::String,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub package_managers: ::std::option::Option<ProjectPackageManagers>,
    pub processes: ProjectProcesses,
    #[doc = "App directory inside the repository, for monorepos. Default: the repository root."]
    #[serde(default = "defaults::project_root")]
    pub root: CommonRelativePath,
    #[serde(
        rename = "$schema",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub schema: ::std::option::Option<CommonSchemaRef>,
    pub schema_version: ProjectSchemaVersion,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub security: ::std::option::Option<ProjectSecurity>,
    #[doc = "Used in server paths (/srv/veltrix/<slug>/<environment>/), container and volume names. Defaults to a slug of the name."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub slug: ::std::option::Option<CommonIdentifier>,
}
#[doc = "`ProjectApp`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectApp {
    pub framework: ProjectAppFramework,
    pub language: ProjectAppLanguage,
    #[doc = "server: long-running web process; ssr: framework production server; static: files served by Caddy, no app process (FR-27)."]
    #[serde(rename = "type")]
    pub type_: ProjectAppType,
}
#[doc = "`ProjectAppFramework`"]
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
pub enum ProjectAppFramework {
    #[serde(rename = "laravel")]
    Laravel,
    #[serde(rename = "php-generic")]
    PhpGeneric,
    #[serde(rename = "express")]
    Express,
    #[serde(rename = "fastify")]
    Fastify,
    #[serde(rename = "nestjs")]
    Nestjs,
    #[serde(rename = "koa")]
    Koa,
    #[serde(rename = "node-generic")]
    NodeGeneric,
    #[serde(rename = "nextjs")]
    Nextjs,
    #[serde(rename = "nuxt")]
    Nuxt,
    #[serde(rename = "vite-static")]
    ViteStatic,
    #[serde(rename = "astro-static")]
    AstroStatic,
    #[serde(rename = "static-generic")]
    StaticGeneric,
}
impl ::std::fmt::Display for ProjectAppFramework {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Laravel => f.write_str("laravel"),
            Self::PhpGeneric => f.write_str("php-generic"),
            Self::Express => f.write_str("express"),
            Self::Fastify => f.write_str("fastify"),
            Self::Nestjs => f.write_str("nestjs"),
            Self::Koa => f.write_str("koa"),
            Self::NodeGeneric => f.write_str("node-generic"),
            Self::Nextjs => f.write_str("nextjs"),
            Self::Nuxt => f.write_str("nuxt"),
            Self::ViteStatic => f.write_str("vite-static"),
            Self::AstroStatic => f.write_str("astro-static"),
            Self::StaticGeneric => f.write_str("static-generic"),
        }
    }
}
impl ::std::str::FromStr for ProjectAppFramework {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "laravel" => Ok(Self::Laravel),
            "php-generic" => Ok(Self::PhpGeneric),
            "express" => Ok(Self::Express),
            "fastify" => Ok(Self::Fastify),
            "nestjs" => Ok(Self::Nestjs),
            "koa" => Ok(Self::Koa),
            "node-generic" => Ok(Self::NodeGeneric),
            "nextjs" => Ok(Self::Nextjs),
            "nuxt" => Ok(Self::Nuxt),
            "vite-static" => Ok(Self::ViteStatic),
            "astro-static" => Ok(Self::AstroStatic),
            "static-generic" => Ok(Self::StaticGeneric),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectAppFramework {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectAppFramework {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectAppLanguage`"]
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
pub enum ProjectAppLanguage {
    #[serde(rename = "php")]
    Php,
    #[serde(rename = "node")]
    Node,
}
impl ::std::fmt::Display for ProjectAppLanguage {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Php => f.write_str("php"),
            Self::Node => f.write_str("node"),
        }
    }
}
impl ::std::str::FromStr for ProjectAppLanguage {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "php" => Ok(Self::Php),
            "node" => Ok(Self::Node),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectAppLanguage {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectAppLanguage {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "server: long-running web process; ssr: framework production server; static: files served by Caddy, no app process (FR-27)."]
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
pub enum ProjectAppType {
    #[serde(rename = "server")]
    Server,
    #[serde(rename = "ssr")]
    Ssr,
    #[serde(rename = "static")]
    Static,
}
impl ::std::fmt::Display for ProjectAppType {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Server => f.write_str("server"),
            Self::Ssr => f.write_str("ssr"),
            Self::Static => f.write_str("static"),
        }
    }
}
impl ::std::str::FromStr for ProjectAppType {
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
impl ::std::convert::TryFrom<&str> for ProjectAppType {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectAppType {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectBuild`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectBuild {
    #[doc = "\"generated\" uses the VELTRIX template (recorded in templates.lock). Otherwise a path to the user's own Dockerfile."]
    #[serde(default = "defaults::project_build_dockerfile")]
    pub dockerfile: ProjectBuildDockerfile,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub frontend: ::std::option::Option<ProjectBuildFrontend>,
    #[doc = "Node build script for ssr and static apps."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub script: ::std::option::Option<::std::string::String>,
    #[doc = "Build output directory for static apps (e.g. dist, .output/public, out)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub static_output: ::std::option::Option<CommonRelativePath>,
}
impl ::std::default::Default for ProjectBuild {
    fn default() -> Self {
        Self {
            dockerfile: defaults::project_build_dockerfile(),
            frontend: Default::default(),
            script: Default::default(),
            static_output: Default::default(),
        }
    }
}
#[doc = "\"generated\" uses the VELTRIX template (recorded in templates.lock). Otherwise a path to the user's own Dockerfile."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(untagged)]
pub enum ProjectBuildDockerfile {
    Variant0(ProjectBuildDockerfileVariant0),
    Variant1(CommonRelativePath),
}
impl ::std::fmt::Display for ProjectBuildDockerfile {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match self {
            Self::Variant0(x) => x.fmt(f),
            Self::Variant1(x) => x.fmt(f),
        }
    }
}
impl ::std::default::Default for ProjectBuildDockerfile {
    fn default() -> Self {
        ProjectBuildDockerfile::Variant0(ProjectBuildDockerfileVariant0::Generated)
    }
}
impl ::std::convert::From<ProjectBuildDockerfileVariant0> for ProjectBuildDockerfile {
    fn from(value: ProjectBuildDockerfileVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<CommonRelativePath> for ProjectBuildDockerfile {
    fn from(value: CommonRelativePath) -> Self {
        Self::Variant1(value)
    }
}
#[doc = "`ProjectBuildDockerfileVariant0`"]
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
pub enum ProjectBuildDockerfileVariant0 {
    #[serde(rename = "generated")]
    Generated,
}
impl ::std::fmt::Display for ProjectBuildDockerfileVariant0 {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Generated => f.write_str("generated"),
        }
    }
}
impl ::std::str::FromStr for ProjectBuildDockerfileVariant0 {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "generated" => Ok(Self::Generated),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectBuildDockerfileVariant0 {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectBuildDockerfileVariant0 {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "Frontend asset build for server apps (e.g. Laravel + Vite)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectBuildFrontend {
    pub script: ::std::string::String,
}
#[doc = "Database migration tool. Destructive-change analysis is Laravel-only in the MVP; other tools are 'risk unknown – review required' (FR-27)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectMigrations {
    #[doc = "Where migration files live, for the deployment diff."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub paths: ::std::vec::Vec<CommonRelativePath>,
    #[doc = "Name of the release task that runs migrations."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub release_task: ::std::option::Option<CommonIdentifier>,
    pub tool: ProjectMigrationsTool,
}
#[doc = "`ProjectMigrationsTool`"]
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
pub enum ProjectMigrationsTool {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "laravel")]
    Laravel,
    #[serde(rename = "prisma")]
    Prisma,
    #[serde(rename = "typeorm")]
    Typeorm,
    #[serde(rename = "knex")]
    Knex,
    #[serde(rename = "sequelize")]
    Sequelize,
    #[serde(rename = "drizzle")]
    Drizzle,
    #[serde(rename = "custom")]
    Custom,
}
impl ::std::fmt::Display for ProjectMigrationsTool {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::None => f.write_str("none"),
            Self::Laravel => f.write_str("laravel"),
            Self::Prisma => f.write_str("prisma"),
            Self::Typeorm => f.write_str("typeorm"),
            Self::Knex => f.write_str("knex"),
            Self::Sequelize => f.write_str("sequelize"),
            Self::Drizzle => f.write_str("drizzle"),
            Self::Custom => f.write_str("custom"),
        }
    }
}
impl ::std::str::FromStr for ProjectMigrationsTool {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "none" => Ok(Self::None),
            "laravel" => Ok(Self::Laravel),
            "prisma" => Ok(Self::Prisma),
            "typeorm" => Ok(Self::Typeorm),
            "knex" => Ok(Self::Knex),
            "sequelize" => Ok(Self::Sequelize),
            "drizzle" => Ok(Self::Drizzle),
            "custom" => Ok(Self::Custom),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectMigrationsTool {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectMigrationsTool {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectPackageManagers`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectPackageManagers {
    #[doc = "Frozen-lockfile installs are always used. Bun is R2."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub node: ::std::option::Option<ProjectPackageManagersNode>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub php: ::std::option::Option<ProjectPackageManagersPhp>,
}
#[doc = "Frozen-lockfile installs are always used. Bun is R2."]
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
pub enum ProjectPackageManagersNode {
    #[serde(rename = "npm")]
    Npm,
    #[serde(rename = "pnpm")]
    Pnpm,
    #[serde(rename = "yarn")]
    Yarn,
}
impl ::std::fmt::Display for ProjectPackageManagersNode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Npm => f.write_str("npm"),
            Self::Pnpm => f.write_str("pnpm"),
            Self::Yarn => f.write_str("yarn"),
        }
    }
}
impl ::std::str::FromStr for ProjectPackageManagersNode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "npm" => Ok(Self::Npm),
            "pnpm" => Ok(Self::Pnpm),
            "yarn" => Ok(Self::Yarn),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectPackageManagersNode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectPackageManagersNode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectPackageManagersPhp`"]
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
pub enum ProjectPackageManagersPhp {
    #[serde(rename = "composer")]
    Composer,
}
impl ::std::fmt::Display for ProjectPackageManagersPhp {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Composer => f.write_str("composer"),
        }
    }
}
impl ::std::str::FromStr for ProjectPackageManagersPhp {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "composer" => Ok(Self::Composer),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectPackageManagersPhp {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectPackageManagersPhp {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectProcesses`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectProcesses {
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub release_tasks: ::std::vec::Vec<ProjectReleaseTask>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub scheduler: ::std::option::Option<ProjectScheduler>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub web: ::std::option::Option<ProjectWebProcess>,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub workers: ::std::vec::Vec<ProjectWorker>,
}
#[doc = "`ProjectReleaseTask`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectReleaseTask {
    pub command: CommonArgv,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    pub name: CommonIdentifier,
    #[doc = "before_activate runs in a one-off container from the new image before traffic switches (PRD §16.3 step 8)."]
    #[serde(default = "defaults::project_release_task_phase")]
    pub phase: ProjectReleaseTaskPhase,
    #[serde(default = "defaults::project_release_task_timeout")]
    pub timeout: CommonDuration,
    #[doc = "True for migrations and seeders. Triggers the backup policy."]
    #[serde(default)]
    pub touches_database: bool,
}
#[doc = "before_activate runs in a one-off container from the new image before traffic switches (PRD §16.3 step 8)."]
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
pub enum ProjectReleaseTaskPhase {
    #[serde(rename = "before_activate")]
    BeforeActivate,
    #[serde(rename = "after_activate")]
    AfterActivate,
}
impl ::std::fmt::Display for ProjectReleaseTaskPhase {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::BeforeActivate => f.write_str("before_activate"),
            Self::AfterActivate => f.write_str("after_activate"),
        }
    }
}
impl ::std::str::FromStr for ProjectReleaseTaskPhase {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "before_activate" => Ok(Self::BeforeActivate),
            "after_activate" => Ok(Self::AfterActivate),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectReleaseTaskPhase {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectReleaseTaskPhase {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for ProjectReleaseTaskPhase {
    fn default() -> Self {
        ProjectReleaseTaskPhase::BeforeActivate
    }
}
#[doc = "`ProjectScheduler`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectScheduler {
    pub command: CommonArgv,
    #[doc = "process: a long-running scheduler (e.g. artisan schedule:work); cron: the command runs every minute from a timer."]
    pub mode: ProjectSchedulerMode,
}
#[doc = "process: a long-running scheduler (e.g. artisan schedule:work); cron: the command runs every minute from a timer."]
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
pub enum ProjectSchedulerMode {
    #[serde(rename = "process")]
    Process,
    #[serde(rename = "cron")]
    Cron,
}
impl ::std::fmt::Display for ProjectSchedulerMode {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Process => f.write_str("process"),
            Self::Cron => f.write_str("cron"),
        }
    }
}
impl ::std::str::FromStr for ProjectSchedulerMode {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "process" => Ok(Self::Process),
            "cron" => Ok(Self::Cron),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for ProjectSchedulerMode {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for ProjectSchedulerMode {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
#[doc = "`ProjectSchemaVersion`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct ProjectSchemaVersion(i64);
impl ::std::ops::Deref for ProjectSchemaVersion {
    type Target = i64;
    fn deref(&self) -> &i64 {
        &self.0
    }
}
impl ::std::convert::From<ProjectSchemaVersion> for i64 {
    fn from(value: ProjectSchemaVersion) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for ProjectSchemaVersion {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<i64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<i64> for ProjectSchemaVersion {
    type Error = self::error::ConversionError;
    fn try_from(value: i64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_i64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for ProjectSchemaVersion {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<i64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "Security settings for the project's own files (E18-07)."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectSecurity {
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub secret_scan: ::std::option::Option<ProjectSecuritySecretScan>,
}
#[doc = "`ProjectSecuritySecretScan`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectSecuritySecretScan {
    #[doc = "Paths whose pre-build secret scan findings are intended (test certificates, example keys). Their findings are still listed, marked as ignored, and never block. Adding one is a security-sensitive change (Engine Service Specification §6.5)."]
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub ignore: ::std::vec::Vec<CommonGlobPattern>,
}
#[doc = "`ProjectWebProcess`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectWebProcess {
    #[doc = "Overrides the image's default command."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub command: ::std::option::Option<CommonArgv>,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub health_check: ::std::option::Option<CommonHealthCheck>,
    pub port: i64,
    #[doc = "Whether the app can run two versions side by side during the switch. If false, VELTRIX states a short restart before approval (PRD §16.3 step 9)."]
    #[serde(default = "defaults::default_bool::<true>")]
    pub zero_downtime: bool,
}
#[doc = "`ProjectWorker`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ProjectWorker {
    pub command: CommonArgv,
    #[serde(default = "defaults::default_u64::<i64, 1>")]
    pub count: i64,
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<CommonDescription>,
    pub name: CommonIdentifier,
    #[serde(default, skip_serializing_if = "::std::vec::Vec::is_empty")]
    pub queues: ::std::vec::Vec<::std::string::String>,
    #[doc = "How long a worker gets to finish its current job on restart."]
    #[serde(default = "defaults::project_worker_stop_grace")]
    pub stop_grace: CommonDuration,
}
#[doc = "Which template versions generated which files, so upgrades can be offered as a diff and hand edits detected (FR-25). JSON despite the .lock extension. Written only by the engine."]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TemplatesLock {
    #[serde(
        rename = "$schema",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub schema: ::std::option::Option<CommonSchemaRef>,
    pub schema_version: TemplatesLockSchemaVersion,
    pub templates: ::std::vec::Vec<TemplatesLockTemplateEntry>,
}
#[doc = "`TemplatesLockSchemaVersion`"]
#[derive(:: serde :: Serialize, Clone, Debug)]
#[serde(transparent)]
pub struct TemplatesLockSchemaVersion(i64);
impl ::std::ops::Deref for TemplatesLockSchemaVersion {
    type Target = i64;
    fn deref(&self) -> &i64 {
        &self.0
    }
}
impl ::std::convert::From<TemplatesLockSchemaVersion> for i64 {
    fn from(value: TemplatesLockSchemaVersion) -> Self {
        value.0
    }
}
impl ::std::str::FromStr for TemplatesLockSchemaVersion {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value
            .parse::<i64>()
            .map_err(|e| ::std::string::ToString::to_string(&e).into())
            .and_then(Self::try_from)
    }
}
impl ::std::convert::TryFrom<i64> for TemplatesLockSchemaVersion {
    type Error = self::error::ConversionError;
    fn try_from(value: i64) -> ::std::result::Result<Self, self::error::ConversionError> {
        if ![1_i64].contains(&value) {
            Err("invalid value".into())
        } else {
            Ok(Self(value))
        }
    }
}
impl<'de> ::serde::Deserialize<'de> for TemplatesLockSchemaVersion {
    fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
    where
        D: ::serde::Deserializer<'de>,
    {
        Self::try_from(<i64>::deserialize(deserializer)?)
            .map_err(|e| <D::Error as ::serde::de::Error>::custom(e.to_string()))
    }
}
#[doc = "`TemplatesLockTemplateEntry`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TemplatesLockTemplateEntry {
    pub files: ::std::vec::Vec<TemplatesLockTemplateEntryFilesItem>,
    #[doc = "Template ID from a pack, e.g. laravel/dockerfile, node/compose, caddy/site."]
    pub id: ::std::string::String,
    #[doc = "SHA-256 of the canonical template inputs (profile, dependency and environment values used)."]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    pub inputs_hash: ::std::option::Option<::std::string::String>,
    pub version: ::std::string::String,
}
#[doc = "`TemplatesLockTemplateEntryFilesItem`"]
#[derive(:: serde :: Deserialize, :: serde :: Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TemplatesLockTemplateEntryFilesItem {
    pub path: CommonRelativePath,
    #[doc = "Hash of the file as generated. A different hash on disk means it was edited by hand."]
    pub sha256: ::std::string::String,
    #[doc = "generated: managed by VELTRIX. ejected: the user took ownership; VELTRIX never overwrites it and offers upgrades as a suggestion only."]
    #[serde(default = "defaults::templates_lock_template_entry_files_item_status")]
    pub status: TemplatesLockTemplateEntryFilesItemStatus,
}
#[doc = "generated: managed by VELTRIX. ejected: the user took ownership; VELTRIX never overwrites it and offers upgrades as a suggestion only."]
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
pub enum TemplatesLockTemplateEntryFilesItemStatus {
    #[serde(rename = "generated")]
    Generated,
    #[serde(rename = "ejected")]
    Ejected,
}
impl ::std::fmt::Display for TemplatesLockTemplateEntryFilesItemStatus {
    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        match *self {
            Self::Generated => f.write_str("generated"),
            Self::Ejected => f.write_str("ejected"),
        }
    }
}
impl ::std::str::FromStr for TemplatesLockTemplateEntryFilesItemStatus {
    type Err = self::error::ConversionError;
    fn from_str(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        match value {
            "generated" => Ok(Self::Generated),
            "ejected" => Ok(Self::Ejected),
            _ => Err("invalid value".into()),
        }
    }
}
impl ::std::convert::TryFrom<&str> for TemplatesLockTemplateEntryFilesItemStatus {
    type Error = self::error::ConversionError;
    fn try_from(value: &str) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::convert::TryFrom<::std::string::String> for TemplatesLockTemplateEntryFilesItemStatus {
    type Error = self::error::ConversionError;
    fn try_from(
        value: ::std::string::String,
    ) -> ::std::result::Result<Self, self::error::ConversionError> {
        value.parse()
    }
}
impl ::std::default::Default for TemplatesLockTemplateEntryFilesItemStatus {
    fn default() -> Self {
        TemplatesLockTemplateEntryFilesItemStatus::Generated
    }
}
#[doc = " Generation of default values for serde."]
pub mod defaults {
    pub(super) fn default_bool<const V: bool>() -> bool {
        V
    }
    pub(super) fn default_u64<T, const V: u64>() -> T
    where
        T: ::std::convert::TryFrom<u64>,
        <T as ::std::convert::TryFrom<u64>>::Error: ::std::fmt::Debug,
    {
        T::try_from(V).unwrap()
    }
    pub(super) fn common_health_check_expected_status() -> ::std::vec::Vec<i64> {
        vec![200_i64]
    }
    pub(super) fn common_health_check_interval() -> super::CommonDuration {
        super::CommonDuration("5s".to_string())
    }
    pub(super) fn common_health_check_path() -> ::std::string::String {
        "/".to_string()
    }
    pub(super) fn common_health_check_start_period() -> super::CommonDuration {
        super::CommonDuration("10s".to_string())
    }
    pub(super) fn common_health_check_timeout() -> super::CommonDuration {
        super::CommonDuration("5s".to_string())
    }
    pub(super) fn dependencies_runtime_update_policy() -> super::DependenciesRuntimeUpdatePolicy {
        super::DependenciesRuntimeUpdatePolicy::Patch
    }
    pub(super) fn dependencies_service_update_policy() -> super::DependenciesServiceUpdatePolicy {
        super::DependenciesServiceUpdatePolicy::Manual
    }
    pub(super) fn environment_backup_policy_verify() -> super::EnvironmentBackupPolicyVerify {
        super::EnvironmentBackupPolicyVerify::Basic
    }
    pub(super) fn environment_proxy_engine() -> super::EnvironmentProxyEngine {
        super::EnvironmentProxyEngine::Caddy
    }
    pub(super) fn environment_proxy_tls() -> super::EnvironmentProxyTls {
        super::EnvironmentProxyTls::AcmeHttp01
    }
    pub(super) fn environment_secret_declaration_as() -> super::EnvironmentSecretDeclarationAs {
        super::EnvironmentSecretDeclarationAs::Env
    }
    pub(super) fn pipeline_concurrency() -> super::PipelineConcurrency {
        super::PipelineConcurrency::Queue
    }
    pub(super) fn pipeline_approval_stage_approval_self_approval(
    ) -> super::PipelineApprovalStageApprovalSelfApproval {
        super::PipelineApprovalStageApprovalSelfApproval::AllowedWhenSolo
    }
    pub(super) fn pipeline_image_build_stage_context() -> super::CommonRelativePath {
        super::CommonRelativePath(".".to_string())
    }
    pub(super) fn pipeline_retry_on() -> super::PipelineRetryOn {
        super::PipelineRetryOn::Infrastructure
    }
    pub(super) fn pipeline_stage_secret_object_as() -> super::PipelineStageSecretObjectAs {
        super::PipelineStageSecretObjectAs::Env
    }
    pub(super) fn pipeline_stage_variant3_context() -> super::CommonRelativePath {
        super::CommonRelativePath(".".to_string())
    }
    pub(super) fn pipeline_stage_variant5_approval_self_approval(
    ) -> super::PipelineStageVariant5ApprovalSelfApproval {
        super::PipelineStageVariant5ApprovalSelfApproval::AllowedWhenSolo
    }
    pub(super) fn pipeline_trigger_variant1_interval() -> super::CommonDuration {
        super::CommonDuration("5m".to_string())
    }
    pub(super) fn pipeline_trigger_variant1_remote() -> ::std::string::String {
        "origin".to_string()
    }
    pub(super) fn pipeline_trigger_variant3_catch_up() -> super::PipelineTriggerVariant3CatchUp {
        super::PipelineTriggerVariant3CatchUp::None
    }
    pub(super) fn pipeline_trigger_variant3_ref() -> ::std::string::String {
        "HEAD".to_string()
    }
    pub(super) fn pipeline_when_status() -> super::PipelineWhenStatus {
        super::PipelineWhenStatus::OnSuccess
    }
    pub(super) fn project_root() -> super::CommonRelativePath {
        super::CommonRelativePath(".".to_string())
    }
    pub(super) fn project_build_dockerfile() -> super::ProjectBuildDockerfile {
        super::ProjectBuildDockerfile::Variant0(super::ProjectBuildDockerfileVariant0::Generated)
    }
    pub(super) fn project_release_task_phase() -> super::ProjectReleaseTaskPhase {
        super::ProjectReleaseTaskPhase::BeforeActivate
    }
    pub(super) fn project_release_task_timeout() -> super::CommonDuration {
        super::CommonDuration("10m".to_string())
    }
    pub(super) fn project_worker_stop_grace() -> super::CommonDuration {
        super::CommonDuration("30s".to_string())
    }
    pub(super) fn templates_lock_template_entry_files_item_status(
    ) -> super::TemplatesLockTemplateEntryFilesItemStatus {
        super::TemplatesLockTemplateEntryFilesItemStatus::Generated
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
