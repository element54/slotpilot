# Data import

Whoever changes to SlotPilot from another race program can take their data along. This file describes how that data is read: the crate `slotpilot-import` (`crates/slotpilot-import/src/`). It reads files into a neutral model and knows nothing of the server, the store or SlotPilot's profiles; choosing what to take and storing it will build on the model alone.

Sections:

- [How it fits together](#how-it-fits-together)
- [The model](#the-model)
- [Keys](#keys)
- [Source formats](#source-formats)
- [The two formats there are](#the-two-formats-there-are)
- [Adding a format](#adding-a-format)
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

`cxp-sqlite` and `cxp-paradox` are two states of the same program, which changed its database at some time. Their tables have the same names and nearly the same columns, so `formats/cxp/` reads both through the trait `Tables`; only `formats/cxp/mod.rs` names the program ([CLAUDE.md](../../CLAUDE.md), "Naming rule and confidential material"). An import reads one of them; whoever has both imports twice. Only exported data was used to find out what the tables mean.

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
5. Naming the other program is only allowed as [CLAUDE.md](../../CLAUDE.md) says.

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
- **Never use real exports in tests**, not even parts of them: they hold names of people.
