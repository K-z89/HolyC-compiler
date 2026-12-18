-- Optional local build-history schema. No telemetry is sent anywhere.
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS build_runs (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  source_file TEXT NOT NULL,
  compiler_version TEXT NOT NULL,
  backend TEXT NOT NULL DEFAULT 'c99',
  target_triple TEXT,
  optimization_level TEXT NOT NULL DEFAULT 'O0',
  status TEXT NOT NULL CHECK (status IN ('success', 'failure', 'skipped')),
  duration_ms REAL NOT NULL CHECK (duration_ms >= 0),
  artifact_bytes INTEGER CHECK (artifact_bytes IS NULL OR artifact_bytes >= 0),
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_build_runs_project_created
  ON build_runs(project, created_at DESC);
CREATE TABLE IF NOT EXISTS diagnostics (
  id INTEGER PRIMARY KEY,
  build_run_id INTEGER NOT NULL REFERENCES build_runs(id) ON DELETE CASCADE,
  severity TEXT NOT NULL CHECK (severity IN ('note', 'warning', 'error')),
  code TEXT,
  message TEXT NOT NULL,
  source_line INTEGER,
  source_column INTEGER
);
