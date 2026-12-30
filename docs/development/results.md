# Results

How finished runs are saved and replayed, and how records, statistics, race series and race evenings are worked out from them.

- [Overview](#overview)
- [Saved results](#saved-results): saving, storage, the lap log, names of runs, CSV exports, certificates, printouts, the results page.
- [Replays](#replays): what a replay shows, playing it on every display or on one, the sample race, the UI.
- [Records](#records): working them out, ghost laps, the records page, the track record during a run.
- [Statistics](#statistics): facts and figures, rules, API, caching, activity.
- [Race series](#race-series): storage, assigning results, the table, export, API, import, the page.
- [Race evenings](#race-evenings): storage, planning, the state machine, the overview, beginning one, following the session, series, locks, API, and the UI, which calls them race days.

## Overview

Every finished run (and every heat) is saved as a result in the database by the session's result changes.

- The store's `results.rs` defines the `slotpilot.result` format.
- The server's `result_api.rs` serves the results with their exports and certificates.

Everything else in this file is worked out from those saved results:

| What | Where |
|---|---|
| replays in the race views | `replay.rs` |
| the sample race of the previews | `sample.rs`, `preview_api.rs` |
| lap records | `records.rs` |
| statistics | `statistics.rs` |
| how much went on at the track, with the lap log | `activity.rs` |
| the tables of race series | `series.rs`, `series_table.rs` |
| the overviews of race evenings | `evening.rs`, `evening_plan.rs`, `evening_overview.rs` |

They are worked out when asked for; the server keeps the statistics' facts and the ghost laps in memory until the results change. Each area has its public API in the server and its page in the UI.

## Saved results

Every finished run is kept with all its laps and events, for everyone to read, export and print certificates of.

### Saving

The session gives each run a random id and, at each publish, hands over `ResultChange`s (`take_result_changes`):

- `Save` once per finished run or heat;
- `Forget` when race control discards a run (or restarts one not yet over);
- `ForgetHeat` when race control discards a heat to be driven again, only for the [lap log](#the-lap-log);
- `SaveIfMissing` from a replay of the journal (see [crash recovery](architecture.md#crash-recovery));
- `Name` when a run begins that has a name: the name of the next run, or its start command's own (see [Names of runs](#names-of-runs)).

A result's `length` is the length the run was driven with: the race profile's, or the one race control set in setup in place of it ([The length in setup](racing.md#the-length-in-setup)); the results page and the printout show that one beside the race profile, and the certificates, which show what each driver drove, follow from the run.

A result that cannot be saved is handed over again at the next publish while its run is still there (`Session::result_not_saved`).

### Storage and API

`app/results.rs` writes the results through `slotpilot-store/src/results.rs`:

- `RaceResult`;
- the `slotpilot.result` format with `schemas/slotpilot.result.v1.schema.json`;
- JSON and CSV export.

The amounts of penalties and corrections are in whole milliseconds, `time_ms` and `replacement_ms`, as in the run's commands, the UI turning typed seconds into milliseconds once.

The server's `results.rs` builds results from the core types, with what the session measured besides lap times (`Measurements`: sector times, pit stops, driver changes, the reactions to the start and the start gaps of a pursuit race). These give each entry its `reaction_s` and `start_gap_s` ([Reaction times](racing.md#reaction-times), [Pursuit races](racing.md#the-pursuit-start-in-the-session)); results saved before read without them. `result_api.rs` serves `/api/results`:

- list, detail, `export.json`, `export.csv` for everyone;
- delete for race control and administrators.

### The overall result follows its heats

`Database::save_changed_result` (`overall.rs` in the store) saves a result changed after the race. If it is one of a race in heats, it works out the overall result and every heat's `standings_after` anew from the saved heats, in the same transaction. What reads results (series tables, statistics, certificates, replays, the slide show) follows by itself.

- **The rules are those of the race.** The heats add up and place the drivers through `slotpilot_core::Figures`, as in `Meeting`. The finalists are the drivers of the first heat of the final, a knock-out final has the order of its heat, and in a tournament bracket the winners of all rounds before the last one planned stay. The tests in `session/tests/after_the_race.rs` make the same change while racing and after saving, in every kind of race in heats, and compare all results.
- **Only when it is sure.** The heats as they were before the change have to give what is saved, figures and order. If they do not, the overall result stays as it is (`OverallAfter::Kept`), because heats are missing (`HeatsMissing`) or for any other reason (`DoesNotFit`). Each heat's standings are checked on their own and need only the heats up to it.
- **Changes of older versions.** Up to 0.3.0 a change after the race did not reach the overall result. Those changes have no race clock (`at_s`), so if the heats do not give what is saved, they are tried without them, then also with what was taken back after the race put in force again (told by the events at the end of the log). If that gives what is saved, the next change puts everything right. No migration changes a result.
- **Whoever the change does not concern** keeps their figures and their order among each other, and the others get the difference it makes: results keep milliseconds, and the race may have counted finer, so adding up what is saved can be off by one per heat.
- **Between equal drivers** the seed decides, as in the race: `ResultEntry::seed` in the overall result (missing in results saved before, where the saved order decides), the lane in the first heat of the final for finalists.
- **Its own disqualifications** are applied again on top (`classify`). Taken back, the driver returns to the place the heats give.

The API answers what became of the overall result as `overall`, only in the answer to the change (`OverallAnswer`); the results page shows it at the list of penalties or corrections (`OverallAfterChange.svelte`).

### The track of a result

A result keeps what shows it where its track profile is not known (`result_track.rs`, `ResultTrack` in `RaceResult::track`): besides the profile's id and name its UUID and its lanes, each with its colour and, if the profile has them, its name (at most `MAX_RESULT_LANE_NAME_CHARS`, cut) and length. UUID and lanes are optional, missing in results saved before and in those of a [data import](data-import.md).

`OwnTracks` says which track profile here a result belongs to (`track_of`):

- **a result of here** (not `imported`): the profile with its UUID; without one, or with one no profile here has any more (the profile was replaced by a file with another), the one with its track id, also if that is deleted since. So no result of here drops out of its track.
- **a result of another installation:** the profile with its UUID, else none: its track id says nothing here.

**The race profile** of a result that came with the [package of a series](series-package.md) is stored by its UUID where one driven here has the id. `race_of` gives the id of the race profile here with that UUID, or with the one it became because both had the same content (`profile_aliases`); one that is not here keeps its UUID, and the result its name. So the result page finds the catalogue of penalties.

What is stored is never written again for it. Everything that hands results out or works something out from them first puts them through `place` or `placed`, which gives a result of a track here the id and UUID that track has now, and one brought in the id of its race profile here: the results and their exports, records, ghost laps, the track record, the slide show, replays. Only the results listed with a series keep the id as stored. Changing a saved result (a penalty, a correction) reads and writes it as it is stored.

`App` holds the profiles' ids and UUIDs as `SharedTracks`, read anew whenever the profile files may have changed (`read_own_tracks`; the aliases of the race profiles, which are in the database, in `note_profiles` after it), also during a run. A change counts as one of the results (`results_touched`), so what is kept by `Database::results_stamp` is worked out again.

Lanes are shown as the result has them, for an older one as its profile here has them now: in a replay (`App::lanes_of`) and in the UI (`resultLanes` in `lib/lanes.ts`, by the `own_track` that `GET /api/results/{id}` gives). A result of another installation never gets the lanes or the logo of a profile here that merely has the same id: its logo is that of [the foreign track](series-package.md#tracks-of-other-installations), in a replay and as `track_logo` of the result (`App::track_logo`).

### The track's own past

A [data import](data-import.md) brings results this track saw before SlotPilot. They are not of another installation (`imported`) but marked with the import that brought them, `SavedResult::past`:

- **Order:** they were saved later than driven, as those of another installation were (`SavedResult::came_later`), so as soon as there are any of either, records and statistics go by `started_at` instead of the id (`in_driving_order`) and lists by `ended_at` (`UnreadResults::read`), so that the overall result of a race in heats stays above its heats. Without any, nothing changes.
- **Records:** they count only if chosen, from a shortest credible lap time on (`records_from_ms`), and practice never (`SavedResult::counts_for_records`).
- **Statistics:** they count like results measured here. A track only known by its name has the id `former:<name>`, which no track profile can have. The overall result of a race day is left out, as its heats are races of their own there. A series has that result in its round, so the series filter counts those heats instead (`RunFacts::race_day`): the races of the past that ended while the race day lasted, with nobody in them who is not in its standings. Practice laps without a result come from the lap log (`Database::past_practice`) and count for whoever drove them, not as best laps.
- **Best laps without lap times:** many of these results name an entry's best lap but keep no lap times, or not all. `SavedResult::named_best` gives such a lap and who drove it, and the statistics (`Drove::best_s`), the records and the ghost laps take it from there:
  - only of a result taken over (of the past, or with `untimed_laps` in a result file), and only if none of the single laps is as fast. A result measured here has every lap there is a time for, so its `best_lap_s` never counts by itself, whatever corrections and penalties did;
  - for the driver if the entry has only one, else for the team and its car alone; not at all if nobody knows who drove, or for the disqualified;
  - not of an overall result, whose heats have it;
  - its lap number is not known (`lap` is `null`), and it has no sector times.
- **Penalties and corrections** of such an entry keep the best lap it names (`ResultEntry::best_beyond_laps`, `set_best_lap`): it counts as one more lap beside those with a time.
  - Laps struck in a qualifying take the named one first, as it is the best for certain. Then the best lap is the best of the laps with a time that are left; without any, there is none, as nobody knows it.
  - Every other penalty and laps added or taken off by number leave it. Splitting a lap or changing its time only replaces it if that makes a faster one.
  - While `best_lap_s` is another one, `named_best_lap_s` keeps the named one, so taking the penalty or correction back brings it back. Results measured here never have it.
- **Best laps too short to be real ones,** as a sensor makes them, are left out of the statistics (`SavedResult::credible_from_s`):
  - The limit is the import's `records_from_ms`. Without one it is half of what laps usually take on the track, the rule of the [fun facts](ui.md#fun-facts) (`UsualLaps::shortest_ms`). If that is not known either (under 100 laps with a time in the lap log), nothing is left out. A lap at the limit counts.
  - It goes for the best lap a result names and for its single laps. The best credible lap left is the best lap, else there is none. Laps, races and places stay, and the result itself shows what was taken over.
  - `run_facts` does it once for everything made from its facts: the figures of drivers, cars and teams, the development of the best lap, the slide show and the fun facts. It works on results imported before, as nothing of it is stored.
  - Consistency is rated as the result itself shows it, with every lap.
  - Results measured here count with every lap, as in the records: the lanes have a shortest lap time of their own. So do those of other installations, whose best laps are under a track of their own that has no usual time here. The fun facts also leave out who has a best lap measured here under half the usual time.
- **The slide show's** latest races leave them out.
- **Laps without times:** `untimed_laps` of an entry says how many laps it counts beyond `lap_times_s`, so a penalty or a correction later starts from the right number. Entries with neither lane nor driver cannot be told apart if there are several: penalties and corrections refuse them (`RaceResult::entry_of`).
- **A qualifying of several runs** (groups, or one after another) saves one result. `runs` of an entry (`ResultRun`: `run`, `lane`, `laps`, `timed_laps`) says how its `lap_times_s` and `timed_laps`, which have the laps of all runs one after the other, fall into them (`ResultEntry::stints`); its `lane` is that of the best lap.
  - A penalty or correction there belongs to one run (`run`, with the lane of that run): laps are counted, corrected and struck within it. Named without a run, the entry's last is meant (`PenaltyTarget`); the entry is told by its driver, not by its lane. Disqualified in one run is disqualified.
  - Events have their `run` too, as every run has a race clock of its own.
  - The laps of a run count for the lane driven on, in the records (`lane_of_lap`) and in the lap log (one stint per run).
- **A practice whose drivers changed** ([Practice in turns](racing.md#practice-in-turns)) has one entry for everyone who had a lane, with their stints in `runs` (`run` counts the stints of all drivers) and `timed_laps` 0, as practice keeps none.
  - `lane` and `car` are those of the best lap, without one those of the last stint. A stint with another car says it (`ResultRun::car`), and records and the lap log take each lap's own (`car_of_lap`). The statistics of a car count the entry's laps for the entry's car.
  - A team's starter drives again when the team gets a lane once more; if another drove last, that is a change in `driver_changes`.
  - A practice nobody changed has no `runs`, and its result is as before.

### The lap log

Every lap driven on the track is kept in tables of its own, also of runs that leave no result, with the passes that did not count. The results stay what places, wins and records are worked out from; the log is where laps are counted. `slotpilot-store/src/lap_log/` holds it:

| Table | What a row is |
|---|---|
| `lap_drives` | A run, or a heat of one: its kind, start, track, race profile, `state`, `origin` and, once saved, its `result`. An import later adds its number in `import`. `laps_deleted` marks one whose laps were deleted for good. |
| `laps` | A lap: driver, team, car, track lane and its length then, number, time, the race clock, when it ended (UTC, ms), place, device, whether it counted. Laps known only as a number, such as laps added by hand, are one row with their number in `laps`: always use `sum(laps)`, never `count(*)`. |
| `lap_passes` | A pass that did not count, with its `reason` (too soon, in a pause, after the finish, …) and the time since the pass before; `removed` for a lap race control struck. |
| `lap_day_totals` | What stays of laps deleted for good: how many, how many of them counted, their time and length, by day, track, lane and kind. Imported laps have their `drive` there, so taking the import back takes their share too. |

- **The view `lap_log`** joins laps and drives with the state of each lap: `under_way`, `counted`, `deducted` (driven, but taken off by a penalty or a correction), `discarded`, `restarted`, `deleted` (its result was deleted). `free` is for laps driven without a run. Read the log through it.
- **What is unknown is empty**, never guessed: the lap time of a lap known as a number, the lane length of a result taken over.
- **References** to a driver, car or team are emptied when it is deleted; the lap stays.

**The rule:** the counted laps of a run in the log are exactly the laps of its saved result. Only `project.rs` decides which laps count, from the result and the `LapNotes` (what a result does not hold: when a lap ended, on which place, by which device). Whatever changes a saved result (`save_run_result`, `update_result`, `delete_result`, `forget_run`) writes the laps of its run anew in the same transaction. Tests drive random runs of every kind with corrections, penalties, driver changes, crashes and deletions and compare the two after each step: `lap_log/tests.rs` in the store, `session/tests/lap_notes.rs` in the server.

**Recording.** The session notes each pass at start/finish as it applies it (`session/lap_notes.rs`):

- The notes go along with each `Save`, `Forget` and `ForgetHeat`, so a result and its laps are written together.
- In between, `take_lap_batches` gives what is new; `App::tend_lap_log` writes it every 2 s (`LAP_LOG_INTERVAL`) on a thread for blocking work, never in the way of timing. Laps still waiting are also written before a backup and when the service stops.
- After a crash the replay of the journal notes everything again; the first batch of the run replaces its rows, so no lap is lost or there twice. What is left of a run that cannot go on counts as discarded (`discard_unfinished_laps`).
- A run whose main device is the simulator is not logged (`Session::logs_laps`), nor is a replay or a wiring test, which are no runs of the session. Passes after the end of a run or between two heats are free driving.

**Free driving** is what is driven while nothing is measured: in setup, between runs or heats and after the end (`Session::drives_free`), not in a pause or while metre laps are entered. `session/free_driving.rs` watches it, for live passes only (`device_event`), never those of a replayed journal; nothing shows it.

- Driver, team and car are always empty, and there is no way to give one later: a lane still names whoever drove there last. The laps count for the track alone.
- A lap is two passes in a row on a lane, at least its minimum lap time and at most three times the median of its last 9 laps (runs included) apart; without any, 30 s. After longer the car stood, and a lap begins anew.
- A pass that comes too soon is kept with its reason and begins the lap anew, so a car pushed back and forth over the line makes no lap however long that takes. A car that stood on the sensor for a second or more has its minimum lap time counted from when it left. Of passes too soon in a row, 10 are kept.
- `cut_free_laps` ends the laps under way without one: with every command of race control, another or changed track profile, the track power switched, and while the track is tested (`App::track_is_tested`: the page for testing it asked for its levels in the last 3 s, or a relay was tested). A device lost, interrupted or connected cuts its lanes, the main device all. A lane whose relay is off and one whose device has its clock still being matched have none.
- `log_free_laps` adds the laps to the last drive if that is free driving on the same track (and lane lengths) at most 30 min ago, else it begins one. Its `kind` and `state` are `free`; laps have no number.
- Administrators switch it off with `/api/settings/lap-log` (`count_free_driving`, on by default).

**Failures.** A lap log that cannot be written never stops a run or a result: the error is logged once, `lap_log_failing` in the status tells race control, and it is tried again. A result saved without its laps is taken over later, from the result alone. The laps of free driving and of a run or heat thrown away meanwhile wait in memory with those of the run under way (`LapsWaiting`), and the notice stays until all are written; only ending the service before that loses them.

**Taking over results.** The column `results.lap_log` says whether the laps of a result are in the log (0 due, 1 there, 2 left out). Results from before the log, and those of an older backup, are due: `tend_lap_log` takes them over in small steps while nothing runs, letting go of the database in between, so an interruption costs nothing. Their laps have the origin `taken_over`. Left out are

- the overall result of a race in heats, whose heats have the laps;
- results imported from another installation: nobody drove them on this track;
- runs on the simulator, as far as today's track profile tells.

**Reading.** `lap_log/query.rs` reads the laps by a `LapFilter`, newest first by `(ended_at, id)`, from where the page before ended (`LapCursor`), so a page late in the log is as quick as the first. The log grows without limit, so every call looks at 10,000 laps at most and says where to go on; the caller lets go of the database in between. `lap_log_api.rs` (tag `laps`, experimental) serves:

| Route | What it does | Role |
|---|---|---|
| `GET /api/laps` | a page of laps by filters: period, track, lane, driver (an id, or `unknown`), car, kind, state, origin | race control |
| `GET /api/laps/totals` | laps, counted ones, time, distance and laps without a known lane length; those deleted apart (`deleted`) | race control |
| `GET /api/laps/export.csv` | the same laps, streamed 1,000 at a time | race control |
| `GET /api/laps/passes` | the passes that did not count by track lane and reason, with hints | race control |
| `GET /api/laps/tracks` | the tracks in the log, for the filter | race control |
| `GET /api/laps/deletion`, `DELETE /api/laps` | what deleting a period takes, and deleting it | administrators |
| `GET`/`PUT /api/settings/lap-log` | whether free driving counts | administrators |

- **Not public:** who drove when is for race control; only what is worked out from it may be public.
- **Hints** (`hints`): a bouncing sensor from 5 passes less than 0.5 s after the one before and one per 50 laps; a minimum lap time that is too long from 5 passes of runs that came after at least half of what the track profile has now. Free driving is left out of the second, as cars are placed by hand then.
- **`Database::laps_stamp`** changes with everything that changes the log, for whoever keeps what is worked out from it, as `results_stamp` does for the results. While cars drive that is every 2 s.
- **All of it at once** (`lap_log/sums.rs`): `SumUp` adds the log up to laps per drive, minute, lane and lane length, with what stays of laps deleted. It reads `LAP_ROWS_STEP` laps at a time, so the database is free in between.

The page is `ui/src/LapLogPage.svelte` (`/lap-log`, `view_lap_log`), with `LapLogDelete.svelte` for administrators (`delete_laps`) and the filter, the period to delete and the words in `ui/src/lib/lapLog.ts`. Its table does not sort or search: only the pages loaded are there to sort.

**Deleting** (`lap_log/delete.rs`, `App::delete_laps`) takes a period for good. A run or heat goes as a whole if it began in it, a lap of free driving if it ended in it; the run under way stays. Each step deletes about 2,000 laps and adds them to `lap_day_totals` in one transaction, so the totals of the track, which are always the laps kept **and** those of the day totals, are right at any time.

- **Laps deleted never come back.** The drive of a run stays, marked with `laps_deleted`; correcting its result, saving it again or taking it over writes no laps for it, and the day totals stay as they are. So for such a run the log no longer follows its result.
- Before deleting, the laps waiting are written and all results due are taken over, also during a run, or they would come later.
- Passes that did not count leave no totals. The day is that of the service's time zone, which SQLite takes from the system; so tests that compare days after deleting laps go by `LocalTime::of_this_computer()`, not by a zone of their own.
- Only restoring a backup made before brings the laps back, with the day totals of then.

`measure_reading_and_deleting_two_hundred_thousand_laps` measures both. `measure_a_hundred_thousand_laps` ([testing.md](testing.md#tests-that-only-run-by-hand)) measures the takeover, the size and the time a save takes.

### Names of runs

Race control may name a run; all results of the run (`results.run`) share the name.

- **Storage:** a table of its own, `run_names (run TEXT PRIMARY KEY, name TEXT NOT NULL)`, not the result document (`RaceResult` refuses unknown fields, and a name changes without touching the results).
- **Rules:** `slotpilot-store/src/run_names.rs`: `checked_run_name` (trimmed, empty is none, at most `MAX_RUN_NAME_CHARS` = 60 characters, as a preset's name); `Database::run_name`, `set_run_name` (none deletes; it changes the results stamp), `run_has_results`.
- **Reads:** every read of saved results joins the table, so `SavedResult::name` reaches whatever is worked out from them: the records' laps (`RecordLap::name`), the statistics' best laps (`RunFacts::name`, `BestLap::name`), the slide show's latest races (`RecentResult::name`), the results of a series, the sections of an evening's overview (filled in by `Database::evening_overview`) and the runs of the log of commands (`CommandRun::name`, filled in when the log is read, never kept with the command).
- **Deleting:** `forget_run` deletes the name; `delete_result` deletes it with the run's last result, except that `DELETE /api/results/{id}` keeps it for the run under way.

The name travels as follows:

- **The name of the next run** is part of the shared setup: the session keeps it (`Session::name_next_run`, `next_run_name`), the snapshot shows it as `next_run_name` (left out without one) and the setup choices keep it over a restart of the service (`SetupChoices::next_run_name`, optional; choices kept before have none, and a name too long is dropped on restoring).
  - Race control sets it with the command `name_next_run` (`name`, checked by `checked_run_name`; empty or left out: none), over the WebSocket and `POST /api/commands`, at any time: it changes nothing of a run under way. It is a setup choice, so it is not in the log of commands.
  - `Session::new_run` copies it into `ResultChange::Name`, which `App::store_results` writes, so a run that waits for the start lights is named once they go out, and a start that begins no new run (the next heat) leaves it unused.
  - It stays for a restart and a run discarded, which begin the run again under the same name, and only `back_to_setup` (`Command::BackToSetup`) empties it, as the race page's field did when the name lived in the browser.
- **Naming at the start:** the WebSocket's `start` takes an optional `name` as well. `App::dispatch` checks it and, if it is not empty, makes it the name of the next run before the start (put back if the start is refused), so it wins and a restart keeps it. A start without one, such as the race page's and the buttons over a race view, takes the name of the next run. A replay of the journal names nothing: the name was written when the run began.
- **Naming later:** `PUT /api/runs/{run}/name` (`result_api.rs`, race control) for a run with a saved result or the run under way.
- **Where it shows:** `name` in `ResultSummary`, `SavedResult`, `LiveRun` (`GET /api/run`), `ReplayFrame` and the WebSocket's `replay` (`Replay::name`), the statistics' best laps (`StatisticsBestLap`), the series' results and the import preview.
- **In the UI:**
  - race control's setup on the race page has the field of the name of the next run (`runName` in `App.svelte`, a `RunNameField` of `lib/runName.svelte.ts`, with its field in `RacePage.svelte`): it shows the snapshot's `next_run_name` (`follow`, only when that changed, and never over what is typed and not sent yet, nor over the same name with spaces the service trims) and sends `name_next_run` 600 ms after the last key (`RUN_NAME_DELAY_MS`) or at once when the field is left or Enter is pressed (`commit`); the page commits it before every command it sends, so a start right after typing takes it. The connection drops what is sent without a socket, e.g. while it reconnects, so a name sent stays unconfirmed until a snapshot brings it (or another name) and is sent again whenever the page connects (`connected`), else the field would show a name the run does not get. Starts carry no name (`commandMessage` in `lib/raceControl.ts`), from the race page as from the buttons over a race view;
  - race control's bar reads `GET /api/run` whenever the state of the run changes and after the results page renamed a run (`onrunnamed`, the counter `renamed` in `App.svelte`), to show the name of the run under way; a rename in another browser shows there from the next change of state;
  - `resultTitle(result, t, name)` in `lib/results.ts` titles a result: with a name `"Club race · Heat 3"` (the heat short, `results.part.*`), without one by its kind; `withName(name, title, t)` puts a name before any other title (the slide show, the series' calendar and import, an evening's plan, the replay's title, the log of commands); pass the result's or summary's own `name` (`SavedResult.name`, not `result.name`, which only an exported file has);
  - the result page renames the run (`Api.setRunName`, action `name_runs`), and the certificates fill the name in as the event (`defaultTexts`, `textsOf`) until texts are kept.
- **Exports:** `download` puts the name's slug (`run_name_slug`, as an id is made of a name) after the id in the file name; `titled_csv` puts a title row of the name alone before every result CSV of a named run; `RaceResult::to_file_json` writes it as `name` after the document, which `schemas/slotpilot.result.v1.schema.json` allows (optional, so older files stay valid). `RaceResult::from_file` takes it off before the document is read, and the import into a series names the new run with it.

### CSV exports

Every CSV export (results, events, timing, drivers, cars, series, evenings) writes its fields through the store's `csv.rs` (`csv_field`, `csv_row`).

The results CSV (`RaceResult::to_csv`) has columns only some results need only where they are used: `race_spread_s` in a consistency race, the tire columns with tires (tire wear, or rain without it), the knock-out and bracket columns, `reaction_s` once an entry has a reaction time, `start_gap_s` once an entry has a start gap (a pursuit race), and `metre_lap` once an entry has a metre lap ([The metre lap](racing.md#the-metre-lap)); in a heat only the entries whose last heat it was have one, and laps and marks stay separate numbers, never "123,047". `track` and `track_uuid`, the same in every row, stand before the laps. `laps_off_pace` names an entry's [laps off pace](racing.md#laps-off-pace) by their numbers, separated by a space, once one has any. The events CSV has a row per event, a `reaction` with its time in `time_s`.

- A driver's name has the year of birth behind it where the result gives one (`ResultDriver::shown_name`); in the JSON it is the optional field `birth_year` of the driver, which results without it still match, so the format stays at version 1.
- Fields are quoted per RFC 4180.
- A field beginning with `=`, `+`, `-`, `@`, a tab or a carriage return gets a `'` in front unless it is a plain number such as `-1.5`, since names may come from guests without a login.

### Certificates

Certificates print one A4 page per entry of a result. They live at `/results/<id>/certificates`, the editor action `certificates` of the results page.

- **Files.**
  - `ui/src/CertificatesPage.svelte`, which shows the print view `ui/src/CertificatePrint.svelte` (shared with a series' certificates);
  - `ui/src/certificates/Certificate.svelte` picks the field design to draw (the design of one's own the choice names, else one built in from `ui/src/lib/certificateDesign/builtin/`, else classic), which `ui/src/certificates/OwnDesign.svelte` draws with `ui/src/lib/certificateDesign/render.ts` ([extensions.md](extensions.md#drawing-a-certificate-design));
  - the mapping from a result in `ui/src/lib/certificates.ts`;
  - shrink-to-fit in `ui/src/lib/fit.ts`: a line keeps its size if it fits, else gets smaller down to the field's smallest size (`min_size`), then wraps (at `wrap_size`, else at the smallest size; `fitOptions` in `render.ts`); nothing is cut off (`fitPlan` is the arithmetic).
- **Pictures.** `pnpm viewshots` takes each design built in and the starter design of one's own in the print view with fixed sample data, one printed page at a time, so a change of the designs can be compared pixel by pixel ([building.md](building.md#comparing-the-race-views)).
- **Printing.** `@page` A4 without margins is set only while the view is shown, nothing else printed. The page is as the design gives it (`page`; the five built in are upright): `pageOf(design, choices)` and `pageCss(page)` in `lib/certificates.ts`, the sheet sized by `pageSize` (`lib/certificateDesign/validate.ts`) and its small preview a sixth of it (`previewSize`: 35 × 49.5 mm, on its side 49.5 × 35 mm). A sheet on its side wider than the window scrolls sideways.
- **Content.** What a certificate shows depends on the kind of run (`statsOf`). Every design, built in or of one's own, shows these values in its field `values`, and its texts at the size it gives, made smaller and then wrapped when they do not fit (see **Files** above). Places 1–3 not disqualified are ticked at first (`preselected`).
- **Texts.** The texts (event, place, date, signature) are filled in from the result (`defaultTexts`) or come from the store's `certificates.rs`.
  - `CertificateTexts` are kept as JSON in the `certificate` column of `results`, next to the document so that replacing it keeps them.
  - They are given as `certificate` in `GET /api/results/{id}`.
  - They are set and forgotten with `PUT`/`DELETE /api/results/{id}/certificate` (race control, at most 200 characters each, also for the run under way).
- **Design.** The design printed last is the `certificate_design` setting: `GET /api/settings/certificates` for everyone (in `PUBLIC_READS`), `PUT` with a login (the UI offers it to race control: `edit_certificates` in `permissions.ts`).
  - The setting is one text: the name of a design built into the UI (`CertificateDesign::NAMES`) or the id of a certificate design of a package, `<package>/<part>` ([extensions.md](extensions.md#certificate-designs)). A part's id has a `/` and a name of a design built in none, so the text is never ambiguous.
  - The store reads it as `CertificateChoice` (`certificates.rs`): `Builtin(CertificateDesign)` for a name, `Own(id)` for anything else of the form of a part's id (`is_part_id`), `Builtin(Classic)` for anything else (such as the id of a package alone) and while nothing is kept.
  - `CertificateChoice::parse` tells a value that names nothing apart (`None`); `from_setting` reads what is kept, `as_setting` writes it. `Database::certificate_choice` and `set_certificate_choice` read and keep it. Whether a design of one's own still exists, or has a problem, the store does not know there; the caller looks it up in the packages.
  - **API** (`result_api.rs`): `CertificateSettings {design}` is a text, the name or the id as kept (the schema's pattern takes a name or a part's id). The designs themselves are `GET /api/certificate-designs[/{package}/{part}]` ([extensions.md](extensions.md#certificate-designs-in-the-service)).
    - `PUT` reads it with `CertificateChoice::parse` (`bad_request` for `None`) and takes a design of one's own only if `certificate_api::usable_design` finds it without a problem (`unknown_certificate_design`, 404; `certificate_design_unusable`, 409, with `reason`), then keeps it with `set_certificate_choice`.
    - `GET` answers the design that applies: a design of one's own that is gone (deleted later) or has a problem gives `classic`, while the setting keeps the id, so it applies again once the package is back. `ResultState` holds the app's `Extensions` for this; the packages are read after the database lock is let go.
    - Before designs of one's own `design` was an enum of the five names; old clients that send those go on working.
  - **UI.** The UI handles the choice in four steps:
    - names: `BuiltinCertificateDesign` names the designs built in (`designs` in `lib/certificates.ts`, held in step with `CertificateDesign::NAMES` by a store test; `isBuiltinDesign` tells them apart);
    - loading: `CertificatePrint.svelte` reads the list of designs of one's own (`api.certificateDesigns()`) and the full design of each without a problem (`api.certificateDesign(id)`); one is offered once it is read, one that cannot be read is not;
    - choosing: `designChoices(designs, own, language)` gives the `DesignChoice`s (those built in in their order, then those of one's own by name, then id, without those with a problem); `chosenDesign(setting, choices)` preselects the design the setting names if it is offered, else `classic` (also while the designs of one's own are still being read);
    - drawing: `Certificate.svelte` takes `design` (a name or an id) and `own`, the `CertificateDesignDetail` of a design of one's own; it draws that, else the design built in of that name (`builtinFieldDesign(name)`, data in `lib/certificateDesign/builtin/`), else the classic one, all with `OwnDesign.svelte`, so the designs built in print the way a design of one's own does ([extensions.md](extensions.md#drawing-a-certificate-design)).
  - **Copies.** All five designs built in can be copied as a design of one's own on the extensions page's **Certificates** tab (`copyableBuiltins` in `lib/certificateDesign/builtinCopy.ts`, in the order of `designs`; [ui.md](ui.md#extensions-page)). The service does not know these designs, so the UI makes the copy with the calls the editor saves with (`copyBuiltinDesign`):
    1. it loads the images the design names from its own build (`/certificates/<name>/<file>.svg`); nothing is made if one fails;
    2. it makes a design named "<name> (copy)" in the UI language (`builtinCopyName`; the part's id comes from that name) in the package the administrator chooses (`choosePackage`, a new one named so at first);
    3. it puts the images at the design's paths, or at free ones where that package has files of those names (`PUT /api/certificate-designs/{package}/{part}/files/{*path}`, where the service makes each SVG safe as any put);
    4. it sends the design as it is built in (`saveDesign`).

    A refusal deletes a new package again, and removes the copy from a package that was there (`removeExtensionPart`). A store test (`svg.rs`) holds that making the images of `ui/public/certificates/` safe leaves every element and attribute of them, so a copy looks as the design built in.
  - **Backups.** The packages are in `extensions/` and the setting in the database, so a backup brings both; a backup without the package chosen gives `classic`.
  - **Updates.** Reading is the migration: a name kept by an older version is the design built in it names (`tests/installed.rs`), and nothing is rewritten. An older version reads the id of a design of one's own as a design it does not know and offers the classic one; the value stays until a design is chosen there.
- **Look.** The designs use fixed paper colours, not the design values, so they print as they look in either colour scheme and with any theme ([ui.md](ui.md#printing)), and their own fonts (`ui/public/fonts/certificates.css`, linked only by the print view: Noto Serif Display, Tangerine, Roboto, Roboto Condensed, Fraunces and Jost as OFL Latin subsets, plus Inter and JetBrains Mono).
- **Images.** Every design gets the same props (`props.ts`), the images among them by address:
  - the logo (shown by every design), the driver's photo and the car's image (motorsport);
  - the logo is the first that loads of the design's own (`designLogo` in `lib/certificateDesign/render.ts`), then the chain of [Printouts](#printouts):
    - `CertificatePrint.svelte` reads `PrintSettings` itself and takes `certificateLogos(designLogo, settings, trackLogo, themeLogo)` per design offered, so each preview shows its own; `loadedLogo` picks the first of the chain not known to fail once it has loaded;
    - its caller gives `trackLogo`: the logo of the track a saved result was driven on (`CertificatesPage.svelte`), of the chosen one for a race evening and a series (`printTrackLogo(printSettings)` in `RaceDaysPage.svelte`), that of its track for an evening on one of another installation (`dayTrackLogo`);
    - the logo shows once it is known whether there is a logo for printouts, so the track's does not flash first;
    - the five designs built in show it in their logo place and carry no SlotPilot logo or lettering of their own (Classic's line above the title is the signature's caption, left out without one; a test fills in each field of a design built in and looks for the name);
  - they are the current ones, found by the ids in the certificates and by trying to load them (`imagesOf(certificates, ...logos)` with the chain of logos of every design offered, each address once); past the browser's cache with the time the view opened as `?v=`, unless the address carries a version already, as the logo for printouts and the chosen track profile's do (`freshImageUrl`);
  - `null` for one that is gone, whose room then stays out.

### Printouts

Printouts of a result, a race evening or a series and the guests' sign-up poster show a logo at the top. The logo for printouts comes first; without one the track profile's logo is used, without that the light logo of the display's theme, without that SlotPilot's. A logo that does not load gives way to the next.

- **File.** The logo for printouts is one image for the whole installation: `photos/print-logo.<ext>` (`PrintLogo` in the store's `photos.rs`, `Photos::print_logo`), stored as track logos are (scaled to at most 1024 pixels, SVG made safe). Lying in `photos/`, it is in every backup. A backup made before it existed removes it on restore; an older SlotPilot leaves the file alone.
- **API** (`slotpilot-server/src/print_api.rs`, tag `settings`):
  - `GET /api/settings/print` for everyone (in `PUBLIC_READS`): `PrintSettings {logo, track_logo}`, each the address with a version (the file's modification time, as for photos) or `null`. `track_logo` is the logo of the chosen track profile (`App::chosen_track_logo`), as the snapshot's `track.logo`.
  - `GET /api/print-logo` for everyone (in `PUBLIC_READS`): the image as `photo_response` serves photos (`nosniff`, cached, `SVG_POLICY` for SVG); 404 `unknown_profile` without one, as for a track profile without a logo.
  - `PUT /api/print-logo` (administrators, the raw image up to 25 MiB, `unsupported_photo`, `invalid_svg`, `photo_too_large`) and `DELETE /api/print-logo` (administrators; none is no error) both answer `PrintSettings`.
- **UI.** `api.printSettings()`, `api.putPrintLogo(file)` and `api.deletePrintLogo()` (`ui/src/lib/api/client.ts`). The printouts show the logo in `PrintHeader.svelte`, only on paper except on the sign-up poster; a saved result takes the logo of the track it was driven on, a race evening on a track of another installation the one of that, other evenings, a series and the poster that of the chosen track profile (`ui/src/lib/printLogo.ts`; [ui.md](ui.md#printing)).

### The results page

`ui/src/ResultsPage.svelte` is the results page (`/results`; its editor actions `view` and `certificates` give `/results/<id>/view` and `/results/<id>/certificates`), with its helpers in `ui/src/lib/results.ts`. In a race or a heat it notes "(not finished)" after a driver who did not reach the finish (`missedFinish`), but not in a knock-out race nor where the time ran out for the metre lap (`metre_lap_end`, in results saved before an entry with a metre lap), as those have no finish to cross.

- **The list.** A `DataTable` of `api.results()` with the columns when, run (`resultTitle` with the run's name), track, race profile, winner and entries, the results of a run kept together (`groupRuns`). A click on a row opens the result (`rowOpen` of `DataTable.svelte`); each row has buttons for its certificates and, for race control, delete (`delete_results`).
- **The buttons of a result.** **Back to the list**, **Print / PDF**, **Certificates**, the exports **JSON**, **CSV** and **Sectors as CSV** (with timing only), **Analysis** and **Event log** (not for the overall result of a race in heats), the replay ([Replays in the UI](#replays-in-the-ui)) and **Delete** (`delete_results`).
- **Unknown drivers.** Where neither driver nor team is known, tables say **Unknown** (`entryLabel`, `winnerLabel` in `lib/teams.ts`). Where the lane otherwise stands for an entry (captions, the analysis, certificates), only a result of a [data import](data-import.md) says so (`entryOrLane`), as in one measured here nobody was assigned to the lane. The files keep it empty: `driver` is `null` in JSON and an empty cell in CSV, as in the lap log's.
- **Imported results** have the mark **imported** (`ImportedMark.svelte`) beside their title, in the list and on their page. For administrators it links to the import, if a data import brought them; those from a series package or a result file have none.
- **The evening.** Above the buttons, for a result an evening counts, **Part of race day** with a link to the evening's overview (`SavedResult.evening`, see [Race evenings](#race-evenings)); not printed.
- **The sheet**, which is what prints:
  - `PrintHeader` with the logo ([Printouts](#printouts)), the title and the facts: when, track, race profile with length and knock-out, and the series rounds the result is assigned to (unassigned there with `manage_series`);
  - for race control, the field **Name of the race** (`name_runs`, [Names of runs](#names-of-runs)) and assigning the result to an open series (`manage_series`, `slotOf`, [Assigning results](#assigning-results)); neither prints;
  - the table of entries, whose columns appear only where the result needs them (`hasStartGaps`, `hasReactions`, pit stops, race spread, knock-out, consistency), then the bracket, the standings after a heat, penalties and corrections (given and taken back with `give_penalties`, `correct_laps`), lap times, sector times, pit stops, tires and rain, and the event log without the passes (`printedEvents`).
- **Late answers.** An answer counts only for the result still shown: the result the path names (`Latest`), its race profile's catalog, and a result changed by a penalty, a correction or a series given or taken back (`showChanged`), as another result may have been opened meanwhile.

## Replays

A saved run can be played again in the race views, on every display or on one display alone. This is not the journal's replay for crash recovery.

### What a replay shows

The server's `replay.rs` builds, purely from a saved result:

- what the views would have shown at any moment (`Replay::snapshot(at_ms)`, a `Snapshot` as during the run);
- the race events as announcements (`cues`).

`Replay::new` takes the chosen `SavedResult`, the run's other results and `Known` lanes, logo, drivers, cars and teams. The lanes and the logo are those of [the track of the result](#the-track-of-a-result); drivers, cars and teams are not looked up for imported results, whose ids are foreign.

- **Laps and holds.** Each entry's laps at their `timed_laps` end times; pauses, chaos and lost connections as holds of the clock; the result as saved (penalties, corrections) and its podium at the end.
- **Segments.**
  - A qualifying [by turns](racing.md#qualifying-by-turns) plays one part per run driven, as a race in heats its heats: each is a result of its own (`RaceResult::of_run`), with the run's drivers on their lanes. Between the runs the state is `between_runs` with `heat_podium`, 10 s after a group and 5 s after a single driver, and at the end the overall podium. `TurnsContext` makes `qualifying.plan` with the standings over all runs so far and announces the end of each group.
  - One after another where every driver has a lane of the track plays one segment after another, with everyone in the standings; each entry's `runs` say in which it drove. Results of up to 0.3.0 name no runs and play as before.
  - A practice whose drivers changed plays as one part. `RaceResult::by_stint` gives an entry for every stint, `stint_times` takes from the log from when to when each had its lane, and every lane shows the stint under way there (`Part::row_on`) with all laps of its driver.
  - The overall result of a race in heats plays its heats in order with the heat's finish screen between (`HEAT_SCREEN_MS`, state `between_runs` with `heat_podium` and `meeting`) and the overall podium at the end (`END_SCREEN_MS`).
  - A heat alone plays as a race.
- **Imported results** of a [data import](data-import.md):
  - A lane or an entry on the podium without a known driver has `driver_unknown`, so the views say so instead of the lane's name.
  - They do not say how long the run was: the mode is then a race of 0 laps, which the views show as no length at all.
- **Weather.** The result's `rain` phases on the race clock and its `rain_warning` events (`rain_coming`/`rain_ending` cues) give the snapshot's `weather` (`PartWeather`), dry before the start and between runs.
- **Start lights.**
  - `split` takes `countdown`, `lights_out`, `countdown_aborted` and events before the start from the event log and hangs them on the start or resume they lead to.
  - `Countdown`: red one per second from its begin, out, green for 3 s; yellow while paused. A saved result keeps no start mode, so every countdown replays as five-light start lights (`mode` `f1`, `step` as `red`, no `false_starts`).
  - A stood clock without a `countdown` event counts down the standard 5 s (`STANDARD_COUNTDOWN_MS`).
  - Each segment begins its countdown and a second (`LEAD_MS`, at most `MAX_LEAD_MS`) before its start, the views showing setup until then.
- **Fuel and tires** (`RowGauges`).
  - They come from:
    - the result's `gauges` (the profile's per-lap amounts, low and worn levels, reminders, change time, by driving style);
    - each entry's `levels` (start, after every lap, fuel taken in) and `tires.changes`.
  - Levels step at each lap's end.
  - Fuel rises evenly over each refuel piece (`refuelling` meanwhile).
  - New tires come at the change, with `changing_ms` counted over the change time before it.
  - By driving style, the last lap's use and the laps left from the last three judged laps.
  - `fuel_low`/`tires_low` are announced again with the reminder level.
  - Tires without wear (`gauges.tires.wear` false) have no levels: they replay at 100 % with their changes (`RowGauges::new`).
  - Results without `levels` or `gauges` (saved before) replay without bars.

### Playing

`ReplayPlayer` moves the replay on in real time at 1, 2, 4 or 8 times (`SPEEDS`), pauses, jumps (a jump says nothing of what it skips) and gives the `Replay` DTO. `ReplayDto` in `protocol/messages.rs` carries:

- result, `scope` (`all` or `own`), `at_ms`, `length_ms`, speed, paused;
- `parts` (where each heat begins);
- the `snapshot`;
- `events`, its race events since the last message.

`announcements` stays about the live race.

### On every display

Race control's commands `replay_start` (`result`), `replay_control` (`speed`, `paused`, `at_ms`, each optional) and `replay_stop` steer a replay on every display.

- `App::start_replay` starts one only while `replay_may_run` (no start lights counting down and the state setup or over).
  - Else `not_allowed`.
  - `unknown_result` for an unknown result, 404 over HTTP.
  - `nothing_to_replay` for an overall result whose heats are not saved (imported from a series, or its heats deleted one by one), 409 over HTTP: `Replay::new` gives `None` when it has no part to play, and every replay has at least one (`first`, then `rest`). `/ws?replay=<id>` and `GET /api/results/{id}/replay` answer the same.
- `App::tick_replay` (from the live loop in `main.rs`, 10 times a second) sends the message `replay`, which a `Feed` also sends on connecting and after lagging.
- `{"replay": null}` is sent when it ends: played to its end, stopped, or at once when `publish` sees a run under way or the start lights.

### On one display

`/ws?replay=<id>` (optionally `at_ms`, `speed`, `paused`; `live.rs`, `serve_replay`) serves only the status and that display's own replay (scope `own`) on the socket.

- It is steered by `replay_control` without a login.
- Every other command is refused (`not_allowed`).
- It goes on whatever the race does meanwhile.

`GET /api/results/{id}/replay?at_ms=` (public, experimental) gives one moment.

### The sample race

Result 0, which no saved result has (SQLite gives ids from 1), is a sample race built into the service (`sample.rs`), for previews of the race views without a race of one's own.

- **The file.** `crates/slotpilot-server/assets/sample-result.json` is a `slotpilot.result` v1 file embedded with `include_str!`: a race of 8 laps on four lanes with fuel, five-light start lights, a pause, a time penalty on lane 1 and a refuelling stop on lane 3, with invented drivers and cars. It was driven on the simulator ([testing.md](testing.md#the-sample-race) says how to make it anew). Reading it migrates it like any result file.
- **Its replay.** It is replayed like an imported result: `Known::default()`, so no drivers, cars or teams from the database, no `run_results`, the lane colours of `LANE_COLORS` and no track logo. It is built once (`sample::replay()`, an `Arc<Replay>`); `ReplayDto.result` is 0, `pursuit_preview` empty as in every replay.
- **Only a display's own replay.** `App::own_replay(id)` gives the sample for 0 and `replay_of` for anything else; only `/ws?replay=<id>` (`live.rs`) uses it. `replay_start` with `result: 0` and `GET /api/results/0/replay` go through `replay_of` and answer `unknown_result`; the result lists never have it.
- **Scenes** (`sample::scenes()`, `SceneKind`), worked out once from the replay of its events, searched every 100 ms (`SCAN_MS`):
  - `start_lights`: the first moment the countdown shows three reds;
  - `paused`: the middle of the pause;
  - `racing`: the last moment of the running race at least 1.5 s before the first driver finishes, so every lane races with its fuel and the penalty;
  - `finished`: 2 s after the winner screen begins.
- `GET /api/preview/sample` (`preview_api.rs`, public, experimental) gives `{result: 0, length_ms, scenes: [{scene, at_ms}]}` in the order the replay shows them; a view shows a scene with `/view/<view>?replay=0&replay_at=<at_ms>&replay_paused=on` (the path by the view's id, `viewPath`).

### Replays in the UI

- `ui/src/lib/replay.ts`: link and socket query, `replayMayStart`, `replaySounds`, `replayJumped`, `replayMoved`; `replayLinkQuery`, `replayLinkPosition`, `replayLinkKey`.
  - A display's own replay writes `replay_at`, `replay_speed`, `replay_paused` into its link with `history.replaceState` every 5 s of the replay and at once on pause, play, speed or a jump.
  - A reload opens the socket there.
- `Connection.replay` and `onreplayevents`:
  - a replay on every display kept from a lost connection is forgotten with the next socket's first snapshot;
  - a display's own goes on where it stood.
- `ui/src/ReplayBar.svelte` (play and pause, slider, speeds, end) is shown in race control on the race page and the results while a replay plays on every display (`replay_all` in `permissions.ts`).
- The results page offers:
  - playing on every display;
  - with a view chosen among those with lanes (`replayEntries()` of the directory, [views.md](views.md#who-reads-the-directory)), the link `/view/<view>?replay=<id>` (`replayViewUrl(view, id)` over `viewPath`, `viewUrl` with `replay`) for one display.
- `ViewPage.svelte` shows the replay's snapshot in place of the race:
  - a `Replay · n×` notice at the top in every design and the bar at the bottom (always for its own replay, for race control on every display while the mouse moves or it is paused);
  - it hides race control's buttons and keys and the slide show (the chaos design's button and the phone's chaos and pause buttons call nothing: `chaosButton`/`phoneButtons` with `replay`);
  - it lets the rain overlay take a replay that moved (`Connection.replayMoves`, `forgetRain`) as weather seen first (rain jumped into fades in calm, rain played into bursts);
  - it speaks and plays tones only at 1× (`replaySounds`), its log cleared when a replay begins, ends or jumps.

## Records

Lap records are the track record and the best lap of each driver, car and lane per track profile, worked out from the saved results and shown on a public page; a lap beating the track record is announced during the run.

### Working them out

`slotpilot-store/src/records.rs` works them out from the saved results (`track_records`, `track_record`):

- every counted lap (`lap_times_s`, as corrected, and a best lap a result of the past [only names](#the-tracks-own-past)) of every result but the overall result of a race in heats and results imported from another installation (`SavedResult::imported`), of the track's own past only as chosen;
- without disqualified entries;
- grouped by the id of the track profile it belongs to ([The track of a result](#the-track-of-a-result));
- of equal times the older keeps it.

`GET /api/records` (in `result_api.rs`, public) serves them.

### Ghost laps

`ghost_laps` gives per track the track record and each driver's best lap as `GhostLap`s with their sector times.

- The sector times come from the entry's `lap_timing`, the lap as driven found by `driven_lap`:
  - the same lap in practice;
  - else the timed lap of the same time;
  - none for a time corrections made, nor for a best lap a result only names.
- They are served by `GET /api/records/ghosts?track=<id>` (public, experimental, in `PUBLIC_READS`).
- They are worked out for every track at once and kept in `ResultState::ghosts` (`GhostCache`) until the results stamp changes.

### Records page

`ui/src/RecordsPage.svelte` (`/records`, public, logic in `ui/src/lib/records.ts`) shows, each linking to the run's analysis:

- the track record;
- tabs with the best lap per driver, car and lane;
- plus, where results measured them, the best time of each sector per lane and the highest top speed per driver.

### The track record during a run

- The session holds the chosen track's record (`set_track_record`; `wants_track_record` asks for it again after a result change or another track). `App::look_up_track_record` reads it from the database in `publish`.
- After each pass `check_track_record` announces `track_record` when the run's fastest lap beats it (never without a lap saved before) and logs it as a race event (`track_record` in the result's events).
- The journal's `Begin` keeps the record from before the run (`track_record_ms`, left out without one), and a replay holds the laps against it (no announcements, as always in a replay).
  - So a run continued after a crash has its record in the log and on the winner screen and does not announce it again.
  - A journal without it (written before it was kept) replays no records, as before.
- The snapshot has the record as `track_record_ms` for the race views, so a display polls nothing. `App::shown_track_record` fills it in as `evening` is, not the session:
  - It is the fastest lap saved on the track, read again only when the results stamp or the track changed (`saved_track_record`, which `look_up_track_record` uses too), or a faster lap of the run (the heat) in the snapshot's standings until the run is over, disqualified drivers left out.
  - So a record that falls shows with the lap that broke it, and none is left behind by a lap corrected away, a run thrown away or a result deleted or corrected. A change of saved results alone sends no snapshot: a display has it with the next one.
  - Missing without a lap saved (as nothing is announced then either) and in a replay.

## Statistics

Statistics of drivers, cars and saved teams (races, wins, podiums, laps, best laps per track and their development, consistency, reaction times at the start, two drivers compared) are worked out from the saved results and shown on a public statistics page.

### Facts and figures

`slotpilot-store/src/statistics.rs` works them out from the saved results in two steps:

1. `run_facts` takes from each result what counts (`RunFacts`/`EntryFacts`):
   - kind, start, track;
   - each entry's place among those not disqualified (only in a race, mini race or the overall result of a race in heats with more than one entry; `race`);
   - the drivers of a team (`members`, the starter added if missing), the saved team, the car, and in a practice driven with several cars the part with each (`by_car`), which the figures of the cars go by;
   - the laps and best lap of each driver who drove (`Drove`, by `lap_driver`; none in the overall result, whose heats count; no best laps of the disqualified, as the records);
   - the consistency rating of an entry driven alone;
   - for a race or heat driven with SlotPilot what its events and gauges tell (`moments`, `race_moments.rs`), for the [fun facts](ui.md#fun-facts);
   - the entry's reaction time at the start (`reaction_s`), for the driver who started it (`driver`, a team's starter), only from a race, mini race, heat or qualifying (`ResultKind::Race`, `Heat`, `Qualifying`; never the overall result, which repeats its heats), not of a disqualified entry and not of an imported result (`imported`: another installation's sensors and start light time otherwise; its best laps count on its own track).
2. `overview`, `driver_statistics`, `car_statistics`, `team_statistics` and `duel` count the facts a `StatisticsFilter` lets through:
   - `from`/`to` as UTC instants compared as text with `started_at`, `utc_instant` normalising them;
   - `track`.

### Rules

- Races are races, mini races and races in heats as a whole (never a heat, practice or qualifying).
- A race of one entry is driven but no win or podium.
- A disqualified entry drove the race without a place (`disqualified` counted apart), and those behind move up.
- A team's place counts for each of its drivers, counted apart as well (`*_in_team`).
- Laps and best laps of every kind of run go to the driver who drove them; also a best lap a result of the past [only names](#the-tracks-own-past), without a lap more being counted, but none of the past too short to be a real one. Consistency and the lap time analysis use single lap times only.
- Reaction times go to the driver who started the entry; a car and a saved team count those of their entries. `Figures` has the best and the mean (`best_reaction_s`, `mean_reaction_s`, `null` without any, as for results saved before reaction times were kept); the count and sum behind the mean stay out of the API (`#[serde(skip)]`). They follow the filter like every other figure.
- A saved team has figures of its own.
- Names are those of the newest result (else of the roster, for a driver, car or team without results; else `unknown_*`).
- The track a result counts on is chosen in one place (`OwnTracks::counted_on`, taken into `RunFacts::track`), and the filter in one struct:
  - one of a track here under that profile's id, also an imported one that is known by its UUID;
  - one of another installation under the id `foreign:<uuid>`, without a UUID `foreign:<name>` (`FOREIGN_TRACK`), by its own name: two tracks of the same name stay apart if their UUIDs differ, those without are joined by name.
- The filter also:
  - holds the series filter (`runs`, the runs of a series' results, `Database::series_runs`).

### API

The server's `statistics_api.rs` (tag `statistics`, experimental, public, in `PUBLIC_READS`) serves:

- `GET /api/statistics`: every driver, car and saved team with their `Figures` (the best lap only with a track chosen), and every track with results.
- `/api/statistics/drivers|cars|teams/{id}`:
  - figures;
  - best lap per track (`BestLap`, with its result's id, `kind`, `heat`, `mini` and run `name`, to title it);
  - the best lap of each run and lane as `LapPoint`s;
  - a driver's `SpreadPoint`s of runs driven alone;
  - cars and teams used, or the drivers of a car or team.
- `/api/statistics/duel?first&second`.

Each takes `track`, `series` and either `from` and `to` or a `period` by name (`bad_request` for an instant or period that is none, and for both together). `calendar.rs` in the store turns a `Period` (`this_month`, `last_month`, `this_year`, `last_year`, `last_12_months`) into instants, by the calendar of the service's time zone: `LocalTime` asks SQLite for it, and tests give it another one.

### Caching

The server keeps the facts (`StatisticsState`) until the store's `results_stamp` changes or the consistency threshold changes. `results_stamp` is a process-wide counter that every save, replacement and deletion of a result and every database opened, such as a restore, advances.

- Only if a result of the past has no limit for its best laps does it also read the lap log for the usual lap times (`StatisticsState::read_laps`, in steps that let go of the database, as for the activity). Laps driven since the results last changed do not count in them yet.
- It works the facts out anew outside the database's lock: it holds the database only to fetch the stored rows (`Database::unread_results`), read after it is let go.
- Requests that find them stale at once (after a heat, from the slide show and every statistics page) wait for one of them to work them out (`StatisticsState::facts`, single-flight).
- A request holds the database only for the series of its filter and the names it looks up, not while its figures are worked out.
- Beside the facts only the [activity](#activity) is kept.

### Activity

`slotpilot-store/src/activity.rs` counts how much went on at the track: laps, races, race days, drivers and the way driven, the same for the period before, the laps by month or year, lists of ten (most laps, most race days, longest winning streaks) and the busiest day, the race with the most starters and the closest finish. `activity_api.rs` serves it as `GET /api/statistics/activity` (`getActivity`, tag `statistics`, experimental, in `PUBLIC_READS`), with the filter of the statistics.

An `ActivitySource` is put together from the facts of the statistics and the sums of the lap log; `activity` answers a query from it, and `drivers`, `most_starters` and `closest_finish` can be asked alone.

- **Laps of the track** are all in the lap log, whatever their state, with those deleted for good, by the minute they ended: the same as `/api/laps/totals`. With a series chosen, they are those of its runs; of runs whose laps were deleted, only those their result counts are known.
- **Laps of a driver** are those the results count, practice and qualifying included, by when the run began: the same as in the statistics. So a run over midnight can fall on another side of a period than its laps.
- **Left out:** results imported from other installations and runs on the simulator. The track's own past counts.
- **A race day** is a day of the service's time zone with a race or a heat. A race in heats is one race, on the days of its heats, and its overall result adds no laps.
- **The way** takes the lane's length as it was driven, else today's from the track profile, else the mean of the track's lanes, which makes it `approximate`. Laps without any length are told in `laps_without`.
- **A winning streak** goes over the races of more than one starter a driver took part in, by when they were driven, from two wins on. Wins in a team count for everyone in it and are told apart (`wins_in_team`). Of equally long ones the first counts; `running` says that it has not ended.
- **The closest finish** needs the total times of the first two, with the same laps, in a race decided by laps and time. Of equals the first counts, as for the other two.
- **The period before** has as many days as have begun of the period: this month to the 10th against the last one to the 10th, a whole month against the whole one before. There is none without a begin.
- **The course** goes by month up to 36 months, then by year, from the first lap ever at the earliest.
- **Lists** share places between equals, who go by name.

The server keeps the source (`ActivityState`) until the facts change; when only the lap log does, for 30 s at least. If the log changes while it is read, it is read again, three times at most. The filter, the day and the lane lengths are applied to each request, so a new day or a lane measured counts at once. `measure_the_activity_of_many_laps` ([testing.md](testing.md#tests-that-only-run-by-hand)) measures it: with a release build, 100,000 laps took 30 ms to put together and 500,000 about 150 ms, 2 ms of it at a time with the database held for laps; an answer from it takes up to 4 ms.

### Statistics page

- `ui/src/StatisticsPage.svelte` (`/statistics`, in the public section): tabs drivers with the saved teams below, cars, compare, [activity](#the-activity-tab).
  - The filter sits above everything, turned into the query by `statisticsRange`:
    - period (`periods`: all, those the API knows by name, sent as `period`, or from–to as local days, the last day whole). The lap log offers the same periods, but its API takes only instants, so `periodInstants` works them out in the browser;
    - track (`trackNames`: each by its own name, one of another installation with a number, "Club (2)", if another track has the same);
    - series.
- A page per driver, car and team as the page's editor (`/statistics/<id>/driver|car|team`, `statisticsUrl`; links open in the page on a plain click, `opensHere`) in `StatisticsDetail.svelte`.
- The best laps per track name their run as the results list does: `resultTitle(lap, t, lap.name)` from the best lap's `kind`, `heat`, `mini` and `name` (taken into `RunFacts` with the result), linked to the analysis, with the date after it.
- `StatisticsCompare.svelte`, the tiles of `StatisticsFigures.svelte` (the reaction times as two more tiles, formatted as times, only when there are any: `reactionTiles`).
- The development of the best lap in `BestLapDevelopment.svelte`:
  - track and lane picked there;
  - per race day the best lap as a line and the best so far, `runningBest`, as a step line;
  - on `StatisticsChart.svelte` (built as the analysis chart, values over local days, `niceScale` from `lapTimeChart.ts` with finer steps).
- Logic in `ui/src/lib/statistics.ts`.
- The drivers, cars and teams pages link each row to its statistics ([drivers-cars-teams.md](drivers-cars-teams.md#pages-export-and-import)).

### The Activity tab

`ui/src/StatisticsActivity.svelte` shows the answer of `GET /api/statistics/activity`, logic in `ui/src/lib/activity.ts`. It asks when the tab opens and when the filter changes, as the other tabs do, and does not poll.

- **Totals** are tiles (`dl.figures`, as the key figures of a driver) with the period before below: an icon and words, no colour, since more is not better. Ways are compared only where both periods have one, and without a difference if one lacks laps (`laps_without`).
- **Ways** are written as in the lap log (`distanceText`); approximate ones with "about" and fewer decimals (`driven`).
- **No lengths:** if laps were driven but `mm` is `null`, those who may edit track profiles get a hint with a link to them; everyone sees a dash.
- **The chart**, `ui/src/ActivityChart.svelte`, stacks races, practice and free driving in a bar per month or year, each kind always in its colour (`lapKindColors`, chosen to stay apart for the colour-blind in both colour schemes), with the numbers as a bar's tooltip and in a table below. `barLabels` leaves out labels that would touch.
- `ui/src/ChartFrame.svelte` is the frame it shares with `StatisticsChart.svelte`: axes, lines across and legend.
- **A streak** is called running only if the period reaches today (`streakRuns`), as the service does not count what came after it.

## Race series

A race series (of drivers or of saved teams) counts the results assigned to its planned rounds by a points scheme, with bonuses, dropped results and a tie-break, and shows its table on a public page, on the winner screen, in exports and on certificates.

### Storage

The store's `series.rs` keeps them (tables `points_schemes`, `series`, `series_rounds` from a migration, which also gave `results` the column `imported`).

- A `Series` has `kind` drivers or teams, `scheme` (a `PointsScheme` copied into the series), `drop_results`, `tie_break` (`places`/`last_round`/`shared`), `closed`, and `rounds` by date, then as made.
- A `SeriesRound` has a name (may be empty and shows as "Day n"), a date, an optional track profile id, and one `race` and one `qualifying` result, each `ON DELETE SET NULL`. Every round is one race evening ([Planned evenings](#planned-evenings)); `evening` and `cancelled` tell of it.
- `entrants` and `plan` are the series' regular drivers with their cars and what its evenings drive by default.
- A `PointsScheme` gives:
  - `points` by place, or `linear` (the first gets as many as entries, each next one less);
  - bonuses `fastest_lap`, `pole`, `participation` (0 none).

  Built in: `f1`, `linear`, `club`. Schemes are saved as templates (`SchemeTemplate`).

### Assigning results

`Database::assign_result` puts a result into a round given, else the first round without a race whose evening is neither cancelled nor under way (its own final race would take the place), else a new one dated the run's local day with the result's track. A result in another round of the series in the same slot moves.

- `RoundSlot::of`: a race but no mini race and the overall result of a race in heats go to `race`, a qualifying to `qualifying`, anything else `NotCountable`.
- `fits`: a driver series takes no entry with a team, a team series only entries of saved teams, else `WrongEntrants`.
- A closed series refuses every change (`Closed`).

Every change advances `results_touched`.

`Database::atomically` runs a step as a savepoint (a transaction of its own, or a part of one begun already), undone if it fails or panics. `assign_result` uses it, so a round it adds goes again if the result cannot be assigned.

### The table

`series_table.rs` works the table out, pure (`series_table`, `Database::table_of`, `open_series_tables` for every open series):

- **Places** among those not disqualified.
  - Shared places of a bracket get the average of their points, rounded up.
  - That average is held to the places there are and added up only over the places that score, so a saved result with a shared place far beyond its entries costs nothing.
  - The places of a result are worked out once by sorting its positions (`Places`), and the rounds' scores are looked up by competitor, so a long result costs about as much as sorting it, not its entries squared.
- **Fastest lap** to the best lap of those not disqualified (on a tie the better placed).
- **Pole** to the qualifying's first if they drove the race and were not disqualified.
- **Participation** to every entry not disqualified.
- **Disqualified**: 0 with no bonus.
- **Dropped results**: at most `drop_results` and never all rounds driven; missed rounds first, then the fewest points, then the earlier.
- **Ties** by `tie_break`:
  - `places`: more wins, seconds, … then the better place in the last round both drove;
  - `last_round`: that alone;
  - `shared`: sharing the place.

### Export

`series_file.rs` exports:

- the `slotpilot.series` file (`schemas/slotpilot.series.v1.schema.json`, held to the code by `tests/schema.rs`);
- a CSV (a dropped result in parentheses, `-` missed, `DSQ`).

### API

The server's `series_api.rs` (tag `series`, experimental):

- **For everyone** (in `PUBLIC_READS`): `GET /api/series`, `/api/series/{id}` (series, table, the results assigned), `export.json`, `export.csv` and `/api/series/schemes`.
- **For race control**:
  - creating, changing, closing (`PUT …/closed`) and deleting series;
  - rounds (`…/rounds`, `…/rounds/{round}`);
  - `POST …/assign` (`{result, round}`, through `App::assign_to_series`, which publishes) and `…/unassign`;
  - templates;
  - the import: `POST …/import/preview` and `…/import` (see below).

`GET /api/results/{id}` says where a result is assigned (`series`, `Assignment`) and whether it was `imported`.

### Import

The import takes a `slotpilot.result` file of another installation, at most 16 MiB.

1. It is checked against the result schema (the server's `result_validator`) and with `foreign_result_fits` (`result_bounds.rs` in the store), which says what the schema cannot; `invalid_result_file` else. Every result brought in from elsewhere has to pass both, whichever way it comes. `foreign_result_fits` asks that:
   - its places lie among its entries (`places_fit`: positions and shared places from 1 to the number of entries);
   - every number is one a run can give (`hold`): at most 1,000,000 of anything counted, times up to 100,000,000 s, lanes 1–16 …, far beyond any run, but nothing that runs over when added up or makes a list as long as it says;
   - what it says of its track can be (`track_fits`): no more lanes than `MAX_LANES`, each with a colour `#rrggbb`, a short name and a length above 0, and no entry on a lane beyond them;
   - no list is longer than a run makes it (`MAX_RESULT_LAPS`, `MAX_ENTRY_RUNS`), and the runs of a qualifying are numbered up to `MAX_QUALIFYING_RUNS`;
   - `entries` and `standings_after` have at most `MAX_RESULT_ENTRIES` entries each, 256 (`MAX_LANES` squared: a full track's drivers in as many heats as it has lanes), as the schema says too (`maxItems`); `a_result_file_has_no_more_entries_than_a_run_can_have` keeps the two equal. Results saved here have no such limit.
2. `result_import.rs` in the store lists its drivers and replaces every id of the file:
   - drivers as chosen, else the driver of the same full name, ignoring case and extra spaces, else a new one; where several have the name, here or in the file, or the year of birth says otherwise, the preview gives no `driver` but everyone of the name (`same_name`), and an import without a choice is refused (`ambiguous_driver`);
   - the years of birth show as in a run of here ([drivers-cars-teams.md](drivers-cars-teams.md#birth-dates-and-drivers-of-the-same-name));
   - saved teams and cars by name, an unknown team losing its id and an unknown car left out.
3. It is saved with `save_imported_result` under a run id `import-<random>`, its track never a round's track.
4. The new drivers are checked before anything is made; then they are made, the result saved and assigned in one `Database::atomically`, so a refusal on the way leaves no driver behind.

A saved result may hold such numbers all the same, from an import before they were checked. So every saved document is read with `read_document`, which holds its numbers to the same limits (those of a run stay as they are), and what reads results need not ask. **A new number of a result goes into `hold`**, and into `tests/data/every-number.result.json`, whose numbers `tests/extreme_results.rs` and the replay's tests set to their extremes one by one.

### How a result gets there

- The final race of a [race evening](#series) of the series and the qualifying before it go to the evening's round by themselves.
- Any other result only when race control assigns it, or imports it. Setup knows no series; up to 0.3.0 it had one chosen, see [Updating from 0.3.0](#updating-from-030).

### Series page

- The tab `series` of `ui/src/RaceDaysPage.svelte` ([The page of series and race days](#the-page-of-series-and-race-days)):
  - `SeriesTable.svelte`: the list, closed series apart;
  - `SeriesForm.svelte`: name and kind, scoring (`SchemeFields.svelte`, folded), regular drivers, plan and, for a new one, its dates (`DatesFields.svelte`) in one form. The service takes these one by one: `saveSeries` (`ui/src/lib/series.ts`) sends them and deletes a new series again when one part is refused, so that the form can be corrected; turning a series of drivers into one of teams empties its drivers first;
  - `SeriesView.svelte`: the table, its race days (`DayTable.svelte`) with what counts, drivers, plan, scoring, exports, print, more dates and the import (`SeriesImport.svelte`).
- The block `series` of a layout shows the table of the series of the race evening (`Snapshot.series_choice`), read from `GET /api/series/{id}` without a login whenever the series, its round or the race's state changes ([views.md](views.md#the-blocks-of-times-and-of-the-kinds-of-race)).
- Assigning on the results page.
- Logic in `ui/src/lib/series.ts`; certificates of places 1–3 from `seriesCertificatesOf` in `ui/src/lib/certificates.ts`, their texts from `seriesTexts`: the date is that of the last round with a race, not cancelled (planned, or the race's day if none was or it was driven earlier), and empty before the first; `manage_series` in `permissions.ts`.

## Race evenings

A race evening runs sections (practice, qualifying, races of any format) one after the other. It is planned with its track, its drivers and its plan, alone or as a round of a series. The service sets up each section, race control may skip, repeat or finish early, and the evening is kept in the database over a crash or days, with an overview per driver on a public page.

### Storage

The store's `evening.rs` keeps them (tables `evening_templates` and `evenings` from a migration). An evening's sections and where it stands are one JSON document in `state`. An evening that is a round of a series is called as its round (`series_rounds.name`, empty: "Day n"); the migration `NAMES_OF_ROUNDS` gave rounds without a name that of their evening, unless it was a template's or shared by several.

JSON that cannot be read is an error, never a default that the next save would write over:

- `evening`, `open_evening` and `evening_template` fail;
- the lists leave such a row out and say so in the log at error level;
- the server's `load_evening` then has no open evening, so nothing writes over it.

What is kept:

- **Templates** (`EveningTemplate`): name, `TemplateSection`s of `kind` practice, qualifying or race and a race profile id; 1 to `MAX_EVENING_SECTIONS` 40.
- **Evenings** (`Evening`):
  - the sections with the profiles' names, copied from its plan (or a template) when begun, so later edits change nothing; each `pending`, `done` or `skipped` with the `run` whose result counts;
  - `current`, the next to drive;
  - `running`, the section and run under way;
  - `series`, what was assigned;
  - `finished_at`.

At most one evening is open (`AlreadyOpen`).

### Planned evenings

`evening_plan.rs` plans evenings, alone or as rounds of a series, up to `MAX_EVENINGS_AT_ONCE` (100) in one step.

- **Status** (`Evening::status`): planned (no `started_at`), cancelled, under way, done. An evening that never began is done while its round has a race, one assigned by hand or imported. `reopen_evening` opens a finished one again.
- **One evening per round, one round per evening** (`evenings.round_id`, unique):
  - `add_round` makes both. A round's name, date and track are kept with the round only, since its date orders the table; `EveningDay` reads the evening's own values first, then the round's. An evening driven before there was planning keeps its own name.
  - `put_in_series` makes an evening of its own a round of a series, a new one or one there, whose evening it takes the place of: one planned is deleted, one begun stands alone. What it drove goes along. A round without a name takes the evening's, unless that is a template's.
  - A date nobody planned is the local day the evening began, or the round's race was driven.
- **Entrants and plan** (JSON; `EntrantInput` is the shape of the one list of drivers) are the series' until the evening has its own or begins; `begin_evening` copies them.
  - The series' plan is a copy of a template's sections, as its points scheme is, so changing or deleting the template changes no series.
  - JSON has no foreign keys: who was deleted is left out on reading (`entrants_left`). A track or race profile deleted stays named by its id.
- **Its track** is a profile here (`track`) or, for a race day of another installation, a foreign one (`foreign_track`), never both ([Tracks of other installations](series-package.md#tracks-of-other-installations)).
- **Operations**, each all or nothing and refused in a closed series:
  - `plan_evenings`: several at once;
  - `set_series_entrants`, `set_series_plan`: what its evenings not begun follow;
  - `update_day`: name, date and track at any time, the entrants and the plan until it begins (under way, who drives is who is in setup);
  - `set_evening_cancelled`: the round stays, without a race; a result assigned to it by choice brings it back;
  - `take_out_of_series`: the evening stays with all it had as its own, the round goes;
  - `move_day`: into another series or out of one, and changed as `update_day` does, in one step, so a refusal leaves the evening with all it had. The form of a race day saves with it (`saveDay` in `ui/src/lib/raceDay.ts`).
- **Who fits a series** (`entrants_fit`): no team in a series of drivers, only saved teams in one of teams (`WrongEntrants`). It holds for the series' entrants and for those of its evenings, when they are set and when the kind of the series changes. A saved team deleted later may leave its driver there; the evening is then refused when it begins.
- **Its UUID** is that of the round too ([UUIDs, changes and deletions](users-and-api.md#uuids-changes-and-deletions)).
- **Its name** may be empty in a series; `Evening::title` is then the series' name with the round's number (`title` in the API, `evening.name` in the snapshot).
- **Deleting** never deletes a result:

  | Deleted by | The evening | The round |
  |---|---|---|
  | `delete_day` | goes | goes, its results count no more |
  | `delete_round`, `delete_series` | stands alone if it began, else goes | goes |

- **Migration** (`PLANNED_EVENINGS`, schema version 21): the table is made anew, since SQLite cannot make `started_at` optional; nothing refers to it, so foreign keys stay on. A round gets the evening whose `state.series.round` names it (of several the one whose race counts, else the last), any other round one that never began. The rounds themselves are not touched, so the tables stay the same.
- **Migration** (`EVENINGS_ASSIGNED_BY_HAND`, schema version 23): up to 0.3.0 a race assigned to a round by hand left no trace of the round in its evening, so the round got an empty one beside the evening driven. A finished evening of no round takes the round whose `race_result` is of one of its runs, and the empty evening goes. The date, the track and the name of the round stay (one without a name takes the evening's, as in `NAMES_OF_ROUNDS`), and so do its results, so the table says the same. What is ambiguous stays as it was: results of one evening in several rounds, an evening still open, a round's own evening with drivers, a plan or a start of its own.

### State machine

Its state machine is pure and tested on its own:

- `run_began` binds a run of the current section's kind (never a mini race, never a run already a section's).
- `run_saved` (the whole run's result, not a heat's) makes it done and moves `current` to the next pending.
- `run_forgotten` and `run_gone` undo a binding. A section already done whose run is thrown away is to drive again, before those after it.
- `skip`: pending, or the done section being repeated.
- `repeat`: done or skipped; the old result counts until the new one is saved.
- `finish`: also with sections left; never while a run of it is under way.
- `final_race` is the last race not skipped once done, after finishing the last race done.

### Overview

`evening_overview.rs` works the overview out from the results of the sections' runs, pure (`evening_overview`, `Database::evening_overview`, never stored):

- a row per driver or team (`d<id>`, `t<id>`, else by name);
- the place in the final race (else the last race driven, `final_decided` false);
- a cell per section;
- pole: first not disqualified of the qualifying before the final race;
- the fastest lap of the evening over every section, practice included, disqualified laps not;
- rows by place, then best lap, then name.

It exports the `slotpilot.evening` file (`schemas/slotpilot.evening.v1.schema.json`, held to the code by `tests/schema.rs`; sections and the final race counted from 1) and a CSV.

### Beginning an evening

`App::begin_evening` and `reopen_evening` (`take_up`) set up the track, the drivers and the first section, all or nothing:

1. Everything named is looked up first: the drivers, their cars and teams, the race profile of every section, the track.
2. `Session::set_up_day` (`session/race_day.rs`) checks what the session knows and then changes it in one go: the track, the one [list of drivers](drivers-cars-teams.md#the-field), what runs and its race profile, the lengths set for another run taken back. The same drivers as before keep their lanes.
3. One transaction writes the evening (`begin_evening`) and the setup choices, so that a crash leaves either both or neither. If it fails, the session gets its choices back.

- All of it holds the lock of `publish`, so no browser sees a half of it.
- Without a track of its own the evening takes the one chosen in setup, without anybody planned the drivers in setup; both are then the evening's.
- `reopen_evening` refuses an evening driven on a track of another installation (`evening_driven_elsewhere`): its day would name the track there with a race driven here, which the next package takes to the others in place of theirs.
- `reopen_evening` leaves out a track or a driver deleted since, `begin_evening` refuses them (`unknown_track`, `unknown_driver`).
- A start right after another track was set up is refused with `not_connected` until its devices are connected (`App::devices_ready` asks the links for the track chosen itself, since another browser's choice may not have been published yet).

### Following the session

The server's `evening.rs` follows the session in `App::publish` (`follow_evening`: run begun, results saved, forgotten, who drives). It is persisted at once, so after a crash the run recovered still counts for its section.

The drivers in setup are who drives at the evening: whoever is added or taken out while it is open is, or is not, at this evening (`EveningDay::entrants`), never in the series' list or at another evening.

Back in setup with no run offered for recovery, it sets up the next section (`apply_evening_section`):

- `select_kind`;
- `select_race`;
- the start order `qualifying` for a race after a qualifying of the evening done, by that qualifying: if another was driven since (`SetupChoices::qualifying_run`), it is taken from its saved result. The day that begins drops a start order `qualifying` of a day before, and a race set up without a qualifying before it one whose qualifying was thrown away.

This happens once per section and is kept in memory only, so a restart sets it up again; race control may still choose otherwise. A race profile deleted meanwhile is a problem in the snapshot, and is set up once it is back.

Back in setup with nothing left to drive, the evening closes by itself (`close_evening_driven`), not before: the last result may still get penalties or be thrown away. Opened again with nothing left to drive, it stays open until a section is repeated or race control finishes it. The evening closed last stays in the snapshot, `done`, until another run or evening begins or the service restarts. One finished early while a result shows stays over that run too. Once the setup choices are others than those it closed with, `evening.set_aside` says so (`set_closed_evening_aside`): displays then show it no more, while its problems are still told and its results still go to a series opened again.

### Series

Once the final race is decided (its result saved, or the evening finished early) `App::settle_evening` lets `Database::assign_evening_series` assign it and the qualifying before it to the round the evening is; after a repeat they replace the earlier results there. It is tried again after a restart and whenever a series changes (`App::evening_changed`), so a crash in between loses nothing and a series opened again gets its race.

The snapshot's `evening.problems` (`EveningProblem`) says why a race will not count, or did not, before and after it is driven:

| Problem | Meaning |
|---|---|
| `unknown_race_profile` | the race profile of the next section is gone, another one is set up |
| `wrong_entrants` | drivers in a series of teams, or a team in one of drivers |
| `series_closed` | the series was closed meanwhile |
| `not_assigned` | the database refused it; the log says why |

A series or round deleted meanwhile leaves the evening standing alone, without a problem.

### Updating from 0.3.0

Setup had a series and round chosen, which every result saved went to (`series` in the setup choices, still read, never written). An evening open at the update becomes a round of that series (`App::keep_series_chosen`): the round chosen, or the next without a race. It keeps its name there if the round has none. Without an open evening the choice is dropped.

### Locks and snapshot

- Lock order: `publishing`, the evening, the database; never the session with the evening.
- The snapshot's `evening` (`EveningDto`: id, name, `status`, `date`, `series` with its round, `problems`, sections with kind, profile, its name and status, `current`, `running`; left out without one open or just closed) and `series_choice`, the series and round of that evening.

### API

`evening_api.rs` (tag `evenings`, experimental):

- **For everyone** (in `PUBLIC_READS`): `GET /api/evenings` (every one, also planned, `RaceDay`: the evening with its `status` and `title`), `/api/evenings/templates`, `/api/evenings/{id}` (`EveningDetail`: evening and overview), `export.json`, `export.csv` (begun ones, else `not_allowed`).
- **For race control**:
  - templates (`POST`, `PUT`/`DELETE /api/evenings/templates/{id}`);
  - planning, each through `App::change_days`, which reads the evening under way again and publishes:
    - `POST /api/evenings/plan` (`{series?, evenings: [EveningInput]}`, all or none);
    - `PUT …/{id}` (`EveningInput`, whole), `…/{id}/cancelled` (`{cancelled}`), `…/{id}/series` (`{series: id | null, evening?: EveningInput}`);
    - `DELETE …/{id}`, with its round (the results stay);
    - in the series' API `PUT /api/series/{id}/entrants` and `…/plan`;
  - `POST /api/evenings` (`{template, name}`, only in setup; `not_in_setup`, `unknown_profile`, `evening_open`);
  - `POST …/{id}/begin` (`{track?, entrants?, plan?}`: who is there, else as planned; `unknown_track`, `unknown_race_profile`, `unknown_driver`, `unknown_car`, `unknown_team`, `driver_twice`, `wrong_entrants`, `series_closed`, `evening_not_planned`, `evening_open`, `not_in_setup`);
  - `POST …/{id}/reopen` (`{section?}`, the one to repeat; `evening_driven_elsewhere`);
  - `POST …/{id}/skip` and `…/repeat` (`{section}`), `…/finish`.

`GET /api/results/{id}` says which evening counts the result (`evening`, `RunEvening`, schema `ResultEvening`: id, name, section; `null` for none): `Database::evening_of_run` looks for the evening whose `runs()` hold the result's run (`Evening::section_of_run`), so every result of that run gets it, the heats of a race in heats as well as its overall result. A run under way, a run a repeat replaced and a run of a deleted evening belong to none. The evening is looked up when the result is read, never kept with it, so the evening's state stays the one source.

### The page of series and race days

In the UI a race evening is a **race day**, its template a **plan** and a round "Day n"; the code, the API and the files keep `evening`, `template` and `round`.

`ui/src/RaceDaysPage.svelte` (`/race-days`, public section) loads the lists and shows what the address names, in three tabs with paths of their own:

| Path | Shows |
|---|---|
| `/race-days/dates` | `DayTable.svelte` twice, the days ahead (under way, then planned by date) and those over (`dayGroups`) |
| … `/new`, `/<id>/edit` | `DayForm.svelte` |
| … `/<id>/view`, `/<id>/certificates` | `DayView.svelte`, the certificates (stats `pole` and `fastest`) |
| … `/<id>/start`, `/new/start` | [the attendance page](#the-attendance-page) |
| `/race-days/series` and its forms | [the series](#series-page) |
| `/race-days/plans`, `/new`, `/<id>/edit` | `PlansTab.svelte`, `PlanForm.svelte` |

The paths of 0.3.0, `/series…` and `/evenings…`, still open what they named (`placeFromPath` in `menu.ts`).

- **Names** (`ui/src/lib/raceDay.ts`): `dayTitle`, `titleOf` and `eveningName` name a day without a name of its own "series · Day n", in the UI's language, instead of the service's `title`.
- **Buttons of a day** (`DayActions.svelte`), in a row and on its page: **Drive** and **Open again** with their text, as they are decisions, the others icons. Nothing begins or opens while another day is under way.
- **Saving a day** (`saveDay`) puts the calls in the order a move into or out of a series needs. Deleting a planned day of a series offers to cancel it instead (`confirmDeleteOr`).
- **Without a result** (`withoutResult`) is a day over without its race, or without a series one without a section driven; the table marks it.
- **The table of its series** (`SeriesStandings.svelte`, also on the series' page) stands on the page of each of its days.
- **Problems** (`offProblems`) are `Snapshot.evening.problems` in words, for race control on the day's page, in `EveningPanel.svelte` and above every other page (`App.svelte`).

The result page names the evening that counts the result above its buttons and links to its overview (`SavedResult.evening`, with `series` for one of a series, `results.of_evening`; not printed). `manage_evenings` in `permissions.ts` is the right to plan and drive.

### The attendance page

`ui/src/EveningStart.svelte` begins a planned evening with `POST …/{id}/begin`. It is filled in as planned; who, where and what is not planned is as chosen in setup now.

- **Who is there**: `EntrantsFields.svelte` is the list of drivers in a form, made of the pieces of the one list in setup (`EntrantRow.svelte`, `FieldAdd.svelte`), whose commands `changeList` (`ui/src/lib/entrantList.ts`) applies to the form's list. With `absent` everyone has a tick, a team's drivers one each (`presentOf`: the team starts with who is there). `RosterChoice` (`ui/src/lib/rosterChoice.svelte.ts`) is what is chosen from, with guests entered by name.
- **The plan**: `PlanFields.svelte`, as in the forms of a series, a day and a stored plan.
- **What does not fit** says `dayProblems` before it begins: nobody there, no plan, a track or race profile gone, who does not fit the series. The service refuses all of these too, and they hold the button back. A race without heats with more drivers than lanes only warns. What the service refuses stands where it belongs (`placeOfRefusal`).
- **A day nobody planned** (`/new/start`, `UNPLANNED`) begins with who is in setup and the first stored plan: `beginDay` plans it for today, begins it, and deletes it again if that is refused.

### An evening under way in the UI

- **On the race page**, in setup below the choices of the race, else beside the standings, race control has `ui/src/EveningPanel.svelte`: the section now or next, the plan with skip and repeat, finishing early, the problems, and that the run set up is not on the day's track (`otherTrack`). Without one open `NextDay.svelte` stands in setup instead, with the day planned next (`nextDay`) and the ways to begin.
- **From one section to the next** leads the command `back_to_setup`, as after any run: leaving the result, the service sets up the section next or closes the evening.
  - While an evening is open the command's button (`RaceCommands.svelte`, so in the race views too) says where that leads (`dayStep`, `stepText` in `ui/src/lib/evening.ts`).
  - Leaving a run beside the plan sets the section next up again too, so that the button leads where it says (`in_run` in the server's `evening.rs`).
  - `StartHold` holds the start back for a moment after it.
  - `DayEnd` takes the race page that closed the evening to the day's page; the race views stay and show the day (below).
- **The race views in setup** are covered by `ui/src/views/EveningScreen.svelte`: `resultScreen` gives `evening`, governed by the display's `winner` setting. The slide show stays away while an evening is open, also on a display without that screen.
  - Its heading and the drivers are about what the start begins, which race control may have chosen otherwise: `setUpText` (`lib/evening.ts`) names the section next where its kind and race profile are set up, else what is, with a notice that this is not as planned; `otherTrack` gives the notice about the track. The plan beside it marks the section next all the same.
  - Who drives at the start that comes next says `nextDrivers` (`ui/src/lib/views/nextDrivers.ts`), for every kind of run, from the snapshot and the status's `field` (who waits in a practice). `NextSeats.svelte` draws it, also below the bracket (`BracketScreen.svelte`) in setup and between duels.
  - Only a race in heats has a start order (`meeting.order`, the places those of `meeting.entrants`). It is settled in setup already, also when drawn. In a race of one run everybody starts together on their lane, in a pursuit race by the gaps of `pursuit_preview`; the screen says so in the same place.
- **Once the evening is closed** `resultScreen` gives `day` in setup, also governed by `winner`, until `set_aside` or another run or evening: `ui/src/views/ClosedDayScreen.svelte` shows who won, the pole and the fastest lap, the overview, the table of the series and the race day next (`dayAfter`: of the series, else any planned, none missed).
  - It survives a reload of the display, not a restart of the service. The slide show stays away as long as it shows; its wait begins once it is gone. A display without the screen has the slide show as after any run.
  - It reads `/api/evenings`, `/api/evenings/{id}` and `/api/series/{id}`, all without a login, whenever the snapshot's `evening` changes and every 30 s. The problems (`offProblems`) show only with race control's buttons.
  - Nobody may be there to scroll: `topRows` keeps the top of a long table and says how many more, `shownParts` the sections with room for a column.
  - With race control's buttons it says above them, small, what **Start** begins and who drives (`startText`, `NextLine.svelte` with `closed`, as below the slide show): mostly the last race once more.
- **The winner screen** has the day's name as its heading and names the next section. Its card and its list are drawn smaller where they are higher than the room left between the two (`cardNeeds`, `listNeeds` in `ui/src/lib/views/winnerCard.ts`), as with the table of a series.
- `openEvening` tells the evening open from the one just closed, which only the screen of the closed day and the block `evening` show.
