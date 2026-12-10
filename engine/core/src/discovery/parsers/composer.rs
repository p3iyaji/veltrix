//! `composer.lock` (Discovery Spec §6.2 `composer_lock`; E14-03).
//!
//! Read straight into small records (each package's name, version and `require`); everything
//! else is skipped as it is read. Direct dependencies are the names in `composer.json`'s
//! `require` and `require-dev` (not `php`, `ext-*`, `lib-*` or `composer-*`).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;

use super::{Lock, Resolved, plain_version};

#[derive(Deserialize)]
struct LockFile {
    #[serde(default)]
    packages: Vec<Package>,
    #[serde(default, rename = "packages-dev")]
    packages_dev: Vec<Package>,
    /// An object, or `[]` when empty.
    #[serde(default)]
    platform: Value,
    #[serde(default, rename = "platform-overrides")]
    platform_overrides: Value,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
    #[serde(default)]
    require: Value,
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    require: Value,
    #[serde(default, rename = "require-dev")]
    require_dev: Value,
}

/// What discovery reads from `composer.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Composer {
    pub lock: Lock,
    /// `platform`: what the root package requires of the platform (`php`, `ext-intl`, …).
    pub platform: BTreeMap<String, String>,
    /// `platform-overrides`: versions `config.platform` pretends are installed.
    pub platform_overrides: BTreeMap<String, String>,
    /// Every `ext-*` any locked package or the platform requires, without the prefix.
    pub extensions: BTreeSet<String>,
}

fn strings(v: &Value) -> BTreeMap<String, String> {
    v.as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

/// A platform requirement rather than a package.
fn platform_name(name: &str) -> bool {
    name == "php"
        || name.starts_with("php-")
        || name.starts_with("ext-")
        || name.starts_with("lib-")
        || name.starts_with("composer-")
}

/// Parses `composer.lock`, with `composer.json` to know the direct dependencies.
pub fn parse(lock: &[u8], manifest: Option<&[u8]>) -> Result<Composer, String> {
    let file: LockFile = serde_json::from_slice(lock).map_err(|e| e.to_string())?;
    let direct: BTreeSet<String> = match manifest {
        Some(m) => {
            let m: Manifest =
                serde_json::from_slice(m).map_err(|e| format!("composer.json: {e}"))?;
            strings(&m.require)
                .into_keys()
                .chain(strings(&m.require_dev).into_keys())
                .filter(|n| !platform_name(n))
                .map(|n| n.to_ascii_lowercase())
                .collect()
        }
        None => BTreeSet::new(),
    };
    let mut out = Composer {
        platform: strings(&file.platform),
        platform_overrides: strings(&file.platform_overrides),
        ..Composer::default()
    };
    for (section, list) in [
        ("packages", &file.packages),
        ("packages-dev", &file.packages_dev),
    ] {
        for (i, p) in list.iter().enumerate() {
            for req in strings(&p.require).keys() {
                if let Some(ext) = req.strip_prefix("ext-") {
                    out.extensions.insert(ext.to_ascii_lowercase());
                }
            }
            let name = p.name.to_ascii_lowercase();
            if direct.contains(&name) {
                out.lock.direct.entry(name).or_insert(Resolved {
                    version: plain_version(&p.version),
                    line: None,
                    pointer: Some(format!("/{section}/{i}/version")),
                });
            }
        }
    }
    for req in out.platform.keys() {
        if let Some(ext) = req.strip_prefix("ext-") {
            out.extensions.insert(ext.to_ascii_lowercase());
        }
    }
    Ok(out)
}
