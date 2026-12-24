//! Brings the database in line with the records of all imports: results,
//! laps without one, and series.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::{OptionalExtension, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::db::{Database, DbError};
use crate::lap_log::{DriveHead, LapNotes};
use crate::results::{RaceResult, ResultId, ResultKind, SavedResult, results_touched};
use crate::series::{PointsScheme, RoundId, RoundInput, SeriesId, SeriesInput, SeriesKind};

use super::convert::{RunRecord, SessionRecord, made_of};
use super::{DataImportError, ImportKind, KeptBecause, Misfit, Report, Status, Target, hash, json};

/// A series, as a group of race days makes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct SeriesRecord {
    pub name: String,
    pub kind: SeriesKind,
    pub scheme: PointsScheme,
}

/// A round of it, a race day whose overall result it counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct RoundRecord {
    /// The key of the series.
    pub series: String,
    pub date: String,
    pub track: Option<String>,
}

/// What several imports bring of one object: the first import first.
type Brought<T> = BTreeMap<String, Vec<(i64, T)>>;

/// A result an import made, as it is now.
enum There {
    /// Deleted.
    Not,
    /// It is there, but its document cannot be read.
    Unreadable,
    Is(Box<SavedResult>),
}

/// The run a result of an import belongs to: one of its own.
pub(super) fn run_of(key: &str) -> String {
    format!("past-{}", key.replace('/', "-"))
}

/// How a result was written: its document alone, which corrections and
/// penalties change.
fn document_hash(result: &RaceResult) -> String {
    hash(&json(result))
}

impl Database {
    /// Writes what the records of all imports make together, as far as it
    /// is not there. Results deleted here stay deleted unless their race is
    /// in `again`. Answers what became of each result, by key.
    pub(super) fn rebuild(
        &self,
        again: &BTreeSet<String>,
        report: &mut Report,
        progress: &dyn Fn(usize, usize),
    ) -> Result<Vec<(String, Status)>, DataImportError> {
        let runs: Brought<RunRecord> = self.brought("result")?;
        let mut sessions: Brought<SessionRecord> = self.brought("session")?;
        // A lap is of one drive: what is of a result in one source is no
        // lap without a result, whatever another source says.
        let of_results: HashSet<&str> = runs
            .values()
            .flatten()
            .flat_map(|(_, run)| run.stints())
            .collect();
        for (_, session) in sessions.values_mut().flatten() {
            session
                .stints
                .retain(|loose| !of_results.contains(loose.stint.key.as_str()));
        }
        sessions.values_mut().for_each(|records| {
            records.retain(|(_, session)| !session.stints.is_empty());
        });
        sessions.retain(|_, records| !records.is_empty());
        drop(of_results);

        let total = runs.len() + sessions.len();
        let mut done = 0;
        let mut step = || {
            progress(done, total);
            done += 1;
        };
        self.remove_gone("result", &runs, report)?;
        self.remove_gone("session", &sessions, report)?;
        let mut statuses = Vec::new();
        for (key, records) in runs {
            step();
            let race = key.split('/').next().unwrap_or(&key);
            let status = self.rebuild_result(&key, records, again.contains(race))?;
            statuses.push((key, status));
        }
        for (key, records) in sessions {
            step();
            let status = self.rebuild_session(&key, records)?;
            report.count(ImportKind::Laps, status);
        }
        self.rebuild_series(report)?;
        progress(total, total);
        Ok(statuses)
    }

