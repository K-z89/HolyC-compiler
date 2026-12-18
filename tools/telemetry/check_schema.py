#!/usr/bin/env python3
"""Validate the optional local SQLite build-history schema."""
from pathlib import Path
import sqlite3

root = Path(__file__).resolve().parents[2]
schema = (root / "tools/telemetry/schema.sql").read_text(encoding="utf-8")
with sqlite3.connect(":memory:") as db:
    db.executescript(schema)
    cursor = db.execute(
        "INSERT INTO build_runs(project, source_file, compiler_version, backend, status, duration_ms) "
        "VALUES (?, ?, ?, ?, ?, ?)",
        ("smoke", "examples/hello.HC", "3.3.0", "c99", "success", 1.25),
    )
    run_id = cursor.lastrowid
    db.execute(
        "INSERT INTO diagnostics(build_run_id, severity, message) VALUES (?, ?, ?)",
        (run_id, "note", "schema smoke test"),
    )
    assert db.execute("SELECT COUNT(*) FROM build_runs").fetchone()[0] == 1
    assert db.execute("SELECT COUNT(*) FROM diagnostics").fetchone()[0] == 1
print("SQLite telemetry schema: ok (in-memory only; no data uploaded)")
