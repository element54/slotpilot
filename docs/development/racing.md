# Racing

What runs and how a run goes: race formats, sector times, pit stops, tires and rain, start lights, reaction times, track power and chaos buttons, penalties, lap corrections and the event log of a run.

- [Overview](#overview)
- [What runs](#what-runs): mini races, the length in setup, lanes without a driver, race events, fuel events.
- [Races in heats](#races-in-heats)
- [Sector times and top speeds](#sector-times-and-top-speeds)
- [Pit stops](#pit-stops)
- [Tires and rain](#tires-and-rain), with the [rain overlay](#rain-overlay) of the race views.
- [Consumption by driving style](#consumption-by-driving-style)
- [Consistency](#consistency), with [consistency races](#consistency-races).
- [Knock-out races](#knock-out-races)
- [Tournament brackets](#tournament-brackets)
- [Pursuit races](#pursuit-races)
- [Event log of a run](#event-log-of-a-run), with [sensor bounce](#sensor-bounce).
- [Start lights](#start-lights)
- [Carrera Digital Control Unit](#carrera-digital-control-unit): its start lights, start key, fuel, pit lane and mask.
- [Reaction times](#reaction-times)
- [Track power and chaos buttons](#track-power-and-chaos-buttons), with [start buttons](#start-buttons) and [ready buttons](#ready-buttons)
- [Lane off at the finish](#lane-off-at-the-finish)
- [The metre lap](#the-metre-lap)
- [Penalties](#penalties)
- [Lap corrections](#lap-corrections)

## Overview

Race control chooses in setup what runs: practice, qualifying, a race or a mini race; a race may run in heats or as a tournament bracket.

- The race logic is in `slotpilot-core` (`Race`, `Qualifying`, `Meeting`), configured by the race profile, whose sections the store's `profile` module reads (`crates/slotpilot-store/src/profile/`, a file per section).
  - The rules for start lights, tires, rain, driving style, consistency, knock-outs, brackets, penalties and lap corrections are in modules of their own.
- The server's session (`session/`) runs it:
  - it feeds the track events and race control's commands into the core;
  - it journals what a replay needs;
  - it keeps the event log of the run (`run_log.rs`);
  - it times sectors (`lap_timing.rs`);
  - it counts pit stops (`pit_stops.rs`);
  - it times the reactions to the start (`reaction_times.rs`).
- After each change the server sends the snapshot and the race events to the browsers, where race control and the race views show them.

Finished runs are saved as results, in which penalties and lap corrections can still be given and taken back.

## What runs

Race control chooses what runs (practice, qualifying, race or mini race) in setup with `select_kind`; the session keeps it as a `Heat`. It may change the length of the race profile for it ([The length in setup](#the-length-in-setup)). Race control may name the next run in setup (`name_next_run`, or a name given with `start`); the session keeps the name (`Session::name_next_run`) and hands it over as `ResultChange::Name` once a run begins, keeps it for a restart and empties it with `back_to_setup` (see [Names of runs](results.md#names-of-runs)).

### Mini races

A mini race (`SessionKind::Mini`) is a race without a race profile, set up in a few fields.

- `set_mini` (race control, only in setup) takes `MiniRace` from the store (`profile/mini_race.rs`: laps or duration, fuel consumption per lap or none, five-light start lights on or off).
- It makes a `RaceProfile` with every other setting at its default and an empty id and name.
- `Session::profile` is the profile the chosen kind runs under, so the race logic, journal (the `Begin` entry carries the mini profile) and recovery need no special case.
- The chosen race profile stays chosen meanwhile.
- The settings are kept in the setup choices (`mini`) and sent in the status's `mini`.
- Its result is a `race` with `mini: true` and an empty race profile.
  - The UI names it with `kind.mini` (`isRace` in `protocol.ts` treats both as a race; `MiniSetup.svelte`, `ui/src/lib/mini.ts`).

### The length in setup

Race control may drive the chosen race profile with another length than its own, so one profile per kind of race is enough. The profile's file stays as it is.

- **What:** the length of the chosen kind (`RaceProfile::length`, `LengthOf` in the store's `profile/length.rs`): the race's laps or duration (per heat in a race in heats; also of a consistency race, a bracket's duels and the heats before a knock-out final; not of a knock-out race of one run), practice's time limit (only where the profile has one: no limit is added or taken away) and qualifying's laps or duration. It keeps the profile's kind (laps or time); a mini race has its own fields.
- **Command:** `set_length` (race control, only in setup, else `not_allowed`; `kind` and `length`, a `RunLength` of `laps` or `duration_s`, `null` for the profile's again; `invalid` for a mini race, a kind without such a length, the other kind of length or no length at all).
- **Session:** `Session::lengths` holds the lengths that differ from the profile (`Session::set_length`; the profile's own length clears it). `take_race` applies them to a copy of the stored profile (`RaceProfile::with_lengths`), which is `race_profile`, so the snapshot, the start, the journal's `Begin` entry, the standings and the results all see the effective length without a case of their own. Lengths that no longer fit, e.g. after the file was changed to a time race, are dropped there.
- **How long:** until another race profile is chosen (`select_race`, also by a race evening, or the chosen one gone when the files are read again); choosing the same one, reading the files again and the profile edited meanwhile keep them. A changed length of the chosen kind makes the next start a new race, not a restart, like any other setup choice (and drops what waited for that start); one of another kind, e.g. practice's while a race is chosen, does not.
- **Fixed from the start:** it changes only in setup, so a run under way, also a race in heats between its heats, keeps the length it began with. A run continued after a crash runs by the profile in its journal, with the length it began with; back in setup the lengths of setup apply again (`choose_stored_race`). If the run's profile is not the one chosen in setup (race control chose another while the run was offered), `restore` drops the lengths, as choosing another profile does, so back in setup the run's profile has its own.
- **Shown:** the status's `setup_length` (`SetupLengthDto`: the kind, the profile's own length and the changed one, `null` where there is none to change); the snapshot's `mode`, `practice.time_limit_ms` and `qualifying.length` are the effective ones, already in setup. The race profile's name stays its own: a run is not marked as changed anywhere, and records, series and race evenings take it as any other.
- **Kept:** in the setup choices (`lengths`), so a restart of the service keeps them.
- **UI:** `SetupLength.svelte` below the race profile in race control's setup, named as in the race profile editor (`lengthField` in `ui/src/lib/setupLength.ts`: **Laps**, **Duration (min)**, **Time limit (min)**), sends `set_length` once the field is left; while it differs, it says so with the profile's length and offers to set it back. A refused length (`Connection.refusals` counts every refusal, also of the same reason twice) puts the length in effect back into the field, and the app's notice says why.

### Lanes without a driver

A race or mini race ends once every lane with a driver has finished or is disqualified.

- The session's `begin` leaves each lane without a driver out (`Race::leave_out`); its car may still drive but is not waited for.
- A lane left out is placed after the lanes with a driver (before the disqualified), whatever its laps, in a race by distance and a consistency race. So it never leads (`Race::leader`), and with the finish after the leader its car never finishes the others; it finishes at its next pass after the leader, as anyone.
  - `Race::let_lanes_left_out_lead` keeps the earlier rule, placed by its laps, for a run begun before rules version 6.
- With no driver on any lane every lane counts (`Race::left_out`).

Qualifying likewise: only the lanes with a driver qualify, every lane if none has a driver. Drivers without a lane qualify too, by turns ([Qualifying by turns](#qualifying-by-turns)).

### Who qualifies

A qualifying has three numbers that must not be taken for each other:

- the **participant** (`ParticipantId`), as the core's `Qualifying` numbers them. `Qualifying::seats` says who drives on which track lane in a run, `latest_run` and `current_run` which run that is;
- their **standings row**, the `lane` of the standings, penalties, corrections and race events in the protocol and of the journal, and the key of measured times, pit stops and reactions. It is the lane whose driver they are;
- the **track lane** they drive on in a run.

`Heat::Qualifying` keeps a `Qualifiers` (`qualifiers.rs`) beside the core's `Qualifying`: who each participant is (the lane's entry when the qualifying began) and their row. `Session::plan_qualifying` makes both. Only what asks the core sees participants; everything else in the session takes rows, and gets the row of a track lane from `row_of_lane` (who drives there now or next), `row_logged` (who drove there last) or `row_named` (for race events, in setup too), all in `session/qualifying.rs`.

### Qualifying by turns

The race profile's `qualifying.format` says how the drivers take turns (core's `QualifyingStyle`):

- `simultaneous`: everyone once. As many groups as the lanes need, as even as they go (9 drivers on 4 lanes: three of 3), as the heats of a race are formed (`group_heats`).
- `every_lane`: everyone on every lane once, in groups by the rotation of a race in heats, with sitting out if there are more drivers than lanes. The best lap over all runs counts, whatever lane it was on.
- `one_at_a_time`: all one after another on `lane`.

A `Qualifiers` comes in two kinds:

- **`of_lanes`**: everybody in the [field](drivers-cars-teams.md#the-field) has a lane and drives once. Rows are the drivers' lanes, in lane order, and nothing is drawn: snapshot, journal and result are as in 0.3.0.
- **`in_turn`** (`Qualifiers::by_run`): somebody has no lane, or the format is `every_lane`. Then a run is kept as a heat of a race in heats is: the place of measured times, pit stops, reactions, penalties, corrections and log entries is the run with the track lane, and `heat` in the protocol and the journal is the run, from 0. The snapshot's lanes and standings are those of the run on show (between runs the one driven last), and `qualifying.plan` (`QualifyingPlanDto`) has the whole: the entrants, the runs with their seats, the run under way and on show, and the standings over all runs by driver id.

`Session::qualifies_by_run` decides which; a replay goes by whether the journal's `Begin` has a draw (`qualifying_draw`).

**The draw** (`qualifying_draw`, driver ids in the order they drive) is a setup choice, as the start order of a race in heats is. Groups and lanes follow from it alone.

- It is made the first time it is needed; whoever joins the field later gets a random place in it (`keep_qualifying_draw`), and who leaves drops out, so the others keep theirs.
- `draw_qualifying_order` draws again, `set_qualifying_order` takes the whole order by hand; both only in setup and only by turns (`not_allowed` otherwise). An order that does not have exactly the field's drivers is `invalid`.

**Runs:**

- Between runs the snapshot has the finished run's classification in `heat_podium`, for the screen between the runs. The end of each run announces `qualifying_group_over` with the group (from 1) and who leads over all runs so far; one at a time it is `qualifying_run_over`. After the last the end of the qualifying follows as `meeting_over` with the driver on pole, who may not be on the track any more.
- `end_run` ends the run under way, which counts as far as it got.
- `discard_heat` drops the run under way: its laps, penalties, corrections, times and log entries go (`drop_run`), the other runs stay, and the same drivers drive it again.
- A penalty or correction names its run in `heat`; without one the driver's latest is meant. One for an earlier run works as long as the qualifying is under way, and stands in the log on the clock of that run.
- There is one result, by the best lap over all runs ([A qualifying of several runs](results.md)). The start order, a race evening and pole go by it as by any other.

**In the UI** groups are shown as heats are. `ui/src/lib/meeting.ts` has one view of both: `heatsOf` gives the plan of a qualifying by turns or of a meeting (`HeatsPlan`; a group's `round` is `group`, a single driver's `driver` with the name), `turnsOf` says which of them run (`heats`, `groups`, `drivers` or `null`). Ask these, not `snapshot.meeting`: with a race profile in heats that is there in a qualifying, too.

- `HeatPlan.svelte` shows the plan where that of a race in heats stands ([Race control's page](#race-controls-page)). In setup it gets `order`: draw again, and two drivers picked one after the other trade places (`swapped`), sent as a whole order.
- `OverallStandings.svelte` shows `plan.standings` beside the group's own standings (`overallRows` in `ui/src/lib/overallStandings.ts`), and everyone's of a [practice in turns](#practice-in-turns).
- `commandsFor` takes `partsOf` for the buttons that end or discard a group, a single run or a heat: as `turnsOf`, but `null` for a qualifying of one run, where `end_run` would do what `end` does, and `lanes` for one at a time where every driver has a lane (no `plan`, so no `discard_heat`). `commandText` names the part and the whole ([ui.md](ui.md#race-controls-command-buttons)). `stateKey` (`meeting.ts`) says the state in words: between groups or between runs. Ask it rather than `status.${state}`.
- The event log of a result has a column for the group or run (`runsLabel` and `eventRun` in `ui/src/lib/results.ts`), which a practice has not: its `run` is a stint.
- `HeatScreen.svelte` is the screen between them: the run from `heat_podium` with the standings of all (`qualifyingSoFar`); after a single driver, whose own podium tells nothing, the standings stand large instead.
- In the race views `fastestTimeOf` and `fastestOfRun` (`ui/src/lib/views/standings.ts`) take the fastest lap over all runs, and a driver alone on the track has the place among all (`placeAlone`); a group keeps its own places.

### Practice in turns

While a practice is driven, race control changes who drives with the commands of [the field](drivers-cars-teams.md#the-field) (`session/practice_lanes.rs`). A time on a lane is a **stint** (`Practice::take_over` in core).

- **Stints are lanes of the practice's `Race`.** The first stint of each lane has the lane's number; every change of a lane adds one after the last. `Practice::stint_on` says which is under way on a lane, `lane_of` where a stint was. So everything measured (times, pit stops, tires, fuel, driver changes of a team) is kept by stint, and a practice nobody changed has the same numbers, journal and result as before there were stints.
- **A new stint** starts as a car added at the start does, with a full tank and new tires fitting the weather, but its first lap begins at its first pass (`FirstPass::StartsTiming`). The lap under way at the change counts for nobody.
- **Who comes back** goes on: `take_over` is given their first stint, and `Practice::everyone` and `standings` have the laps of all their stints together. Who is the same is decided by the driver, the saved team, or for a team put together for the run by its drivers (`same_entrant`). A lane nobody has goes on timing for nobody, each lane for itself.
- **Another car** on a lane is a new stint too, so that each lap keeps its car. A renamed driver or car is none.
- **When:** while the practice runs or is paused, chaos included, until its time is up or it is over (`Practice::closed_to_changes`, `Session::field_open`). After that and in any other run the commands are `not_allowed`.
- **The field** does only what race control says (`Field::while_driven`): who is added waits, a lane that becomes free stays free, and who makes way waits.
- **Journal:** `PracticeLanes` has the field after the change, as `Begin` has it, and which lanes changed. `RULES_VERSION` did not rise, since no older journal has the entry.
- **Log:** `put_on_lane` and `taken_off_lane` in the event log with the driver, and one entry per lane in the log of commands. Once a driver changed, each event on a lane has its stint in `run`.
- **Snapshot:** `standings` keep one row per lane, with all laps of who drives there now. `practice.standings` has everyone who drove, also without a lane now; it is empty until the first change.
- **Announcements** are made by lane. If the best driver has no lane at the end, that is announced as `meeting_over` with the driver instead of `race_over`, as in a qualifying by turns. Personal bests go by the driver over all their stints.

**In the UI** the race page and a dialog over the race views ([ui.md](ui.md#race-controls-command-buttons)) change drivers: both show setup's `LaneSetup.svelte` with `driving` (`RaceDrivers.svelte`) while `practiceOpen` (`ui/src/lib/views/practice.ts`) and the role may. Then each driver who waits has a button per lane, each driver on a lane one to leave it, and teams on a lane and emptying the list are left out. The button pressed is gone after the change, so the focus moves to the one that undoes it; on the page itself the space bar would pause the practice.

The snapshot's `standings` have lanes only, so the race views ask for everyone:

- `withEveryone` gives a snapshot in which who waits has a lane of their own behind the track's, without a colour. Blocks with one list (`StandingsBlock`, `TowerList`, `BestLapsBlock`) take their lanes from `lanesOfEveryone`, which leaves them out on a display of chosen lanes.
- Blocks per lane keep their lanes and take place and fastest lap from `rowsOf`, `fastestTimeOf` and `fastestOfRun` (`ui/src/lib/views/standings.ts`), which go by everyone. Ask these, not `viewRows` and `fastestTime` with `snapshot.standings`.

### Race events

After each change the server sends the snapshot and then, if any, an `announcements` message with the race events; `ui/src/lib/announcements.ts` turns them into text.

- Races use `Announcer` in core (`final_lap` never for the disqualified or a lane nobody drives, `Race::left_out`, which is never the leader of `lead_change` nor the winner of `race_over` either).
- Practice and qualifying announce less.
  - Both announce the start, a restart, pauses, resuming and discarding as a race does; qualifying also the start of every run. No lap times.
  - `PracticeAnnouncer`: personal and fastest laps, time up, the end with whoever tops the standings.
  - `QualifyingAnnouncer`:
    - a new best time of the qualifying, said as provisional pole;
    - the end of each run when drivers go one at a time as `qualifying_run_over`, of each group as `qualifying_group_over`;
    - the end with pole as `race_over`, by turns as `meeting_over`.
- The very first lap only sets the mark.
- Qualifying events name participants by the lane whose driver they are, as the qualifying standings do; so do penalties, pit stops and false starts (`Session::row_named`). `chaos_called` says the lane of the button and the start lights' `false_starts` the track lanes; where somebody else's row drives there, `rows` and `false_start_rows` name those who drive (`Session::rows_named`).
- The session itself announces the best start of each start through a start mode, `best_start` (see [Reaction times](#best-start)), and in a pursuit race each lane's own green, `lane_go` (see [Pursuit races](#the-pursuit-start-in-the-session)).

### Fuel events

Fuel runs in races and practice, not in qualifying. The race profile's `fuel` section sets it (on in new profiles, the same for every car).

Core's `FuelWatch` (`fuel.rs`) decides what a driver is told:

- `fuel_low` with the level, when the tank drops to one of the profile's `reminders`.
  - Of several passed at once only the lowest; again after refuelling.
  - It is apart from `low_level`, the level from which displays show the tank as low.
- `fuel_empty` at every lap that ends on an empty tank until the car has refuelled, also for laps that do not count.
  - The `Tank` counts those laps (`EmptyLaps`), so the warning does not depend on when somebody looks.
  - The event log keeps only the one that emptied the tank (`Session::announce`), since the passes after it say themselves that they were on an empty tank.

Where a lane refuels is set per lane in the track profile: over the start/finish sensor, over a refuel sensor of its own, in a refuel zone between an entry and an exit sensor, or not at all.

Start/finish may be an end of the lane's refuel zone (an input may have several purposes):

- As the exit, every lap brings a `RefuelExit` and then the `Pass` at the same time ([controllers.md](controllers.md#inputs-with-several-purposes)). A stop under way ends with its fuel, tires, pit stop and stop-and-go before the lap counts; an exit without an entry changes nothing.
- As the entry, the lap counts and the stop begins with the same pass.

## Races in heats

A race in heats lets more drivers race than there are lanes: each heat is a race of its own on the track, and standings over all heats decide the result.

### Planning

`slotpilot-core/src/heats.rs` plans the heats, aiming in this order for:

1. everyone once on every lane;
2. then as few drivers as possible twice in a row;
3. then the same drivers meeting as rarely as possible.

Raise `HEAT_PLAN_VERSION` whenever plans change, since crash recovery plans again and drops journals of rotating heats with another version.

### Running heats

The session runs a `Meeting` as `Heat::Meeting` (`session/heats.rs`). Between heats the state is `between_runs`.

While a heat runs, `track.lanes` and `standings` show that heat, so race views need no special case.

Between heats they keep the last heat driven until the start lights count down to the next one. From then on (also if the countdown is called off, or the heat discarded) they show the next heat with nothing driven, and the snapshot's `meeting.shown_heat` names the heat shown.

Two notions in the session, not to be mixed:

- `heat_on_show` is for the browsers (`snapshot`) and for penalties and corrections that name no heat (refused for a heat not started).
- `latest_heat` (under way, else last driven; `snapshot_at`) is for the log, the race profile's rules, records and `run_result`.

### Finish screen of a heat

While the heat just driven is on show, the snapshot's `heat_podium` has its classification for the finish screen (`ui/src/views/HeatScreen.svelte`, logic in `ui/src/lib/views/heatScreen.ts`).

- `heat_podium` comes from `Session::heat_podium`, from the heat's result as saved, so penalties and corrections change it.
- It is a field apart from `podium`, which stays the final result of a run only, so nothing takes a heat for it.

The screen:

- `resultScreen` says which of the two screens covers a view; both are governed by the display setting `winner`.
- They share `ResultFrame.svelte` (header, footer, vintage colours, look of the lists) and `ResultPodium.svelte`.
- The three steps of `ResultPodium.svelte` (2, 1, 3; `podiumSteps`) always stand, gold, silver and bronze by place.
  - The lane's colour is in the stripe on top, the rings of the pictures and the badge of its number.
  - A step without a driver is an empty block with its number and only a hint of the metal, hidden from screen readers.
- The next heat stands above the standings in every layout and is always whole.
  - Beside each driver stand the tank and tires the next heat's seats carry (see [Fuel between heats](#fuel-between-heats) and [Heats and tracks without a refuel point](#heats-and-tracks-without-a-refuel-point)), as in race control's heat plan; with both, the tank above the tires in smaller type (`nextGauges`).
- The standings are those of the round driven (`meeting.rounds`), shortened to what fits (`sideRows`, `rowsShown`: the drivers of the chosen lanes stay). On a phone everyone shows and the screen scrolls.

### Standings

The snapshot's `meeting` carries the plan and overall standings. The standings (also those that seed the final) place by laps, then by the sum of the race clocks at each heat's last lap.

- A driver with laps of a heat added by hand (`HeatResult::laps_added`, `MeetingStanding::untimed`), also with laps of their own, comes after those with as many laps driven, as such a lane does in a race.
  - `Meeting::rank_added_laps_by_last_pass` keeps the earlier rule for a run begun before rules version 5 (laps added count as completed at the last pass before them).
- Saved results re-place races and heats the same way by `time_s`, which stays empty without a completed lap, and the laps added by the corrections in force.

### Fuel between heats

Fuel goes with the driver from heat to heat unless the race profile's `fuel.carry_between_heats` is false (missing: true; `FuelRules::carry_between_heats`, always written).

- `Meeting::start_heat` fills each tank with what its driver had left at the end of their last heat, every heat of the final with a full one.
  - What is left is `Race::fuel_left`, worked out anew from the heats driven, so a discarded heat begins again with the same fuel.
- In every race, a tank takes no more fuel from its driver's finish, disqualification or knock-out, a bar on refuelling or the end of the race on (`Race::refuels`).
  - This holds also when the race resumes with the car standing at its refuel point.
- A tank low or empty at the start is announced after the first lap, not at the start (`FuelWatch`).
- Between heats the next heat's seats in the plan carry `fuel` (`Meeting::fuel_at_start`).
  - It is shown in race control's heat plan and beside the next drivers on the heat's finish screen.
  - The standings carry it too once the next heat is on show. The last heat's standings have no tanks.

### Race control's page

On race control's page (`RacePage.svelte`) the plan (`ui/src/HeatPlan.svelte`) stands:

- in setup below the choice of drivers over the whole width, with who is ready at the seats of the first heat ([Setup on the race page](ui.md#setup-on-the-race-page));
- between heats above the standings of the heat just driven, with who is ready at the seats of the next one;
- else below them, from the start lights to the end of the heat and once the race is over, so that nothing moves in between.

`heatPlanPlace` in `ui/src/lib/meeting.ts` decides this outside setup. The standings over all heats (`ui/src/MeetingStandings.svelte`, those per round folded below them) stand beside, as [The race page during a run](ui.md#the-race-page-during-a-run) says. Of a tournament the bracket stands below everything over the whole width, the plan folded unless it tells who is ready.

### Announcements

- A heat's race ending, also by a penalty or correction (`announce_end_of`), is announced as `heat_over`.
- The end of the whole race is announced as `meeting_over` with the overall winner, never as `race_over`.

## Sector times and top speeds

Sector times come from the timing points of each lane, top speeds from its speed trap; both are shown live, kept in results and listed in the analysis and the records.

### Timing

The server's `lap_timing.rs` (`LapTiming`, in the session, reset per run) times:

- each sector from the timing points and start/finish;
- each speed trap per lap;

by driver (lane, the qualifying participant, or heat and lane, also of a [qualifying by turns](#qualifying-by-turns)). A sector across a pause or a state change does not count.

### Events and results

- The session logs them as `sector_time` and `speed` events (`speed_m_s`, the model's own).
- It announces `top_speed` (lane, `speed_mm_s`, `scale`) when a faster one of the run or heat beats an earlier one (the first only sets the mark).
- Results keep them per entry in `lap_timing` (`ResultLapTiming`: lap as driven, `sectors_s`, `top_speed_m_s`) with the entry's `scale` (the race profile's, else the car's).
- A replay of the journal (`SpeedTrap` entries besides the `Sector` passes) rebuilds them.
- `GET /api/results/{id}/timing.csv` downloads them, one row per lap.

### UI

- `ui/src/lib/timing.ts`: the summary (best sectors, ideal lap, top speed) and speeds as shown;
- the analysis;
- the results page;
- the records' `sectors` and `top_speeds` tabs;
- the event log's group `timing`;
- the track profile editor.

### The lap under way

`LapTiming` also keeps, for the ghost lap of the race views:

- each lane's lap under way (`UnderWay`: its pass at start/finish and the timing points passed since; `lap_clock`, cleared by `interrupt`);
- whether each driver's last counted lap was timed whole.

The snapshot's standings carry it as `lap_clock` (`with_ghost` in practice and qualifying, `with_race_lap_clock` in a race and the heat under way of a race in heats; between heats none):

- In practice and qualifying `running_ms` is `LapTiming`'s: from the last pass at start/finish, none after a pause or a start until the next.
- In a race it is the race's own, as the lap time will count (core's `Race::lap_under_way`, `Meeting::lap_under_way` by track lane): from the last counted pass (`LaneTimer::running_since`), or from the start, a pursuit lane's own green, where the first pass completes lap 1; through a pause if the race profile's `pause.running_lap` is `continue` (the pause is in it), after a `restart` from the first pass after the resume. None while the race does not run (a pause, the time up for the metre lap, over) and for a driver finished, disqualified or knocked out or a lane left out.
- The splits in a race are `LapTiming`'s only while its lap is the same one (both began at the same pass), so not for lap 1 from the start or a lap kept through a pause.
- None of it goes into the journal or the results: it is worked out from the race at each snapshot, so a replay of the journal gives the same.

## Pit stops

Every stop at a lane's pit long enough to count is a pit stop, in every run; the race profile may limit them in races.

### Counting

The server's `pit_stops.rs` (`PitStops`, reset per run, keyed like sector times) counts every stand at a lane's pit that begins while the run runs and lasts the race profile's `pit_stops.min_stand_s`.

- The pit is its refuel sensor or zone, else start/finish (`Session::pits_apart`); on a Carrera Control Unit with its pit lane adapter, its pit lane (see [Fuel on a Control Unit](#fuel-on-a-control-unit)).
- `pit_stops.min_stand_s` defaults to 1 s, so driving through never counts.
- A pause ends a stand.

### Limits

The race profile's `pit_stops` section is applied by the session. It is `PitStopSettings` in the store:

- `max` with `then` `no_refuel` or a `penalty`;
- `min` with a `penalty`;
- races and each heat only.

How the session applies it:

- Reaching the most allowed bars refuelling (`Race::bar_refuel`, `Meeting::bar_refuel`); a stop beyond gives the penalty.
- A driver done (finished, or the race or heat over) with stops missing gets the penalty once per stop (`check_pit_minimum` from `observe`, once per driver).

These penalties have the source `pit_stops` and are journaled like any other; a replay skips giving them and takes them from the journal.

### Log, snapshot and results

- Each stop is logged (`pit_stop` with `duration_s`, `place`, `at_s` at arrival) and announced (`pit_stop`, `stood_ms`).
- The snapshot's standings carry `pit_stops` and `pit_stops_open` (`with_pit_stops`); in setup `pit_stops` is 0, as the stops counted are those of the run before until the next run begins.
- Results keep `pit_stops` per entry (`ResultPitStop`) and the CSV counts them.

### UI

- `ui/src/lib/pits.ts` (badges);
- the race profile editor;
- the results page (column and list, also printed);
- the analysis.

## Tires and rain

Tires wear lap by lap and are changed at the refuel point; rain comes at random or when race control calls it, and the wrong tires for the weather cost laps or time. Both are for races and practice.

### Rules

The race profile's optional `tires` and `rain` sections give core's `TireRules` and `RainRules` in `RaceRules` (also `PracticeRules`; never qualifying, and mini races have neither).

- In the store they are `TiresFile` and `RainFile` in `profile/tires.rs`, every field defaulted; `tires_and_rain` reads both, `tires_and_rain_files` writes both.
- Missing means off.
- With rain, `RaceRules::tires` is always there: tire wear (`tires`) or tires without wear (see [Tires without wear](#tires-without-wear)).
- The change time and the penalty for the wrong type are the rain section's `tire_change_s` and `wrong_type_penalty_s` while rain is on, with and without wear; without rain the tires section's `change_s` and `wrong_type_penalty_s`.
  - Profiles of 0.2.0 kept both in the tires section also with rain: missing in the rain section, they are read from there, and written back in the rain section (`tests/installed.rs`, `tests/data/v0.2.0-rain/`).
  - A profile without rain is written as before.
- Rain at random (`RandomRainFile`) is given by average times: `average_dry_s`, `average_rain_s`, `shortest_rain_s` and `shortest_dry_s`, from 0 (the averages from 1) to 86400 s.
  - An average below its shortest time or the warning could not be reached and is refused; a missing time gives way to those given.
  - Profiles up to 0.3.0 gave a grid of the race clock instead (`every_s`, `chance`, `shortest_s`, `longest_s`). `averages_of` reads it as the averages that come closest: dry for `every_s` ÷ chance, rain for the middle of shortest and longest and at least the shortest, no rain at random with a chance of 0. Times beyond the limits take the nearest within them, so such a file always loads. It is written back by averages, which 0.3.0 refuses.
  - A file without `random`, or with an empty one, means what the grid's defaults meant (1500, 210, 120 and 60 s). A new profile in the editor starts with 1200, 180, 60 and 60 s.
- A profile of 0.2.0 with rain and without tires now races with tire types and the penalty for the wrong type; journals of runs begun before keep racing without tires (see [Seed and replay](#seed-and-replay)).

### Wear

Core's `tires.rs` has `Tires` per lane beside the `Tank`, arriving, leaving, pausing and barred with it.

- It wears tires per lap in one place, `TireRules::lap_wear`, as `FuelRules::lap_consumption` is the one place for fuel.
- Both take the factor of the driving style (see [Consumption by driving style](#consumption-by-driving-style)).
- Rain tires on a dry track wear `rain_tires_dry_factor` times faster.

### Tires without wear

With rain on and tire wear off, every lane still has a tire type: `TireRules::without_wear` (`wear` false) with the rain section's change time and wrong-type penalty.

- Such tires stay at 100 %: `lap_wear` is 0, they are never worn (`is_worn`), reach no reminder and have no consumption by driving style.
- They change only while they are the wrong type for the weather (see [Tire changes](#tire-changes)).
- They are judged for the wrong type and their changes recorded (`tire_changes`, `TireTally`) as for tires that wear; `Tires::wear_level` is `None`, so `Race::levels` keeps no tire levels and is `None` without fuel.
- `SimWatch` announces their changes, never `tires_low` or `tires_worn`.

### Tire changes

A stand at the refuel point of `change_time` changes the tires once per stop to the type for the weather (`TireType::for_weather`), if they need it:

- Tires that wear need it at every stand, also when they are new.
- Tires without wear need it only while they are the wrong type. If rain begins or ends while the car stands, the change time counts from then; if they suit the weather again before it is over, nothing is changed.
- `Tires::change_since` alone decides about the need and when it began; both the change (`Tires::settle`) and the gauge's `changing` go by it.
- `Tires` keeps the weather and when it turned. `Race` tells it (`Tires::turn_weather`) at the moment the weather turned on the race clock, after settling the changes due by then, so a change noticed later comes out the same.

Besides:

- A pause restarts the stand; a stop barred by the most pit stops gets no change.
- The change happens when due on the clock even if noticed later (`Race::advance`, called first by every change of the race and by the session's `observe_run`).
- Refuelling goes on, and `pit_stops.rs` counts the stand as a pit stop as any other.

### Judging laps

A lap is judged on the level it was driven on:

- Below `worn_level` it either:
  - does not count (`RaceRejection::WornTires`, pass status `worn_tires`; an empty tank's rejection comes first), or
  - costs `worn_penalty` (fixed, or rising linearly from the worn level to 0 %).
- On the wrong type for the weather at the lap's end it costs `wrong_type_penalty`.

Both go into `TireTally::penalty`, part of `Race::penalty` (practice ignores it, as it has no total time).

### Weather

Core's `weather.rs` (`Weather`) works the rain out on the race clock, so pauses stop it.

- With rain at random (`RandomRain`), the length of each phase, dry or wet, is drawn once as it is due: its shortest time plus a rest distributed exponentially that makes the average (`Weather::draw_phase`, whole ms). That is the same as a small chance every second, so the clock tells nobody when the weather turns.
  - The draws come from `RainRules::seed`, one number per phase (SplitMix64), so the weather does not depend on how often `Weather::advance` is called.
  - No phase is shorter than `warning`, so the warning always comes in full. At the start of a run only that holds, not the shortest dry time.
  - It rains in a run of length T with a chance of 1 − exp(−(T − w) ÷ (average dry − w)), w being the warning. The editor shows it for a few lengths (`rainChances` in `ui/src/lib/profiles/rainChance.ts`). The store's test `rain_chances.rs` counts it in runs the core draws, into `schemas/examples/rain-chances.json` (`UPDATE_RAIN_CHANCES=1` writes it anew), and the UI's test holds the formula to those counts, so a change of the draw makes both fail.
- Each change is announced `warning` before; with a warning of 0 not at all, and `Weather::pending` never shows one coming.
- Race control's `weather` command calls rain or dry weather after the warning, lasting until called off.
  - It is `Race::call_weather`, `ClientMessage::Weather` and `CommandAction::Weather`, for race control.
  - It works in running or paused practice, races and heats, not qualifying.
  - It leaves start lights counting down to a resume alone.
  - Calling the weather as it is calls off a change coming. Dry weather then lasts at least the shortest dry time before it rains at random again.
  - Rain at random that race control calls again, coming or falling, lasts until race control ends it. After that it rains at random again.

### Seed and replay

The session takes the seed from the run's id (`rain_seed`, FNV-1a), which the journal keeps. So a replay draws the same rain, and the tires follow from the replayed passes and commands.

Changing the draw or the wear means raising `RULES_VERSION`.

Before `RULES_VERSION` 7, rain alone was only weather: `Session::restore` drops the tires without wear from a journal of an older version, so such a run goes on without tires.

Before `RULES_VERSION` 8, every long enough stand changed tires without wear too: `Session::simulation` sets `TireRules::change_fitting` for a run of an older version, in races, heats and practice.

Before `RULES_VERSION` 11, rain at random came on a grid of the race clock: every `every_s` it was drawn whether it rains. `Session::restore` takes the grid from the profile file in an older journal (`rain_grid_of`) into `RainRules::grid`, which goes before the averages, so such a run draws the same rain again and goes on so. `RainGrid` is there for these runs only.

### Heats and tracks without a refuel point

- A heat mixes its number into the seed (`RainRules::for_part`) and starts dry.
- Between heats drivers keep their tires as slicks (`Meeting::tires_left_for`, `tires_at_start`, unless `carry_between_heats` is false; the final starts on new ones).
- On a track without a refuel point the session strips both (`Session::simulation`) and the snapshot leaves them out.

### Announcements and the log

`SimWatch` in core's `announce.rs` (used by `Announcer` and `PracticeAnnouncer`) announces:

- `tires_low` at `reminders` (as `FuelWatch` does, a level low at the start after the first lap);
- `tires_worn`;
- `tires_changed` (with `rain`);
- `rain_coming`/`rain_ending` (`in_ms`);
- `rain_started`/`rain_stopped`.

The session logs them at their own moment (`Announcement::at`) as:

- `tires_low`;
- `tires_worn`;
- `tire_change`;
- `rain_warning` (`duration_s`, `tires` rain or slick for what comes);
- `rain_start`;
- `rain_end`.

### Snapshot

- `tires` (`TireRulesDto`: `wear`, reminders, worn level, change time; without wear no reminders and worn level 0) and `weather` (`rain`, `coming` with `in_ms`), both left out without;
- the standings' `tires` (`TiresDto`: percent, rain, worn, `changing_ms`, changes);
- the heat plan's next seats' `tires` when carried (new slicks for the final), shown in race control's heat plan and beside the next drivers on the heat's finish screen.

### Results

- Each entry's `tires` (`ResultTires`: changes with lap, race clock and type, penalty, worn and wrong-type laps) and the result's `rain` phases, also for tires without wear.
- With fuel or tires also:
  - the result's `gauges` (`ResultGauges`: per lap, low or worn level, reminders, change time, by style; for tires also `wear`, false for tires without wear, which keep no levels);
  - each entry's `levels` (`ResultLevels`):
    - `start`;
    - `laps` with race clock `at_s`, fuel and tire percent after each lap, counted or not, and the judged pace factor;
    - `refuels` with the fuel taken in piece by piece.

  They come from the core's `Race::levels` (`LaneLevels`: `Lane::lap_levels`, `Tank::inflows` on the race clock), for the replay's gauges. Older results lack them.
- The CSV adds `tire_changes`, `tire_penalty_s`, `worn_tire_laps`, `wrong_tire_laps` when any entry has tires; the events CSV a `tires` column.

### UI

- `ui/src/TireType.svelte`, the type of tires wherever it shows: a sun for slicks, a rain cloud for rain tires (logic in `ui/src/lib/tires.ts`).
  - With the run's weather (`tireWeather`: `Snapshot.weather` while the run runs or is paused, as the weather is dry again once it is over), it is red and pulsing while the type is wrong for it (`wrongTires`); with `prefers-reduced-motion` only red.
  - Its look is the global `.tire-type` and `.tire-type-wrong` of `app.css` (red as an empty tank, `--fuel-empty`; a design may colour the right type with `--tire-type`).
  - Tires planned for a heat get no weather, as every heat starts dry.
- `ui/src/TireBar.svelte`, drawn as `FuelBar.svelte` (the same variables, with `TireType` in front):
  - in the TV, tower (in the tank column), phone, cockpit and columns cards (`DriverCards.svelte`, also a weather card);
  - on the lane boards as a bar of their own (`BoardMeter.svelte`), with the same levels and texts;
  - in race control's standings and the heat plan, and on a heat's finish screen beside the next drivers;
  - everywhere with the run's rules (`Snapshot.tires` as `rules`), so the same tires look the same: low from the highest reminder level on, empty once worn (`tireState`);
  - without wear (`tiresWear`, the rules' `wear` false) only the type, with `changing` while a change is under way; the cockpit and columns cards then show the type in large.
- In sport, chronograph and vintage only `TireType` per lane, while the run has rain (`typeShown`), never a bar; the chaos view shows no tires.
- `ui/src/WeatherBanner.svelte` (a `.state-badge`) on top (TV, tower, phone, sport, chronograph, lane boards, which also say that it is dry). The vintage design says it on a board of its own beside its badge.
- Rain falling over the TV, cockpit, columns, sport, chronograph, vintage and lane boards designs while it rains (see [Rain overlay](#rain-overlay)).
- Race control's rain button in `RaceCommands.svelte` (`weatherCall` in `ui/src/lib/raceControl.ts`).
- The editor (`profiles/raceFuel.ts`):
  - the tire fields in the fuel, tires and pits tab: a table with a column each for fuel and tires, whose headings switch them on, stacked on narrow screens (`fuelTireRows`, `styleShown`); reminders typed as one list (`remindersFromText`);
  - the rain fields in a rain tab, which also holds the tires in the rain while rain is on, with and without wear: the change time and the penalty for the wrong type (`tireChangeS`, `tireWrongTypeS`, written to the rain section and checked by `rainProblems`); without rain the change time is in the tires column and both are written to the tires section (the penalty left out when it is no time, as it has no field there);
  - the wear of rain tires on a dry track in the tires column's first row, while tires and rain are on (`rainDryFactorShown`).
- The event log's group `tires`, the analysis, and the results page's section of rain phases and tires (without the column of worn laps when `gauges.tires.wear` is false).

### Rain overlay

`ui/src/views/RainOverlay.svelte` is a canvas over the whole view that clicks go through, mounted by `ViewPage.svelte` only while no result screen or slide show covers the design. Its logic is in `ui/src/lib/views/rain.ts` (`hasRainEffect`):

- a burst of 5 s easing into calm rain when the rain begins while the view is open;
- a short fade-in without a burst when it already rains as the view opens or reconnects;
- a fade-out of 4 s when it stops.

Lightning is in `ui/src/lib/views/lightning.ts`:

- two strikes, left then right, when the rain begins while the view is open, then one every 10 to 20 s while it rains, none once it stops;
- each a double flicker of the whole view and a bolt;
- at most 2 brightenings a second;
- strikes missed while the view was not drawn are skipped.

Drawing:

- sizes on a 1280 × 720 draft, scaled by the view's height; the number of streaks by its area in draft pixels; drawn at the device's resolution;
- colours `--rain-streak`, `--rain-veil`, `--lightning-flash` and `--lightning-glow` in `app.css`;
- nothing with `prefers-reduced-motion`, no frames while dry.

It shows unless the link says `rain=off` (preset field `rain`, missing means on; `ViewSettings.rain`, a checkbox on **Set up a display** where `hasRainEffect`).

## Consumption by driving style

Optionally fast laps use more fuel and tires and slow ones less, judged against the driver's own best or the fastest lap of the run. The views show the last lap's consumption and an estimate of the laps left.

### Settings

The race profile's optional `driving_style` section (`DrivingStyleFile` in the store's `profile/driving_style.rs`) gives core's `DrivingStyle` in `RaceRules` and `PracticeRules` (never qualifying or mini races):

| Field | Default |
|---|---|
| `fuel` | true |
| `tires` | true |
| `reference` (`own_best` or `fastest_of_all`) | |
| `fast_factor` | 1.5 |
| `slow_factor` | 0.7 |
| `slow_percent` | 20 |

Missing, or neither `fuel` nor `tires` on, gives `None`, so older profiles and journals race as before and `RULES_VERSION` stayed. `pit_stand` is taken from `pit_stops.min_stand_s`.

### The formula

Core's `driving_style.rs` holds:

- the formula, `DrivingStyle::factor`: linear from `fast_factor` at the reference or faster to `slow_factor` from `slow_percent` slower on;
- `UseLog`: the last lap and the last `ESTIMATED_FROM_LAPS` (3) judged amounts.

### Judging laps

`Race::pace` judges each lap before it uses fuel and tires.

- These laps use `Pace::NORMAL` (factor 1, not judged, no reference):
  - a lap that does not count (empty tank without a penalty, worn tires that do not count);
  - a lap with a pause (`Lane::lap_disturbed`, set by `pause`);
  - a lap with a stand at the pit of at least `pit_stand` (set in `leave_penalty_point`, or a stand under way at the pass).
- Otherwise the factor is taken against `style_best` (own, or the least of all lanes). The first lap without one gets factor 1 but is judged.
- Judged laps set `style_best`.

### Gauges and snapshot

- `Tank::complete_paced_lap`/`complete_lap_during_stop` and `Tires::complete_lap` take the pace (`None` without driving style).
- `FuelGauge::laps_left` becomes the estimate from the average of the judged laps.
- Both gauges carry `consumption` (`Consumption`: `last_lap` with amount and factor, `laps_left`; for tires the laps until worn).
- The snapshot's standings carry it as `consumption` on `Fuel` and `Tires` (`ConsumptionDto`: `last_lap_permille`, `thirst` economical/normal/thirsty, `laps_left`; left out without).

### UI

- `ui/src/ConsumptionLine.svelte` (logic in `ui/src/lib/consumption.ts`; decimal comma or point from the text `consumption.last_lap`) under the bars of the TV and phone views and in the cockpit cards (`DriverCards.svelte`);
- the editor's fuel, tires and pits tab (`profiles/raceFuel.ts`, `style*` fields).

## Consistency

Every result rates each driver's consistency: the spread of the lap times without disturbed laps and outliers. A race profile may also make a race a consistency race, placed by the smallest spread.

### Arithmetic

Core's `consistency.rs` does the arithmetic: population standard deviation of lap times, rounded to µs; `RATED_LAPS` 5.

The rating of a result, `consistency(runs, outlier_percent)`:

1. Of each run (a heat each) the first lap and laps marked disturbed (`RatedLap`) are left out.
2. Then laps over the median of the rest by more than the threshold are left out.
3. The spread comes only from 5 laps counted, with how many were counted and left out.

### Saved results

The store's `consistency.rs` applies it to saved results (`RaceResult::consistency(percent, heats)` → `EntryConsistency` per entry, in entry order):

- Laps as corrected (`book`/`raw_laps` of `result_corrections.rs`; old results without `timed_laps` from `lap_times_s` and `time_s`).
- Disturbed are:
  - the lap a pit stop began in (`ResultPitStop.lap` as index);
  - every lap whose span holds a `pause`, `chaos` or `connection_lost` event:
    - race/heat: by the race clock of `timed_laps`;
    - practice and qualifying: by the lane's counted pass events, only if their count matches.
- The overall result of a race in heats is rated over the laps of the driver's heats of its run (`Database::run_results`).

### Threshold and API

The rating is worked out when asked, never stored, with the `consistency_outlier_percent` setting (`settings.rs`, 50 unless set, `OUTLIER_PERCENTS` 1–1000), so a changed threshold applies to every result.

- `GET`/`PUT /api/settings/results` in `result_api.rs` (administrators) sets it; the page is `ui/src/ResultSettingsPage.svelte` (`/result-settings`, logic in `ui/src/lib/resultSettings.ts`).
- `GET /api/results/{id}` answers the rating as `consistency`.
- `export.csv` has it as the columns `consistency_s` and `consistency_left_out` (and `race_spread_s` in a consistency race).

### UI

- The results page shows it as a column (`formatSpread` in `ui/src/lib/results.ts`, also printed).
- The analysis shows it per driver with the most consistent driver (`mostConsistent`: rated, not disqualified, smallest spread, the better placed on a tie).
- The statistics show a driver's mean spread per race day (runs driven alone, see [Statistics](results.md#statistics)).
- Not on the winner screen.

### Consistency races

The race profile's `ranking` makes a consistency race:

- `consistency` makes it one; missing means `distance`;
- it is `Ranking` in core's `RaceRules`;
- it is written only when not the default, so older profiles and journals replay as before without a `RULES_VERSION` change;
- it is set in the editor's race tab.

In the core:

- `Race::ranking` places by `RaceSpread::score`: the spread of every lap but each run's first, nothing else left out, plus time penalties.
  - Drivers are rated from 5 laps; those with fewer laps come behind all rated, by laps.
  - On a tie more laps win; the disqualified come last.
- The finish after the leader still follows the leader by distance (`distance_ranking`).
- `Standing::consistency` (`LiveConsistency`: the spread from 2 laps, `last_off_mean_ms`) goes to the snapshot's standings as `consistency` (`ConsistencyDto`, whole ms with penalties, `rated`; left out in other races), and `gap` is null.
- In heats, `MeetingStanding::spread` over the heats driven (the final's alone for finalists) orders the standings and the overall result; each heat result follows its race's standings (`ranked_standings`).

In results and the UI:

- Saved results carry `ranking: consistency` (re-placed after penalties by `consistency_score` in `result_penalties.rs`).
- The podium's ranking is `consistency` (no gap to the winner; the views show the time).
- In the UI `spreadText`/`offMeanText` in `ui/src/lib/views/standings.ts` replace the gap in every race view (tower: spread and deviation in the gap and interval columns; TV, phone, cockpit card, race control's column).
- `MeetingStandings.svelte` adds the spread to the line below the driver.

## Knock-out races

In a knock-out race the last driver goes out at the end of each section until one is left. It also works as the final of a race in heats.

### Settings

The race profile's optional `knockout` section (`KnockoutFile` in the store's `profile/race_format.rs`) gives core's `KnockoutRules` in `RaceRules` (`knockout.rs`):

- `every`: a length of laps of the leader or `duration_s`;
- `warn_laps` (default 1) and `warn_s` (default 30), 0 for no warning.

Missing means no knock-outs, so older profiles and journals race as before without a `RULES_VERSION` change; it is written only when set.

### Formats

- Without `meeting` it makes a knock-out race, whose `mode`, `finish` and `ranking` (which must be `distance`) are not used.
- With `heats_and_final` (and `final_rotation` null) only the final knocks out: `Meeting::start_heat` strips it from the heats, and `knockout_final_order` places the finalists.
- A `rotation` is refused; mini races have none.

### Sections and who goes out

`Race::knock_out` is called by `advance`, `record`, `resume`, and around penalties and corrections only in knock-out races, so other journals replay alike. It ends each section, only while running:

- by laps, when the leader's net laps reach `every × section`;
- by time, at the exact moment of racing time without pauses, whatever `race_clock` says (`racing_time`).

Who goes out:

- Whoever is last among those still in by net laps goes out (`Knockout`: lane, race clock, laps, section).
- Laps taken off count.
- On a tie whoever completed their last lap later goes out, one with laps added by hand before; at 0 laps the last lane.

The rules around it:

- The driver is warned before (`KnockoutEvent::Warning`, once per section; `danger()` follows the order live).
- A knock-out due in a pause comes at the resume.
- The disqualified are not knocked out but placed last.
- Lanes nobody drives are left out (`Race::leave_out`, by the session's `begin`).
- With one driver left (of at least two) the race is sealed at once; one driver alone is never knocked out.
- `knockout_ranking` places those still in, then those out in reverse order.

### Knocked-out lanes

A knocked-out lane's passes are refused (`RaceRejection::KnockedOut`, pass status `knocked_out`).

The session cuts its power at once while the race runs or is paused (`cut_knocked_out`, in `power_cut`). This needs a relay, as for [a lane off at the finish](#lane-off-at-the-finish).

### Announcements and snapshot

- `Announcer` announces `knockout_warning` and `knocked_out` (logged as such; no `final_lap` or `time_up` in a knock-out race).
- The snapshot carries `knockout` (`KnockoutDto`: `every`, section, remaining, `laps_left` or `in_ms`).
  - In setup it is there as the race begins, kept once over; for the final while it runs.
- The standings carry `knocked_out` (lap, race clock) and `in_danger`.

### Results

- Results rank `knockout` (`ResultRanking::Knockout`) for the knock-out race and the final's heat result.
- The overall result of a race in heats keeps distance.
- Each entry has `knocked_out` and no `length`:
  - lap, `at_s`, section;
  - CSV columns `knocked_out_lap`, `knocked_out_s`;
  - re-placed after penalties by `classify`.

### UI

- The editor offers it as a race format beside laps and time, and a race in heats a knock-out final (`knockoutRace`, `knocksOut`, `raceFormat` in `profiles/race.ts`).
- Every race view puts the mark of a driver in danger or out in the place of the finish mark (`FinishMark.svelte` with `mark`, `raceMark` in `ui/src/lib/knockout.ts`).
- Race control shows the same as a pill and a status line (`knockoutStatus`).
- The views leave out the lap target and countdown.
- The results page and its print add a column (`knockedOutText`).

## Tournament brackets

A tournament bracket is a race with more drivers than lanes run as duels in single elimination.

### Format

The race profile's `meeting` format `bracket` (`{"format": "bracket"}`, `MeetingFormatFile::Bracket`) makes core's `MeetingFormat::Bracket`.

- It needs `ranking` `distance` and no `knockout`.
- It is a `Meeting` whose heats are the runs of duels (`Round::Bracket`). So heats, the journal, penalties, corrections, teams and heat results work as in any race in heats.

### Shape

Core's `bracket.rs` (`Bracket`, pure) is the shape:

- single elimination of the next power of two (`seed_order`: 1 v last, byes to the best seeds);
- each duel fed by seeds or the winners (losers for the match for third place, last of all, between the semi-final losers; none with three entrants);
- `places`:
  - final 1 and 2;
  - third-place match 3 and 4;
  - a semi-final loser alone 3rd after a walkover;
  - everyone out in an earlier round sharing its places;
  - those still in sharing the top ones if the race ended early.

Participants are in seeding order: the session's start order (qualifying, drawn with the draw button, or by hand).

### Planning

`Meeting` plans a round once the heats before are driven (`plan_bracket`, `plan_bracket_round`):

- lanes in pairs (an odd last lane unused);
- two runs per duel with the lanes swapped;
- the duels of a round chunked over the pairs;
- in the last round with one pair the third-place match comes before the final.

### Winning a duel

A duel's winner (`duel_won`):

1. fewer laps lose;
2. then laps of a run added by hand lose (`DuelEntrant::untimed`);
3. then the larger sum of the race clocks at the last laps loses;
4. then the worse seed loses.

A disqualified side loses. The winners of a round are fixed once the next is planned, so later penalties change no pairing (the last round's stay live).

Fuel and tires go only from a duel's first run to its second (`carried_from`), still subject to `carry_between_heats`.

### Snapshot

- `Meeting::bracket` gives the `BracketView`, `MeetingStanding::place` the shared place.
- Heat results of a bracket have no `standings_after`.
- The snapshot's `meeting.bracket` (`BracketDto`: duels with sides, heats (indices) and winner, `unused_lane`, `unused_lane_off`) and the standings' `place`.
- The session cuts the unused lane while the bracket is under way, between duels too (`cut_unused`, only with a relay; `unused_lane_off` only for one no other lane shares).

### Results

The overall result ranks `bracket` (`ResultRanking::Bracket`) with:

- `bracket` (`ResultBracket`: rounds and duels counted from 1, sides by driver id and seed, heat numbers, winner);
- each entry's `shared_place` (`{from, to}`, only when shared; `position` stays sequential; CSV columns `place_from`, `place_to`).

After a disqualification `classify` places again from the stored duels (`result_bracket.rs`, `bracket_standings`: the disqualified last, the others closing up).

### UI

- `ui/src/lib/bracket.ts`: columns by round, duel status, `placeText`.
- `BracketTree.svelte` (also on displays, `display`). In a duel the name goes first, then the laps, and the time shows only where it fits beside them. By the duel's own width (a container query in its font size):
  - below 16 em names break over lines, with the figures below them; below 8 em the seed and the time are left out. This holds where the height is free: on pages, and upright on a screen of its own (`scrolls`, set by `BracketScreen`, not by the block);
  - where the height is given (a display, the block) a duel keeps its two lines, and a round of more than four duels (`dense`) gets the largest font in which all of them fit. A phone on its side goes no smaller than 8 px and scrolls;
  - printed, the rounds stand side by side and the bracket on one page; with more than eight duels in a round (`long`) the rounds go one below the other.
- Race control's `BracketPanel.svelte` beside the heat plan (in setup the seeding behind its help button, and a hint when a lane stays unused).
- `views/BracketScreen.svelte`:
  - covering every race view between duels (`resultScreen` gives `bracket`);
  - always shown in the design `bracket` (no lanes, sound or start lights, outside the arrow keys' circle).
- The results page and its print.
- `MeetingStandings.svelte` with shared places.
- Certificates preselecting places 1–4.

## Pursuit races

In a pursuit race every lane gets its green at a time of its own, from the qualifying, and whoever completes the laps first wins. The core works out the gaps and staggers the race, the race profile turns it on, and the session starts the lanes one after another.

### Settings

The race profile's optional `pursuit` section (`PursuitFile` in the store's `profile/race_format.rs`) gives core's `PursuitRules` as `RaceProfile::pursuit`:

- `order`: `pursuit` or `handicap` (`PursuitOrder`), required;
- `max_gap_s`: the cap, above 0 and at most `MAX_PURSUIT_GAP_S` 300 (default 30), rounded to milliseconds.

Missing or null means everyone starts together, so older profiles and journals race as before; it is written only when set. The parser (`pursuit_rules`) refuses it, each with a message starting `pursuit:`, unless the race is a lap race (`mode` laps) of one run, ranked by `distance`: not with a `meeting` (heats, a rotation or a bracket), not with `knockout`, not with `ranking: consistency`. The schema states these in its description only; it checks the section itself. Mini races never start in pursuit: their profile has no such section.

### Start gaps

Core's `pursuit.rs` (pure) works out the gaps: `gaps(best, laps, rules)` takes each driver's best qualifying lap (`None` without a time), the laps of the race and `PursuitRules {order, max_gap}`.

- `PursuitOrder::Pursuit`: the fastest first, every other `(own best − best of all) × laps` later.
- `PursuitOrder::Handicap`: the slowest first, every other `(slowest best − own best) × laps` later, so that everyone arrives at about the same time.
- No gap is longer than `max_gap`.
- A driver without a time counts as the slowest: in a pursuit they start last, with the largest gap of those timed (so with the slowest timed driver), in a handicap first.
- Without any time everyone starts together (all gaps zero).

### The staggered start in the race

`Race::stagger(gaps)`, called before the first pass, gives each lane its gap.

- The gaps count in running time from the start signal: a pause holds a green still to come. `green_in(lane, now)` is the running time left (still during a pause), `green_at(lane)` the moment on the controller's clock as far as known (`None` while the race is paused before it), `start_gap(lane)` the gap.
- A pass before the lane's green is not counted: `RaceRejection::BeforeGreen`. Whether it is a false start and what follows is for the session to decide (see below).
- The lane's timer starts at its green (`advance` and every other change start it), so lap 1 is timed from there, by the track's first-pass setting; lap times, best laps and records hold no gap.
- The race clock runs from the start signal, the first green: the totals and the order by who crossed first include the gaps, so the first across the line after the last lap wins.
- Without `stagger` every lane is green at the start signal and nothing changes.

### The pursuit start in the session

- **Best laps.** When a qualifying ends, `observe_run` keeps each driver's best lap in ms by driver id (`Session::qualifying_best`, disqualified drivers and drivers without a lap left out) beside the start order of `qualifying_result`. Both are setup choices (`SetupChoices::qualifying_best`, see [Setup choices](architecture.md#setup-choices)). Discarding that qualifying once it is over drops both (`forget_run`, by `Session::qualifying_run`), and those of the one before do not come back; a restart, which keeps the result, and discarding one still under way leave them.
- **Gaps.** `pursuit_next` says whether the next start begins a pursuit race: a race (not a mini race) under a race profile with `pursuit`. Then:
  - `execute`, as the run begins from setup, works out the gaps once (`pursuit_gaps`): `gaps()` over the lanes with a driver, with the best lap of the driver at the controller (with a team, the one starting) and the laps of the race; lanes without a driver get none;
  - they go into the journal's `Begin` as `start_gaps_ms` and into `Session::start_gaps`; `begin_heat` calls `Race::stagger` with them;
  - a replay takes them from `Begin` (`restore`), never from the qualifying, so it starts the lanes alike; an older `Begin` without them starts everyone together.
- **Preview.** In setup before a pursuit race the snapshot's `pursuit_preview` (`PursuitGapDto`: `lane`, `gap_ms`, `best_ms`, `null` without a qualifying time) lists the gap each lane with a driver would get if the race started now, so race control sees them before the start.
- **Preview and start agree.** `pursuit_preview` takes them from `pursuit_gaps` over the same lane entries and best laps the start takes, so the preview and the start cannot differ (tested over both orders, the cap and a driver without a time); it is empty (and missing from the JSON) outside setup, for a qualifying or any other race, and once the run begins, when each lane's `green_in_ms` takes over.
- **Without a qualifying.** If no driver at the controllers has a best lap, every gap is 0: the start is not refused, everyone starts together, and in setup the snapshot's `pursuit_without_qualifying` tells race control (`pursuit_without_qualifying`, shown as a notice).
- **First green.** The occasion's start mode starts the race as any other (`race` of `start_lights`, the countdown and its false starts as usual, the lamps at the track show only this start): the lanes without a gap get their green with it.
- **Each lane's green.** `give_lane_greens(now)` gives every lane whose green came by `now` (`Race::green_at`, in the order they came) its green: the announcement `lane_go` (`AnnouncementDto::LaneGo{lane}`), the event `lane_green` at the green's race clock and the lane's reaction timed from it (`ReactionTimes::go`). It runs before anything else at a time: in `tick`, `command_at` and `apply_event`, so a replay of the journal gives the same greens at the same times as the live run did. `greens_given` keeps each lane given once per run.
- **Track power and countdown.** Until its green a lane is in the snapshot's `power_cut` (with relays it has no power), and its `green_in_ms` (`LaneDto`) is the running time left, held during a pause; missing once green, for lanes without a gap and in any other run.
- **Pause and chaos.** The greens count in running time, so a pause holds them. The resume goes through the race profile's `resume` start mode as always; a lane whose green fell into the pause gets it after the resume with the time it had left.
- **False starts.**
  - Before the first green the race profile's false-start rule applies unchanged (the countdown is called off or the false start reported).
  - After it, a pass before the lane's own green is logged as a pass with `PassStatus::BeforeGreen` and does not count.
  - The first such pass of a lane (`early`, once per lane and run in `early_lanes`) is a false start: logged as `false_start`, announced as `false_start` with `aborted: false` (the race is under way, so it is never called off) and given the race profile's false-start penalty (`penalties.false_start`) unless the lane has one from the countdown already. A replay gives the penalty from the journal, not again.
- **Reactions.** `begin_reactions` starts a lane with a gap without a green (`None`); it waits for `ReactionTimes::go`. A pause closes only the lanes that had their green; the best start is due once every lane taking part had its green.
- **Results.** `time_s` and the order include the gaps (see [The staggered start in the race](#the-staggered-start-in-the-race)); each entry of a pursuit race has `start_gap_s` (`Measurements::start_gaps`), also 0 for the first (see [CSV exports](results.md#csv-exports) for its column).

### UI

The race tab of the race profile editor has a **Pursuit start** switch with the order and the largest gap (`pursuit`, `pursuitOrder`, `pursuitMaxGapS` of `RaceForm` in `ui/src/lib/profiles/race.ts`). `pursuitAllowed` shows it only for a lap race without heats or knock-out and ranked by distance, the profiles the parser takes; under any other format the switch is kept in the form but not written, like a knock-out final under a rotation. `pursuitProblems` holds the cap to the parser's range.

Race control shows the pursuit start as follows:

- **Notice:** `race.pursuit_without_qualifying` while the snapshot's `pursuit_without_qualifying` is set; without any qualifying time nothing else shows.
- **Preview:** otherwise the lanes' rows in setup show the snapshot's `pursuit_preview` ([Setup on the race page](ui.md#setup-on-the-race-page)): the gap as the standings write one, `+4.200`, or **With the first green**, and below it the best lap of the qualifying or **No time** (`pursuitGap`, `startGapText` and `qualifyingBestText` in `ui/src/lib/pursuit.ts`); the help stands in the box's head. The race views show no preview: in setup they have no place for it.
- **Announcement:** `lane_go` is in the start group of the sound settings (`say.ts`, `soundGroups.ts`; no tone in `signals.ts`, its beep comes with the start lights' tones below); its text names the lane number and the driver (`announce.lane_go`), prepared for speech per lane (`prepare.ts`).
- **Event log:** `lane_green` goes with the start lights (`eventLog.ts`), and a pass `before_green` is named `log.pass.before_green` and not counted (`isCounted`).

In the race views, each lane waiting for its own green counts down at the lane, from the snapshot's `green_in_ms` of the lane:

- **The mark.** `laneStart` gives `greenInMs`, and the lane start mark shows "Start in 3.2" in the place of the finish mark in every design, after a false start of the lane and before a reaction (see [Lane start mark](ui.md#lane-start-mark)). It holds still in a pause, as the snapshot's value does, and is gone with the green.
- **The beeps.** `laneCountdownTones(before, now, lanes)` in `ui/src/lib/startLights.ts` compares two snapshots for the lanes a view shows:
  - a `step` beep when a lane's countdown, rounded up to whole seconds, reaches 3, 2 or 1 (also one that begins there, once for a missed snapshot, never while it holds or goes up);
  - the `go` beep when a lane at 3 s or less got its green while the run is `running` (not when the run ended or was thrown away);
  - `ViewPage.svelte` plays them with the start lights' tones (`lightsBeep`, the `start_lights` tone choice), each tone once per snapshot, nothing for its first snapshot and in a replay only as the replay's sounds allow.
- **Race control's page.** The race page's standings show the same countdown under the lane's name (`laneCountdown`, see [Lane start mark](ui.md#lane-start-mark)), without beeps: the race page plays no start light tones.

The results page shows a **Start gap** column (`start_gap_s`, `hasStartGaps` and `formatStartGap` in `ui/src/lib/results.ts`, written like the other seconds) where an entry has one, printed too.

## Event log of a run

The event log records what happened in a run, for the log page, the analysis and saved results.

### What it holds

`run_log.rs` (`RunLog`) keeps, each with the race clock, its lap and its heat:

- every pass at start/finish with what became of it (`PassStatus`: counted, too soon, paused, after the finish, empty tank, …; passes between qualifying runs or heats belong to none);
- race control's commands (start, pause, resume, end, discard, restart, heat discarded);
- the start lights (countdown, lights out, called off);
- each change of the track power;
- chaos buttons;
- lost, interrupted and restored connections (an interrupted one is no pause: the run goes on);
- the race events the analysis lists (best laps, lead changes, time up, finishes, fuel warnings, refuelling stops, reaction times);
- each driver's reaction to the start (`reaction`, see [Reaction times](#reaction-times));
- in a pursuit race each lane's own green (`lane_green`, see [Pursuit races](#the-pursuit-start-in-the-session));
- penalties and corrections (with their ids), driver changes and breaches of the change rules, pit stops, sector times and speeds, tires and rain, knock-outs, track records and sensor bounce, each described in its section.

The lap of an entry is that of who it is about. `Moment` has the laps twice, as in a qualifying one at a time the track lane does not say who that is: `laps` by track lane (who drives there, or drove there last), for passes, sectors and the like, and `row_laps` by standings row, for penalties, corrections and announced events.

Some entries name their device:

- lost, interrupted and restored connections;
- chaos from a device's button or switch (`chaos`, and `chaos_off` when a switch goes off again; a pause a device made becomes its `chaos` or `connection_lost` entry);
- passes, leaves, sectors, speed traps and refuel points.

How the device is named and shown:

- `device` `{id, name}` on the result event, `device` on the journal entries; older journals without it still replay.
- A pause called in a race view, chaos included, names none.
- The device is shown after the event (e.g. "connection lost · Relay board"), and the log page filters by device when a run names several.

What happens before a start (a countdown, a run thrown away just before, a false start) waits as pending and is placed before the start at a negative time once it comes. Changing the choices in setup forgets it.

Cars reaching and leaving a refuel point apart from start/finish are logged (`refuel_enter`, `refuel_exit`); an exit only if the car had reached the refuel point (`RunLog::departed`), or every lap would log one where start/finish is the exit of the refuel zone. Refuelling stops, those too, carry where they happened (`place`: `start_finish`, `sensor`, `zone`).

`RunLog::events` gives them by the race clock, those of a qualifying of several runs run by run, as each run has a race clock of its own. Each has its `run` (`Moment::run`, saved from 1): the drivers of a run cannot be told by the lane, and a run driven again has two starts. The replay goes by it ([Replays](results.md#replays)). Results of up to 0.3.0 have the runs of such a qualifying mixed, so their replay shows them mixed too.

### Feeding and replay

The session feeds the log from:

- `say`;
- `command_at` (state before and after);
- passes, leaves and refuel points;
- `check_power`.

A replay of the journal rebuilds it.

- What a replay cannot rebuild (the start lights, the power they switch, false starts, an interrupted or restored connection) is journaled as `Logged` entries, held in `pending_journal` while no run is under way and written after `Begin`.
- Chaos buttons and lost connections are journaled (`Chaos`, `ConnectionLost` entries) so a replay rebuilds the events.

### Results and UI

- Saved results carry it in the optional `events` field (old results have none; `pass` only on passes); `GET /api/results/{id}/events.csv` exports it, with the lanes of a shared chaos button in one cell (`1, 2`) and their drivers (`Anna / Ben`).
- The analysis lists only the race events (`isRaceEvent` in `ui/src/lib/analysis.ts`).
- The log page (`/log`, `?result=<id>` for a saved one; `ui/src/EventLogPage.svelte`, `ui/src/lib/eventLog.ts`) shows it all, filtered by group and lane.
- The printed result lists it without the passes.
- `Session::run_result` builds the run under way (for a race in heats the heat on show) as a result so far with its events, served by `run_api.rs` as `GET /api/run` without login (`no_run` in setup).

### Sensor bounce

A bouncing start/finish sensor is noticed and shown to race control.

- Each pass rejected as too soon (`PassStatus::TooSoon`) feeds a `BounceWatch` (core's `bounce.rs`) per driver as sector times go.
  - That is `lap_timing::Driver`, so per lane and run, heat or qualifying participant (`Session::watch_bounce`, reset in `new_run`).
- The rule is the track profile's `sensor_bounce` (`BounceRule`):
  - more than `rejections`, default 2, within `laps`, default 5, laps of the lane;
  - written only when not the default.
- The first time a bout crosses it, it is logged as `sensor_bounce` (lane and lap, group passes on the log page).
- The snapshot's `sensor_bounce` lists the track lanes in a bout noticed until `laps` laps passed without a rejection (`Session::bouncing_lanes`, empty in setup).
  - Race control shows it as a notice with a tip (`sensorBounceNotices` in `ui/src/lib/raceControl.ts`).
  - It is never announced and nothing shows in the race views.
- Races, mini races, qualifying and practice alike. The race profile's `sensor_bounce_notice` (default true, written only when false) turns it off.
- A replay rebuilds it from the journaled passes, so a run recovered from a journal of an older version may log bounces it did not log before.

## Start lights

Start lights count down before a start or a resume, in race control, in the race views and on lamps at the track. The race profile chooses a start mode for each occasion, and the session counts down in that mode.

### Timing

`slotpilot-core/src/start_lights.rs` is the timing. `StartLights` is the five-light countdown:

1. five reds one per second;
2. a random hold of 0.2 to 3 s;
3. lights out = start;
4. then 3 s green.

`StartSequence` times every start mode (`StartMode`) the same way: `StartSequence::new(mode, begun, fraction)` takes the random wait as a fraction (0 to 1) between the mode's bounds, `go_at()` is the start, and `phase(now)` is `Ready` (dark), `Step(n)` (from 1 to `StartMode::steps()`, one tone each) or `Go { since }`. The modes:

| Mode | Countdown | Steps |
|---|---|---|
| `F1` | as `StartLights` (step n = n reds, the hold stays at 5) | 5 |
| `TrafficLight` | 1 s each: red, red and yellow, red and yellow; green at 3 s; no hold | 3 |
| `DragSportsman` | hold of 0.2–3 s, dark; the three ambers one at a time, 0.5 s each; green 0.5 s after the third | 3 |
| `DragPro` | hold of 0.2–3 s, dark; all three ambers together; green 0.4 s later | 1 |
| `RaceControl` | green at once | 0 |
| `LeMans` | 3–8 s to get ready, dark; then green | 0 |

`lamps(light_type, mode, phase, pause, false_start)` gives the `Lamps` (`red` and `ambers` as bit masks, `yellow`, `green`) a start light of a `LightType` (`F1`, `TrafficLight`, `DragTree`) shows:

- `LightType::shows(mode)`: each type shows its own modes (the drag tree both drag modes); race control and Le Mans every type, as green only. A light that cannot show the mode stays dark.
- Green shows for 3 s after the start in every mode.
- A pause lights the yellow of a five-light start light and a traffic light, and all three ambers of a drag tree, whatever the mode.
- A false start lights the drag tree's red in a drag mode.
- A five-light start light with fewer than five reds shows the first bits of `red`, so its last red stays on until the start (`Lamps::red_on`).

### The countdown in the session

- The race profile's `start_lights` (`StartLightSettings` in the store) has a start mode or none for each occasion: `race` (a race, a heat, a mini race), `qualifying` (a qualifying run) and `resume` (after a pause or chaos, not in practice), each an `Option<StartMode>`.
  - `start_mode(command)` gives the one a start or resume waits for, none to execute it at once.
- The session (`session/start.rs`) holds a `Start` or `Resume` that waits for the lights as a `Countdown` (checked before it begins, so it cannot fail later): the occasion's `mode` and a `Sequence::Own(StartSequence)`, whose random wait comes from the session's `hold` source (a fraction from 0 to 1; tests fix it).
- It lets them go out in `advance` from `tick` and from track events, and then applies the command stamped with the time they went out (`lights_go_out`, which logs `lights_out`).
- Per mode:
  - `F1`, `TrafficLight`, `DragSportsman`, `DragPro`: count down as `StartSequence` times them (see the table above).
  - `RaceControl`: no countdown. The command is checked and executed at once through `lights_go_out`, so `lights_out` is now, green shows for 3 s and the event log has `lights_out` (no `countdown`); with no countdown there is no false start.
  - `LeMans`: the `to_start_positions` announcement when the countdown begins; dark while the drivers get ready (3 to 8 s), then green. The track power is off during the whole countdown, whatever `start_lights.power` says.
- Nothing is journaled during the countdown; the command is journaled at that time, so a replay needs no lights.
- While it runs, the session is not in setup; any other command calls it off (a pause, so also chaos), also one the session then refuses, such as `back_to_setup` in a pause; `App::change` then publishes all the same, so the displays and the track power follow.
- `App::is_live` includes the countdown so it ticks 10 times a second.

### False starts

A pass during the countdown is a false start (`false_start` announcement), in every mode with a countdown, also during the dark wait of a drag hold or a Le Mans start.

The exception is a countdown to resume within the race profile's `start_lights.roll_out_s` (default 2) of the pause, while the cars still roll out.

The race profile's rule decides as before: `abort` calls the countdown off, `report` lets the start go ahead (`judge_false_start`). Either way the lane shows red on the displays (the snapshot's `false_starts`, and a drag tree's red in a drag mode):

- reported: from the false start until 3 s after the start (`false_starts_shown`, set in `advance`);
- called off: for 3 s after the countdown stopped;
- a new countdown begins without them.

### Controllers with start lights of their own

A controller with start lights of its own (feature `own_start_lights`, e.g. a digital system) times the countdown instead. So does the simulator with `"own_start_lights": true` in the track profile, timed on a thread of its own. Then:

- the session's `Countdown` holds a `Sequence` (`Own` timed by `StartSequence`, or `Controller`), the controller's for every mode with a countdown; `RaceControl` still starts at once;
- the snapshot shows its reds as five-light start lights (`mode` `f1`, during a pause too), whatever the occasion's mode; a Le Mans start still announces `to_start_positions` and cuts the track power;
- `set_drive(Countdown)` begins the controller's lights;
- its `TrackEvent::StartLights`, `LightsOut` (the start, on the controller clock) and `FalseStart` drive the countdown; a `FalseStart` without its lane (a Carrera Control Unit does not tell the car) calls the countdown off and begins it again at once (`count_down_again`: logged `false_start` without a lane, `countdown_aborted` and `countdown`, announced `false_start_restart`), without a penalty, while the controller begins its lights again;
- passes are then not judged as false starts by the service.

### In the browser

The snapshot's `start_lights` (`StartLightsDto`, `start_lights_dto` in the session: `LightsShown::dto` of what `lights_shown` says shows now, from the core's `lamps` for the light of the mode) says:

- `mode`: the start mode shown: of the countdown, of the start it led to while green and false starts show, and during a pause the one the run was started with (`paused_mode`: the occasion `race` or `qualifying`, else `resume`, else `f1`);
- `counting`: whether a countdown runs (also while dark), which race control's buttons, the chaos button, the replay and the connection alarm go by (`isCountingDown` in `ui/src/lib/startLights.ts`); `red > 0` does not say it;
- `step`: the countdown steps reached (0 while dark and when not counting), one tone each (`lightsTone`);
- `red`: the reds lit on the light of the mode (five-light start lights 0–5, the traffic light's one, the drag tree's one while a false start shows);
- `green`, for 3 s from the start;
- `yellow`: a pause;
- `ambers`: bit mask, the traffic light's yellow as bit 0, the drag tree's three as bits 0–2;
- `false_starts`: the track lanes whose false start shows red (see [False starts](#false-starts)).

It drives `ui/src/StartLightsPanel.svelte` in race control and the race views, which draws the light of the `mode` from `lampsShown` in `ui/src/lib/startLights.ts` (tested per mode):

| `mode` | Drawn | Lit |
|---|---|---|
| `f1` | five pods of two lamps | the first `red` pods red; all green, or all yellow in a pause |
| `traffic_light` | red, yellow and green from the top | red while `red`, yellow while `ambers` bit 0 (red and yellow at steps 2 and 3), green; the yellow in a pause |
| `drag_sportsman`, `drag_pro` | three ambers, green, red from the top | the ambers of `ambers` (one at a time or all three), green, red while `red` (a false start); all three ambers in a pause |
| `race_control` | one lamp | green, or yellow in a pause |
| `le_mans` | "Ready" while counting, then one lamp | green, or yellow in a pause |

- The yellow of a pause flashes (`pause` lamps), the countdown's yellows are steady.
- `lampsShown` is `null` when nothing is lit and nothing counts down, as for 3 s after a start called off with only `false_starts` left (on a drag tree its red still shows): then the page shows no panel at all, only the lanes' start marks.
- Its `aria-label` names what the light of the mode shows (`lightsLabel`), not only the reds.
- In every live race view it is big over the whole screen while counting down and green, small at the top while yellow (`lightsSize` in `ui/src/lib/startLights.ts`; smaller still on a phone, so it leaves the race clock free), each light as large as the screen's height allows.
- The block `start-lights` of a layout shows it in its field (size `fill`, as large as the field allows by the same measures), and, if set so, with the lamps of the start mode unlit while nothing is lit (`dark`, `darkLamps`); see [views.md](views.md#the-blocks-of-the-race).
- It shows unless the link says `start_lights=off` (preset field `start_lights`, `ViewSettings.startLights`, a checkbox on **Set up a display**).
  - That hides only the panel: tones, the lanes' start marks, the phone's buttons and the chaos button still follow the countdown.
- The race views mark the lanes in `false_starts` red with their start mark (`laneStart`, `LaneStartMark.svelte`; see [Lane start mark](ui.md#lane-start-mark)).
- Displays play tones from `lightsTone` in `ui/src/lib/startLights.ts` and `lightsBeep` in `tones.ts` (Web Audio, offline), switched with the `start_lights` entry in `say.ts`:
  - `step`: a short beep at every step of the countdown (each red, each step of a traffic light, the ambers), none for a dark wait;
  - `go`: a long high beep at the green after a countdown, and at the green of a start by race control, which has none;
  - `le_mans`: a loud horn (two square waves a third apart, 1.2 s) at the green of a Le Mans start, for drivers who stand away from the track;
  - nothing for the first snapshot a display gets, so one that joins while green shows stays silent.

### Lamps at the controller

A device's `start_lights` in the track profile (`StartLight::Outputs` in the store, at most 16 over all devices) wire lamps:

- `type`: five-light start light, traffic light or drag tree (see [Start lights](profiles.md#start-lights) for the lamps each may have);
- `red`: outputs of that device, a five-light start light's up to five in the order they come on, the last staying on until the start if fewer;
- `green`;
- `yellow`;
- `ambers`: a drag tree's, from the top;
- `yellow_blinks`, default true.

They become the connector's `StartLightOutputs` (`light_type`, `red`, `yellow`, `ambers`, `green`) in `WiringConfig.start_lights` of their device, several per device.

`Controller::set_lights` takes `Lights` (`slotpilot-cc`; a no-op by default), the core's `Lamps` lit right now for each type: `f1`, `traffic_light`, `drag_tree`. `Lights::of(light_type)` picks a type's, and `Lights::f1(red, green, yellow)` lights the first `red` reds of the five-light start lights with the other types dark.

`Lights` goes to every device at once; each start light shows the `Lamps` of its type, red output `n` lit by bit `n` of `red` and amber output `n` by bit `n` of `ambers` (`StartLightOutputs::switched`). The type logic stays in the core and the session; the connectors only switch.

`Session::lamps` gives what they show: from the same `LightsShown` as the snapshot (mode, phase, pause, false starts), the core's `lamps` once for each type, so:

- each type shows the running mode only if `LightType::shows` it (a five-light start light the five-light start, a traffic light the traffic light start, a drag tree both drag starts), else it stays dark;
- race control and a Le Mans start show their green on every type;
- green from the moment the lights go out, for 3 s, on every type that shows the mode;
- a pause lights every type, whatever the mode: the yellow of a five-light start light and a traffic light, all three ambers of a drag tree; flashing 500 ms on, 500 ms off on the race clock unless the first light (the main device's if it has one) is steady;
- a drag tree's red while false starts show in a drag mode (during the countdown, and up to 3 s after the start or after it was called off);
- a controller with start lights of its own shows its reds as five-light start lights (the snapshot's `mode` `f1`), the other types dark.

`App::switch_lights` sends it when it changes, after every publish and every 10 ms from a task in `main.rs`, so the start shows at once (the USB box shows output changes with a short delay).

The simulator keeps the last `lights()` for tests.

## Carrera Digital Control Unit

On a track whose main device is a Carrera Control Unit (`TrackProfile::on_control_unit`, `Session::on_control_unit`) the session follows what the Control Unit does to the cars itself; the connector is in [controllers.md](controllers.md#carrera-digital-control-unit).

### Start lights, pauses and false starts

- `start_mode` gives the five-light start for every start but practice's (races, heats, mini races, qualifying runs) and for every resume, practice's too, whatever the race profile says: they count down on the Control Unit's lights (`Sequence::Controller`, also before it is connected), shown as five-light start lights also without a race profile's start lights (`lights_shown`). Lights out is the Control Unit's 7, or 0 if 7 was missed. So start modes, resuming at once and the Le Mans start (`to_start_positions`, the power off) have no effect; the track power stays on during the countdown, as the Control Unit holds the cars.
- A pause is `Drive::Halted`, which presses its start key: every car stops (all reds). A resume counts down on it.
- A false start, which it cannot tie to a car, counts down again without a penalty (see [Controllers with start lights of their own](#controllers-with-start-lights-of-their-own)); the connection presses the key back to all reds and on to the countdown, as `Drive::Countdown` is still wanted.

### The start key

The start key halts every car (0 to 1), begins the countdown (1 to 2) or goes back to all reds during one, before the service hears of it (`TrackEvent::Key`). `App::start_key` (`app/events.rs`) follows it as the track profile's entry says (`key_action`, chaos without one):

| State | `chaos` | `start` |
|---|---|---|
| a countdown or a run under way | `TrackEvent::Chaos` of no lane through the session (journaled as chaos, `chaos_called`), which calls a countdown off | race control's `Pause`, given by the key (`given_by_button`, the device's name and no input in the log of commands) |
| paused | race control's `Resume` with its checks (`press_start`, as a start button's): the Control Unit counts down and the resume waits for its lights; refused, the cars stay halted, as the connection presses the key again while `Halted` is wanted | the same |
| setup, between heats or qualifying runs | nothing: the Control Unit halts and releases the cars by itself | race control's `Start` with a start button's checks, or `start_refused` |
| over | nothing | `start_refused` (`run_over`) |

### No power per lane

A Control Unit switches no single lane (no `lane_power`), so lanes off at the finish, those knocked out and the unused lane of a bracket keep driving (`has_lane_relay`), and a pursuit race starts everyone together (`pursuit_next` false, no `start_gaps`).

### Fuel on a Control Unit

`session/control_unit.rs` keeps what the Control Unit reports (`ControlUnitFuel`: the switch with the pit lane adapter from `TrackEvent::FuelMode`, each car's level from `Fuel`, who is in the pit lane from `PitLane`), in setup too.

- When a run begins (`execute` in setup, before `begin_entry`) it takes `ControlUnitRun { fuel, pit_lane }` from them (`control_unit_next`: `fuel` with the switch on ON or REAL, `pit_lane` with the adapter; off and none until the Control Unit said), journaled in `Begin` as `control_unit` (left out on other tracks) and restored by a replay. `control_unit_now` is the run's while one is under way, else the next run's.
- `fuel`: the run's rules have no fuel (`race_rules`, practice's, `plan_meeting`), the snapshot's `fuel` is true, its `fuel_reminders` empty, and each standing's `fuel` comes from the Control Unit's level (`control_unit_tank`, `with_control_unit_fuel`, not in qualifying): 0 to 15 as 0 to 100 % rounded up, `low` at the race profile's low level (else the default), `refuelling` while in the pit lane, `laps_left` from how far the level fell over the laps driven since it was last full or refilled (a level a lap until it fell). No `fuel_low` or `fuel_empty` announcements: the Control Unit's own displays tell.
- `pit_lane`: every lane that refuels does so in the pit lane (`refuel_place` is `sensor`, the core's lanes `RefuelPoint::Apart` through `track_settings`), so a `PitLane` event during a run is a `RefuelEnter` or `RefuelExit`, journaled as such: [pit stops](#pit-stops) are counted there, and tires are changed and stop-and-go penalties served there.
- Without `fuel` the race profile's fuel runs as on any track; without `pit_lane` cars refuel at start/finish or nowhere, as the profile says, which a Control Unit's passes (a pass and a leave at once) never allow, so the race profile's fuel is best left off without the adapter.
- A switch or adapter changed during a run changes nothing of it; `control_unit_switched` (the run's choice against what the Control Unit says now) is the status's `control_unit.changed`, which race control shows as a warning (`controlUnitNotices` in `ui/src/lib/controlUnit.ts`), with which fuel applies.

### Timer reset and mask

`Session::starts_begun` counts the starts begun (a countdown to a start, or a start at once), so the app resets the Control Unit's timer before the start key is pressed for each; `Session::lanes_in_run` gives the lanes of the run under way (a race's not left out, a heat's or qualifying run's driven, practice's with a driver or all), `None` in setup, between runs and after the end, for the Control Unit's mask (see [controllers.md](controllers.md#what-the-service-does-with-it)). The reset also fills the Control Unit's tanks unless its lights are on: a run's tanks are full when it began after the cars drove.

## Reaction times

A driver's reaction time is how long they take from the green to their first pass at start/finish or a timing point. It is timed after every start through a start mode (races, heats, qualifying with each of its single runs, mini races), never on a resume and never in practice, which has no start lights.

### Tracking

Core's `reaction.rs` (pure, no clock) tracks one start: `Reactions::new(rows)`, one row per lane or driver.

- `go(row, at)` gives a row its green, each row its own, so a [pursuit start](#pursuit-races) can give every lane its own green. A second green starts the row over.
- `pass(row, at)` records a pass. The first pass at or after the row's green sets its reaction (`at` minus the green) and returns it; passes before the green, of a row without a green and after the reaction give `None`.
- `reaction(row)` is the row's reaction once it has one.
- `best()` is the shortest reaction with every row on exactly that time, in ascending order (a tie names them all); `None` until a row has reacted.
- `complete(participants)` is true once every row taking part has its reaction (also for none); a row without a green has none.
- Rows outside the tracker are ignored.

### In the session

The server's `reaction_times.rs` (`ReactionTimes`) keeps the reactions of the run under way, by driver as sector times go (`lap_timing::Driver`: the heat of a race in heats with the track lane, the participant in qualifying, else the lane), and the tracker of the latest start (rows are track lanes).

- `Session::command_at` asks `start_mode` before it applies a `Start`: only if the occasion has a start mode does `begin_reactions` start a tracker at the time of the command, which is when the lights went out (a start by race control: at once).
- Every lane that `takes_part` gets that green with who drives there (`driving`): in a race the lanes not left out, in a heat its seats, in qualifying the lanes of the run. In a pursuit race a lane with a start gap takes part without a green; `ReactionTimes::go` gives it its own when it comes (see [Pursuit races](#the-pursuit-start-in-the-session)), and the best start waits for it.
- `reacted` feeds it every pass at start/finish that belongs to the run and every timing point not behind a later pass (`apply_event`). The pass that sets a driver's reaction keeps it with the race clock then (`Reaction{time, clock_ms}`) and logs a `reaction` event.
- A pause (race control, chaos, a lost connection) closes the start: who had their green and had not reacted gets no reaction, so a pass after a resume is never one. A pursuit lane still waiting for its own green reacts from it after the resume.
- A new run forgets them all (`new_run`), a heat thrown away its own (`drop_heat`).
- Nothing new is journaled: the start command is journaled at its green and the passes and timing points with their times, so a replay of the journal rebuilds the same reactions. After the replay the latest start counts as announced (`settle`), so a recovered run does not announce its best start late.

### Best start

`observe_run` calls `announce_best_start`, which announces `best_start` (`AnnouncementDto::BestStart{lane, reaction_ms}`) once per start, as soon as every driver taking part reacted or `BEST_START_AFTER` (10 s) after the last green (never while a pursuit lane still waits for its own), also if a pause closed the start before:

- `lane` is the driver's (in qualifying the lane whose driver it is), `reaction_ms` the reaction;
- of a tie, the driver on the first track lane;
- nothing if nobody reacted;
- in a qualifying one at a time each run is a start of its own, so each driver's start is announced;
- it is not in the event log (the `reaction` events are).

### Snapshot and results

- Each standing has `reaction_ms` (its driver's, of the heat shown in a race in heats, missing until they reacted), `best_reaction` (the shortest of the standings shown; all on exactly that time) and `reaction_at_ms`, the race clock of `elapsed_ms` when they reacted, only for the drivers of the latest start (the race views show the reaction for a few seconds from then; earlier runs of a qualifying one at a time have none). `with_reactions` adds them; a replay of a saved result shows none.
- Results: `reaction_s` per entry (`results.rs` takes it from `Measurements::reactions`); the overall result of a race in heats and practice have none.
- Event log: `reaction` (`lane` counting from 1 as other race events, in qualifying the lane whose driver it is; `time_s` the reaction) at the race clock of the pass.
- Statistics: the best and mean reaction of each driver, car and saved team (see [Statistics](results.md#facts-and-figures)).

### In the UI

- The race views show each driver's reaction for 5 s at the lane, the best highlighted, with the lane start mark (`laneStart`, see [Lane start mark](ui.md#lane-start-mark)).
- The `best_start` announcement is spoken and shown as other race events, without a tone.
- The results page has a **Reaction** column, printed too, where an entry has `reaction_s` (`hasReactions`, `formatReaction`, the best highlighted with `bestReaction`; `ui/src/lib/results.ts`).
- The `reaction` event is a race event: the analysis lists it (`RACE_EVENTS` in `ui/src/lib/analysis.ts`), the log page files it under the race group and the printed result lists it, labelled "Reaction time … (0.412)".

Without timing points and with a grid behind the line, the reaction is in effect lap 1.

## Track power and chaos buttons

The service switches the lanes' power with the state of the run, and chaos buttons at the track pause a run as race control would.

### Track power

The snapshot's `track_power` says whether the lanes get power:

| State | Power |
|---|---|
| setup and between runs | on, so cars can drive to the grid |
| a run runs | on |
| the start lights count down | on, unless the race profile's `start_lights.power` is false (default true); always off for a Le Mans start |
| a pause, after the end, while a recovery is offered | off |

`App::publish` switches it through `Controller::set_power` whenever it changes; connectors without relays ignore it.

Apart from it, `Controller::set_drive` gets what the cars should do, for controllers that stop all cars at once (feature `halts`, e.g. a digital system):

- `Drive`: `Free`, `Countdown` while the start lights count down, `Halted`;
- worked out by `wanted_drive` in `app/devices.rs`.

`track.power_relays` is true for either feature.

### Chaos buttons

A chaos button is an entry of the track profile's `buttons` with `action` `chaos` ([profiles.md](profiles.md#buttons)), with a lane or without. Pressed, it is the track event `TrackEvent::Chaos { lanes }`. `lanes` is a `Lanes` (`slotpilot-cc`), a small set: usually one lane, empty for a button that belongs to no lane, several for a button that lanes share.

While something runs or counts down, the session pauses it as race control would (journaled as that pause) and announces `chaos_called` with the lanes, if any.

**A button that lanes share** is one input listed for each of them ([Inputs with several purposes](controllers.md#inputs-with-several-purposes)). A press of it is one chaos:

- one pause, one `chaos_called`, one `chaos` event and one `Chaos` journal entry, so nothing that counts interruptions counts more than one;
- each of them has the first lane in `lane`, as for one lane, and all in `lanes`, which is left out for one lane or none: such files and messages look as they did in versions without shared buttons. In the saved result both count from 1;
- the chaos penalty goes to each lane somebody drives on ([Penalties](#penalties)). A lane without a driver in a race, and one nobody drives on in a qualifying one at a time, gets none;
- a lane the track profile lacks is left out (`Session::known_lanes`); with none left, the press is ignored.

The UI names them all:

- the announcement joins the names of the lanes' drivers (`announcementText` in `ui/src/lib/announcements.ts`: "Chaos: Anna and Ben"), a lane without a driver by its own name as elsewhere. A race view of only some lanes shows and says it with any of the lanes (`isForLanes` in `ui/src/lib/views/events.ts`);
- the log, the analysis and the printed result list the lanes by number ("chaos (lanes 1, 2)", `eventLabel` in `ui/src/lib/analysis.ts`);
- the snapshot's `track.shared_chaos` has the lanes of each such button (missing without one), so that its announcement is prepared ahead too (`ui/src/lib/prepare.ts`).

### Chaos switches

Each chaos entry of the track profile's `buttons` is a button or a switch (`TrackButton::kind`, `ButtonKind`, default `button`).

A switch is the track event `TrackEvent::ChaosSwitch { lanes, on }`, `lanes` as for a button:

- reported on and off;
- on connecting, reported for every switch already on (the Cockpit-XP tracker reports them at its first sample; the connector maps `ChaosButton::switch`).

What the session does:

- The session keeps the switches that are on (`chaos_switches`, by device, a device's cleared when it connects again, in the snapshot too: there a switch that lanes share has an entry for each of them).
- Switching one on pauses as a button does.
- While any is on, start and resume are refused (`chaos_switch_on`) and the track power is off.
- Switching one off is logged as `chaos_off`, once with all its lanes for one that lanes share. Switching the last one off, if a switch made the pause, makes a resume due (`Session::take_resume_due`); the session does not resume by itself, since it does not know the devices.
- `App::track_event` takes it and resumes through `App::resume_after_chaos_switches` with the checks of race control's `resume`: not while a firmware update runs or a needed device is missing or matching its clock (`devices_ready`). The resume is then as race control's (start lights included) and journaled as a command. Otherwise the race stays paused, the service logs why, and race control resumes once it can (its resume button says what holds it back).
- The replay never touches the switches.

### Start buttons

A start button at the track (an entry of the track profile's `buttons` with `action` `start`, always a button of no lane, [profiles.md](profiles.md#buttons)) is the track event `TrackEvent::StartButton { button }`, reported once it was held for the profile's hold time ([controllers.md](controllers.md#controller-connection)).

`App::track_event` takes it before the session (`App::start_button` in `app/events.rs`):

- It finds the profile's entry by the device and the button's place among that device's start buttons (`TrackProfile::start_buttons`; a press of the simulator without one in the profile counts as a button of the simulator, `input` `null`; another unknown one is only traced).
- `Session::button_press` says what it does (`ButtonPress`): in setup and between heats or qualifying runs (`BetweenRuns`) race control's `Start`, in a pause `Resume`; during a run and any countdown nothing (`Ignored`, only traced); refused (`Refused`) after the end (`run_over`: a button never restarts) and in setup while a run waits to be recovered (`recovery_offered`: a start would throw it away).
- Then the checks of race control's buttons: no firmware update (`update_running`), no data import (`import_running`), every needed device ready and synced (`devices_ready`, else `not_connected`), and the session's own (`no_entrants`, `drivers_without_lane`, `chaos_switch_on`, else `not_allowed`). The start or resume is race control's own (`Start` with the name of the next run, the start lights of the race profile), given through `Session::given_by_button`: no giver, as no login is needed, and the log of commands keeps the button (`LoggedCommand::button`: the device's name, the input).
- A refusal (`Session::button_refused`) queues the announcement `start_refused` with its reason (`StartRefusal`) outside the run's event log, which race control shows as a notice and the race views play with a warning tone (group `technical`), and logs the press with `refused` in the log of commands under the action it would have been.

Nothing new is journaled: a start by button is journaled as race control's, so a replay is unchanged.

### Ready buttons

A ready button at the track (an entry of the track profile's `buttons` with `action` `ready`, always a button of a lane, [profiles.md](profiles.md#buttons)) lets a lane's driver say they are ready to start. The connectors report a press as the track event `TrackEvent::Ready { lane }` ([controllers.md](controllers.md#controller-connection)); `Session::device_event` hands it to `Session::ready_pressed` (`session/ready.rs`).

- **When it is asked** (`ready_asked`): on a track with a ready button, while no start lights count down, in setup before a race (kind `Race`; never practice, qualifying or a mini race) and between the heats of a race in heats (`MeetingState::BetweenHeats`; a knock-out race in heats is a race in heats too). Never before a resume, after a pause, chaos or a crash, nor between qualifying runs.
- **Who is asked** (`ready_seats`): the track lanes with a driver at the next start that have a ready button. In setup who is on the lanes, in a race in heats the seats of the next heat (in setup, the first: `heat_lane_entries` of `current_heat`). A plain race without any driver asks every lane with a ready button, as all of them race; a lane without a ready button is never waited for.
- **A press** toggles the lane: ready, and pressed again not ready. Presses while nothing is asked of the lane are only traced. When the last lane asked becomes ready (by button or by race control) the announcement `all_ready` comes, outside the run's event log (group `start` of the sounds, with a bell).
- **What is kept** (`Session::ready`): per track lane, whom the lane had when it became ready (`ready::Seated`: driver, car, team and the team's drivers). A lane counts as ready only while it still has them, so another driver on it in the next heat makes it wait again without code of its own. A change of the setup that seats someone else on a lane (`Session::seats_changed`, from every change of the field, the start order, what runs next and the profiles) also drops what the lane had, so a lane given another driver and then the first one back waits until it is said to be ready again; the same assignment again, e.g. after a driver was renamed, keeps it. A start forgets all once it takes effect, when the run or heat begins (`Command::Start` in `execute`: at once for a start by race control without start lights, otherwise when the lights go out, `lights_go_out`), so everyone waits again before the next. While the start lights count down nothing is asked (`ready_asked`) but what is kept stays, so a countdown called off by a pause keeps who was ready. Another track forgets them too (`set_track`).
- **The rule** of the race profile, `start_when_ready` (default false, written only when true, in the editor's general tab): while some lane asked is not ready (`not_ready_lanes`), `Session::button_press` refuses a start by a start button or the Control Unit's start key with `start_refused`, reason `not_ready`, as any refusal of a start button (announcement, notice, log of commands). It never starts anything by itself once everyone is ready. A resume is never held back.
- **Race control** starts all the same: its `start` is refused with `not_ready` (`Session::check_ready`, `SessionError::NotReady`) unless it carries `anyway: true`, which the UI sends after asking "Not everyone is ready – start anyway?"; the log of commands keeps that start with the lanes not ready then (`LoggedCommand::not_ready`, counting from 1). Without the rule, `anyway` changes nothing.
- **By hand**: `set_ready` (`lane`, `ready`; race control) marks a lane asked ready or not ready, logged as `mark_ready` or `mark_waiting` with the lane and its driver or team; refused with `not_allowed` while the lane is not asked and `unknown_lane` beyond the track.
- **The snapshot** has `ready` while anything is asked: `lanes` (asked), `ready` (those ready) and `required` (the rule); missing otherwise.

Nothing of it is journaled: it is state before a start only, and the start itself is journaled as a command. After a crash everyone presses again; journals and replays of older versions are unchanged.

### Simulator

- The simulator presses a lane's ready button with `sim_ready` (`lane`; the bottom row of letters from **Z** in race control, by position).
- The simulator presses a start button with `sim_start_button` (**S** in race control; `button` counts the profile's start buttons on the simulator, a button of the simulator's own without one).
- The simulator presses a chaos button with `sim_chaos` (**Shift** + the lane's digit in race control, **Shift** + **0** for one without a lane; a switch in the track profile, the first chaos entry of that lane or of none (`TrackProfile::chaos_button`), toggles on and off). An input that lanes share is pressed for all of them (`TrackProfile::chaos_lanes`).
- It holds a car at its refuel point with `sim_refuel_enter` and `sim_refuel_exit` (**Alt** + the digit).

The snapshot's track lanes say where each refuels (`refuel`), so the cockpit and phone views tell where to refuel and do not ask to on a lane that does not.

## Lane off at the finish

A lane can be switched off shortly after its driver finishes while others still drive.

The race profile's optional `lane_off_at_finish` switches a lane off that long after its driver's finishing pass.

- It is `{delay_s}`, 0 to 60 s, default 2, 0 at once.
- In the code it is `RaceProfile::lane_off_at_finish`, `None` by default; in the editor's race tab.

It applies to:

- races;
- heats (by track lane, not seat);
- a qualifying with everyone at once or in groups;
- practice with a time limit.

Not to mini races, which have no race profile.

It is worked out, not kept:

- `Session::cut_at_finish` works it out from `finished_at` of `Race`, `Practice` and `Qualifying`, so a replay gives the same.
- It adds the lane to the snapshot's `power_cut` while the run runs or is paused (a countdown to resume leaves it off).
- `App::tick` switches it as time passes.
- Once the run is over every lane is as without it.

Limits:

- Only lanes with a relay (`Features::lane_power` and the lane's `power`, or the simulator).
- `Session::power_cut` turns each lane's wish into the relays' state by the rule for relays several lanes share (`TrackProfile::relay_power`): such a relay stays on while any of its lanes should have power, so a lane is in `power_cut` only once every lane of its relay is off. The same goes for knock-outs, the unused lane of a bracket and the lanes still waiting for their green in a pursuit race. Lanes share a relay where the track profile gives them the same output (see [Track profiles](profiles.md)).
- `track_power` and the event log's `power_on`/`power_off` stay about the whole track.
- A finished driver never becomes unfinished (corrections and penalties leave them finished).

## The metre lap

A time race either has every driver finish the lap under way when the time is up (the finish rule decides how), or ends right then with the power off, and race control enters each lane's metre lap: how far its car got on the last lap, in marks along the track.

### Rules

The race profile's `time_end` (`TimeEnd` in core: `FinishLap`, the default and what a file without it means, or `MetreLap`) chooses it. `RaceRules::ends_with_metre_lap` holds only for a time race that is no knock-out race; practice, qualifying and their inner races always finish the lap. With the metre lap the finish rule has no effect: nobody finishes by a pass (`Race::reached_goal`).

### In the race

- `Race::advance` notices the time running out (`time_up_by`): once the race clock passed the length, the race is sealed where it reached it (`ended_at`, so the race clock stands at the length; tanks, tires and stop-and-gos close as at any end). A pass at exactly the length still counts; one after it only while the cars roll out (below), else it is rejected as `Over`. With the race clock stopped in a pause the time cannot run out then; with it running it can, and the pause ends there.
- What happened before the end may be reported after it: the race clock runs ahead of a second device and of devices whose clock follows the service's, by milliseconds, or by seconds after a connection interrupted for a while. Until race control enters the metre laps or ends the race it still counts as if reported at once (`Race::at_its_time`): `Race::run_out` keeps how the race stood before its end (`BeforeEnd`: lanes with tanks and tires, pauses, penalties, weather); a pass, a leave or a refuel point entry or exit at or before the end goes into that race, which then ends again where it did. So the laps, fuel, tires, their penalties and a stop-and-go served come out the same, and what race control did meanwhile (penalties, corrections) stays. If the time ran out in a pause, a late pass is rejected as `Paused`, as before the end.
- Without power the cars roll on: a pass up to `ROLL_OUT` (3 s, a constant) after the time ran out counts too, at most one of each lane, while the race waits for its metre laps (`Race::record_rolling_out`). So a car that stops just past the line has the lap, and its metre lap begins at the line.
  - `Race` keeps these passes in time order (`rolled_out`) and counts them anew each time the end is worked out (`count_rolled_out`), so the race stands the same in whatever order they and late reports come in.
  - The lap is off pace (`TimedLap::off_pace`, `RacePass::LapOffPace`): it counts, but its time says nothing about the driving. See [Laps off pace](#laps-off-pace).
  - It uses no fuel, wears no tires and costs no penalty for either (also not on an empty tank): there is no power to drive with. A stop-and-go due was replaced when the time ran out.
  - Nothing rolls out of a time that ran out in a pause, and a disqualified driver completes no lap.
- The race then waits in `RaceState::TimeUp`: no pause, resume or weather; penalties and corrections still apply, and a disqualification ends nothing.
- `Race::enter_metre_laps` takes the marks in lane order (missing ones 0) and the race is over. `Race::end` ends it without them, also before its time is up; `Race::end_with_metre_laps` then gives every lane of `Race::open_metre_laps` (those that race and have none) theirs, a missing one 0. Ended before its time is up, the race has a finish to miss as ever (`ended_by_metre_lap` is false), and no car rolls out.
- `Race::pause`, `resume`, `end`, `end_with_metre_laps`, `call_weather` and `penalize` advance first only when the time ran out by then (`advance_if_time_up`), so a replay that reaches them before anything after the time ran out ends the time the same way; `enter_metre_laps` always does. Otherwise they judge the race as it stood, as before: a command just after the last knock-out of a knock-out race fell due, before a tick worked it out, is still taken, and applying it works out the knock-out, which ends the race.

### Laps off pace

A lap off pace counts as any other but is no measure of the driver: one completed rolling out, or one begun in the heat before ([Over the heats](#over-the-heats)). Corrections keep the mark: both halves of a split lap have it, and a lap that takes in a removed one has it if either had.

- `Standing::best_lap` and `last_lap` leave it out, and so do driving style's reference, the spread of a consistency race (`Race::laps_at_pace`) and `HeatResult`.
- `Race::laps_off_pace` and `HeatResult::laps_off_pace` name such laps by their number; `Race::laps` and `raw_laps` have them with their times.
- `Announcer` does not announce it with its time, and never as a best lap. It may take the lead.
- A lap begun in the heat before uses fuel and tires as any lap, by their normal amount whatever the driving style: nothing was used for it before.
- In the session it is a `PassStatus::Lap` in the event log, but it gives no sector time, no lap timed whole, no reaction time and no usual lap of the lane, and a car that stands on the line then makes no pit stop. `with_laps` leaves it out of the best lap's number and the best lap before the last; `recent_laps_ms` and `timed_laps` have it.
- That of a lap completed rolling out is past the length on the race clock (`Race::lap_clocks`, `total_time`), as the last laps of a race finishing the lap are; the race clock itself stands at the length, also in the event log.
- Snapshots, results and the lap log name it, so that whoever works something out from lap times can leave it out: `StandingDto::laps_off_pace`, `ResultEntry::laps_off_pace` (of `lap_times_s`, worked out anew by a correction) and `ResultTimedLap::off_pace` (as timed), all missing without any and in results saved before, and the column `off_pace` of the lap log (`LAPS_OFF_PACE`).
- `ResultEntry::laps_at_pace` leaves it out of best laps, records, ghost laps and statistics; `consistency.rs` takes it for a disturbed lap, and the spread of a consistency race treats it as the race does. In the lap log it counts as a lap but not for the usual lap or too short ones. A replay leaves it out as the run did.
- In the UI the chart of lap times has a gap there (`timesAtPace`, `pathOf` in `lapTimeChart.ts`); the lists of laps show it with `*` (`OffPaceMark.svelte`) and say why, the race views' latest laps dim and in italics (`recentLaps`, the mark `off-pace`).

### Ranking

On the same laps the longer metre lap comes first (`Standing::metre_lap`, `None` until entered and on a lane left out), then who completed their last lap first (a lap completed rolling out at the time it was), in a race by distance and a consistency race alike.

Saved results keep it per entry (`ResultEntry::metre_lap`, in the overall result of a race in heats that of the driver's last heat; optional, so results saved before read without it), and placing them again after a penalty or correction (`RaceResult::classify`) puts the longer metre lap first on the same laps, before the laps added by hand and `time_s`.

### Over the heats

In a race in heats each driver drives one distance over their heats. A car stays where it stopped, or is put at the same mark on its next lane, and starts there in its driver's next heat; only after a driver's last heat does race control enter their metre lap. All laps and that metre lap are the distance.

**Which heats are one distance** (`Meeting::same_distance`):

- the heats, by the plan;
- the final, which begins anew at the line, over all its heats if it changes lanes;
- in a tournament bracket each duel, over its two runs: their laps together decide it, so the metre lap after the second run does on the same laps. The next round begins at the line.

A team is one entrant like a driver. A final as a knock-out race finishes the lap: it has no metre lap, though its heats do.

**The start of a heat.** `Meeting::start_heat` has a car start within a lap (`Race::start_within_lap`) if it stood within one at the end of its driver's last heat of the distance (`Race::within_lap`: it started past the line or crossed it). This is worked out from the heats driven, so a driver sitting out keeps their place and a discarded heat leaves no trace.

- The first pass then completes the lap begun before, whatever the grid (`first_pass`), however soon it comes (the minimum lap time holds from the second pass on), and as a lap [off pace](#laps-off-pace). A pause that drops the running lap keeps it to be completed.
- A car that never crossed the line starts from the grid again.
- The driver has no reaction time in that heat (`begin_reactions`): how far it is to the line says nothing about them. With nobody else there is no best start.

**Who owes a metre lap** (`Meeting::owes_metre_lap`): whoever drives their last heat of the distance, by the plan as it is now. So a heat planned later turns the metre lap entered before it into a mere position, and it counts no more.

- `MeetingState::TimeUp` waits for those. A heat in which nobody owes one is over by itself once the cars have rolled out, `ROLL_OUT` after its time (`Race::owe_metre_laps`, `Race::rolled_out_by`), at the first tick, pass or command after that. What a second device reports later still is lost for it.
- `Meeting::enter_metre_laps` takes marks by track lane, each optional. Those owed count, missing ones 0 (`HeatResult::metre_lap`); the others are positions.

**A heat ended early.** `Meeting::end_heat` ends the time of the heat's race where it stands (`Race::end_time`, which runs the same `run_out` as the time itself) if one of its drivers owes a metre lap: `MeetingState::TimeUp`, with the roll-out, late reports and positions as after its time. In a pause no car rolls out. While it waits, only the entry ends the heat (`MetreLapsOwed`), so a second click skips nothing. Nobody owes one: it is over at once, without a roll-out. `RULES_VERSION` became 12 with it; a heat of an older journal is over at once (`Meeting::end_heats_without_metre_laps`).

**Positions** say where a car stopped, in marks, and never count.

- They are optional and come with the metre laps or later, until the race is over (`Meeting::note_positions`); a metre lap is one too.
- `Meeting::position` is that noted for a heat, `Meeting::start_position` where a car starts a heat: only if it was noted for its driver's last heat of the distance, else it stands elsewhere by now.

**An early end.** `Meeting::end` gives nobody a metre lap. `Meeting::open_metre_laps` names who has none for the distance they drove, with the last position noted (`outdated` if they have driven since), and `Meeting::end_with_metre_laps` ends the race with theirs, a missing one 0. In a bracket these are only the drivers of duels in their second run, as no other duel can be decided.

The overall standings place by laps, then that metre lap (`MeetingStanding::metre_laps`, `None` until entered, or if disqualified in that heat), then the existing tie-breaks; a duel by the metre lap after its second run (`DuelEntrant::metre_laps`).

### Announcements

`Announcer` announces the time up as in any time race, also when race control ended the heat's time early, but no final laps, and no lead change when the metre laps are entered, also at an early end: the race over names the winner. A lap reported late is announced as any other, with the lead it takes.

### In the session

- The snapshot's state is `RaceStatus::MetreLaps` meanwhile. The track power is off in it (`snapshot_of` gives it only in setup, between runs and running), so `check_power` logs `power_off` when the tick notices the time up, and between heats the power comes back with the next state. In a heat in which nobody owes a metre lap it lasts for the roll-out only; the service keeps ticking for that long (`Session::rolling_out`, part of `App::is_live`).
- Race control enters them with the command `enter_metre_laps` (`Session::enter_metre_laps`, by track lane, `null` or left out where nothing is given, more than the track's lanes refused as `invalid`, a mark not below the track profile's `marks_per_lap`, where it has one, as `mark_too_large`; logged in the log of commands as `enter_metre_laps`). It is journaled as `JournalEntry::MetreLaps` and replayed as entered, without checking the marks again, so a crash after it gives the same result; a heat ended this way is announced as any other (`announce_end_of`). In a heat, the marks of lanes that owe none are positions.
- Positions are noted and corrected between the heats with `note_positions` (`Session::note_positions`, by heat and track lane, `null` takes one back; the marks are checked the same way). It is journaled as `JournalEntry::Positions`. The service takes corrections until the race is over, also of a driver who has driven on since: they count for nothing, and only the prefilled metre laps of an early end still use them. They are in no saved result.
- `end` with `metre_laps` ends a race with the metre laps still open (`Session::end_with_metre_laps`), by driver in a race in heats, else by track lane, as a lane may have no driver; it is journaled as `JournalEntry::EndWithMetreLaps` in place of the command. A driver who sat out the last heats gets theirs in a heat saved before, so that heat is saved again with every heat after it, whose standings count it too (`ending_with`, `save_again`). In any other run it is refused.
- The snapshot's heat plan says for each seat what is entered after the heat (`metre_lap`: `owed` or `position`), the position noted, and whether the car starts within a lap and where (`starts_within_lap`, `start_position`). The meeting's `open_metre_laps` are those an early end would leave without one (`Meeting::open_metre_laps`), in a race of one run the snapshot's `open_metre_lap_lanes`. All of it is missing in any other race.
- A heat that ends by itself does so in `observe_run` (`command_at` looks first, so a start after it is that of the next heat). It is journaled as `JournalEntry::HeatRolledOut`: a replay without it would count what was reported too late.
- Pause, resume, chaos and a start button do nothing then, a driver change is refused, and sector and speed trap passes are ignored like passes between heats. Those from before the end that are reported late count (`Heat::counts_at`, `Heat::time_ran_out`), also as the begin of a pit stop; a stop-and-go logged as replaced at the end is logged as served instead (`RunLog::drop_replaced`).
- The tick that ends the time is not journaled, so a replay may take a late pass while the race still runs; as both ways come out the same, `RULES_VERSION` stayed. With the laps completed rolling out it became 9: a race or heat of an older journal stops dead at its time (`Race::stop_dead_at_its_time`, `Meeting::stop_dead_at_its_time`). With one distance over the heats it became 10: a race in heats of an older journal begins every heat at the line, asks for metre laps after each and adds them up (`Meeting::add_up_metre_laps`). `end` without `metre_laps` ends the race without them, `discard_heat` drops the heat, `discard` and `restart` as ever.
- The standings carry `metre_lap` per lane once entered (`StandingDto`), the overall standings of a race in heats `metre_laps`, the podium `metre_lap` per entry, and results build `ResultEntry::metre_lap` from them; a heat's standings and result place on the same laps by them.
- The snapshot's `track` has the track profile's `marks_per_lap`. A result with metre laps keeps it (`RaceResult::marks_per_lap`), so it looks the same after the track profile changes; a replay shows the result's, not the track profile's.

- Results say that a race or heat ended by its time running out for the metre lap (`RaceResult::metre_lap_end`, `Race::ended_by_metre_lap`), also where nobody owed one or it was ended without them: nobody crossed a finish there. Results saved before only have the metre laps to tell it by (`RaceResult::ended_by_metre_lap`).

### In the UI

- The race profile editor offers **At time end** for a time race that knocks nobody out (`timeEnd`, `endsWithMetreLap` in `ui/src/lib/profiles/race.ts`) and hides the finish with the metre lap.
- In `metre_laps`, the race page shows `MetreLapPanel.svelte` to race control: a field per lane with a driver, those who owe a metre lap first, and below them, marked as optional, those who only note where their car stands (`metreLapFields` by the seats' `metre_lap`, `ui/src/lib/markEntry.ts`). In a heat in which nobody owes one it stays away: the heat is over by itself after the roll-out. Race control's buttons offer only ending, discarding (the heat) and restarting (`commandsFor`).
- A race view asks race control for them in a dialog that opens by itself ([ui.md](ui.md), "The metre laps").
- The fields are `MarksForm.svelte`, which knows nothing of the page around it (fields in, marks out by `onconfirm`), so it fits a panel and a dialog: whole numbers from 0, below the track's marks per lap where the track profile has them and else without a bound (`metreLapMarks`, what is wrong with a field `metreLapProblem`, `ui/src/lib/metreLaps.ts`). What was typed is kept by the field's key while snapshots come. Enter goes on to the next field and confirms only from the last, as most of it cannot be changed afterwards.
- Between the heats `PositionsPanel.svelte` notes and corrects the positions (`positionFields`: each driver's last heat driven, if they go on from there; `positionMessages`: one `note_positions` per heat with a change). It offers a position until the driver's next heat begins, though the service would take it longer. The race views have the same form (`PositionsForm.svelte`) in a dialog ([ui.md](ui.md), "Beside the commands").
- The heat plan and the heat screen say where a car starts (`startText`: "Starts at 47", or "Starts where the car stands" without a note), at the driver's next heat only (`goes_on` in `session/snapshot.rs`).
- Ending a race with `open_metre_laps` or `open_metre_lap_lanes` asks for them (`askMetreLaps`, `EndRaceDialog.svelte`) in place of the question, wherever `giveCommand` is used, and sends `end` with `metre_laps`. Once the time of a race of one run is up their fields are open already: then it asks whether to end without them (`commandQuestion`).
- Wherever laps are shown as a number (the race views' standings and lane cards, the finish and heat screens, race control's tables, results and their printout, certificates), the metre lap follows them once entered: "123,047", with a comma in every language. The component `LapsCount.svelte` shows it, with the words "123 laps and 47 marks" for screen readers (`spokenMetreLap`); where only text goes (certificates, the podium, measuring widths), `lapsWithMetreLap` writes it.
  - It is no decimal number: laps and marks are only put together as text, never calculated with as one.
  - The marks are filled up with zeros to the same number of digits all over a run or a result (`runMetreLapDigits`, `resultMetreLapDigits`): those of the largest mark of the track (`marks_per_lap` less one), more if a mark shown needs them (`metreLapDigits`). Without `marks_per_lap` they stay as entered: "123,47", "123,5". Columns get the room of the longest (`metreLapWidth`).
  - A lap target stands behind both: "123,047 / 200". Large laps have smaller marks (`--metre-lap-size`).
  - No announcement speaks a metre lap.
- The podium writes the winner's laps with the metre lap and the others' gap followed by theirs (`entryResult`, `winner.gap_metre_lap`: "+2 laps · 121,012"); its gap on the same laps counts the marks (`gap.marks`) before the time. Dials and digit boards (Sport, Chrono, Vintage) show the laps alone.

## Penalties

Race control gives penalties (time, laps, stop-and-go, disqualification) and takes them back during and after a run, also in saved results.

### Kinds and the book

`slotpilot-core/src/penalty.rs` keeps a run's `PenaltyBook` (`Penalty`: `Time`, `Laps`, `StopAndGo`, `Disqualified`).

- Ids count from 0 per run, per heat in a race in heats, over all runs of a qualifying.
- A revoked penalty keeps its id.
- One `Laps` takes off at most `MAX_PENALTY_LAPS` (10000): the session refuses more as `invalid`, the API of saved results as `bad_request`. Laps taken off add up saturating, in the book and in saved results.

`Race`, `Qualifying` and `Meeting` take `penalize` and `revoke_penalty`:

- `Qualifying`: laps strike the best laps; no time or stop-and-go.
- `Meeting`: each driven heat keeps its race, so a penalty after the heat changes its result and the totals but never re-seeds the final.

### Stop-and-go

A stop-and-go is `Pending` for `within_laps` laps and served by standing `stand` at the penalty point.

- The penalty point is the lane's refuel point if apart from start/finish, else start/finish.
- Every new arrival starts the stand again; refuelling goes on meanwhile.
- A lap too many, the finish or the end replaces it by `replacement` time.

### Effects

- In a lap race the goal must be reached with net laps.
- A disqualified driver's passes are refused (`PassStatus::Disqualified`) and the lane counts as done.

### Settings

The race profile's `penalties` section (`stop_and_go`, `catalog`, `false_start`, `chaos`; left out while all default) is `PenaltySettings` in the store.

A penalty's name, in the catalog or given (the reason), has at most `MAX_PENALTY_NAME_CHARS` (60, in `slotpilot-core`, in the limits file as `penalty_name_chars`) characters. Profile files are read with longer names, as files from before the limit had no such rule; only new input is held to it:

- the profile API refuses a longer catalog name with `invalid_profile` when it creates, changes or imports a race profile (`PenaltySettings::check_new_names`, through `Kind::check_new` in `profile_api.rs`), unless the profile it replaces had that name already;
- `give_penalty` (the session) and `POST /api/results/{id}/penalties` refuse a longer name (`invalid`, `bad_request`) unless the catalog of the race profile has it: the chosen one, or, for a saved result, its race profile as it is now (`ResultState::race_catalog`).

### In the session

The session takes `give_penalty`/`revoke_penalty` over the WebSocket:

- from race control;
- the standings row is the lane, in qualifying the participant;
- in heats the heat on show unless `heat` is given.

It:

- journals them (`Penalty`, `PenaltyRevoked`) for the replay;
- logs them with the penalty's id (`penalty`, `penalty_revoked`, `stop_and_go_served`, `stop_and_go_replaced`);
- announces `penalty` and `stop_and_go_served`;
- asks to save a result again (`save_or_replace_result` replaces the run's earlier one of the same kind and heat).

A false start's penalty waits until lights out; a lane's chaos button gives one at once (one that lanes share to each of them, `Session::penalize_chaos`), but during the countdown before a start (also between heats) it waits for that start as well (`pending_penalties`). What waits goes with the run when it is thrown away, restarted or over, and so with a run left by `back_to_setup` (cleared in `execute`): the next start begins another run, whose first heat may seat someone else on that lane. Only a start from setup that was called off keeps them for the next try, and changing the choices in setup forgets them.

Between heats or runs the journal keeps what waits (`JournalEntry::PenaltyWaits`, by lane: who drives there next is fixed once the heat before is over), so it hits the same driver after a crash. In a replay the start drops it again, as the penalties given there follow as entries of their own. Older journals have no such entry; there a crash drops it, as before.

### Snapshot

The snapshot carries:

- each standing's `laps_deducted`, `disqualified` and `stop_and_go` (laps left, how long it stands);
- the run's `penalties`.

The status carries the profile's `penalty_rules`.

### Saved results

Saved results keep `penalties` (`result_penalties.rs` in the store) and take more through `POST /api/results/{id}/penalties` and `DELETE …/penalties/{penalty}` (race control):

- refused with `run_under_way` for the run the session still holds;
- a stop-and-go there is replaced at once;
- the overall result of a race in heats takes only disqualification;
- one in a heat changes the overall result too ([The overall result follows its heats](results.md#the-overall-result-follows-its-heats)).

How heats add up and place the drivers is in `figures.rs` alone (`Figures::of`, `place`, `place_in_duel`): `Meeting` uses it while racing, the store for saved results.

### UI

- `ui/src/lib/penalties.ts`, for race control, the results page and the race profile editor.
- Race control gives a penalty at the driver's row of the standings ([The race page during a run](ui.md#the-race-page-during-a-run)).
- Race control and the results page share the form (`PenaltyForm.svelte`): in race control for one driver (`single`), on the results page with a choice of the driver, of the run if a driver has several (`runsOf`), and the catalog of the result's race profile as it is now, the form off until it is loaded, as the stop-and-go's replacement comes from it.
- What was given stands in race control's list with the corrections (`RaceEntries.svelte`), on the results page in `RevocableList.svelte`.

## Lap corrections

Race control corrects laps in races, heats and qualifying, during and after a run, also in saved results: split a long lap in two after a missed pass, strike a lap, change a lap time, add or take off laps.

### Kinds and the book

`slotpilot-core/src/correction.rs` keeps a run's `CorrectionBook` (`Correction`: `SplitLap`, `RemoveLap`, `SetLapTime`, `AdjustLaps`). Ids count from 0 per run, per heat in a race in heats, over all runs of a qualifying.

Corrections are an overlay on the laps as timed (`TimedLap`: time and end), applied in order. A lap number means the lap as the corrected laps stood when the correction was made.

### What each does

- Splitting halves the lap on whole milliseconds.
- Striking a lap puts its time into the next; striking the last makes the lap under way count from the pass before.
- Setting a lap time moves its pass, and the next lap gets the difference (only the last lap changes the total).
- `AdjustLaps` adds or takes off laps without times, at most `MAX_LAP_ADJUSTMENT` (10000) at once.
  - The session refuses more as `invalid` before the core's check, which refuses it as `InvalidLaps`, as for saved results.
  - Counts add up saturating.
- On the same laps, a lane with laps added by hand (`Race::laps_added`: more added than taken off) is placed after the lanes that drove all of theirs, also when it completed laps of its own, as the laps added have no time (`Race::crossed_key`).
  - Among such lanes the earlier last pass comes first, a lane with no lap completed last.
  - So it never leads by them, also not for the finish after the leader.
  - `Race::rank_added_laps_by_last_pass` keeps the earlier rule for a run begun before rules version 5: laps added counted as completed at the lane's last pass.

Only the latest correction of a lane still in force can be taken back (`NotLatest`). Fuel and stop-and-go go by the laps driven, not the corrected ones.

### Finishing by a correction

- A correction that reaches the goal finishes the lane at its last pass, its tank taking fuel until the correction. With laps added by hand it is placed as above, not by that pass.
- If it was the last lane, the race ends when the correction is made, never before anything recorded (a lap, a finish, a pause), so the race clock and a pause under way run until then.
- A finished lane stays finished.
- With the finish after the leader, a correction finishes a lane by the same rule as a pass (`Race::finishes`): only if its last pass came at or after the leader's finish, or brings it ahead at its goal. So correcting a lap of a driver still racing never ends their race early.

### Where they apply

`Race`, `Qualifying` and `Meeting` take `correct` and `revoke_correction`; practice has none.

- `Qualifying`: laps, best lap and, over a number of laps, the finish as in a race.
  - The run's inner `Race` never finishes a driver by laps; the qualifying does by the laps as corrected.
  - So a lap struck must be driven again and a lap split off counts.
- `Meeting`: a heat's `HeatResult` follows them in `Meeting::sync` (laps, lap times, last and best lap), so the overall standings and the saved heat result do too.

### In the session

The session takes `correct`/`revoke_correction` over the WebSocket (race control; the standings row as for penalties). It:

- journals them (`Correction`, `CorrectionRevoked`);
- logs them with the correction's id (`correction`, `correction_revoked`);
- saves the result again.

The snapshot carries `corrections`.

### Saved results

Saved results keep `corrections` (`result_corrections.rs` in the store) and each entry its laps as timed (`timed_laps`, race clock at each lap's end; in qualifying from the first pass).

- So `POST /api/results/{id}/corrections` and `DELETE …/corrections/{correction}` apply the corrections in force again.
- Results without `timed_laps` get them from their lap times and total.

### UI

- `ui/src/lib/corrections.ts`.
- `CorrectionForm.svelte` in race control, for one driver (`single`), and on the results page (laps to add or take off bounded as the service bounds them, `MAX_LAP_ADJUSTMENT`, marked at the field beyond).
- What was corrected stands in race control's list with the penalties (`RaceEntries.svelte`), on the results page in `RevocableList.svelte`.
