-- The schema of a new database of SlotPilot 0.3.0 (user_version 19),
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
    spoken_name TEXT,
    last_name TEXT,
    preferred_car_id INTEGER REFERENCES cars (id) ON DELETE SET NULL
, birth_date TEXT, guest INTEGER NOT NULL DEFAULT 0 CHECK (guest IN (0, 1))) STRICT;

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
    certificate TEXT,
    imported INTEGER NOT NULL DEFAULT 0
, lap_log INTEGER NOT NULL DEFAULT 0 CHECK (lap_log IN (0, 1, 2)), import INTEGER, records_from_ms INTEGER) STRICT;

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

CREATE INDEX results_lap_log_due ON results (id) WHERE lap_log = 0;

CREATE TABLE lap_drives (
    -- In the order driven here, also while the computer's clock is wrong;
    -- only laps taken over or imported come later than they were driven.
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run TEXT,
    -- The heat of a race in heats, counting from 1, and its round.
    heat INTEGER,
    round TEXT CHECK (round IN ('heats', 'final', 'bracket')),
    result INTEGER REFERENCES results (id) ON DELETE SET NULL,
    kind TEXT NOT NULL CHECK (kind IN ('practice', 'qualifying', 'race', 'mini', 'free')),
    state TEXT NOT NULL CHECK (state IN
        ('under_way', 'counted', 'discarded', 'restarted', 'deleted', 'free')),
    origin TEXT NOT NULL CHECK (origin IN ('measured', 'taken_over', 'imported')),
    -- The import that brought it, to take it back.
    import INTEGER,
    started_at INTEGER,
    ended_at INTEGER,
    -- It began before the drive before it ended: the computer's clock was
    -- wrong.
    clock_behind INTEGER NOT NULL DEFAULT 0 CHECK (clock_behind IN (0, 1)),
    track TEXT,
    track_name TEXT,
    race_profile TEXT,
    race_name TEXT,
    -- By track lane, as a JSON array.
    lane_lengths_mm TEXT
, laps_deleted INTEGER NOT NULL DEFAULT 0 CHECK (laps_deleted IN (0, 1))) STRICT;

CREATE INDEX lap_drives_run ON lap_drives (run, heat);

CREATE INDEX lap_drives_result ON lap_drives (result) WHERE result IS NOT NULL;

CREATE INDEX lap_drives_import ON lap_drives (import) WHERE import IS NOT NULL;

CREATE INDEX lap_drives_under_way ON lap_drives (id) WHERE state = 'under_way';

CREATE TABLE laps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    drive INTEGER NOT NULL REFERENCES lap_drives (id) ON DELETE CASCADE,
    -- Whose laps of the drive belong together, counting from 1: the lane,
    -- or the driver where several drive on one lane after each other.
    entry INTEGER NOT NULL,
    lane INTEGER,
    -- The lap as the result counts it and as driven (NULL for a lap race
    -- control added), both counting from 1.
    number INTEGER,
    driven INTEGER,
    -- More than one for laps known only as a number, without times.
    laps INTEGER NOT NULL DEFAULT 1 CHECK (laps > 0),
    -- 0 for a lap taken off, by a penalty or by hand.
    counted INTEGER NOT NULL DEFAULT 1 CHECK (counted IN (0, 1)),
    -- When it ended; where that is not known (`time_known` 0), when its
    -- drive began.
    ended_at INTEGER NOT NULL,
    time_known INTEGER NOT NULL DEFAULT 1 CHECK (time_known IN (0, 1)),
    clock_ms INTEGER,
    time_ms INTEGER,
    -- How long the run was paused during the lap.
    paused_ms INTEGER,
    -- A JSON array, null for a sector not timed.
    sectors_ms TEXT,
    speed_mm_s INTEGER,
    driver INTEGER REFERENCES drivers (id) ON DELETE SET NULL,
    team INTEGER REFERENCES teams (id) ON DELETE SET NULL,
    car INTEGER REFERENCES cars (id) ON DELETE SET NULL,
    scale INTEGER,
    length_mm INTEGER,
    device TEXT,
    place INTEGER,
    -- In percent as the lap ended.
    fuel REAL,
    tires REAL,
    tire_type TEXT CHECK (tire_type IN ('slick', 'rain')),
    -- By driving style: the factor on what a lap uses normally.
    pace REAL,
    rain INTEGER CHECK (rain IN (0, 1)),
    pit_stop INTEGER CHECK (pit_stop IN (0, 1)),
    -- Counted with a penalty (empty tank, worn or wrong tires).
    penalised INTEGER CHECK (penalised IN (0, 1)),
    last INTEGER NOT NULL DEFAULT 0 CHECK (last IN (0, 1)),
    disqualified INTEGER NOT NULL DEFAULT 0 CHECK (disqualified IN (0, 1))
) STRICT;

