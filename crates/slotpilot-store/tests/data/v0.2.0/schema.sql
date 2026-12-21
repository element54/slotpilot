-- The schema of a new database of SlotPilot 0.2.0 (user_version 12),
-- as its sqlite_master holds it, in the order of its making.

CREATE TABLE users (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    role TEXT NOT NULL CHECK (role IN ('admin', 'race_control')),
    password_hash TEXT NOT NULL
);

CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
);

CREATE INDEX sessions_user_id ON sessions (user_id);

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE api_tokens (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'race_control')),
    secret_hash TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    created_by TEXT NOT NULL,
    last_used_at INTEGER,
    expires_at INTEGER
);

CREATE TABLE drivers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    first_name TEXT NOT NULL,
    short_name TEXT NOT NULL,
    spoken_name TEXT
, last_name TEXT, preferred_car_id INTEGER REFERENCES cars (id) ON DELETE SET NULL) STRICT;

CREATE TABLE cars (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    maker TEXT,
    model TEXT,
    class TEXT,
    scale INTEGER
) STRICT;

CREATE TABLE teams (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    short_name TEXT NOT NULL,
    spoken_name TEXT
) STRICT;

CREATE TABLE team_members (
    team_id INTEGER NOT NULL REFERENCES teams (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    driver_id INTEGER NOT NULL REFERENCES drivers (id) ON DELETE CASCADE,
    PRIMARY KEY (team_id, driver_id)
) STRICT;

CREATE TABLE lane_assignments (
    lane INTEGER PRIMARY KEY CHECK (lane >= 0 AND lane < 16),
    driver_id INTEGER REFERENCES drivers (id) ON DELETE SET NULL,
    car_id INTEGER REFERENCES cars (id) ON DELETE SET NULL,
    team_id INTEGER REFERENCES teams (id) ON DELETE SET NULL
) STRICT;

CREATE TABLE lane_drivers (
    lane INTEGER NOT NULL CHECK (lane >= 0 AND lane < 16),
    position INTEGER NOT NULL,
    driver_id INTEGER NOT NULL REFERENCES drivers (id) ON DELETE CASCADE,
    PRIMARY KEY (lane, driver_id)
) STRICT;

CREATE TABLE view_presets (
    slug TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    settings TEXT NOT NULL
, in_menu INTEGER NOT NULL DEFAULT 0 CHECK (in_menu IN (0, 1))) STRICT;

CREATE TABLE results (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run TEXT NOT NULL,
    document TEXT NOT NULL,
    certificate TEXT
, imported INTEGER NOT NULL DEFAULT 0) STRICT;

CREATE INDEX results_run ON results (run);

CREATE TABLE journal (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    entry TEXT NOT NULL
) STRICT;

CREATE TABLE journal_clock (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    at_ms INTEGER NOT NULL
) STRICT;

CREATE TABLE device_pins (
    device_id TEXT PRIMARY KEY,
    pins TEXT NOT NULL,
    seen_at INTEGER NOT NULL
) STRICT;

CREATE TABLE track_devices (
    track_id TEXT PRIMARY KEY,
    device_id TEXT NOT NULL
) STRICT;

CREATE TABLE track_device_pins (
    track_id TEXT NOT NULL,
    device TEXT NOT NULL,
    device_id TEXT NOT NULL,
    PRIMARY KEY (track_id, device)
) STRICT;

CREATE TABLE command_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL,
    command TEXT NOT NULL
) STRICT;

CREATE INDEX command_log_at ON command_log (at);

CREATE TABLE auto_backup_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    since INTEGER NOT NULL,
    success_at INTEGER,
    success_file TEXT,
    failure_at INTEGER,
    failure_kind TEXT,
    failure_detail TEXT
) STRICT;

CREATE TABLE points_schemes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    scheme TEXT NOT NULL
) STRICT;

CREATE TABLE series (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('drivers', 'teams')),
    scheme TEXT NOT NULL,
    drop_results INTEGER NOT NULL DEFAULT 0,
    tie_break TEXT NOT NULL DEFAULT 'places',
    closed INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE series_rounds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    series_id INTEGER NOT NULL REFERENCES series (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    date TEXT,
    track_id TEXT,
    race_result INTEGER REFERENCES results (id) ON DELETE SET NULL,
    qualifying_result INTEGER REFERENCES results (id) ON DELETE SET NULL
) STRICT;

CREATE INDEX series_rounds_series ON series_rounds (series_id);

CREATE INDEX series_rounds_race ON series_rounds (race_result);

CREATE INDEX series_rounds_qualifying ON series_rounds (qualifying_result);

CREATE TABLE evening_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    sections TEXT NOT NULL
) STRICT;

CREATE TABLE evenings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    state TEXT NOT NULL
) STRICT;

CREATE TABLE signup_desk (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    open_until INTEGER,
    key TEXT,
    hours INTEGER NOT NULL DEFAULT 4,
    wifi_name TEXT,
    wifi_password TEXT
) STRICT;

CREATE TABLE signups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    token_hash TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    first_name TEXT NOT NULL,
    last_name TEXT,
    spoken_name TEXT,
    car_id INTEGER REFERENCES cars (id) ON DELETE SET NULL,
    car_maker TEXT,
    car_model TEXT,
    state TEXT NOT NULL DEFAULT 'pending'
        CHECK (state IN ('pending', 'accepted', 'rejected')),
    driver_id INTEGER REFERENCES drivers (id) ON DELETE SET NULL,
    decided_at INTEGER
) STRICT;

CREATE INDEX signups_state ON signups (state);

CREATE TABLE extension_state (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    data TEXT NOT NULL DEFAULT '{}'
) STRICT;

CREATE TABLE run_names (
    run TEXT PRIMARY KEY,
    name TEXT NOT NULL
) STRICT;

