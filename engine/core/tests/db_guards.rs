//! The guard suite (SQLite Schema Specification §4, §13; backlog E05-01): the triggers in
//! migration V1 stop engine code from rewriting history.
//!
//! - Class A (append-only) and B (immutable): every update is rejected; deletes are rejected,
//!   except class A tables with a retention policy while the retention flag is on.
//! - Class C: every frozen column is rejected; set-once fields are rejected once set; terminal
//!   approval states are final; the current-state columns can still change; rows are never
//!   deleted.
//!
//! The frozen-column lists below are checked against the triggers' own SQL, so a trigger
//! change that this suite doesn't cover fails the suite instead of passing silently.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use rusqlite::Connection;

const ROWS: &str = include_str!("fixtures/guarded_rows.sql");

/// Class A tables that retention may prune (SQLite spec §9).
const APPEND_ONLY_PRUNABLE: &[&str] = &[
    "state_transitions",
    "audit_logs",
    "compatibility_reports",
    "compatibility_checks",
];
/// Class A tables kept indefinitely.
const APPEND_ONLY_KEPT: &[&str] = &[
    "audit_checkpoints",
    "deployment_steps",
    "change_plan_step_runs",
    "migration_records",
    "config_approvals",
];
/// Class B.
const IMMUTABLE: &[&str] = &[
    "releases",
    "readiness_reports",
    "deployment_diffs",
    "change_plan_steps",
];

/// Class C: (table, a row's id literal, frozen columns, set-once groups as (guard, columns)).
struct ClassC {
    table: &'static str,
    id: &'static str,
    frozen: &'static [&'static str],
    set_once: &'static [(&'static str, &'static [&'static str])],
    /// A state change that must stay allowed.
    allowed: &'static str,
}

const CLASS_C: &[ClassC] = &[
    ClassC {
        table: "jobs",
        id: "X'05050505050505050505050505050505'",
        frozen: &[
            "id",
            "kind",
            "parent_id",
            "project_id",
            "environment_id",
            "input_hash",
            "input",
            "commit_sha",
            "config_hash",
            "correlation_id",
            "created_at",
            "max_attempts",
            "timeout_ms",
        ],
        set_once: &[("finished_at", &["finished_at", "result", "error"])],
        allowed: "state = 'succeeded', attempt = 2, checkpoint = 'step-3', timeout_at = 'x'",
    },
    ClassC {
        table: "pipeline_runs",
        id: "X'05050505050505050505050505050505'",
        frozen: &[
            "id",
            "project_id",
            "number",
            "trigger_type",
            "commit_sha",
            "config_hash",
            "created_at",
        ],
        set_once: &[
            ("release_id", &["release_id"]),
            ("finished_at", &["finished_at"]),
        ],
        allowed: "state = 'succeeded'",
    },
    ClassC {
        table: "deployments",
        id: "X'06060606060606060606060606060606'",
        frozen: &[
            "id",
            "project_id",
            "environment_id",
            "server_id",
            "release_id",
            "kind",
            "method",
            "created_at",
        ],
        set_once: &[
            ("approval_id", &["approval_id"]),
            ("finished_at", &["finished_at"]),
        ],
        allowed: "state = 'readiness', failure_code = NULL",
    },
    ClassC {
        table: "approvals",
        id: "X'0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b'",
        frozen: &[
            "id",
            "subject_type",
            "subject_id",
            "bindings",
            "binding_hash",
            "requested_at",
        ],
        set_once: &[("decided_at", &["decided_at", "decided_by"])],
        allowed: "state = 'pending', expires_at = '2026-12-01T00:00:00.000Z'",
    },
    ClassC {
        table: "project_profile_versions",
        id: "X'19191919191919191919191919191919'",
        frozen: &["facts", "proposal", "project_id"],
        set_once: &[("confirmed_at", &["confirmed_at", "confirmed_config_hash"])],
        allowed: "head_sha = 'a1b2c3d'",
    },
    ClassC {
        table: "server_host_keys",
        id: "X'11111111111111111111111111111111'",
        frozen: &[
            "fingerprint_sha256",
            "public_key",
            "trusted_at",
            "server_id",
        ],
        set_once: &[("superseded_at", &["superseded_at"])],
        allowed: "key_type = 'ssh-ed25519'",
    },
    ClassC {
        table: "change_plans",
        id: "X'12121212121212121212121212121212'",
        frozen: &[
            "plan_hash",
            "server_id",
            "based_on_inspection_hash",
            "created_at",
        ],
        set_once: &[],
        allowed: "state = 'proposed', approval_id = X'0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b'",
    },
];

fn database() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    veltrix_core::db::migrate(&mut conn).unwrap();
    conn.execute_batch(ROWS).unwrap();
    conn
}

