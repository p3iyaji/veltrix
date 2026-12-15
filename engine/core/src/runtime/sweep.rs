//! Orphan clean-up (Engine Spec §8.4; E06-05).
//!
//! At start-up (once a runtime is detected) and every [`SWEEP_EVERY`], the engine removes the
//! containers, networks and volumes **of this install** that nothing needs any more:
//!
//! - labelled with a job (`dev.veltrix.job`, else `dev.veltrix.run`) that is finished, or that
//!   this database doesn't know (a reset database, a job row pruned by retention);
//! - left by the capability check (`dev.veltrix.probe`) more than [`PROBE_MAX_AGE`] ago.
//!
//! **Only this install's** (owner decision 2026-12-02): everything the engine creates carries
//! `dev.veltrix.install=<label>`, a hash of the install's random `install_id`, and the sweep
//! lists nothing else. On a runtime shared by several OS users or VELTRIX installs, nobody
//! removes another's running containers. Unlabelled resources are never touched; neither are
//! this install's resources whose job is still running (or `interrupted`, which restart
//! recovery handles).

use std::collections::HashMap;
use std::time::Duration;

use bollard::Docker;
use bollard::query_parameters::{
    ListContainersOptions, ListNetworksOptions, ListVolumesOptions, RemoveContainerOptions,
};
use sha2::{Digest, Sha256};

use super::check::LABEL as LABEL_PROBE;
use super::container::{LABEL_INSTALL, LABEL_JOB, LABEL_RUN};
use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;
use crate::ipc::secret::{hex, os_random, parse_uuid};

pub const SWEEP_EVERY: Duration = Duration::from_secs(60 * 60);
/// Capability-check resources older than this are leftovers of an interrupted check.
pub const PROBE_MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// This install's label value: the first 32 hex digits of a SHA-256 of `install_id`, which is
/// created (random, 16 bytes) on first use and kept in `engine_meta`.
pub async fn install_label(database: &Database) -> Result<String, DbError> {
    let mut bytes = [0u8; 16];
    os_random(&mut bytes).map_err(|e| DbError::Sqlite(to_sql_error(e)))?;
    let fresh = hex(&bytes);
    let id: String = database
        .write(move |tx| {
            tx.execute(
                "INSERT OR IGNORE INTO engine_meta (key, value) VALUES ('install_id', ?1)",
                [fresh],
            )?;
            tx.query_row(
                "SELECT value FROM engine_meta WHERE key = 'install_id'",
                [],
                |r| r.get(0),
            )
        })
        .await?;
    let digest = hex(&Sha256::digest(format!("veltrix-install:{id}").as_bytes()));
    Ok(digest[..32].to_owned())
}

fn to_sql_error(e: std::io::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

/// What a resource belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Job([u8; 16]),
    Probe,
    /// This install's label but no job: left alone.
    Unknown,
}

pub fn owner(labels: &HashMap<String, String>) -> Owner {
    if labels.contains_key(LABEL_PROBE) {
        return Owner::Probe;
    }
    [LABEL_JOB, LABEL_RUN]
        .iter()
        .find_map(|l| labels.get(*l).and_then(|v| parse_uuid(v)))
        .map_or(Owner::Unknown, Owner::Job)
}

/// What a sweep did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Swept {
    pub removed: usize,
    pub kept: usize,
}

/// Whether job `id` no longer needs its resources: finished, or unknown here.
async fn done(database: &Database, id: [u8; 16]) -> Result<bool, DbError> {
    let finished: Option<bool> = database
        .read(move |c| {
            use rusqlite::OptionalExtension;
            c.query_row(
                "SELECT finished_at IS NOT NULL FROM jobs WHERE id = ?1",
                [id.as_slice()],
                |r| r.get(0),
            )
            .optional()
        })
        .await?;
    Ok(finished.unwrap_or(true))
}

