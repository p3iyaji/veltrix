#!/usr/bin/env python3
"""Loads every SQLite migration into a fresh in-memory database and checks it.

Usage: python3 tools/check-sqlite-ddl.py [schemas/sqlite]
Needs SQLite 3.37+ (STRICT tables).
"""
import pathlib
import sqlite3
import sys

root = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "schemas/sqlite")
if sqlite3.sqlite_version_info < (3, 37, 0):
    sys.exit(f"SQLite {sqlite3.sqlite_version} is too old; STRICT tables need 3.37+")

problems = 0
for db_dir in sorted(p for p in root.iterdir() if p.is_dir()):
    con = sqlite3.connect(":memory:")
    con.execute("PRAGMA foreign_keys = ON")
    for migration in sorted(db_dir.glob("V*__*.sql")):
        try:
            con.executescript(migration.read_text(encoding="utf-8"))
        except sqlite3.Error as e:
            print(f"FAIL {migration}: {e}")
            problems += 1
            break
    else:
        counts = {
            kind: con.execute(
                "SELECT count(*) FROM sqlite_schema WHERE type = ? AND name NOT LIKE 'sqlite_%'",
                (kind,),
            ).fetchone()[0]
            for kind in ("table", "trigger", "index")
        }
        integrity = con.execute("PRAGMA integrity_check").fetchone()[0]
        fk = con.execute("PRAGMA foreign_key_check").fetchall()
        ok = integrity == "ok" and not fk
        problems += not ok
        print(
            f"{'ok  ' if ok else 'FAIL'} {db_dir.name}: {counts['table']} tables, "
            f"{counts['trigger']} triggers, {counts['index']} indexes"
        )
    con.close()

print(f"SQLite {sqlite3.sqlite_version}: " + (f"{problems} problem(s)" if problems else "all DDL loads"))
sys.exit(1 if problems else 0)