fn retention(conn: &Connection, on: bool) {
    conn.execute(
        "UPDATE engine_flags SET active = ?1 WHERE name = 'retention'",
        [on as i64],
    )
    .unwrap();
}

/// Runs `sql` in a savepoint that is always rolled back; returns the error message, if any.
fn attempt(conn: &Connection, sql: &str) -> Option<String> {
    conn.execute_batch("SAVEPOINT probe;").unwrap();
    let r = conn.execute_batch(sql).err().map(|e| e.to_string());
    conn.execute_batch("ROLLBACK TO probe; RELEASE probe;")
        .unwrap();
    r
}

fn first_column(conn: &Connection, table: &str) -> String {
    conn.query_row(
        &format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid LIMIT 1"),
        [],
        |r| r.get(0),
    )
    .unwrap()
}

/// An expression that gives `column` a different value of its declared type.
fn changed_value(conn: &Connection, table: &str, column: &str) -> String {
    let ty: String = conn
        .query_row(
            &format!("SELECT type FROM pragma_table_info('{table}') WHERE name = ?1"),
            [column],
            |r| r.get(0),
        )
        .unwrap();
    match ty.as_str() {
        "BLOB" => "randomblob(16)".into(),
        "INTEGER" => format!("coalesce({column}, 0) + 1"),
        _ => format!("coalesce({column}, '') || '.changed'"),
    }
}

fn guard(err: Option<String>) -> String {
    err.expect("the change was accepted, but a trigger should have rejected it")
}

fn is_guard_message(msg: &str) -> bool {
    ["append-only", "immutable", "history", "frozen columns"]
        .iter()
        .any(|g| msg.contains(g))
}

#[test]
fn the_fixture_covers_every_guarded_table() {
    let conn = database();
    for table in APPEND_ONLY_PRUNABLE
        .iter()
        .chain(APPEND_ONLY_KEPT)
        .chain(IMMUTABLE)
        .chain(CLASS_C.iter().map(|c| &c.table))
    {
        let n: i64 = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert!(n >= 1, "{table} needs a fixture row");
    }
}

#[test]
fn every_table_with_a_trigger_is_in_this_suite() {
    let conn = database();
    let mut stmt = conn
        .prepare("SELECT DISTINCT tbl_name FROM sqlite_schema WHERE type = 'trigger'")
        .unwrap();
    let guarded: BTreeSet<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let covered: BTreeSet<String> = APPEND_ONLY_PRUNABLE
        .iter()
        .chain(APPEND_ONLY_KEPT)
        .chain(IMMUTABLE)
        .map(|t| (*t).to_owned())
        .chain(CLASS_C.iter().map(|c| c.table.to_owned()))
        .collect();
    assert_eq!(guarded, covered);
}

#[test]
fn append_only_and_immutable_rows_are_never_updated() {
    let conn = database();
    for table in APPEND_ONLY_PRUNABLE
        .iter()
        .chain(APPEND_ONLY_KEPT)
        .chain(IMMUTABLE)
    {
        let c = first_column(&conn, table);
        for flag in [false, true] {
            retention(&conn, flag);
            let msg = guard(attempt(&conn, &format!("UPDATE {table} SET {c} = {c};")));
            assert!(is_guard_message(&msg), "{table}: {msg}");
        }
    }
}

#[test]
fn history_is_never_deleted_even_by_retention() {
    let conn = database();
    for table in APPEND_ONLY_KEPT
        .iter()
        .chain(IMMUTABLE)
        .chain(CLASS_C.iter().map(|c| &c.table))
    {
        for flag in [false, true] {
            retention(&conn, flag);
            let msg = guard(attempt(&conn, &format!("DELETE FROM {table};")));
            assert!(is_guard_message(&msg), "{table} (retention {flag}): {msg}");
        }
    }
}

#[test]
fn prunable_history_is_deleted_only_with_the_retention_flag() {
    let conn = database();
    for table in APPEND_ONLY_PRUNABLE {
        retention(&conn, false);
        let msg = guard(attempt(&conn, &format!("DELETE FROM {table};")));
        assert!(is_guard_message(&msg), "{table}: {msg}");
    }
    // The retention task's own transaction: checks before their report (foreign keys).
    retention(&conn, true);
    let pruned = attempt(
        &conn,
        "DELETE FROM state_transitions; DELETE FROM audit_logs;
         DELETE FROM compatibility_checks; DELETE FROM compatibility_reports;",
    );
    assert_eq!(pruned, None);
}

/// The columns a frozen trigger compares (`NEW.x IS NOT OLD.x`), from its SQL.
fn trigger_columns(conn: &Connection, table: &str) -> BTreeSet<String> {
    let sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE type = 'trigger' AND tbl_name = ?1
             AND name LIKE '%frozen'",
            [table],
            |r| r.get(0),
        )
        .unwrap();
    sql.split("NEW.")
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect()
        })
        .collect()
}