/// Seconds since the Unix epoch of an RFC 3339 time (`2026-12-02T10:30:00.5+01:00`, `…Z`);
/// fractions are dropped. `None` if it doesn't parse.
pub fn epoch_secs(t: &str) -> Option<i64> {
    let b = t.as_bytes();
    let num = |r: std::ops::Range<usize>| -> Option<i64> { t.get(r)?.parse().ok() };
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') {
        return None;
    }
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    // Skip a fraction, then read the zone.
    let mut i = 19;
    if b.get(i) == Some(&b'.') {
        i += 1;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    }
    let offset = match b.get(i)? {
        b'Z' | b'z' if i + 1 == b.len() => 0,
        sign @ (b'+' | b'-') if i + 6 == b.len() && b[i + 3] == b':' => {
            let m = num(i + 1..i + 3)? * 60 + num(i + 4..i + 6)?;
            if *sign == b'+' { m * 60 } else { -m * 60 }
        }
        _ => return None,
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + sec - offset)
}

/// Whether a resource with these labels, created at `created` (RFC 3339; containers pass the
/// time converted), should go. Probe resources go once older than `probe_cutoff`.
async fn should_remove(
    database: &Database,
    labels: &HashMap<String, String>,
    created: Option<&str>,
    probe_cutoff: &str,
) -> Result<bool, DbError> {
    Ok(match owner(labels) {
        Owner::Job(id) => done(database, id).await?,
        Owner::Probe => match (created.and_then(epoch_secs), epoch_secs(probe_cutoff)) {
            (Some(c), Some(cut)) => c < cut,
            _ => false,
        },
        Owner::Unknown => false,
    })
}

/// One sweep. Failures to list or remove are logged and skipped.
pub async fn sweep(docker: &Docker, database: &Database, install: &str) -> Result<Swept, DbError> {
    let cutoff = rfc3339_utc_millis(now_millis().saturating_sub(PROBE_MAX_AGE.as_millis() as u64));
    let filter = HashMap::from([(
        "label".to_owned(),
        vec![format!("{LABEL_INSTALL}={install}")],
    )]);
    let mut swept = Swept::default();

    let containers = docker
        .list_containers(Some(ListContainersOptions {
            all: true,
            filters: Some(filter.clone()),
            ..Default::default()
        }))
        .await
        .unwrap_or_default();
    for c in containers {
        let labels = c.labels.unwrap_or_default();
        let created = c
            .created
            .map(|secs| rfc3339_utc_millis(u64::try_from(secs).unwrap_or(0) * 1000));
        if should_remove(database, &labels, created.as_deref(), &cutoff).await? {
            let Some(id) = c.id else { continue };
            let gone = docker
                .remove_container(
                    &id,
                    Some(RemoveContainerOptions {
                        force: true,
                        // With the image's anonymous volumes (a database's `VOLUME`);
                        // named volumes stay.
                        v: true,
                        ..Default::default()
                    }),
                )
                .await;
            swept.removed += usize::from(gone.is_ok());
        } else {
            swept.kept += 1;
        }
    }

    let networks = docker
        .list_networks(Some(ListNetworksOptions {
            filters: Some(filter.clone()),
        }))
        .await
        .unwrap_or_default();
    for n in networks {
        let labels = n.labels.unwrap_or_default();
        if should_remove(database, &labels, n.created.as_deref(), &cutoff).await? {
            let Some(name) = n.name else { continue };
            swept.removed += usize::from(docker.remove_network(&name).await.is_ok());
        } else {
            swept.kept += 1;
        }
    }

    let volumes = docker
        .list_volumes(Some(ListVolumesOptions {
            filters: Some(filter),
        }))
        .await
        .ok()
        .and_then(|v| v.volumes)
        .unwrap_or_default();
    for v in volumes {
        if should_remove(database, &v.labels, v.created_at.as_deref(), &cutoff).await? {
            let gone = docker
                .remove_volume(
                    &v.name,
                    None::<bollard::query_parameters::RemoveVolumeOptions>,
                )
                .await;
            swept.removed += usize::from(gone.is_ok());
        } else {
            swept.kept += 1;
        }
    }
    Ok(swept)
}

#[cfg(test)]
mod tests;