CREATE INDEX laps_drive ON laps (drive);

CREATE INDEX laps_ended_at ON laps (ended_at);

CREATE INDEX laps_driver ON laps (driver, ended_at) WHERE driver IS NOT NULL;

CREATE INDEX laps_team ON laps (team) WHERE team IS NOT NULL;

CREATE INDEX laps_car ON laps (car) WHERE car IS NOT NULL;

CREATE TABLE lap_passes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    drive INTEGER NOT NULL REFERENCES lap_drives (id) ON DELETE CASCADE,
    entry INTEGER,
    lane INTEGER,
    at INTEGER NOT NULL,
    time_known INTEGER NOT NULL DEFAULT 1 CHECK (time_known IN (0, 1)),
    clock_ms INTEGER,
    -- As a result names what became of a pass, or `removed` for a lap race
    -- control struck, which `driven` and `place` are of.
    reason TEXT NOT NULL,
    device TEXT,
    -- Since the pass before it on the lane.
    gap_ms INTEGER,
    driven INTEGER,
    place INTEGER
) STRICT;

CREATE INDEX lap_passes_drive ON lap_passes (drive);

CREATE INDEX lap_passes_at ON lap_passes (at);

CREATE VIEW lap_log AS
SELECT laps.*,
    CASE WHEN lap_drives.state = 'counted' AND laps.counted = 0
        THEN 'deducted' ELSE lap_drives.state END AS state,
    lap_drives.kind, lap_drives.origin, lap_drives.import, lap_drives.run,
    lap_drives.heat, lap_drives.result, lap_drives.track,
    lap_drives.track_name, lap_drives.race_profile, lap_drives.race_name,
    lap_drives.started_at, lap_drives.clock_behind
FROM laps JOIN lap_drives ON lap_drives.id = laps.drive;

CREATE TABLE lap_day_totals (
    -- The day as the computer's time zone had it, `2026-12-24`.
    day TEXT NOT NULL,
    -- Empty, and lane 0, if unknown.
    track TEXT NOT NULL,
    lane INTEGER NOT NULL,
    kind TEXT NOT NULL,
    -- The drive of imported laps, 0 for all others.
    drive INTEGER NOT NULL DEFAULT 0,
    laps INTEGER NOT NULL,
    -- Those of them that counted.
    counted INTEGER NOT NULL,
    time_ms INTEGER NOT NULL,
    distance_mm INTEGER NOT NULL,
    -- Those of them whose lane length was not known.
    without_length INTEGER NOT NULL,
    PRIMARY KEY (day, track, lane, kind, drive)
) STRICT, WITHOUT ROWID;

CREATE TABLE imports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- The id of the source format.
    format TEXT NOT NULL,
    -- Unix milliseconds, UTC.
    made_at INTEGER NOT NULL,
    made_by TEXT,
    -- The time zone its local times were turned to UTC with.
    zone TEXT NOT NULL,
    -- The backup made before.
    backup TEXT,
    -- What was chosen and what it did, as JSON.
    choice TEXT NOT NULL,
    report TEXT NOT NULL
) STRICT;

CREATE TABLE import_records (
    import INTEGER NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    key TEXT NOT NULL,
    content TEXT NOT NULL,
    PRIMARY KEY (kind, key, import)
) STRICT;

CREATE INDEX import_records_import ON import_records (import);

CREATE TABLE import_targets (
    kind TEXT NOT NULL,
    key TEXT NOT NULL,
    target TEXT NOT NULL,
    records TEXT NOT NULL,
    written TEXT NOT NULL,
    PRIMARY KEY (kind, key)
) STRICT;

CREATE TABLE import_mappings (
    kind TEXT NOT NULL CHECK (kind IN ('name', 'track')),
    key TEXT NOT NULL,
    mapping TEXT NOT NULL,
    PRIMARY KEY (kind, key)
) STRICT;
