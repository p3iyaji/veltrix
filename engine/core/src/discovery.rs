//! Project discovery (Project Discovery Specification; E14).
//!
//! Discovery turns a folder of code into a proposed application profile, statically: it parses
//! and pattern-matches, and never runs anything from the repository, contacts the network or
//! reads secret values (SR-04, Discovery Spec §4).
//!
//! - [`index`]: the bounded, safe walk that classifies the project's files (§5; E14-01).

pub mod index;
