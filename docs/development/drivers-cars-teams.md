# Drivers, cars and teams

How drivers, cars and teams are stored and put on lanes, and how guests sign themselves up by QR code.

## Overview

Its code is spread over the store, the server, the session and the UI:

- **Store:** drivers, cars, teams and guest sign-ups live in the database of the store (`drivers.rs`, `cars.rs`, `teams.rs`, `signups.rs`). Who drives next is part of the setup choices ([The field](#the-field)). Photos, car images and winner melodies are files in the data directory beside it.
- **Server:** `roster.rs` builds each lane's driver, car and team for the snapshot, and `roster_api.rs` and `signup_api.rs` are the HTTP API for them.
- **Session:** in setup, race control assigns drivers, cars and teams to lanes over the WebSocket. During a run the session keeps the driver changes of team lanes in `crews.rs`, and results keep who drove each lap.
- **UI:** a page each for drivers, cars, teams and sign-ups, and the guests' own sign-up page.

Sections:

- [Drivers, cars and the field](#drivers-cars-and-the-field): names, photos and car images, track logos, the server side, winner melodies, car scale, the car form, the field, pages with export and import.
- [Teams](#teams): storage, API and UI, driver changes by hand, who drove which lap, the change plan, procedure and rules, teams in a race in heats.
- [Guest sign-up by QR code](#guest-sign-up-by-qr-code): storage, checks, photos, deciding, the API and the UI.

## Drivers, cars and the field

Drivers, cars and teams have a UUID beside their id, by which other installations know them: [UUIDs, changes and deletions](users-and-api.md#uuids-changes-and-deletions). A photo or melody is part of them, so saving or removing one calls `mark_changed`.

Drivers and cars are in the same database (`drivers.rs`, `cars.rs`).

### Driver names

A driver has a first name and an optional last name (`DriverName` in the store). The API takes `first_name` and `last_name` and gives `name`, both on one line, with them, for lists, race control, results (which keep only `name`), certificates and logs.

A name on one line is split by one rule, `DriverName::split` (the last of several words is the last name), where only such a name is known, as in results and series, which keep only `name`.

### Guests

`drivers.guest` marks a driver entered by name in setup or made of a sign-up (`Decision::Accept`; merging leaves the mark). Existing drivers became regular with the migration (`GUESTS`, schema version 14). A guest is a driver in every other respect.

- **Writing:** `DriverInput.guest` is optional. Missing, a new driver is regular and a changed one stays what they are, so a program that knows nothing of guests cannot unmark one. The drivers file (version 4) works the same way.
- **Reading:** only race control: `Driver.guest` of `GET /api/drivers`, the drivers file and its CSV. `DriverRef`, so the snapshot, views and results, does not have it; `EntrantRow.svelte` looks it up in the drivers loaded.
- **`GET /api/drivers/last-driven`** answers the start of the last saved run of each driver, alone or in a team (`last_driven` in the store's `statistics.rs`), from the run facts the statistics keep. It is apart from the list so that the lists to pick from stay cheap; the drivers page reads it only for the guests.
- **Typing a name** (`ui/src/lib/guests.ts`): the pick box ends its list with an entry that makes a guest (see [Pick box](controllers.md#pick-box)). `RosterChoice` (`ui/src/lib/rosterChoice.svelte.ts`), which loads the drivers, teams and cars for setup, for a practice under way and for the forms of series and race days, does it for lanes, teams on a lane and the line that adds to the field (`enter`): it reads the drivers anew, asks with `NamesakeDialog.svelte` if one has the name, else creates the driver, puts them into the lists and answers the id, which is then assigned like any other. If creating fails, nothing is assigned. Names are entered one after the other, so one typed twice is found the second time.
- **Other browsers** hear of new drivers by `roster_revision` in the status (`App::roster_changed`); setup loads the drivers, teams and cars again when it changes.

### Birth dates and drivers of the same name

A driver has an optional birth date (`BirthDate` in `birth_date.rs`, the column `drivers.birth_date` as ISO text): a real date, from `MIN_BIRTH_YEAR` (1900) to today, else `invalid_birth_date`. A change without `birth_date` keeps it, `null` removes it (`DriverInput::birth_date` holds whether it was given), so the UI always sends it. Its only use is to tell drivers of the same name apart. "Same name" is `same_name` of `roster_file.rs`: the full name, ignoring case and extra spaces.

**Who sees what.** The full date is for race control: `GET /api/drivers` (`Driver.birth_date`), the drivers file, its CSV and the import's preview. Anything public has at most the year, as `birth_year`, and only where the run needs it. `BirthDate`'s `Debug` prints the year only, so no log gets the date.

**The service decides**, not a view:

- `show_needed_years` (`namesakes.rs` in the store) takes everyone of one run (or table) and gives those who share their name with another driver there their year, if they have one, and takes it from everybody else.
- `DriverRef` carries the year as known in `known_year`, which is never serialised, and the year to show in `birth_year`. `Roster::entrants` fills it for the field over all entries and the members of their teams; `Session::name_lanes` over the drivers on the lanes the track has.
- A result takes `birth_year` over with the driver (`ResultDriver::from`), so it keeps the year as at the run; the journal does too, so a recovered run shows it again. The winner screen and a replay take the driver from the drivers list as it is now, but the year from the result (`podium::known_driver`).
- The tables over several results (series, evenings, statistics) take the year a result gave and show it only among the drivers of that table.

A new place that sends a driver to everyone uses `DriverRef` or `ResultDriver`, never `Driver`. `what_is_public_has_at_most_the_years_of_namesakes` checks the snapshot, the messages and the result files.

**In the UI**, `ui/src/lib/driverNames.ts` writes the names: `shownName` and `shownTeam` for what the service gives, and `withPickNames` for the lists race control picks from (the year or the short name, then both, then the full date, at last the id). Announcements use `spokenDriver`, which knows no year.

**Nobody is guessed.** A place that finds a driver by name asks when several fit: the import of drivers (`match_drivers`, below), that of a result into a series (`match_local` in `series_api.rs`, `ambiguous_driver`) and merging a sign-up.

### Photos and car images

Driver photos are files in `<data dir>/photos/` and car images in `<data dir>/photos/cars/` (`photos.rs`: `Photos`, `CarPhotos` from `Photos::cars`, so backups hold both), up to 25 MiB as uploaded.

`photo_image.rs` (pure Rust `image` crate) stores raster images upright, without EXIF data and scaled to at most 1024 px. It decodes one at a time.

It refuses as unreadable (`unsupported_photo`), before its pixels are decoded, a picture over `MAX_DECODED_EDGE` 12000 px an edge or `MAX_DECODED_BYTES` 192 MiB decoded, since guests upload without a login.

SVG images are stored as SVG made safe by `svg.rs`: parsed with `roxmltree` and written again with an allow-list of drawing elements and attributes.

- No scripts, `on…` attributes, `foreignObject`, animations or other namespaces.
- Links only to `#id` or, on `<image>`, embedded JPEG, PNG or WebP.
- No style that imports or loads anything.
- A document type with declarations of its own is refused (`invalid_svg`).

Photos are served with `nosniff`, SVG ones also with a strict `Content-Security-Policy` (`SVG_POLICY` in `roster_api.rs`). Photo addresses (a driver's and a car's `photo`) carry `?v=<mtime>` so browsers reload a new photo.

In the browser, `ui/src/lib/photo.ts` prepares an image before sending it:

- It converts HEIC to JPEG with libheif (`libheif-js`, LGPL-3.0, its WebAssembly inlined in a chunk loaded only for HEIC files).
- It scales large photos down before sending them.
- It sends SVG as it is.

One UI component picks, prepares, shows and removes an image (`ui/src/ImageUpload.svelte`, look `.image-upload` in `app.css`; `compact` for the icon buttons of a table row, as on the drivers page). The car form uses it in full and sends the change when the car is saved (`ui/src/lib/imageChange.ts`); the cars table shows a `.thumb`. With `prepare`, a form checks an image in its own way instead of preparing a photo (the forms from a description, which keep a theme's images as they are; [ui.md](ui.md#forms-from-a-description)).

### Car images and track logos in the snapshot

The snapshot carries a car's image address as `photo` on its `CarRef` (lanes, and the `car` of the podium's entries) and the chosen track's logo address as `track.logo`, both versioned as a driver's photo. The session has no files, so `App::read_track_logos` gives it the logo addresses whenever profiles or logos change (a logo shows at once, also during a run).

Race views show the track's logo as their one logo, before the theme's and SlotPilot's, unless the display hides it with **Show logo** ([views.md](views.md#the-logo)).

### Server side

- The server's `roster.rs` shares the database with `auth.rs` (one `Arc<Mutex<Database>>`) and builds each lane's driver and car for the snapshot.
- `roster_api.rs` is the HTTP API under `/api/drivers` and `/api/cars` for race control and administrators.
- `GET /api/drivers/{id}/photo` and `GET /api/cars/{id}/photo` are public because race views show photos without a login (`PUT`/`DELETE` of both for race control).

### Winner melodies

Each driver and each saved team may have one sound file, played on the winner screen.

- Storage: `melodies.rs` in the store (`Melodies`, `TeamMelodies` from `Melodies::teams`), files `<data dir>/melodies/<id>.<ext>` and `melodies/teams/<id>.<ext>`, so backups hold them and no database change was needed.
- Formats: MP3, Ogg or WAV, told by their first bytes (`AudioType::detect`: an ID3 tag or an MPEG layer III frame, `OggS`, `RIFF…WAVE`). At most `MAX_MELODY_BYTES` 2 MiB, kept as uploaded, never converted.
- Reading: `GET /api/drivers/{id}/melody` and `/api/teams/{id}/melody` are public (in `PUBLIC_READS`), served with the type detected, `nosniff` and a sandboxing `Content-Security-Policy`.
- Writing: `PUT`/`DELETE` for race control (`unsupported_melody` 415, `melody_too_large` 413), experimental. Deleting a driver or team deletes its melody.
- Addresses: drivers and teams in answers, the snapshot's `DriverRef` and `TeamRef` (a spontaneous team never has one) and each podium entry carry the melody's address, versioned as a photo.
  - `PodiumEntryDto::melody` is a team's own if a team drove, never its starting driver's, else the driver's.
  - `podium::Known` hands the session's teams in.
- UI: the driver and team forms pick, play and remove it with `ImageUpload.svelte` with `kind="audio"` (checked by `melodyProblem` in `ui/src/lib/melody.ts`, sent when saved through `imageChange.ts`).

### Car scale

A car's scale is a number, the denominator of 1:n (1–1000; `scale.rs` in the store).

In the UI a scale (a car's, and a race profile's for every car) is entered with `ui/src/ScaleInput.svelte` on `ComboBox.svelte`:

- It is typed as `32` or `1:32` (`scaleFromText`; `NaN` for text that is no number).
- Or it is picked from a list of the common scales and those of the cars entered (`offeredScales`, both in `ui/src/lib/scale.ts`).
- It is shown as `1:32`.

The cars page passes its cars; the race profile editor has them loaded the first time the list opens.

A scale that is not valid (text that is no number, or not whole from 1 to 1000; empty means none; `scaleProblem`, message `scale.invalid`) is marked at the field with its problem below it:

- It uses the `.error` look, shown once the field is left, or while typing after saving was tried (`checked`).
- Neither the car nor the race profile (which also lists it among its problems) is saved until it is fixed.

So the input sits in a `.combo-labelled` with a `<label for>`, not inside a label.

### Car form

In the car form, maker, model and class are combo boxes (`ComboBox.svelte`, `prose`) suggesting the values the cars already use; any other value may be typed. `ui/src/lib/carChoice.ts`:

- `distinctValues` trims, drops empty ones and keeps one spelling per value in any case (the most common, on a tie the first seen), sorted alphabetically.
- `matchingValues` narrows by what was typed, in any case.
- The models offered are those of the maker typed, any case, or all while none is.

### The field

Who drives next is one list for every kind of run, the field (`Field` in `session/field.rs`). It stays when the kind, the race profile or the track changes. An entry is an `EntrantDto` (driver, car, team with its drivers) with the lane it has; one without a lane waits. The lanes are nothing of their own: `Field::lane_entries` works out who is on each, and only the car of a lane without a driver is kept beside (`lane_cars`).

- **Nobody is in it twice**, alone or in a team (`driver_twice`). Putting a driver on a lane who is in another entry takes them out of that one (`take_from_others`).
- **Commands**, all only in setup and [while a practice is driven](racing.md#practice-in-turns): `assign_lane` as before the field, now a view on it (`Field::assign`: a driver of the field changes places, anyone else comes in for the one on the lane, nobody frees the lane), `place_entrant`, `add_entrants`, `remove_entrant`, `move_entrant` and `set_entrants` for the whole list. The names, cars and teams are read by `Roster::entrants` before the session takes them (`app/entrants.rs`).
- **Free lanes** go to those waiting, in order, when entries are added, one with a lane leaves or the track changes. A lane race control freed while others wait stays free, so that they choose who gets it.
- **A smaller track** lets those on its missing lanes wait; back on the larger one they have their lanes again.
- **Who takes part:** a race in heats takes everyone (`heats_next`), and so does a qualifying ([by turns](racing.md#qualifying-by-turns) once somebody has no lane); any other run takes those on the lanes. A race without heats and a mini race never leave anyone out silently: while someone waits, `Session::drivers_without_lane` lists them in the snapshot and a start is refused (`drivers_without_lane`), also by a start button. Practice starts, and the others wait until race control gives them a lane. With an empty field every lane drives.
- **The status** has the field in order as `field`, the snapshot only the lanes.

Any change to drivers, teams or cars calls `App::refresh_field`, which reads the field again and publishes it. A driver deleted leaves it; a team whose starter was deleted starts with the next.

#### Updating from 0.3.0

Versions up to 0.3.0 kept two lists: who drives on the lanes in the tables `lane_assignments` and `lane_drivers` (`lanes.rs`), and the entrants of a race in heats in the setup choices. The first start after the update takes over the one that belongs to what was chosen last (`App::restore_choices`): with a race in heats its entrants, in order, the first of them on the lanes; otherwise the drivers on the lanes the track has, by lane. The other one is dropped, since putting them together would bring in drivers nobody chose. From then on the choices have `lanes`, and the tables are read no more.

An interrupted run of such a version is continued with the lanes as it began (its `Begin` has no `places`).

### Pages, export and import

Drivers and cars have a page each (`/drivers`, `/cars`, both `RosterPage.svelte` with its `kind`) and move between services apart, each in a format of its own:

- a `slotpilot.drivers` file (`DriversFile`, photos and winner melodies embedded as Base64),
- a `slotpilot.cars` file (`CarsFile`, `RosterCar`, images embedded the same way),
- or a CSV of their own columns without photos.

A click on a row opens the driver's or car's form (`rowOpen` of `DataTable.svelte`); each row also links to its statistics ([results.md](results.md#statistics)).

Both file formats are in `roster_file.rs` in the store, with `schemas/slotpilot.drivers.v4.schema.json` and `slotpilot.cars.v1.schema.json`, kept in step by `tests/schema.rs`.

Drivers files have the version 4 since the birth dates. Version 3, which 0.1.0 and 0.2.0 wrote, still reads (`OLDEST_DRIVERS_VERSION`, its schema `slotpilot.drivers.v3.schema.json`). Drivers files of versions 1 (with one `name`) and 2 (without melodies) were written only before 0.1.0; they are refused as too old (`RosterFileError::TooOld`, logged with a hint to import them into 0.2.0 and export them again; the API answers `invalid_roster`). Replacing a driver from a file without a melody removes theirs; without a birth date it keeps theirs.

Routes:

- `/api/drivers/export.json|csv`, `/api/cars/export.json|csv`
- `POST /api/drivers/import` or `/api/cars/import` (`{file, replace: [names]}`, answers `{created, replaced, skipped}`; a file of the other kind is refused); for drivers also `decisions: [{index, action: skip|create|replace, driver}]`, which go before `replace`
- `POST /api/drivers/import/preview` (`{file}`): who each driver of the file is here, `new`, `same` or `open` with the drivers they may be

Names (a driver's on one line) clash ignoring case and extra spaces; clashes not listed in `replace` are skipped. The UI asks per item or for all (`ui/src/lib/transfer.ts`, `ClashList.svelte`).

Drivers are matched by name and birth date (`match_drivers` in `roster_file.rs`), always against the drivers there were before the import:

- Two different dates are two drivers. The same date is the same driver, and so is no date on either side if nobody else has the name.
- A date missing on one side, several drivers who fit, or two drivers of the file who would be the same one here are `Match::Open`. The import skips them unless `decisions` say who they are; `replace` does not reach them.
- The UI sends `decisions` only, made from the preview (`importDecisions`).

## Teams

A team drives one car on one lane with several drivers taking turns. It is either saved on a page of its own or put together from several drivers on a lane in setup.

### Storage and roster

`teams.rs` in the store holds the tables `teams` and `team_members` (in order).

An entry of the field (`EntrantInput`) has the starting `driver`, the `car`, an optional saved `team` and `co_drivers`; one with a team or co-drivers is a team.

`roster.rs` gives it a `TeamRef` and `drivers` (the starter first), as the `LaneEntry` of its lane has them, which the snapshot's track lanes carry as `team` and `drivers`. The `TeamRef` is a saved team's, or `spontaneous_team`:

- full names joined,
- initials as short name,
- spoken by the drivers' spoken or first names.

### API and UI

- `/api/teams` (in `roster_api.rs`, race control and administrators) creates, lists, changes and deletes teams.
- `ui/src/TeamsPage.svelte` (`/teams`) edits them; a click on a row opens the team's form (`rowOpen`), and each row links to its statistics.
- `ui/src/LaneAssign.svelte` (logic in `ui/src/lib/teams.ts`), a lane's row in setup, puts a team or several drivers on the lane; the field that adds a driver comes with the row's **Team** button.

### Driver changes by hand

During practice, a race, a heat of a race in heats or a mini race (not qualifying) race control sends `change_driver` (`lane`, `driver`), from the standings on the race page or a dialog over the race views ([ui.md](ui.md#race-controls-command-buttons)). The session keeps the changes per lane on the race clock in `crews.rs` (`Crews`, reset per run) and:

- shows the driver at the controller in the track lanes (`Crews::applied`),
- journals it (`DriverChange`),
- logs it (`driver_change`),
- announces it (`driver_change` with the driver).

### Who drove which lap

Results keep:

- `team`, `drivers`;
- `driver_changes` (race clock, first lap as driven, driver);
- `lap_drivers` (the driver at the controller when each counted lap was completed, from `Race::lap_clocks`; corrections after the run work it out again).

So records count each lap, sector and top speed for the driver who drove it (`ResultEntry::lap_driver`, `driver_of_driven_lap`). The winner screen names the team (`PodiumEntryDto::team`).

### Change plan

The race profile's `driver_changes.plan` (`ChangePlan` in the store: `every_s`, `warn_s`, default 60, 0 for no warning) applies in races and in each heat of a race in heats. It does not apply in mini races, whose profile has none. The race profile editor sets the plan.

- `Crews::planned` gives each team lane its next change: `every` on the race clock after its last change or the start, to the next of its `drivers`, round again. So a change by hand starts the interval again.
- `Session::follow_change_plan` (from `observe`, only while the race runs, never in a replay, which takes the changes from the journal):
  - announces `driver_change_soon` (lane, team, driver, `in_s`) once `warn` before (`Crews::warn`);
  - makes the change when due as race control would.
- The snapshot's standings carry `next_change` (driver, `in_ms`; while running or paused, not for a driver done). It is shown:
  - as a badge in race control, the TV, tower and phone views (`changeBadge` in `ui/src/lib/teams.ts`);
  - as a countdown card in the cockpit views.

### Change procedure

The section also holds `procedure` (`ChangeProcedure`):

- `on_track` by default.
- `pit`: a planned change due is announced as `driver_change_due` once (`Notice::Due`).
  - It is made when the car's next pit stop ends (`Session::change_at_pit` from `pit_leave`, never in a replay).
  - `next_change.in_ms` is 0 meanwhile.
- `power_off` with `off_s`: after each change in a race `Crews::cut` keeps the lane without power.
  - The snapshot's `power_cut` lists it while the race runs.
  - `App::wanted_power` switches the lane off.

### Change rules

The section also holds the rules `min_changes`, `max_stint`, `min_share` (`ChangeRule` with a limit and `then`: `RuleBreach::Warn` or a penalty).

`Session::check_change_rules` (from `observe`, also in a replay, which rebuilds the log):

- flags a stint too long once per stint while the race runs (`Notice::LongStint`);
- once a team's car is done (finished, or the race over; `Notice::Done`), flags too few changes and each driver whose driving time (`Crews::driving_times`, until the finish or the end) is below the share.

Each breach:

- is logged (`stint_too_long`, `too_few_changes`, `driving_share_short`, with the result event's `driver` where it is about one; `driver_change` events carry who took over);
- is announced as `driver_change_rule` (`ChangeRuleDto`) or punished with the penalty source `driver_changes` (not again in a replay; the penalty is journaled).

The analysis, the log and the results name the driver of an event from the entries' `drivers` (`teamDrivers` in `ui/src/lib/teams.ts`).

### Teams in a race in heats

An entry of the field may be a team here as on a lane.

- It goes by its starting driver's id everywhere (seats, standings, setup choices).

`heat_lane_entries` gives each heat's lanes the team, so changes, the plan, the procedure and the rules work in every heat as in a race:

- `Session::team_race` is the race or the heat under way,
- `race_lane` maps a track lane to the heat's lane,
- `team_entry` gives who began on a lane.

Each heat begins with the starting driver and its own `Crews` (`heat_begins` keeps those of the heats before in `past_crews`, `crews_of`), so the plan's interval and the rules count per heat. A heat thrown away (`discard_heat`) takes its changes along: driven again, it saves only those of the new attempt.

Heat results carry, shown on the results page:

- each team's changes and lap drivers;
- `standings_after`: the standings of the heat's round right after it (`Meeting::standings_after` in core, rows built like the overall result by `standing_rows`). A penalty, correction or metre lap of an earlier heat saves the heats after it again too, as long as the run is here (`save_again`).

`FieldAdd.svelte` offers saved teams beside drivers (`teamEntrant`, `availableTeams`, `entrantName` in `ui/src/lib/meeting.ts`).

## Guest sign-up by QR code

While race control has the sign-up open, guests scan a QR code, fill in a form on their phone and wait; race control accepts, merges or rejects each sign-up.

### Storage

The store's `signups.rs` and its migration:

- the one-row table `signup_desk` with `open_until`, the opening's `key` (kept in plain text, since displays show it anyway), `hours` (default `DEFAULT_SIGNUP_HOURS` 4, at most 72) and the Wi-Fi;
- the table `signups`, each with the SHA-256 hash of the guest's token, names, `car_id` or a new car's maker and model, `state` pending, accepted or rejected, and the `driver` it became;
- `drivers.preferred_car_id`, `ON DELETE SET NULL`.

### Checks

- Guest input is checked in `SignupInput::checked`: whitespace collapsed, no control characters, `MAX_SIGNUP_NAME_CHARS` 40, spoken name 60, a saved car must exist.
- `Wifi::checked`: name 1–32 bytes, password 8–63 characters or none for an open network.
- `Wifi::qr_text`: the `WIFI:T:WPA;S:…;P:…;;` text, `\ ; , : "` escaped.

### Photos

Photos of a sign-up are `photos/signups/<id>` and `<id>.car` (`SignupPhotos`, so in backups), deleted once it is decided.

### Deciding

`Database::decide_signup`:

- `Accept` makes a driver (short name from the last name, `short_name_for`) and the new car with their photos.
- `Merge(driver)` names the driver; with several of the name (`same_name`) the page waits for a choice. It fills only what the driver lacks (spoken name, photo).
- Both set the preferred car.
- `Reject` keeps nothing.

The photos are written only after the decision is committed (a new driver or car gets any file left at its id removed), since an id rolled back may be given again.

Decided sign-ups go after `KEEP_DECIDED_S` (a week). Names match as the drivers import does (`drivers_named`, `roster_file::same_name`).

### API

The server's `signup_api.rs` (tag `signups`, experimental):

Race control:

- `GET /api/signups`: the desk with its key, hours and the Wi-Fi with its password, the sign-ups with `same_name` drivers.
- `POST /api/signups/open` (`{hours}`; a new random key each time, so old links stop) and `…/close`.
- `POST /api/signups/{id}/decide` (`{action: accept|merge|reject, driver}`).
- `GET …/{id}/photo` and `…/car-photo`.

Administrators:

- `PUT /api/signups/wifi`.

Public (in `PUBLIC_READS`):

- `GET /api/signup?key=`: the form (closing time, cars to choose).
- `POST /api/signup?key=`: multipart `data` JSON, `photo`, `car_photo`; raster images only, at most 10 MiB each, through `photo_image`; answers the guest's token once.
- `GET /api/signup/status?token=`.
- `GET /api/signup/wifi-qr?key=` (SVG; the password never goes out as text to the public).
- `GET /api/signup/codes`: what the QR codes carry while the desk is open, `SignupCodes {key, wifi_name}`, for displays (the block `signup-qr`); `signup_closed` (410) while closed. It gives what the slide show's sign-up slide gives (`GET /api/slideshow`, `signup`), but whatever the slide show's settings, so the key of an open desk is public; the handbook says so.

Keys are compared in constant time; `signup_closed` (410) for a key not open.

Limits, all answered with `too_many_signups` (429) before the form is read:

- `MAX_PER_HOUR` 30 sign-ups in all (counted in the database, so a restart keeps them);
- `MAX_PER_CLIENT_PER_HOUR` 5 per client address (in memory);
- `MAX_SIGNUPS_AT_ONCE` 4 taken in at the same time, one per client address (`SignupsUnderWay`, held from before the form is read until the sign-up is saved or refused), so that guests cannot make the service hold many photos at once, refused ones included. A form that takes longer than `FORM_TIME` (two minutes) is given up with `bad_request`.

The status carries `signups` (`SignupNotice`: `open`, `pending`, and `revision`, which moves whenever what the QR codes carry changes: the key of an opening, the Wi-Fi, the closing; it starts from the time the service started, as the appearance's), refreshed after each change (the Wi-Fi's too) and every 15 s by `App::refresh_signups` (which also closes by time and forgets old decided ones).

### UI

- The guest page `ui/src/SignupGuestPage.svelte` (`/signup?key=`, mounted by `main.ts` without the app; logic in `ui/src/lib/signup.ts`):
  - the form's problems;
  - the tokens kept in `localStorage` (`signups`), polled while one waits;
  - confirmed ones link to the phone view, `/view/slotpilot-phone` (`phoneViewLink` in `ui/src/lib/signup.ts`).
- Race control's page `ui/src/SignupsPage.svelte` (`/signups`, `manage_signups`):
  - open and close, link and QR codes, the printable sign-up poster (A4);
  - the list with accept, merge and reject;
  - the Wi-Fi for administrators.
- The two numbered codes in `ui/src/SignupPoster.svelte` (also on the slide).
- Race control's notice of sign-ups waiting in `App.svelte`.
- `withPreferredCar` in `ui/src/lib/teams.ts`, which puts a driver's preferred car on a lane without one when race control chooses them in setup.
