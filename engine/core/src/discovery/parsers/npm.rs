//! `package-lock.json` v2 and v3 (Discovery Spec §6.2 `npm_lock`; E14-03).
//!
//! Only these entries of `packages` are read: the root (`""`) and workspace members
//! (`apps/web`), whose dependency lists say what each depends on directly, and the
//! `node_modules/<name>` installs at the top or directly under a member, whose `version` is what
//! those resolve to. Every other entry is skipped as it is read.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Deserialize;
use serde::de::{IgnoredAny, MapAccess, Visitor};

use super::{Lock, Resolved};

#[derive(Deserialize)]
struct LockFile {
    #[serde(rename = "lockfileVersion")]
    lockfile_version: u64,
    #[serde(default)]
    packages: Packages,
}

#[derive(Deserialize, Default)]
struct Root {
    #[serde(default)]
    dependencies: BTreeMap<String, IgnoredAny>,
    #[serde(default, rename = "devDependencies")]
    dev: BTreeMap<String, IgnoredAny>,
    #[serde(default, rename = "optionalDependencies")]
    optional: BTreeMap<String, IgnoredAny>,
}

#[derive(Deserialize)]
struct Top {
    #[serde(default)]
    version: Option<String>,
}

#[derive(Default)]
struct Packages {
    root: Root,
    /// Top-level installs: name → version.
    top: BTreeMap<String, String>,
    /// Workspace members' entries (`apps/web`): their own dependency lists.
    members: BTreeMap<String, Root>,
    /// A member's own installs (`apps/web/node_modules/<name>`): (member, name) → version.
    member_installs: BTreeMap<(String, String), String>,
}

impl<'de> Deserialize<'de> for Packages {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Packages;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("the packages object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Packages, A::Error> {
                let mut out = Packages::default();
                while let Some(key) = map.next_key::<String>()? {
                    if key.is_empty() {
                        out.root = map.next_value()?;
                    } else if let Some(name) = key.strip_prefix("node_modules/")
                        && !name.contains("/node_modules/")
                    {
                        let top: Top = map.next_value()?;
                        if let Some(v) = top.version {
                            out.top.insert(name.to_owned(), v);
                        }
                    } else if !key.contains("node_modules") {
                        out.members.insert(key, map.next_value()?);
                    } else if let Some((member, name)) = key.split_once("/node_modules/")
                        && !member.contains("node_modules")
                        && !name.contains("/node_modules/")
                    {
                        let top: Top = map.next_value()?;
                        if let Some(v) = top.version {
                            out.member_installs
                                .insert((member.to_owned(), name.to_owned()), v);
                        }
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                Ok(out)
            }
        }
        d.deserialize_map(V)
    }
}

/// Parses `package-lock.json` (or `npm-shrinkwrap.json`), versions 2 and 3, for the project
/// at the lock file's folder, or for workspace `member` (`apps/web`, E14-06): its own
/// dependency lists, resolved to its own installs or else the hoisted top-level ones.
pub fn parse(lock: &[u8], member: Option<&str>) -> Result<Lock, String> {
    let file: LockFile = serde_json::from_slice(lock).map_err(|e| e.to_string())?;
    if !matches!(file.lockfile_version, 2 | 3) {
        return Err(format!(
            "lockfile version {} isn't supported (2 and 3 are)",
            file.lockfile_version
        ));
    }
    let p = file.packages;
    let root = match member {
        Some(m) => p
            .members
            .get(m)
            .ok_or_else(|| format!("it has no workspace member {m}"))?,
        None => &p.root,
    };
    let direct: BTreeSet<&String> = root
        .dependencies
        .keys()
        .chain(root.dev.keys())
        .chain(root.optional.keys())
        .collect();
    let mut out = Lock::default();
    for name in direct {
        let own = member.and_then(|m| {
            p.member_installs
                .get(&(m.to_owned(), name.clone()))
                .map(|v| (v, format!("{m}/node_modules/{name}")))
        });
        if let Some((v, key)) =
            own.or_else(|| p.top.get(name).map(|v| (v, format!("node_modules/{name}"))))
        {
            let token = key.replace('~', "~0").replace('/', "~1");
            out.direct.insert(
                name.clone(),
                Resolved {
                    version: v.clone(),
                    line: None,
                    pointer: Some(format!("/packages/{token}/version")),
                },
            );
        }
    }
    Ok(out)
}
