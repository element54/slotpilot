# Data import

Whoever changes to SlotPilot from another race program can take their data along. Three parts, each knowing only the one before:

| Part | What it does |
|---|---|
| Crate `slotpilot-import` | Reads files into a neutral model; knows nothing of the server, the store or SlotPilot's profiles |
| `slotpilot_store::data_import` | Turns a choice from the model into results, laps, drivers and the rest; completes it and takes it back |
| Server's `data_import_api/` and `app/data_import.rs` | Uploads, answers, the backup before, and nothing starting meanwhile |

The page for it is [in the UI](#in-the-ui).

Sections:

- [How it fits together](#how-it-fits-together)
- [The model](#the-model)
- [Keys](#keys)
- [Source formats](#source-formats)
- [The two formats there are](#the-two-formats-there-are)
- [Adding a format](#adding-a-format)
- [From the model into the database](#from-the-model-into-the-database)
- [Taking an import back](#taking-an-import-back)
- [Over HTTP](#over-http)
- [In the UI](#in-the-ui)
- [Safety](#safety)
- [Looking at a source by hand](#looking-at-a-source-by-hand)
- [Tests](#tests)

## How it fits together

1. A `Source` (`source.rs`) takes files from a folder, single files or a ZIP archive and keeps those a format asks for.
2. `detect` (`formats/mod.rs`) says which formats the source fits and which of their files are missing. It can be none, one or several.
3. `read` reads the source with **one** format and gives a `Model` (`model.rs`), or an `ImportError` (`error.rs`) if there is nothing to read.

| File | What it does |
|---|---|
| `formats/` | The list of formats and their readers |
| `table.rs`, `sqlite.rs`, `paradox.rs` | Rows of tables, one at a time, from SQLite and Paradox files |
| `xml.rs`, `text.rs`, `time.rs` | XML in columns, text in Windows-1252, local dates and times |
| `key.rs` | The keys of objects |
| `suggest.rs` | Whether a name is likely a driver, a team or nobody |

## The model

- **Names** (`Name`) are drivers and teams alike: other programs may not tell them apart. Each has what helps to decide (starts, laps, first and last day, whether the other program lists it) and a `Suggestion` with its reasons (`Hint`). The user decides.
- **Tracks** have lanes, lap length, minimum lap time and the wiring as far as it is clear. An output's meaning is not, so it keeps the other program's code.
- **Races** (`Race`) are runs with a result, with an `Entry` for each line. An entry has a lane and its laps one by one (`Stint`) only if they are known.
- **Sessions** hold the laps that belong to no result: practice, starts aborted, and laps that cannot be matched.
- **Groups** are race series; their `Day`s hold heats with the lanes, each with the key of its race.
- `not_taken` counts what the source has but the import leaves out; `warnings` what could not be read or matched. A warning's `place` names a table, a file or a track, never a person.

Rules for every reader:

- **Unknown is `None`, never a guess.** What cannot be matched for certain becomes laps without a result or a warning.
- **References are names**, as in the sources. A name, car or track only results know is added with `listed: false`.
- **Times are local, without a zone** (`LocalDate`, `LocalDateTime`), to the second for races and sessions. Turning them into points in time needs the zone the track was in; around the change from summer time an hour is ambiguous.
- `Race::started_at` is measured if the laps have a clock, else estimated (`StartIs`) from the end and the longest time driven.

## Keys

Every name, car, track, template, points table, race, entry, session, stint, group and race day has a `Key`, a hash of what makes the object. It is the same in every format of the same program and in later exports, so an import recognises what an earlier one brought and can complete it. Ids of a source never go into it: they differ between the states of one program.

| Object | What makes it |
|---|---|
| Name, car, track, group | Its name. Changed settings of a track leave it the same track. |
| Template | Its name; `content` changes with its settings |
| Points table | Its name and points |
| Race | Track and time of its end, to the second |
| Entry | Race, kind (practice, qualifying, race) and name |
| Session | Track, start and kind |
| Stint | Session, lane, driver and first lap |
| Race day | Series, date and who was to drive when on which lane |

- **No two objects share a key.** If several have the same identity, their whole content goes into the keys of all of them; if that is the same too, they are one object, there twice (`settle`). `Model::shared_keys` counts exceptions; there must be none.
- **A single lap** has no key of its own: it is its stint and its number, which is there once in a stint.
- **A stint whose session is lost** has a key without day and track, so it differs from that of the same stint in a source that still has the session. `Stint::beginning` and `Stint::is_same_as` recognise it by its laps, also if one of the two has fewer.
- **Never change how keys are made** once imports are stored by them. A test holds the hash.

## Source formats

A `Format` describes itself: a fixed `id`, the `name` shown (the same in every language), the `files` it reads and the `folder` the other program keeps them in, whether it can be looked at before importing (`preview`), and the kinds of data it `delivers`. Any one of its files is enough; what is missing is a warning.

`Source` keeps only files a format names, compared without case, and journals beside them. All files of a source have to come from one folder: if a second folder has them too (a backup in the same archive), reading refuses with `SeveralCopies` instead of picking one.

## The two formats there are

`cxp-sqlite` and `cxp-paradox` are two states of the same program, which changed its database at some time. Their tables have the same names and nearly the same columns, so `formats/cxp/` reads both through the trait `Tables`; `formats/cxp/mod.rs` holds the name of the program, everything else calls the formats by their ids. An import reads one of them; whoever has both imports twice. Only exported data was used to find out what the tables mean.

- **Texts** are Windows-1252, though the SQLite files claim UTF-8.
- **Races** (`results.rs`): the lines of a result share a race number and the time they were stored, right after the end. A result can include the qualifying before it.
- **Laps** (`laps.rs`) have a session (which can hold several heats), a lane, a number and the time driven so far.
  - A stint goes on as long as driver, number and time driven fit; otherwise a new one begins. So a start that was aborted stays apart.
  - A lap stored twice in a row counts once. Lap 0 is the first crossing of the line, not a lap. A first lap too short is not stored, so the numbers may begin at 2.
  - A lap without a driver whose number and time go on exactly belongs to the stint.
- **Which laps are which result** (`matching.rs`): track, kind, driver, number of laps, time driven to the millisecond and best lap have to agree, and the result has to be stored within 24 hours after the session began. If a stint fits two results or a result two stints, neither gets the other.
- **Heats of race days** (`series.rs`) find their race by driver, best lap and time driven of all their entries. The number of laps may differ: race control can correct it there (`Entry::corrected_laps`). Heats without a race keep their results in the heat.
- **The lap length** is in centimetres: only then the average speed stored with each lap fits its time.

`paradox.rs` describes the layout of the Paradox files it reads. The number of records in their header can be out of date, so the chain of blocks counts. Records in blocks no longer used are deleted ones and are not read.

## Adding a format

1. A module in `formats/` with a `Format` constant, listed in `FORMATS`. Choose an `id` that never has to change.
2. Its reader puts a `Model` together. For databases implement `Tables`, or use the ones there are.
3. Follow the rules of [the model](#the-model), make keys with `KeyMaker` and `settle`, warn with `Model::warn`, and call `suggest` at the end.
4. Tests as below: made-up data written by the test, damaged files, equal keys if the program has several formats.

## From the model into the database

`Database::apply_import` (`crates/slotpilot-store/src/data_import/`) takes a `Model` and a `Choice` and does all of it or nothing. `preview_import` does the same and rolls it back, so the numbers shown before are those of the import itself.

The service tries out on a copy of the database (`TrialCopy`, `App::on_a_copy`), as does the preview of taking an import back, so that a race that starts or runs never waits for it. The copy is made with SQLite's online backup over a read connection of its own, 256 pages at a time, so a write waits for one such step at most; one made meanwhile begins the copy again. A run that starts before the copy is done ends the preview (`not_in_setup`); after that it runs to its end beside the race. The copy lies in a hidden `.backup-*` folder of the data folder and goes with the preview.

| File | What it does |
|---|---|
| `mod.rs` | Tables, choice, report, preview, applying |
| `apply.rs` | Picks races and laps, maps names and tracks, makes drivers, profiles and points tables, writes the **records** |
| `convert.rs` | What a record holds, how two are merged, and the result or laps they make |
| `rebuild.rs` | Brings results, laps and series in line with the records of all imports |
| `trial.rs` | The copy of the database to try an import out on |
| `undo.rs` | Takes an import back |

**Records, not differences.** Each import keeps what it brings of every object by the object's [key](#keys) (`import_records`). A result is always made of the records of all imports together: `merged` fills in lanes and laps the first lacks, and where both say something the first stays. So the same comes out whichever import was first, a repeated import changes nothing, and taking one back needs no list of changes. `import_targets` holds what an object became here (its id), a hash of the records it was made of, and one of how it was written.

**Stored records have to stay readable by every later version.** One that cannot be read stops importing, taking back and both previews with nothing changed (`DataImportError::Damaged`, `import_records_damaged`): without it, its result would look as if no import brought it, and be deleted. Only its own import can still be taken back, as its records go first. So:

- A new field of a record, or of a type of results and series in it, needs `#[serde(default)]` and a `skip_serializing_if` for that default: the hash of a record must not change either, or every result is written anew.
- Fields and values are never renamed or removed; else a migration has to rewrite the records.
- `records_stored_before_stay_readable` holds the text of each record type. Add to it, never change what is there.

`rebuild` decides for each result:

| The result here | What happens | `Status` |
|---|---|---|
| Never made | It is made | `new` |
| Made of the same records | Nothing | `there` |
| Its document differs from what was written (corrected or penalised here) or cannot be read | Nothing | `changed` |
| Deleted here | Nothing, unless its race is in `Choice::again` | `deleted` |
| Else | Written anew, with its laps | `completed` |

What becomes of what:

- **Races** become results of [the track's own past](results.md#the-tracks-own-past), one for each kind of run in them. The run is `past-<race key>-<kind>`.
- **Laps** go into the lap log with the origin `imported`: those of results, practice (counted), and laps of races and qualifying without a result (discarded). A lap that is of a result in one import is dropped from the laps without one in all others.
- **Laps whose session is lost** are only reported (`laps_without_session`): nobody knows their day or track. The older format still has it, so its import brings them.
- **Names** become what `Choice::names` says, else what `propose_name` proposes: an earlier mapping, a driver or team an import made or of the same name, else the suggestion. A name left out is "unknown" in the results and is stored nowhere, only its key.
- **Tracks** become track profiles only if they are analog with 1 to 16 lanes; else, or by choice, only their name is kept (`former:<name>`). A new profile has the simulator as its device: which output switches what is not certain, and a wrong one can switch a relay.
- **Templates** become race profiles if they end by laps or by time; their track, drivers and points have no place there (`template_parts`).
- **Series** are only made on request. Each race day whose standings a points table gives exactly becomes a result of the kind "race in heats" and a round of its own; other days are reported. Such a result counts in no statistics, as its heats do already.
- **Records**: laps count for the track's records only if `Choice::records` says so, with the shortest credible lap time. Practice never does. The latest choice counts.

**Mapping stays.** What names and tracks were mapped to is kept (`import_mappings`) also after the import is taken back, so doing it again better is quick. A repeated import does not change who drove in what is there already: take the import back first.

**Times** are turned into UTC by SQLite, that is by the C library's rules for the computer's time zone. If a race's start was estimated from its end, the time between them stays the same over a change of the clocks.

## Taking an import back

`Database::undo_import` deletes the import's records and rebuilds. What no other import brings goes, what one brings too goes back to what that one has. Then everything made for an import and needed by none any more goes: drivers, teams, cars, track and race profiles, points tables.

- **What is used by something else or was changed since stays** and is named (`Report::kept`): a driver in a team, in another result or planned for a series or a race evening, a race profile in one of their plans, a renamed track, a photo added. It is looked at again whenever an import is taken back. If a saved result or a profile cannot be read, nobody knows whom it names, so what it may be about stays too.
- **Corrections and penalties** of a result that goes are lost with it; the report counts these races as `changed`.
- **Rounds of other series** the user put such a result into stay, without it. The report counts these races as `changed` too. Overall results of race days are counted there as well, though `removed` counts only races.
- **Laps deleted from the lap log** leave day totals by drive (`lap_day_totals.drive`), so these go too.

## Over HTTP

`/api/data-imports` ([OpenAPI](../../schemas/openapi.json), tag `data-imports`), for administrators:

1. `POST /uploads` makes a folder in `import-uploads/` of the data folder; `POST /uploads/{id}/files?name=…` streams a file or a ZIP archive into it. The answer lists the formats the files fit. An upload goes an hour after its last use, for a fifth one, and at the next start. No backup has it.
2. `GET /uploads/{id}/formats/{format}` reads it (once, kept in memory): names and tracks with proposals, warnings, what is not taken, the time zone.
3. `POST /uploads/{id}/preview` tries a choice out.
4. `POST /uploads/{id}/import` applies it. `GET /progress` follows it; it needs no login, since checking one would wait for the database.
5. `GET /api/data-imports` lists the imports, `GET` and `POST /{id}/undo` preview and do taking one back.

Everything but reading lists needs setup (`not_in_setup`). `App::change_by_import` holds the session there (`Session::set_importing`, in one step with looking whether it is in setup): starts are refused with `import_running` rather than the import waiting, and so is a restore. It then writes a backup, `before-import-<time>.zip`; without one nothing is changed (`backup_failed`).

## In the UI

`DataImportPage.svelte` (`/data-import`, `import_data`) lists the imports; `/data-import/new` is the dialog in steps and `/data-import/<number>/view` one import with its report. Nothing in the UI knows a format: names, folders, files and kinds come from `GET /formats`.

| File | What it does |
|---|---|
| `lib/dataImport.ts` | The logic without state: the draft, the steps, the files to send, races by year, mapping, the choice sent, the rows of a report |
| `lib/dataImportWizard.svelte.ts` | `ImportWizard`: the draft with its uploads, previews and the import under way |
| `lib/dataImportTexts.ts` | Texts put together: periods, refusals with their reason, warnings, notes |
| `dataImport/` | A component per step, the report, the progress and the undo dialog |

- **The draft** (what was chosen in all steps, and the upload's id) is in the tab's `sessionStorage`, so a reload goes on at the same step. It says only what the user changed; what is proposed comes from the service each time.
- **Files** are filtered by the format's names before they are sent, one after the other. Journals of a database (`-journal`, `-wal`) go along, so that the service can say that the other program is still running. If the folder picked has the files in several folders, the page asks which.
- **An upload that is gone** (`unknown_upload`) leads back to the files with the choice kept; files still at hand can be sent again with one click.
- **Previews** are asked for again after each change, only the last answer counts (`Latest`).
- **The import goes on without the page.** The page follows `/progress`; opened again, it does so too and compares the list of imports with the one before (`Draft::before`) to say whether it was made.
- **Leaving** asks only while files go up.
- **Races** are grouped by year, folded unless there are few, so that hundreds stay quick.

## Safety

All files come from outside and are not trusted.

- **Names are never paths.** Files are stored in the caller's folder under numbers.
- **Limits** (`Limits`): size of a file and of all of them after unpacking, and the number of files. A ZIP archive's list of files is checked before it is read into memory. Rows are limited too (2 million laps, 200,000 of anything else), and a single value to 4 MB.
- **Memory:** rows are read one at a time; only laps are collected, a few dozen bytes each.
- **SQLite** (`sqlite.rs`): opened read-only as a file that never changes (`immutable`), with defensive mode on, no trusted schema, no views or triggers. An authorizer allows nothing but reading, and a file that keeps SQLite busy without end is given up. Only plain tables are read: a view, a virtual table or a computed column in place of one is refused.
- **A journal in force** beside an SQLite file means the other program was still running: `StillInUse`. It is never played back.
- **Paradox** (`paradox.rs`): every number from the file is checked. Blocks in a circle, cut-off blocks and encrypted tables are errors; a long text that is not where it should be is unreadable, which only affects its row.
- **XML:** no document types or entities, a limit on nodes.

## Looking at a source by hand

```sh
cargo run --release -p slotpilot-import --example look -- <folder, ZIP or files> [--format <id>] [--names]
```

It prints counts, warnings and the time reading took. Names of people only appear with `--names`. If the source fits two formats, it also says how many objects and laps they share.

## Tests

- `test_support.rs` writes made-up tables as SQLite and as Paradox files. `formats/cxp/tests.rs` builds a whole club with them; `both_formats_give_the_same_whatever_their_ids` compares the models of both formats.
- Tests change bytes all over ZIP, SQLite and Paradox files and cut them off at many places: reading must end without a panic, and no keys may be shared.
- `slotpilot_import::fake` (feature `fake`) gives the made-up club's files to the server's tests. The example `fake_club` writes them into a folder, to try the page out and for the handbook's pictures: `cargo run -p slotpilot-import --features fake --example fake_club -- <folder>`.
- `data_import/tests.rs` in the store: both orders, repeating, taking back in any order, changes and deletions here in between, summer time.
- **Never use real exports in tests**, not even parts of them: they hold names of people.