    /// What the imports bring of `kind`. A record that cannot be read is an
    /// error: without it its object would look as if no import brought it,
    /// and be deleted.
    fn brought<T: DeserializeOwned>(&self, kind: &str) -> Result<Brought<T>, DataImportError> {
        let mut statement = self.conn().prepare(
            "SELECT key, import, content FROM import_records WHERE kind = ?1 ORDER BY key, import",
        )?;
        let mut rows = statement.query([kind])?;
        let mut brought: Brought<T> = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let (key, import): (String, i64) = (row.get(0)?, row.get(1)?);
            let content: String = row.get(2)?;
            match serde_json::from_str(&content) {
                Ok(record) => brought.entry(key).or_default().push((import, record)),
                Err(error) => {
                    return Err(DataImportError::Damaged {
                        import,
                        record: format!("{kind} {key}"),
                        error,
                    });
                }
            }
        }
        Ok(brought)
    }

    /// Takes away the results or laps no import brings any more.
    fn remove_gone<T>(
        &self,
        kind: &str,
        brought: &Brought<T>,
        report: &mut Report,
    ) -> Result<(), DbError> {
        let gone: Vec<(String, String, String)> = self
            .conn()
            .prepare("SELECT key, target, written FROM import_targets WHERE kind = ?1")?
            .query_map([kind], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let mut races = BTreeSet::new();
        let mut changed = BTreeSet::new();
        for (key, target, written) in gone {
            if brought.contains_key(&key) {
                continue;
            }
            let run = run_of(&key);
            if kind == "result" {
                let race = key.split('/').next().unwrap_or(&key);
                if !key.ends_with("/day") {
                    races.insert(race.to_owned());
                }
                let id = ResultId(target.parse().unwrap_or(0));
                let corrected = match self.there(id)? {
                    There::Not => false,
                    There::Unreadable => true,
                    There::Is(there) => document_hash(&there.result) != written,
                };
                if corrected || self.is_in_a_round_of_ours(id, &key)? {
                    changed.insert(race.to_owned());
                }
                self.conn()
                    .execute("DELETE FROM results WHERE id = ?1", [&target])?;
                self.conn()
                    .execute("DELETE FROM run_names WHERE run = ?1", [&run])?;
            } else {
                report.count(ImportKind::Laps, Status::Removed);
            }
            self.forget_past_laps(&run)?;
            self.forget_import_target(kind, &key)?;
        }
        races
            .iter()
            .for_each(|_| report.count(ImportKind::Races, Status::Removed));
        // Corrected here since, or put into a round: that is lost with it,
        // and has to be told.
        changed
            .iter()
            .for_each(|_| report.count(ImportKind::Races, Status::Changed));
        results_touched();
        Ok(())
    }

    /// The result `id`, telling one that cannot be read from none.
    fn there(&self, id: ResultId) -> Result<There, DbError> {
        if let Some(saved) = self.result(id)? {
            return Ok(There::Is(Box::new(saved)));
        }
        let sql = "SELECT EXISTS (SELECT 1 FROM results WHERE id = ?1)";
        let is = self.conn().query_row(sql, [id.0], |row| row.get(0))?;
        Ok(if is { There::Unreadable } else { There::Not })
    }

    /// Whether the result `id`, made of `key`, is in a round of a series
    /// other than the one an import made for it.
    fn is_in_a_round_of_ours(&self, id: ResultId, key: &str) -> Result<bool, DbError> {
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM series_rounds AS round
             WHERE (race_result = ?1 OR qualifying_result = ?1)
                 AND NOT EXISTS (SELECT 1 FROM import_targets AS made
                     WHERE made.kind = 'round' AND made.key || '/day' = ?2
                         AND made.target = CAST(round.id AS TEXT)))",
            params![id.0, key],
            |row| row.get(0),
        )?)
    }

    fn rebuild_result(
        &self,
        key: &str,
        records: Vec<(i64, RunRecord)>,
        again: bool,
    ) -> Result<Status, DataImportError> {
        let run = run_of(key);
        let import = records.first().map_or(0, |(import, _)| *import);
        let of_laps = records
            .iter()
            .filter(|(_, record)| record.stints().next().is_some())
            .map(|(import, _)| *import)
            .next()
            .unwrap_or(import);
        let merged = records
            .into_iter()
            .map(|(_, record)| record)
            .reduce(RunRecord::merged)
            .expect("something is brought");
        let records_from = merged.track.records_from_ms;
        let made = made_of(&merged);
        let (result, notes) = merged.result();
        let mark = |id: i64| {
            self.conn().execute(
                "UPDATE results SET import = ?2, records_from_ms = ?3 WHERE id = ?1",
                params![id, import, records_from],
            )?;
            self.set_import_of_drives(&run, of_laps)
        };
        let write_laps = |id: ResultId| match result.kind {
            // Its heats have them; it is left out of the lap log.
            ResultKind::Meeting => self
                .conn()
                .execute("UPDATE results SET lap_log = 2 WHERE id = ?1", [id.0])
                .map(drop)
                .map_err(DbError::from),
            _ => self.log_past_result(id, &run, &result, &notes, of_laps),
        };
        let target = |id: ResultId| Target {
            id: id.0.to_string(),
            records: made.clone(),
            written: document_hash(&result),
        };
        let known = self.import_target("result", key)?;
        if let Some(known) = known {
            let id = ResultId(known.number());
            match self.there(id)? {
                There::Not if !again => return Ok(Status::Deleted),
                There::Not => {}
                There::Unreadable => return Ok(Status::Changed),
                There::Is(there) if known.records == made => {
                    if there.past.map(|past| past.import) != Some(import) {
                        mark(id.0)?;
                    }
                    return Ok(Status::There);
                }
                There::Is(there) if document_hash(&there.result) != known.written => {
                    mark(id.0)?;
                    return Ok(Status::Changed);
                }
                There::Is(_) => {
                    self.replace_document(id, &result)?;
                    write_laps(id)?;
                    mark(id.0)?;
                    self.set_import_target("result", key, &target(id))?;
                    return Ok(Status::Completed);
                }
            }
        }
        let id = self.save_result(&run, &result)?;
        mark(id.0)?;
        write_laps(id)?;
        self.set_import_target("result", key, &target(id))?;
        Ok(Status::New)
    }

    fn rebuild_session(
        &self,
        key: &str,
        records: Vec<(i64, SessionRecord)>,
    ) -> Result<Status, DbError> {
        let import = records.first().map_or(0, |(import, _)| *import);
        let merged = records
            .into_iter()
            .map(|(_, record)| record)
            .reduce(SessionRecord::merged)
            .expect("something is brought");
        let run = run_of(key);
        let made = made_of(&merged);
        let known = self.import_target("session", key)?;
        if known.as_ref().is_some_and(|known| known.records == made) {
            self.set_import_of_drives(&run, import)?;
            return Ok(Status::There);
        }
        let head = DriveHead {
            heat: None,
            kind: match merged.kind {
                ResultKind::Practice => "practice",
                ResultKind::Qualifying => "qualifying",
                _ => "race",
            },
            started_ms: Some(merged.started_ms),
            track: (merged.track.id.clone(), merged.track.name.clone()),
            race_profile: (String::new(), String::new()),
        };
        let notes: LapNotes = merged.notes();
        self.log_past_laps(&run, &head, &notes, import)?;
        results_touched();
        let target = Target {
            id: run,
            records: made,
            written: String::new(),
        };
        self.set_import_target("session", key, &target)?;
        Ok(if known.is_some() {
            Status::Completed
        } else {
            Status::New
        })
    }

    /// Series and their rounds. A series changed or closed here keeps what
    /// it has.
    fn rebuild_series(&self, report: &mut Report) -> Result<(), DataImportError> {
        let series: Brought<SeriesRecord> = self.brought("series")?;
        let rounds: Brought<RoundRecord> = self.brought("round")?;
        self.remove_rounds(&rounds)?;
        self.remove_series(&series, report)?;
        let mut ids: HashMap<String, (SeriesId, bool, usize)> = HashMap::new();
        for (key, records) in series {
            let Some((_, record)) = records.into_iter().next() else {
                continue;
            };
            if let Some(known) = self.import_target("series", &key)? {
                let id = SeriesId(known.number());
                match self.series(id)? {
                    None => report.count(ImportKind::Series, Status::Deleted),
                    Some(there) if there.closed => {
                        report.count(ImportKind::Series, Status::There);
                        ids.insert(key, (id, false, 0));
                    }
                    Some(_) => {
                        ids.insert(key, (id, true, 0));
                    }
                }
                continue;
            }
            let made = self.create_series(&SeriesInput {
                name: record.name.clone(),
                kind: record.kind,
                scheme: record.scheme.clone(),
                ..SeriesInput::default()
            })?;
            let id = SeriesId(made.id);
            let target = Target {
                id: made.id.to_string(),
                records: String::new(),
                written: super::undo::row_hash(self, "series", made.id)?,
            };
            self.set_import_target("series", &key, &target)?;
            report.count(ImportKind::Series, Status::New);
            ids.insert(key, (id, true, usize::MAX));
        }
        for (key, records) in rounds {
            let Some((_, record)) = records.into_iter().next() else {
                continue;
            };
            let Some((series, open, added)) = ids.get_mut(&record.series) else {
                continue;
            };
            if self.import_target("round", &key)?.is_some() {
                continue;
            }
            let day = self.import_target("result", &format!("{key}/day"))?;
            let Some(result) = day.map(|day| ResultId(day.number())) else {
                continue;
            };
            if self.result(result)?.is_none() {
                continue;
            }
            if !*open {
                report.note(Misfit::SeriesClosed, None, 1);
                continue;
            }
            let round = self.add_round(
                *series,
                &RoundInput {
                    name: String::new(),
                    date: Some(record.date),
                    track: record.track,
                },
            )?;
            self.assign_result(*series, Some(round), result)?;
            let target = Target {
                id: round.0.to_string(),
                records: String::new(),
                written: super::undo::row_hash(self, "round", round.0)?,
            };
            self.set_import_target("round", &key, &target)?;
            *added = added.saturating_add(1);
        }
        for (_, open, added) in ids.into_values() {
            match added {
                usize::MAX => {}
                0 if open => report.count(ImportKind::Series, Status::There),
                0 => {}
                _ => report.count(ImportKind::Series, Status::Completed),
            }
        }
        Ok(())
    }

    fn targets(&self, kind: &str) -> Result<Vec<(String, Target)>, DbError> {
        let targets = self
            .conn()
            .prepare("SELECT key, target, records, written FROM import_targets WHERE kind = ?1")?
            .query_map([kind], |row| {
                Ok((
                    row.get(0)?,
                    Target {
                        id: row.get(1)?,
                        records: row.get(2)?,
                        written: row.get(3)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(targets)
    }

    /// Rounds go with their day, unless they hold another result by now or
    /// were changed.
    fn remove_rounds(&self, brought: &Brought<RoundRecord>) -> Result<(), DataImportError> {
        for (key, target) in self.targets("round")? {
            if brought.contains_key(&key) {
                continue;
            }
            // Its result went before, so an unchanged round has none now.
            let round = RoundId(target.number());
            let empty: Option<bool> = self
                .conn()
                .query_row(
                    "SELECT race_result IS NULL AND qualifying_result IS NULL
                     FROM series_rounds WHERE id = ?1",
                    [round.0],
                    |row| row.get(0),
                )
                .optional()?;
            if empty == Some(true)
                && super::undo::row_hash(self, "round", round.0)? == target.written
            {
                self.conn()
                    .execute("DELETE FROM series_rounds WHERE id = ?1", [round.0])?;
            }
            self.forget_import_target("round", &key)?;
        }
        Ok(())
    }

    fn remove_series(
        &self,
        brought: &Brought<SeriesRecord>,
        report: &mut Report,
    ) -> Result<(), DataImportError> {
        for (key, target) in self.targets("series")? {
            if brought.contains_key(&key) {
                continue;
            }
            let id = SeriesId(target.number());
            if let Some(series) = self.series(id)? {
                let because = if !series.rounds.is_empty() {
                    Some(KeptBecause::Used)
                } else if super::undo::row_hash(self, "series", id.0)? != target.written {
                    Some(KeptBecause::Changed)
                } else {
                    None
                };
                match because {
                    Some(because) => report.kept.push(super::Kept {
                        kind: ImportKind::Series,
                        name: series.name,
                        because,
                    }),
                    None => {
                        self.delete_series(id)?;
                        report.count(ImportKind::Series, Status::Removed);
                    }
                }
            }
            self.forget_import_target("series", &key)?;
        }
        results_touched();
        Ok(())
    }
}
