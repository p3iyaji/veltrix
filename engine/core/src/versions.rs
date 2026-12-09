//! Version constraints (Catalogue Spec §9; E12-04, owner decisions 2026-12-09).
//!
//! - [`composer`]: Composer's semantics (`composer/semver` 3.6.0), for PHP and Composer
//!   packages. Branch constraints (`dev-main`) and aliases (`… as 1.0.0`) are refused as not
//!   being version ranges; stability flags (`@dev`) are accepted and ignored.
//! - [`npm`]: npm's semantics (`node-semver` 7.8.6, default options), for Node and npm packages.
//! - [`interval`]: the interval sets both produce, so intersection and "satisfies" work the same
//!   way for every runtime.
//!
//! Both are checked against their upstream test data (`tests/version_constraints.rs`), and the
//! set operations by seeded property tests.

pub mod composer;
pub mod interval;
pub mod npm;

/// Why a constraint or version couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// Not a valid version or constraint.
    Invalid(String),
    /// A form VELTRIX doesn't treat as a version range: a branch or an alias.
    Unsupported(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(m) => write!(f, "{m}"),
            Self::Unsupported(m) => write!(f, "{m} isn't a version range"),
        }
    }
}
