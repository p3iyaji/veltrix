//! Project discovery (Project Discovery Specification; E14).
//!
//! Discovery turns a folder of code into a proposed application profile, statically: it parses
//! and pattern-matches, and never runs anything from the repository, contacts the network or
//! reads secret values (SR-04, Discovery Spec §4).
//!
//! - [`index`]: the bounded, safe walk that classifies the project's files (§5; E14-01).
//! - [`detectors`]: declarative detectors that turn files into facts (§6; E14-02), with the
//!   safe readers they use: [`formats`] (JSON, TOML), [`yaml`] and [`env`].
//! - [`parsers`]: lock files, Compose files and Dockerfiles (§6.2; E14-03); they answer the
//!   detectors' `lock` matcher.
//! - [`resolve`]: facts into a proposed profile, with provenance, confidence, candidates and
//!   what needs confirming (§7, §8; E14-04).
//! - [`envvars`]: environment variables and secrets for the environment skeletons (§12;
//!   E15-03).
//! - [`laravel`]: the Laravel pack's resolver: processes and services (§9.2–§9.3; E15-02).
//! - [`hints`]: existing Dockerfiles, Compose, CI and deploy files as hints (§11; E14-09).
//! - [`proxies`]: the trusted-proxies change and the CSRF rename warning (§9.2a; E15-08).
//! - [`node`]: the Node.js package manager (§10.1; E16-01).
//! - [`monorepo`]: workspaces and their app candidates (§8.4; E14-06).
//! - [`hostile`]: the hostile fixtures discovery is tested against (§19.2; E14-08).
//! - [`run`]: the `discovery.run` job, its result (§17) and the stored profile versions
//!   (E14-05).

pub mod detectors;
pub mod env;
pub mod envvars;
pub mod formats;
pub mod hints;
pub mod hostile;
pub mod index;
pub mod laravel;
pub mod monorepo;
pub mod node;
pub mod parsers;
pub mod proxies;
pub mod resolve;
pub mod run;
pub mod yaml;

#[cfg(test)]
mod golden_tests;
#[cfg(test)]
mod laravel_tests;