#[test]
fn the_column_lists_match_the_triggers() {
    let conn = database();
    for c in CLASS_C {
        let listed: BTreeSet<String> = c
            .frozen
            .iter()
            .chain(c.set_once.iter().flat_map(|(_, cols)| cols.iter()))
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(trigger_columns(&conn, c.table), listed, "{}", c.table);
    }
}

#[test]
fn frozen_columns_are_rejected_and_state_columns_still_change() {
    let conn = database();
    for c in CLASS_C {
        for col in c.frozen {
            let v = changed_value(&conn, c.table, col);
            let msg = guard(attempt(
                &conn,
                &format!("UPDATE {} SET {col} = {v} WHERE id = {};", c.table, c.id),
            ));
            assert!(msg.contains("frozen"), "{}.{col}: {msg}", c.table);
        }
        let ok = attempt(
            &conn,
            &format!("UPDATE {} SET {} WHERE id = {};", c.table, c.allowed, c.id),
        );
        assert_eq!(
            ok, None,
            "{}: the state section must stay writable",
            c.table
        );
    }
}

#[test]
fn set_once_fields_are_final() {
    let conn = database();
    // Values that satisfy the columns' checks and foreign keys when first set.
    let first = |table: &str, col: &str| -> String {
        match (table, col) {
            ("pipeline_runs", "release_id") => "X'08080808080808080808080808080808'".into(),
            (_, "result") | (_, "error") => "'{}'".into(),
            (_, "decided_by") => "'local-user'".into(),
            (_, "confirmed_config_hash") => "'sha256:cfg'".into(),
            _ => "'2026-11-30T10:00:00.000Z'".into(),
        }
    };
    for c in CLASS_C {
        for (guard_col, cols) in c.set_once {
            conn.execute_batch("SAVEPOINT once;").unwrap();
            // Setting the fields the first time is allowed (deployments.approval_id is set
            // by the fixture already).
            let already: bool = conn
                .query_row(
                    &format!(
                        "SELECT {guard_col} IS NOT NULL FROM {} WHERE id = {}",
                        c.table, c.id
                    ),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            if !already {
                let set: Vec<String> = cols
                    .iter()
                    .map(|col| format!("{col} = {}", first(c.table, col)))
                    .collect();
                conn.execute_batch(&format!(
                    "UPDATE {} SET {} WHERE id = {};",
                    c.table,
                    set.join(", "),
                    c.id
                ))
                .unwrap_or_else(|e| panic!("{}: first set of {guard_col}: {e}", c.table));
            }
            for col in *cols {
                let v = changed_value(&conn, c.table, col);
                let msg = guard(attempt(
                    &conn,
                    &format!("UPDATE {} SET {col} = {v} WHERE id = {};", c.table, c.id),
                ));
                assert!(msg.contains("frozen"), "{}.{col} after set: {msg}", c.table);
            }
            conn.execute_batch("ROLLBACK TO once; RELEASE once;")
                .unwrap();
        }
    }
}

#[test]
fn terminal_approval_states_are_final() {
    let conn = database();
    let id = "X'0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b'";
    for terminal in ["rejected", "expired", "invalidated", "consumed"] {
        conn.execute_batch("SAVEPOINT t;").unwrap();
        conn.execute_batch(&format!(
            "UPDATE approvals SET state = '{terminal}' WHERE id = {id};"
        ))
        .unwrap();
        let msg = guard(attempt(
            &conn,
            &format!("UPDATE approvals SET state = 'approved' WHERE id = {id};"),
        ));
        assert!(msg.contains("terminal state"), "{terminal}: {msg}");
        conn.execute_batch("ROLLBACK TO t; RELEASE t;").unwrap();
    }
}

#[test]
fn malformed_ids_and_json_are_rejected() {
    let conn = database();
    let short_id = attempt(
        &conn,
        "INSERT INTO workspaces (id, name, created_at) VALUES (X'0102', 'x', '2026-11-30T00:00:00.000Z');",
    );
    assert!(short_id.unwrap().contains("CHECK"));
    let bad_json = attempt(
        &conn,
        "INSERT INTO settings (scope, key, value, updated_at) VALUES ('global', 'k', '{not json', '2026-11-30T00:00:00.000Z');",
    );
    assert!(bad_json.unwrap().contains("CHECK"));
    let two_heads = attempt(
        &conn,
        "INSERT INTO catalogue_versions VALUES ('a', 1, 't', 't', 'k', 'm', '/a', 1, 'baseline', 't');
         INSERT INTO catalogue_versions VALUES ('b', 2, 't', 't', 'k', 'm', '/b', 1, 'download', 't');",
    );
    assert!(
        two_heads.unwrap().contains("UNIQUE"),
        "only one head catalogue"
    );
}
