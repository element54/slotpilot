# API for other programs

<!-- The handbook's API page includes this file from the anchor on; keep its links absolute. -->
<!-- ANCHOR: body -->
How other programs read and steer SlotPilot over its HTTP API and WebSocket.

Everything the browser UI does goes through an HTTP API under `/api/` and a WebSocket at `/ws`, and other programs may use both: a scoreboard, a stream overlay, a timing tower of your own, a bot that starts races.

The API is described as OpenAPI 3.1: every running service serves the specification at `/api/openapi.json` and a browsable Swagger UI at `/api/docs` (offline, built into the program), and a copy is checked in as [`schemas/openapi.json`](https://github.com/element54/slotpilot/blob/main/schemas/openapi.json), from which you can generate a client. The WebSocket's messages are components of the same specification (`ServerMessage`, `Command`), and its info text says what goes which way.

**Logging in.** Reading what anyone may see needs no login:

- the run under way, results and their exports, records, statistics, race series and race evenings and their exports;
- the announcements as the service speaks them (`GET /api/speech`) and its voices (`GET /api/speech/voices`);
- what the slide show of the race views shows (`GET /api/slideshow`), a fun fact and a quiz question among it, and its images;
- driver photos, car images, winner melodies and the logos of track profiles and of tracks of other installations;
- presets, the certificate settings (`GET /api/settings/certificates`) and the certificate designs of packages (`GET /api/certificate-designs`, `GET /api/certificate-designs/{package}/{part}`);
- the logos of printouts (`GET /api/settings/print`) and the logo for printouts (`GET /api/print-logo`);
- the fonts and images of extension packages such as themes (`GET /api/extensions/{id}/files/{*path}`), and the files of packages whose plugins run by the checksum of their code (`GET /api/extensions/{id}/v/{checksum}/{*path}`);
- the themes and the look of each area (`GET /api/appearance`, `GET /api/themes`, `GET /api/themes/{package}` for the standard and the built-in ones, `GET /api/themes/{package}/{part}`);
- the layouts (`GET /api/layouts`, `GET /api/layouts/{package}/{part}`) and what displays get of packages, their layouts and plugins (`GET /api/views`);
- the sample race of the previews (`GET /api/preview/sample`);
- the address for displays (`GET /api/display-address`), the version and licences (`GET /api/about`, `GET /api/about/licenses`) and the specification (`/api/openapi.json`).

A guest's sign-up (`GET`/`POST /api/signup?key=`, `GET /api/signup/status?token=`, `GET /api/signup/wifi-qr?key=`) needs no login either, but the key of the sign-up open. While the sign-up is open, `GET /api/signup/codes` (experimental, no login) gives displays what its QR codes carry, the key and the Wi-Fi's name (`{"key": "…", "wifi_name": "Club"}`, `wifi_name` `null` without a Wi-Fi), whatever the slide show's settings; while it is closed it answers `signup_closed` (410).

Everything else needs a login with a sufficient role:

- **Race control open to everyone:** an administrator may open race control to everyone (see [Login settings](https://element54.github.io/slotpilot/latest/operations/users-and-tokens.html#login-settings) in the handbook). Then a request without a login has race control's rights (`GET /api/me` answers `open_race_control: true`), and so has a WebSocket without one, unless it was opened from a page of another site.
- **Birth dates:** only race control reads a driver's full birth date (`GET /api/drivers`, the drivers export). Public answers and messages have at most the year, as `birth_year` of a driver, and only where drivers of the same run share a name; show it behind the name, "Jonas Keller (1987)". A write without `birth_date` leaves a driver's as it is; `null` removes it.
- **Guests:** `guest` of a driver marks one entered by name in setup or signed up. Only race control reads it (`GET /api/drivers`, the drivers export); public answers and messages do not have it. A write without it leaves a driver as they are (a new one: regular). `GET /api/drivers/last-driven` says when the drivers last drove.
- **API tokens:** programs use an API token. An administrator makes one on the page **Admin** → **Access** → **API tokens** (`/api-tokens`) with a name, a role (administrator or race control) and an expiry, and copies its secret, which is shown only once. Send it as `Authorization: Bearer sp_…`; the program then has the token's role. A token cannot change a password or manage tokens (`login_only`), and a revoked or expired one counts no more from the next request on. An administrator's token is still as powerful as an administrator: it may create a user and log in as them. Give programs race control where that is enough.
- **Pages of other sites:** they may read the public endpoints in the browser (CORS, without cookies). Pages from web addresses an administrator allows on the **API tokens** page (e.g. `http://overlay.local:3000`) may call every endpoint in the browser, but only with an API token, never with the browser's login; everything else is only for programs and for the service's own pages.

**Stability.** Each operation says in `x-stability` how far you may rely on it. `stable`: what other programs may build on; from version 1.0 on it changes in ways that break them only with a new major version, announced before. `experimental`: still taking shape; it may change or go in any release. Versions follow SemVer; before 1.0.0 a breaking change of a stable operation comes with a new minor version.

**Errors.** Every error answer is a problem (Problem Details for HTTP APIs, RFC 9457) sent as `application/problem+json`, e.g. `{"type": "https://element54.github.io/slotpilot/latest/reference/errors.html#unauthorized", "title": "Not logged in", "status": 401, "detail": "No valid login."}`. The [Errors](https://element54.github.io/slotpilot/latest/reference/errors.html) page lists every code.

- `type` names what went wrong: the address of the code's explanation on the handbook's page Errors, the code (`unauthorized`) the part after `#`. It stays the same from version to version, so compare it, or its code, and nothing else.
- `title` and `detail` are English texts for logs and people; some problems carry more fields (`retry_after_s`, `file`, `reason`, `field`).
- Each code has exactly one HTTP status, for example 400 for a request the service cannot read or take, 401 without a valid login, 403 for a role too low or a request from a page of another site, 404 for something that does not exist, 409 when the state does not allow it (the race's, or a name or id already taken), 413 for a body too large, 429 after too many attempts (with `retry_after_s` and `Retry-After`).
- Any operation may also answer `internal` (500), and a method an endpoint does not take answers `method_not_allowed` (405).
- The component `ErrorCode` lists every code with its status and meaning, and each operation lists the codes it may answer.

**Live data over the WebSocket.** Connect to `ws://<host>:8080/ws`. The service sends JSON text messages, told apart by `type`. Reading needs no login, and every client gets the same messages. Lanes count from 0, times are milliseconds. Ignore types you do not know; later versions may add some.

| Message | When | What it carries |
|---|---|---|
| `status` | first, then only when it changes (and with a fresh snapshot if your client was too slow and missed messages): keep the last one | what changes rarely: the track profile's devices, their connections and clocks, speech settings, profiles to choose from, the mini race, the length of the chosen kind race control may change in setup, penalty rules, a run interrupted by a crash, whether guests may sign up and how many sign-ups wait (with a `revision` that changes whenever what the sign-up's QR codes carry changes), the theme chosen per area with the revision of the look, the revisions of the race views of packages and of the presets |
| `snapshot` | after the first `status`, after every change, and ten times a second while a run is live | the race as it stands: state, track and lanes, standings, start lights, track power, penalties, … |
| `announcements` | after the snapshot that shows them | the race events (laps, best laps, lead changes, the finish, …) as data: a program makes its own texts |
| `replay` | while race control plays a saved run on every display: on connecting, ten times a second while it plays, `null` once it ends | its `snapshot`, what the race views show in place of the race, with where it stands, its length, speed and whether it is paused, and its `events`, the replay's race events since its last message (`announcements` stays about the race) |
| `probe` | only while an administrator measures display latency | nothing to answer |
| `heartbeat` | every two seconds, whatever else is sent | if you hear nothing for several seconds, the connection is dead even if nobody told you: connect anew |
| `error` | to the sender of a refused command only | `{"type": "error", "code": …}`; the codes are explained under [WebSocket](https://element54.github.io/slotpilot/latest/reference/errors.html#websocket) on the Errors page |

The service drops a client that reads nothing, or does not answer its WebSocket pings (libraries do so by themselves), for 30 seconds. Parameters of the address:

- `/ws?replay=<result id>` (optionally `&at_ms=…&speed=1|2|4|8&paused=true`) replays a saved result for this client alone: it gets the status and its own `replay` messages but nothing of the race, and steers its replay with `{"type": "replay_control", "speed": 4, "paused": false, "at_ms": 60000}` without a login. `GET /api/results/{id}/replay?at_ms=…` gives a single moment of a replay. An overall result whose heats are not saved (imported, or its heats deleted) has nothing to play: both refuse it with `nothing_to_replay`, as does `replay_start`.
- Result 0 is a sample race built into the service, for trying out views without a race of your own: `/ws?replay=0` plays it (its `replay.result` is 0), and `GET /api/preview/sample` (experimental) names its scenes (`start_lights`, `paused`, `racing`, `finished`) with the `at_ms` to show each at. It is no saved result, so `GET /api/results/0/replay` does not know it.
- `/ws?display=<name>` names your client in the service's log; its commands are then refused with `too_late`, but for `chaos`, when the network held them up for seconds.

A client may send commands as JSON messages (`{"type": "pause"}`), each at most 64 KiB; a larger message ends the connection. `chaos` needs no login; every other command needs race control: send the token as `Authorization: Bearer` with the upgrade request. Browsers cannot set that header on a WebSocket, so a page of another site can read the stream and call chaos, but not command the race.

**Commands over HTTP.** `POST /api/commands` takes the same JSON as the WebSocket (component `Command`) and answers 204, or an error with the code the WebSocket would send (`bad_message` is `bad_request` there, and `unauthorized` with a login of too low a role is `forbidden`). The new state reaches every display over the WebSocket.

**The race clock.** The snapshot's `elapsed_ms` is the race clock when the service made the snapshot, and `race_clock_running` says whether it runs then: while a run is under way, in a pause only if the race profile lets the race clock go on, never before the start (also while the start lights count down), between runs, while the metre laps are awaited and once the run is over. So a program can count on by itself between two snapshots; the next one is right again. In a `replay` message both are those of that moment of the run: count at its `speed`, and not while it is `paused`.

**The lap under way.** Once a run has begun, each standing has `lap_clock` (component `LapClock`; missing in setup and between the heats of a race in heats): `running_ms`, how long the driver's lap under way has run at this snapshot, `null` while the run is paused and when no lap is timed; the splits at the lane's timing points; and whether the last lap was timed whole. In a race it is timed as the lap time will count: from the start where the grid stands past the line, through a pause if the race profile keeps the running lap; `null` for a driver finished, disqualified or knocked out and once the time ran out for the metre lap. A program can show a running lap from it at once, rather than wait for the lane's next pass.

**The length of a run, set in setup.** Race control may drive the chosen race profile with another length than its own, e.g. one time race profile for races of any duration: `{"type": "set_length", "kind": "race", "length": {"kind": "laps", "laps": 15}}` (race control, over the WebSocket or `POST /api/commands`; `length` `{"kind": "time", "duration_s": 900}` for a duration, `null` for the profile's again). `kind` is `race` (laps or duration, per heat in a race in heats; none for a knock-out race of one run), `practice` (its time limit, only where the profile has one) or `qualifying` (laps or duration). The length keeps the profile's kind of length; anything else, a mini race or no length at all is refused with `invalid`, and outside setup with `not_allowed`, so a race in heats keeps its length between heats. It holds until another race profile is chosen and is kept over a restart of the service; the profile itself stays as it is. The status's `setup_length` (component `SetupLength`, `null` where there is none to change) gives the chosen kind's: `profile`, the profile's own, and `changed`, what race control set (`null`: none). The snapshot's `mode`, `practice` and `qualifying` already show the length that will be driven, and results keep it as their `length`; nothing else marks such a run.

**The metre lap.** A time race (or heat) whose race profile ends it with the metre lap (`time_end` `metre_lap`) switches the track power off when its time runs out and waits in the snapshot's `state` `metre_laps`: passes count no more, except one from before the end that a device reports late and the first of each lane up to 3 s after it, as the cars roll out, so the standings are provisional. A lap completed rolling out is in `laps` and `recent_laps_ms`, but never `last_lap_ms` or `best_lap_ms`; the standing's `laps_off_pace` names it. Race control then sends `{"type": "enter_metre_laps", "marks": [12, 47]}`, how far each lane's car got on its last lap in marks along the track (by lane from 0; a lane left out or `null` counts 0). If the track profile says how many marks a lap has (`marks_per_lap`, in the snapshot's `track`), a mark that is not below it is refused with `mark_too_large`, and nothing is entered. Only then is the race or heat over. In a race in heats a car goes on in its driver's next heat where it stopped, so only the metre lap after a driver's last heat counts (in heats with a final once for each, in a tournament bracket after the second run of a duel; up to 0.3.0, and in a race begun with it, every heat has one and `metre_laps` is their sum): marks for other lanes only say where the car stands (`null`: not given), and a heat in which nobody has their last one is over by itself 3 s after its time. Each seat of the meeting's `heats` says which it is (`metre_lap`: `owed` or `position`), the `position` noted, and for the driver's next heat `starts_within_lap` and the `start_position`. `{"type": "note_positions", "heat": 0, "marks": [null, 47]}` notes or corrects positions between the heats, until the race is over. The first pass of a car that goes on completes its lap, which is in `laps` but never `best_lap_ms`, as one completed rolling out. `laps_off_pace` names both by their number, counting from 1 as `timed_laps` counts them (missing without any): leave their times out of whatever you work out from `recent_laps_ms`. Saved results have them as `laps_off_pace` per entry (of `lap_times_s`) and `off_pace` in `timed_laps`, the results CSV in a column `laps_off_pace` once there is one, and the lap log as `off_pace`. A result's `metre_lap_end` says that its time ran out for the metre lap, also where no metre lap was entered. On the same laps more marks come first; the standings, the podium and saved results carry them as `metre_lap` (`metre_laps` in the overall standings of a race in heats), always as a number of its own beside `laps`. SlotPilot shows them together as "123,047", with a comma in every language: 123 laps and 47 marks, filled up with zeros to the digits of the largest mark, or as entered ("123,47") without `marks_per_lap`. That is no decimal number: do not calculate with it. A saved result keeps the `marks_per_lap` it was driven with. `end` meanwhile ends it without them, unless it carries them. `end_run` before the time of a heat is up does the same as its end, if the heat is the last one of a driver in it: the state is `metre_laps` until the metre laps are entered, and another `end_run` meanwhile is refused with `not_allowed`; any other heat is over at once. To end a race in heats early with a complete ranking, send the metre laps of those who have none yet, whom the meeting's `open_metre_laps` names with their last `position` (`outdated` if they have driven since): `{"type": "end", "metre_laps": [{"driver": 7, "marks": 47}]}`; whoever of them is missing gets 0. A race of one run takes them by lane, for the lanes the snapshot's `open_metre_lap_lanes` names: `{"type": "end", "metre_laps": [{"lane": 1, "marks": 47}]}`. Without `metre_laps`, `end` gives nobody a metre lap.

**Start lights in the snapshot.** The snapshot's `start_lights` (component `StartLights`, `null` while none shows) has:

- `mode`, the start mode: `f1`, `traffic_light`, `drag_sportsman`, `drag_pro`, `race_control`, `le_mans`;
- `counting` while a countdown to a start or resume runs: use it to tell a countdown, as `red > 0` no longer says it (a drag hold or a Le Mans start counts down dark);
- `step`, the countdown steps reached, one tone each;
- `red`, the reds lit on the light of the mode (a five-light start light's 0 to 5, a traffic light's or a drag tree's one), `green` for 3 s from the start, `yellow` during a pause, `ambers` (a bit mask: a traffic light's yellow is bit 0, a drag tree's three ambers bits 0 to 2);
- `false_starts`, the lanes whose false start shows red.

A Le Mans start begins with the announcement `to_start_positions`; a start by race control has no countdown and shows only green. Lamps at the track show only the start modes of their type: each device in the status lists its start lights in `start_lights` (component `DeviceStartLight`), each with its `type` (`f1`, `traffic_light`, `drag_tree`, component `LightType`) and the `lamps` wired (`red_1` to `red_5`, `green`, `yellow`, `amber_1` to `amber_3`, component `Lamp`). A light stays dark in the other modes but shows the green of `race_control` and `le_mans` and every pause, each with the lamps it has wired.

**The kinds of the Cockpit-XP devices.** The status, track profiles and the connector test name them `cockpitxp_arduino_due` and `cockpitxp_usb_box`. Up to 0.2.0 they were `legacy_arduino_due` and `legacy_usb_box`: requests may still use these, but the service never answers with them. Their own ids (`device_id`, e.g. in `GET /api/diagnostics/pins`) are now `cockpitxp-due:<port>` and `cockpitxp-usb-box:<box number>`; there the former ones, which began with `legacy-`, find nothing. Their inputs and outputs are each numbered from 1, so input 3 and output 3 are different pins. Those of the Cockpit-XP Arduino Due have the names of the Arduino's pins: in `pins`, `label` names the input and `output_label` the output; for every other device `output_label` is missing and `label` names both.

**Reading a device's pins.** `POST /api/diagnostics/pins` (experimental, administrators, in setup only) asks a device which inputs and outputs it has, without a track profile that uses it: `{"connection": {"kind": "cockpitxp_arduino_due", "port": "COM3"}}`, with `connection` as in a track profile. It answers (component `DevicePins`) with `device_id`, `firmware`, `pins` and `seen_at_s`, and `GET /api/diagnostics/pins` gives them from then on. The device is not configured, and no output is set. It may take several seconds, as an Arduino Due restarts when its port opens. The kinds that can be asked are in `reads_pins` of `GET /api/diagnostics/host`; another one is refused as `unsupported`. The service lets go of its own connection to the device meanwhile, as for a connector test, and connects again afterwards. If the device cannot be opened or does not say, the answer is `device_not_read`, with the cause as `reason`.

**A Carrera Digital Control Unit.** On a track whose main device is a Control Unit, its own start lights count down at every start and resume, whatever the race profile's start modes (`mode` `f1`). A false start it cannot tie to a car comes as the announcement `false_start_restart` (no lane): the countdown begins again, without a penalty. Its device in the status has `control_unit` (component `ControlUnit`: `firmware`, `lights` 0 to 9, `fuel_mode` `off`, `on` or `real`, `pit_lane`; `null` for other devices and before its first status), and the status's `control_unit` (component `ControlUnitRun`, `null` on other tracks) says how the run under way, else the next, keeps its fuel: `fuel` `control_unit` or `race_profile`, `pit_lane` (stops count in its pit lane, whose track lanes then have `refuel` `sensor`) and `changed` (the switch changed during the run, which keeps how it began). With the Control Unit's fuel, the standings' `fuel` is its level as a tank. In a track profile its start key is an entry of `buttons` with `key` instead of `input` and `active` (`{"device": "cu", "key": "start", "action": "chaos"}`). `GET`/`POST /api/diagnostics/carrera-cu-ble` (experimental, administrators) search for Control Units nearby over Bluetooth LE.

**A Bepfe-Impulselektronik.** Its kind is `bepfe`. In a track profile and for the connector test its connection has `port`, `relays` (`standard`, the default, or `classic`) and `start_light` (`five_reds`, `four_reds_green` or `red_green`; missing: none), e.g. `{"kind": "bepfe", "port": "COM3", "relays": "classic"}`. The status of the connector test gives the connection back the same way (`connection`, for every kind), without what is the default. While its bridge switch is on, its device in the status has `power_bypassed` `true`: the track has power past its relays, so neither a pause nor chaos can stop the cars. This is known only while the box is connected; otherwise, and for every other device, the field is missing, which means `false`. Its start light is in the device's `start_lights` like any other. Not tried on a real box yet.

**Reaction times.** After a start through a start mode (a race, a heat, a qualifying run, a mini race; never a resume, never practice):

- each standing gets `reaction_ms`, the time from the green to the driver's first pass at start/finish or a timing point, once they have one, with `best_reaction` on the shortest of the standings shown and `reaction_at_ms`, the race clock of `elapsed_ms` when they reacted (only for the drivers of the latest start); a pause ends the start, so who had not reacted gets none;
- the announcement `best_start` (`lane`, `reaction_ms`) names the fastest once per start, as soon as everyone taking part reacted or 10 s after the green; of a tie, the driver on the first lane;
- saved results have `reaction_s` per entry and a `reaction` event per driver (`time_s`); the results CSV has a `reaction_s` column once an entry has one.

**Best laps and the track record.** Each standing with a best lap has `best_lap_number`, the number of that lap among the timed ones (counting from 1, as `timed_laps` counts them). The snapshot has `track_record_ms`, the fastest lap saved on the track profile, or a faster one of the run shown; it is missing without a lap saved and in a replay. In the records (`GET /api/records`, `GET /api/slideshow`) and the ghost laps (`GET /api/records/ghosts`), `lap`, the number of the lap in its run, is `null` if it is not known, as of a best lap that an imported result only names.

**Start buttons at the track.** A track profile may wire start buttons (entries of `buttons` with `"action": "start"`, held for `start_button_hold_s` before they fire). One held starts what race control's `start` would (in setup, and between heats or qualifying runs) or resumes a pause, with the same checks and without a login; during a run and a countdown it does nothing.

- When it can start nothing, the announcement `start_refused` comes with its `reason` (component `StartRefusal`): `not_connected` (a device the run needs is missing or still matching its clock), `update_running`, `import_running` (an import runs, of data or of the package of a series), `chaos_switch_on`, `no_entrants` (a race in heats without drivers), `drivers_without_lane` (more drivers than lanes in a run that would leave them out, see below), `recovery_offered` (a run interrupted by a crash waits for race control), `run_over` (a button never restarts), `not_ready` (the race profile starts only once everyone is ready, see below) or `not_allowed`.
- The log of commands (`GET /api/command-log`) names the button of such a start, resume or refusal in `button` (`device`, its name then, `input`, `null` for a press the simulator played without a start button in the profile, and `refused`, the reason or `null`); `by` is then `null`. Entries without a button have `button` `null`.
- With the simulator, race control presses one with `{"type": "sim_start_button", "button": 0}` (counting the profile's start buttons on the simulator from 0; without one there, a button of the simulator's own).

**Who drives next.** One list of drivers, the field, holds for every kind of run and stays when another kind, race profile or track is chosen. The status has it in `field` (component `FieldEntry`): in race control's order each entry with its `driver`, `car`, `team` and `drivers`, and the `lane` it has (counting from 0; `null`: it waits). A race in heats and a qualifying take everyone in it; every other run those on the lanes. These commands change it, only in setup and while a practice is driven (see below):

- `assign_lane` puts a driver (or a team) on a lane and into the field. Whoever is in the field already moves there and changes places with the driver on it; anyone else comes in for them. With `driver` `null` the driver on the lane leaves the field, or waits if others are waiting. A lane the track does not have is refused with `unknown_lane`, here and by `place_entrant`.
- `add_entrants` adds at the end (who is in it already stays as they are), `remove_entrant` takes one out, `move_entrant` changes the order, `place_entrant` gives a lane or none, and `set_entrants` sets the whole list. Lanes that are free go to the new entries, and a lane that becomes free to the first who waits.
- Nobody can be in it twice (`driver_twice`).
- A race without heats and a mini race do not start while someone has no lane: `start` is refused with `drivers_without_lane`, and the snapshot names them in `drivers_without_lane` (missing when there are none). Practice starts with those on the lanes.

**Changing drivers during practice.** While a practice runs or is paused, until its time is up, the same commands change who drives; in any other run they are refused with `not_allowed`. `place_entrant` puts a waiting driver on a lane, free or taken, moves or swaps two, and with `lane` `null` takes one off.

- Nobody gets a lane who is not named: who is added waits, a lane that becomes free stays free, and who makes way for another waits.
- The lap under way counts for nobody. The first lap of whoever gets the lane begins at their first pass at start/finish, with a full tank and new tires.
- Who comes back goes on with their laps, on whatever lane. Whoever leaves the field keeps what they drove in the result.
- The end of the practice is announced as `race_over` with the lane of the best driver, or, if they have no lane any more, as `meeting_over` with the driver as `winner`.
- The snapshot's `standings` stay those of the lanes, with all laps of who drives there now. `practice.standings` (component `PracticeStanding`) has everyone who drove, best first: `driver`, `car`, `team`, `on_lane` (`null`: none now), `laps`, `last_lap_ms`, `best_lap_ms`, the `lane` of the best lap and `finished`. It is empty until a lane changes its driver for the first time.
- The result has one entry per driver or team, with their stints in `runs` (`run`, `lane`, `laps`, `car` where it is not the entry's, and `without_car` `true` where it had none though the entry has) and as `lane` that of the best lap. Its events on a lane name their stint in `run`; `put_on_lane` and `taken_off_lane` say who got or left a lane.

**A qualifying by turns.** When somebody in the field has no lane, or the race profile's `qualifying.format` is `every_lane` (everyone once on every lane; `simultaneous`: everyone once, `one_at_a_time`: all on one lane), the drivers of a qualifying take turns, in runs. In a qualifying where everyone has a lane and drives once, nothing of this is there.

- The snapshot's `track` and `standings` are those of the run on show, and `qualifying.run` lists its lanes while it is under way. `qualifying.plan` (component `QualifyingPlan`) has the whole, in setup too: `entrants`, `runs` (each with its `seats`, `lane` and the driver's id, and whether it was `driven`), `current_run` (under way or next) and `shown_run`, both counting from 0, and the `standings` over all runs: `driver`, `laps`, `best_lap_ms`, the `lane` of that lap, `finished`, `laps_deducted`, `disqualified`.
- Who drives in which run and on which lane is drawn. In setup `{"type": "draw_qualifying_order"}` draws again and `{"type": "set_qualifying_order", "drivers": [3, 1, 2]}` takes the order by hand: every driver of the field once, else `invalid`. Both are refused with `not_allowed` when nobody takes turns.
- Between the runs `heat_podium` has the classification of the run just driven, by best lap, as between heats.
- The end of a run is announced as `qualifying_group_over` (`group`, counting from 1, and `leader`, who leads over all runs, or `null`), one at a time as `qualifying_run_over`; the end of the qualifying as `meeting_over` with the driver on pole as `winner`.
- `discard_heat` drops the run under way, which is driven again; it is announced as `heat_discarded` with the number of the run.
- Penalties and corrections have the run in `heat` (from 0). The commands take it too; without it the driver's latest run is meant.
- Where the driver on a lane has another row of the standings than the lane, as one at a time, `chaos_called` names the rows in `rows` and the start lights in `false_start_rows`.
- There is one saved result. Its entries have `runs` (each `run` from 1, `lane`, `laps`, `timed_laps`), into which the entry's laps fall one after the other, and as `lane` that of the best lap; its events have their `run`. Penalties and corrections of the result take a `run`; without it the last is meant.

**Chaos buttons of several lanes.** In a track profile a chaos button or switch that lanes share is one entry of `buttons` for each lane, with the same `device`, `input`, `active` and `kind`. A press is one chaos: the announcement `chaos_called` then has all its lanes in `lanes` (counting from 0), and the `chaos` event of a saved result has them in `lanes` too (counting from 1); `lane` is the first of them. For a button of a single lane or of none, `lanes` is missing. In `events.csv`, `lane` and `driver` name them all. The snapshot's `track` lists the lanes of each such button in `shared_chaos`.

**Ready buttons at the track.** A track profile may wire ready buttons, each of a lane (entries of `buttons` with `"action": "ready"` and `lane`). Before a race starts from setup, and before each heat of a race in heats (never in practice, qualifying or a mini race, nor before a resume), the lanes with a driver and a ready button are asked: a press says the lane's driver is ready, a second press not ready any more.

- The snapshot then has `ready` (component `Ready`): `lanes` (the track lanes asked, counting from 0), `ready` (those ready) and `required`; it is missing while nothing is asked. A lane waits again after every start and when it gets another driver, car or team, also if it then gets the first one back.
- When the last lane asked becomes ready, the announcement `all_ready` comes.
- With the race profile's `start_when_ready` (`required`), the start buttons start nothing until everyone is ready (`start_refused` with `not_ready`), and race control's `start` is refused with `not_ready` unless it says `"anyway": true`; such a start is logged in the log of commands with `not_ready`, the lanes not ready then (counting from 1). Nothing ever starts by itself.
- Race control marks a lane ready or not with `{"type": "set_ready", "lane": 0, "ready": true}` (logged as `mark_ready` or `mark_waiting`); refused with `not_allowed` while the lane is not asked. With the simulator, `{"type": "sim_ready", "lane": 0}` presses the lane's ready button.

**Pursuit races.** In a pursuit race each lane gets its own green after its start gap, worked out from the best laps of the last qualifying (none after that one was discarded with its result).

- Until then the lane is in the snapshot's `power_cut` and its track lane has `green_in_ms`, the running time left (held during a pause; missing once it is green and in any other run).
- At its green the announcement `lane_go` (`lane`) comes; a pass before it is logged with `pass` `before_green` and does not count, and the first such pass after the first green is a reported `false_start`.
- In setup the snapshot's `pursuit_without_qualifying` is true when the next start is a pursuit race without any qualifying time, so everyone starts together, and `pursuit_preview` lists the start gap each lane with a driver would get if the race started now (`lane`, `gap_ms`, and `best_ms`, the driver's best qualifying lap or `null`), worked out as the start works them out; it is missing in any other case.
- Saved results have `start_gap_s` per entry (also in the results CSV) and a `lane_green` event per lane with a gap.

**Speech.** Who speaks the announcements is a table of entries: a display takes the first one that speaks its language, and the next one if that fails or takes too long. All of it is experimental.

- **Settings:** `GET` and `PUT /api/settings/speech` (administrators) have `speak`, whether announcements are spoken at all, `entries`, who speaks them in order of preference, and `fallback_after_s` (1 to 15), after how many seconds the next entry has its turn, beside `muted`, `short`, `prepare` and `pronunciations`. An entry is `{"id": "piper-de", "on": true, "language": "de", "kind": "piper", "voice": "de_DE-kerstin-medium"}`: `kind` is `piper`, `espeak-ng` or `browser`, `language` `null` for every language it can, and only Piper has a `voice`, `null` for the first one installed. A change names all of them; in the form of 0.3.0, with `output` and `voices`, it is refused with `bad_request`. The answer also has the `engines` found and in `paused` the entries skipped after errors.
- **Hearing one:** `GET /api/speech?lang=de&entry=piper-de&text=Start` (no login) answers with the text as WAV, spoken by this entry within `fallback_after_s`. With `last=1`, for when there is nobody else to ask, it has 15 seconds; with `once=1` the text is not kept for the next time. Without `entry` the first entry of the service that can speaks. An entry that is not in the table, is switched off or is the browser is refused with `unknown_speech_entry` (404), and one without a voice for the language with `speech_unavailable` (503). When the speech program fails or takes too long, or the entry is paused after errors, the answer is `speech_failed` (503) with the `reason` `error`, `timeout` or `paused`; up to 0.3.0 a failure was `internal` (500).
- **The status** has in `speech` what a display needs: `speak`, `fallback_after_s` and the `entries` switched on, each with `id`, `kind`, `language` and `speaks`, the languages it has a voice for now (`null` for the browser, as only the display knows). `output` and `voices` of 0.3.0 are deprecated, for pages opened before an update: `output` (`auto`, `server`, `browser`, `off`) is what comes closest to the table, and `voices` is always empty. Go by `entries` instead.

**Extension packages.** A package holds parts, any mix of themes, layouts, certificate designs and plugins, each with an id within the package. Everywhere in the API a part is `<package>/<part>` (`club/colours`), and addressed by two parts of the path (`/api/themes/club/colours`). The themes built into SlotPilot keep their short ids (`slotpilot-neon`). Administrators manage packages under `/api/extensions` (experimental):

| Request | What it does | Refused with |
|---|---|---|
| `GET /api/extensions` | lists the packages in the data folder, each with its parts (`parts: [{id, kind, name}]`, `counts` per kind), `author`, `description`, `size_bytes`, whether it was made with an editor of the service (`own`), whether its plugins are approved (`plugins_approved`) and its `problem` if it is not loaded | |
| `POST /api/extensions` | takes a package as a ZIP archive (`Content-Type: application/zip`, at most 20 MiB) and answers 201; `?replace=true` replaces one with the same id, and if that one's plugins were approved and the new version brings a new plugin or asks for more rights, withdraws the approval (`approval_withdrawn: {new_plugins, more_rights}` in the answer) | `extension_exists`; `extension_invalid` with a `reason` (and `file` or `field`): a plugin that asks for something this version cannot do yet, such as code in the service or HTTP requests, is `feature_missing`, one made for another version of the extension interface `api_mismatch`; `extension_kind_unsupported` (parts of a kind this version does not know); `too_large` |
| `GET /api/extensions/{id}/export.zip` | downloads one, also a built-in theme (`/api/extensions/slotpilot-neon/export.zip` gives `neon.zip`, with the id `neon`) and `standard` (`my-theme.zip`, a template with every value of the standard) | |
| `DELETE /api/extensions/{id}` | deletes one with all its parts | `builtin_theme` for a built-in theme |
| `PUT /api/extensions/{id}/parts/{part}/enabled` | `{"enabled": false}` switches a layout or a plugin off, `true` on again | `extension_not_switchable` for a theme or a certificate design |
| `PUT /api/extensions/{id}/approval` | `{"approved": true}` approves the package's plugins (see Plugins below) | |
| `DELETE /api/extensions/{id}/parts/{part}` | removes a part of a package made with the editors, with the files only it names (`{"package_deleted": false}`); the last one only with `?delete_package=true`, which deletes the package (`{"package_deleted": true}`) | `extension_last_part` for the last part without the flag |

- **Files:** the fonts and images of packages are public at `/api/extensions/{id}/files/<path in the package>`, for pages of other sites too.
- **Revisions:** uploading or deleting a package or a part changes the revision of the look and that of the views (below), switching a part or approving plugins that of the views. Deleting a package or a theme chosen for an area gives that area the standard.
- **Changing parts:** a theme, layout or certificate design of an uploaded package can be copied but not changed (`extension_read_only`); one made with the editors can.
- **Where a new part goes:** making a theme, layout or certificate design takes it as `package`: `{"name": "Club pack"}` for a new package (left out: one named as the part), `{"id": "club-pack"}` for a package made with the editors (`unknown_extension`, or `extension_read_only` for an uploaded one). The part's id within its package comes from its name, told apart from the package's other parts (`club-pack/club-tv`, `club-pack/club-tv-2`); files a copy brings get other names where the package has them already. The package keeps its name when a part is renamed.

**Logo for printouts.** Printouts of results, race evenings and series and the guests' sign-up poster show a logo at the top: the logo for printouts if an administrator set one, else the track profile's logo, else the light logo of the display's theme, else SlotPilot's. A certificate puts its design's own logo before all of them.

- `GET /api/settings/print` (experimental, no login) gives where the first two are served with a version that changes with every new file, or `null`: `{"logo": "/api/print-logo?v=…", "track_logo": "/api/tracks/home/logo?v=…"}`, where `track_logo` is the logo of the chosen track profile, as the snapshot's `track.logo`.
- `GET /api/print-logo` serves the image (`unknown_profile` without one).
- Administrators replace it with `PUT /api/print-logo`, the image as the body (JPEG, PNG, WebP or SVG, up to 25 MiB, stored as a track logo is), and delete it with `DELETE /api/print-logo`; both answer as `GET /api/settings/print`.

**Certificate designs.** Certificates are printed in one of the five designs built into SlotPilot (`classic`, `motorsport`, `minimal`, `retro`, `kids`) or in a design of the club's own, a part of an extension package (format on the handbook's page [Certificate format](https://element54.github.io/slotpilot/latest/reference/certificate-format.html)). All of this is experimental.

- **Read**, without a login and for pages of other sites too:
  - `GET /api/certificate-designs` lists the designs of the packages (`[{id, name, version, own, page, problem?}]`, sorted by id, `id` as `club-frame/club-frame`; `page` is `portrait` or `landscape`, missing for one with a `problem`); the built-in ones are not listed.
  - `GET /api/certificate-designs/{package}/{part}` gives one as it is drawn: `{id, name, version, own, design, files, other_files}`. `design` is the design as the manifest holds it with every default filled in (files as paths in the package), `files` the address of each file by its path (`/api/extensions/club-frame/files/images/frame.svg?v=…`), `other_files` the paths the package's other parts name, which a file cannot be put at.
  - An unknown id is `unknown_certificate_design`, one with a problem `certificate_design_unusable`.
- **Choose:** `GET /api/settings/certificates` gives the design that applies, `{"design": "retro"}`; a design of one's own chosen that is gone or has a problem gives `classic`, but stays chosen. Race control chooses with `PUT /api/settings/certificates` and `{"design": "club-frame/club-frame"}`: a built-in name, or the id of a design of a package without a problem (`unknown_certificate_design`, `certificate_design_unusable`; anything else of a form neither name nor id is `bad_request`). `design` used to be one of the five names only and is now a text; clients that send a built-in name go on working as before.
- **Make and change:** administrators make designs of their own, each in a package of their own, and change those; each answers the design as `GET /api/certificate-designs/{package}/{part}` gives it (the files' `?v=` changes with their content).
  - `POST /api/certificate-designs` with `{"name": "Club frame"}` makes one with the starter layout, with `"copy_of": "<id>"` a copy of another design with the files it names, also one of an uploaded package (201). A new package's id comes from its name, the design's id from the design's: `club-frame/club-frame` (then `club-frame-2/club-frame`).
  - `PUT /api/certificate-designs/{package}/{part}` with `{"name": …, "design": …}` replaces the name and the whole design (a design as read may be sent back changed); the files it no longer names are removed. A design of an uploaded package is `extension_read_only`.
  - `PUT /api/certificate-designs/{package}/{part}/files/<path>` with the file as the body puts an image (PNG, JPEG, WebP, SVG, up to 10 MiB) or a font (WOFF2, WOFF, TTF, OTF, up to 5 MiB) at a path such as `images/frame.svg`, its content fitting the extension; name it in the design after. `DELETE` on the same address takes out a file the design no longer names. A path another part of the package names is refused (`duplicate_path`).
  - What is not taken is `certificate_design_invalid` with `reason` and `field` as in the body (`name`, `design.fields[3].x`) or `file`; `unknown_certificate_design`, `certificate_design_unusable`, `too_large`. Delete a design's package with `DELETE /api/extensions/{package}`.

```sh
curl http://localhost:8080/api/certificate-designs
curl -X PUT -H "Authorization: Bearer $SLOTPILOT_TOKEN" -H 'Content-Type: application/json' \
  -d '{"design": "club-frame/club-frame"}' http://localhost:8080/api/settings/certificates
curl -X PUT -H "Authorization: Bearer $SLOTPILOT_TOKEN" --data-binary @frame.svg \
  http://localhost:8080/api/certificate-designs/club-frame/club-frame/files/images/frame.svg
```

**Layouts.** A layout is a race view of the club's own, made of blocks (the clock, the standings, the lane cards, …) placed on a grid, in up to three variants by the shape of the screen: a part of an extension package (format on the handbook's page [Layout format](https://element54.github.io/slotpilot/latest/reference/layout-format.html)). All of this is experimental.

- **Read**, without a login and for pages of other sites too:
  - `GET /api/layouts` lists them (`[{id, name, version, enabled, own, variants, problem?}]`, sorted by id, `id` as `club-tv/club-tv`; `variants` names those it has, `wide`, `tall`, `phone`, none for one with a `problem`).
  - `GET /api/layouts/{package}/{part}` gives one as it is drawn, also one that is off: `{id, name, version, enabled, own, layout, files, other_files}`. `layout` is the layout as the manifest holds it with every default filled in (images as paths in the package), `files` the address of each image by its path (`/api/extensions/club-tv/files/images/sponsor.png?v=…`), `other_files` the paths the package's other parts name.
  - An unknown id is `unknown_layout`, one with a problem `layout_unusable`.
- **What displays show:** `GET /api/views` gives `{revision, layouts, plugins}`: every layout that is on and has no problem as `GET /api/layouts/{package}/{part}` gives it, and every plugin that runs and has no problem (see Plugins below).
  - The status carries `views_revision`; when it differs from the `revision` you have, read `GET /api/views` again.
  - It changes with every layout made or changed, every package uploaded or deleted, every part switched, every approval of plugins, and a restored backup. It starts anew with each start of the service, so compare it for being different, not larger. A layout copied into the data folder by hand changes no revision.
- **Make and change:** administrators make layouts of their own, each in a package of their own, and change those; each answers the layout as `GET /api/layouts/{package}/{part}` gives it and changes the revision of the views.
  - `POST /api/layouts` with `{"name": "Club TV"}` makes one with the starter layout (the logo, the clock with the weather, the lane cards and the standings), with `"copy_of": "<id>"` a copy of another layout with the images it names, also one of an uploaded package, with `"layout": {…}` the layout given (not both; 201). It is on at once. A new package's id comes from its name, the layout's id from the layout's: `club-tv/club-tv` (then `club-tv-2/club-tv`; `TV` gives `tv-2/tv`).
  - `PUT /api/layouts/{package}/{part}` with `{"name": …, "layout": …}` replaces the name and the whole layout (a layout as read may be sent back changed); the images it no longer names are removed. Whether it is on stays. A layout of an uploaded package is `extension_read_only`.
  - `PUT /api/layouts/{package}/{part}/files/<path>` with the image as the body (PNG, JPEG, WebP, SVG, up to 10 MiB) puts it at a path such as `images/sponsor.png`, its content fitting the extension; name it in the layout after (blocks `image` and `logo`). `DELETE` on the same address takes out an image the layout no longer names. A path another part of the package names is refused (`duplicate_path`).
  - What is not taken is `layout_invalid` with `reason` and `field` as in the body (`name`, `layout.variants.wide.blocks[3].x`) or `file`; `unknown_layout`, `layout_unusable`, `too_large`. Switch a layout off and on with `PUT /api/extensions/{package}/parts/{part}/enabled`, delete its package with `DELETE /api/extensions/{package}`.

```sh
curl http://localhost:8080/api/views
curl -X POST -H "Authorization: Bearer $SLOTPILOT_TOKEN" -H 'Content-Type: application/json' \
  -d '{"name": "Club TV"}' http://localhost:8080/api/layouts
curl -X PUT -H "Authorization: Bearer $SLOTPILOT_TOKEN" -H 'Content-Type: application/json' \
  -d '{"enabled": false}' http://localhost:8080/api/extensions/club-tv/parts/club-tv/enabled
```

**Plugins.** A plugin is a part of an extension package: race views and blocks of the club's own in JavaScript, which the displays' browsers load from the service (format on the handbook's page [Plugin format](https://element54.github.io/slotpilot/latest/reference/plugin-format.html)).

A plugin runs while it is on and its package's plugins are approved. A new package's plugins are on but not approved; approving them (`PUT /api/extensions/{package}/approval` with `{"approved": true}`) lets the code of all of them run in the browser of every display, with the login of whoever looks at it, so approve only plugins you trust; each can still be switched off (`PUT /api/extensions/{package}/parts/{part}/enabled`).

All of this is experimental.

- **For administrators:** `GET /api/plugins` lists them (`[{id, package, name, version, enabled, approved, checksum, problem?, plugin, settings}]`, sorted by id, `id` as `lap-board/board`): `enabled` whether it is on, `approved` whether its package's plugins are approved, `checksum` the SHA-256 of its package's files, which names this version of its code; `plugin` what its manifest carries with every default filled in (`role`, `features`, `settings` the form of its settings, `views` each with its `id` among the race views, `blocks` each with its `type`), `null` with a `problem`; `settings` the values an administrator gave. `GET /api/plugins/{package}/{part}` gives one (`unknown_plugin`).
- **Settings:** `PUT /api/plugins/{package}/{part}/settings` with the value of every setting by its key (`{"club": "SRC", "units": "ms"}`) replaces them all and answers the plugin.
  - A text, a choice or a colour is a string, a number a number, a switch `true` or `false`; one left out, `null` or empty has its default.
  - A value its form does not take is `plugin_settings_invalid` with `field` the key and `reason` why (`required`, `too_long`, `below_min`, `unknown_choice`, `unknown_key`, …); a plugin with a problem is `plugin_unusable`.
  - The values are kept in the service's database, not in the package, so an export carries none, and every display gets them: a plugin of this version has no secret settings.
- **Log:** `GET /api/plugins/{package}/{part}/log` gives the plugin's last 1000 entries since the service started (`{entries: [{n, at, level, text, file?, line?, column?}]}`), `?after=<n>` only those after the number `n`: when its package was uploaded and its plugins approved, when it was switched and its settings changed, and the errors SlotPilot's own pages reported when the plugin's modules failed in an administrator's browser (`POST /api/plugins/{package}/{part}/log` with `{level, text, file?, line?, column?}`, only with an administrator's login from the service's own pages).
- **What displays get:** each plugin in `GET /api/views` is `{id, name, version, api, features, checksum, base, views, blocks, settings}`, with `settings` the values in effect (given, else the defaults). Its package's files are public at `base` (`/api/extensions/<package>/v/<checksum>/`) followed by their path in the package, for pages of other sites too, JavaScript modules as `text/javascript`, and may be kept for good (`immutable`): once the package's files change, its checksum does, and the old address names no file (`not_found`). A package none of whose plugins runs serves none.

```sh
curl -H "Authorization: Bearer $SLOTPILOT_TOKEN" http://localhost:8080/api/plugins
curl -X PUT -H "Authorization: Bearer $SLOTPILOT_TOKEN" -H 'Content-Type: application/json' \
  -d '{"club": "SRC"}' http://localhost:8080/api/plugins/lap-board/board/settings
```

**Themes.** Each page has a look: the theme of the display (the race views and what covers them) or of the interface (every other page). All of this is experimental.

- **Read**, without a login and for pages of other sites too:
  - `GET /api/appearance` gives both areas as a page applies them (`display`, `interface`: the theme with its colours per colour scheme, its fonts and images with the addresses of their files, `null` for the standard, also when the theme chosen is gone or has a problem), the choice as stored (`chosen`) and the `revision` of the look. The addresses are paths on the service (e.g. `/api/extensions/slotpilot-neon/files/images/logo-dark.svg?v=…`): a page of another site puts the service's address in front.
  - `GET /api/themes` lists the themes: `standard` first, then those built into SlotPilot (`slotpilot-neon`, `slotpilot-scanner`, `slotpilot-masters-of-the-circuit`), both with `builtin: true`, then those of the packages (`club-colours/club-colours`), each with `own` and its `problem` if it has one.
  - `GET /api/themes/{package}/{part}` gives one of a package, `GET /api/themes/{package}` the standard or a built-in one (`unknown_theme`, or `theme_unusable` for one with a problem).
- **Choose:** administrators send `PUT /api/settings/appearance` with `{"display": "slotpilot-neon", "interface": null}` (`null` or `standard` is the standard).
- **Follow changes:** the status carries `appearance: {display, interface, revision}` (the ids as chosen). When `revision` differs from the one you have, load `GET /api/appearance` again. It starts anew with each start of the service, so compare it for being different, not larger. A theme copied into the data folder by hand changes no revision.
- **Make and change:** administrators make themes of their own, each in a package of their own, and change those. Each of these answers the theme as `GET /api/themes/{package}/{part}` gives it and changes the revision.
  - `POST /api/themes` with `{"name": "Club colours", "copy_of": "slotpilot-neon"}` makes one (201). A new package's id comes from its name, never a reserved one; the theme's id from the theme's: `club-colours/club-colours`. `copy_of` copies another theme's values and the files it names, also one of an uploaded package; `standard` or none gives an empty one.
  - `PUT /api/themes/{package}/{part}` with `{name, light, dark, fonts: {text: {family, files: [{weight, style}]}}, background: {fit}}` replaces its name and values all at once: everything left out goes back to the standard. The theme's logos and background images stay, and so do the files of each font it names (files change through their slots); a font left out loses its files. A theme read with `GET` may be sent back changed.
  - `PUT /api/themes/{package}/{part}/files/{slot}` with the file as the body puts an image into `logo-light`, `logo-dark`, `background-light` or `background-dark` (up to 10 MiB and 8192 pixels a side), or a font file into `font-text-0` (`font-<text|numbers|headings>-<n>`, `n` from 0 to 15, up to 5 MiB, with `?family=&weight=&style=`). `DELETE` takes it out again.
- **Errors:** a value against the rules is `theme_invalid` with `field` (e.g. `dark.accent`) and `reason`; a theme of an uploaded package is `extension_read_only`.

The format of a package is on the handbook's page [Theme format](https://element54.github.io/slotpilot/latest/reference/theme-format.html), with the JSON schema [`schemas/slotpilot.extension.v1.schema.json`](https://github.com/element54/slotpilot/blob/main/schemas/slotpilot.extension.v1.schema.json).

```sh
curl http://localhost:8080/api/appearance
curl -X PUT -H "Authorization: Bearer $SLOTPILOT_TOKEN" -H 'Content-Type: application/json' \
  -d '{"display": "slotpilot-neon", "interface": null}' http://localhost:8080/api/settings/appearance
```

```sh
curl -X POST -H "Authorization: Bearer $SLOTPILOT_TOKEN" -H 'Content-Type: application/zip' \
  --data-binary @club-colours.zip http://localhost:8080/api/extensions
curl -o my-theme.zip -H "Authorization: Bearer $SLOTPILOT_TOKEN" \
  http://localhost:8080/api/extensions/standard/export.zip
```

**Presets.** A preset keeps the settings of a race view under a name. `GET /api/presets` lists them and `GET /api/presets/{slug}` gives one, without a login; race control and administrators make, change and delete them.

- **`in_menu`** is the box **Show in menu**: whether the side menu lists the preset under **Displays**. A write without it leaves it as it is (a new preset: not listed).
- **Revision:** the status carries `presets_revision`, which changes with every preset made, changed or deleted and with a restored backup; when it differs from the one you saw, read `GET /api/presets` again. Like `views_revision` it starts anew with each start of the service.
- **Drivers, teams and cars:** likewise `roster_revision` of the status changes with every driver, team or car made, changed or deleted, with an import and with a restored backup.
- **`settings`** is kept as the UI wrote it; the service does not read it, so older forms come beside the current one:
  - `design` is the id of the race view, such as `slotpilot-tv`, `slotpilot-tower` or `slotpilot-phone`; a preset saved by an earlier version names it by its old name, the id without `slotpilot-` (`tv`, `tower`, `phone` …), until it is saved again. Read both: the UI takes the old name as the view's id.
  - A preset saved before themes has the colour scheme in `theme` (`{"design": "tv", "theme": "dark", …}`), one saved since has it in `mode` and the display's own theme in `theme` (`{"design": "slotpilot-tv", "mode": "dark", "theme": "slotpilot-neon", …}`, `theme` `null` for the theme set for the display, `standard` for the standard). Read a preset without `mode` whose `theme` is `light` or `dark` as the old form.
  - `options` holds the view's own settings as an object of texts by key (`{"title": "Final"}`). It is there only when the view has own settings that differ from their defaults, which none of the views built in has, and older versions ignore it. A view's link carries them as `o.<key>=<value>`.
- **Links** of race views have the same parameters, `mode=light|dark` and `theme=<id>`; their path is the view's id, `/view/slotpilot-tv` (an old link by the old name, `/view/tv`, still opens the view). A link without `mode` follows the browser's colour scheme. An old link with `theme=dark` or `theme=light` no longer sets the colour scheme: write `mode=dark` instead. A `theme` that is missing or has a problem shows the theme chosen for the display.

**Names of runs.** Race control may name a run, e.g. "Club race December"; every result of the run (`run`: the heats of a race in heats and its overall result) shares the name.

- **Before the start:** the name of the next run is part of the setup every browser of race control shares. Set it with `{"type": "name_next_run", "name": "Club race December"}` (race control, over the WebSocket or `POST /api/commands`; at most 60 characters, trimmed, refused with `invalid` if longer; `""` or left out takes it away), at any time: it changes nothing of a run under way. The snapshot shows it as `next_run_name` (left out without one), and it is kept over a restart of the service. Every start that gives no name of its own, also from the buttons over a race view, names the run it begins with it, once it begins, after the start lights; a start that begins no new run, such as the next heat, leaves it unused. It stays for a restart and for a run discarded, which begin the run again under the same name, and `back_to_setup` empties it.
- **At the start:** the start command takes a name of its own as `{"type": "start", "name": "Club race December"}` (optional, same rules). It wins over the name of the next run and becomes it, so a restart keeps it; a start refused changes nothing.
- **Later:** `PUT /api/runs/{run}/name` (experimental, race control) with `{"name": "…"}` names a run that has a result saved or is under way, renames it, or with `""` or `null` takes the name away; it answers `{"run": …, "name": …}` (`unknown_result` for any other run, `name_too_long`).
- **Where it shows:** as `name` (`null` without one) in the results list and a result (`ResultSummary`, `SavedResult`), the run under way (`GET /api/run`), a replay (`GET /api/results/{id}/replay` and the WebSocket's `replay`), the records' laps, the best laps of the statistics of a driver, car or team (with the result's `kind` and `heat` beside it), the slide show's latest races, the results of a series, the sections of a race evening's overview and the runs of the log of commands.
- **Exports:** the file name gets it after the id, made of lowercase letters, digits and hyphens (`slotpilot-result-12-club-race-december.csv`); each CSV begins with a title row of the name alone (only for a run with a name); the JSON file has it as `name`, which the import into a series takes (a file without it reads as before).
- **Deleting** a run, or the last result of a run that is not under way, deletes its name.

**Drivers files.** `GET /api/drivers/export.json` writes files of version 4, with each driver's birth date and whether they are a guest; up to 0.2.0 it wrote version 3, which `POST /api/drivers/import` still takes.

**Importing a result into a series.** `POST /api/series/{id}/import` (experimental) refuses a file with 409 `ambiguous_driver` when a name in it may be several drivers and `drivers` does not say which; up to 0.2.0 it took the first of the name.

**Taking over the package of a series.** Another SlotPilot wrote it (`POST /api/series/{id}/package` there); taking it over needs race control and setup (`not_in_setup` otherwise). All of it is experimental.

1. `POST /api/series-packages` with the ZIP file as the body (`Content-Type: application/zip`, at most 2 GiB) checks it and answers 201 with the `id` of the upload, which is deleted an hour after it was last used, and its `content`: the series (`here` is the one it is here, or `null` for a new one) and every driver, car and team not known here yet. Each has `suggested`, the id of the one here with the same name, or `null` for a new one, and `candidates`; where `open` is `true` nobody can tell and a choice is needed. `GET` and `DELETE /api/series-packages/{id}` read it again and delete it.
2. `POST /api/series-packages/{id}/preview` with the choices tells what would change, without changing anything. In the choices everything is named by its `uuid` in the package, everything here by its id; what they leave out goes as suggested:

   ```json
   {
     "drivers": {"0c8d…": 12, "5e1f…": null},
     "conflicts": {"9a77…": "here"},
     "leave_out": ["77b0…"],
     "take_deleted": []
   }
   ```

   The answer lists the series, race days, results, drivers, cars, teams and race profiles with their `status`: `new`, `updated` (changed there only), `conflict` (changed on both sides: `conflict` says when and which side is preselected, the later one), `kept` (the state here stays, `reason` says why), `unchanged` or `deleted` (it was deleted here; not taken unless `take_deleted` names it). `taken` is what happens with these choices, `differences` what differs. The overall result of a race in heats, and the standings after its heats, are worked out anew from the heats that are here then: they are `updated` if that changes them, and a `conflict` only if both sides changed the overall result itself. What something taken over needs is `required` and cannot be left out: whoever a result or a field names, a driver's usual car. The results of a race day go with it. `notes` counts results brought in one by one before 0.4.0 that the package's take the place of (`results_replaced`), or that only look like one of its (`similar_results`: both are here then), and results deleted there that go on counting for their race days here (`still_count`), as they were driven here or at a third track; such a day is `kept` with the reason `deleted_there` unless something else of it changes.
3. `POST /api/series-packages/{id}/import` with `{"state": …, "choices": …}`, the preview's `state` and the same choices, makes a backup and takes it over, all or nothing. It answers the series here, the `backup` and the counts. It is refused if anything here changed since the preview (`series_package_outdated`) or a race day of the series is under way (`series_under_way`).

A photo or melody is named by its file in the package, `photos/….jpg` or `melodies/….mp3`, which `GET /api/series-packages/{id}/photos/….jpg` serves.

**Taking back a match.** A driver, car or team matched with one of another installation has `connected: true` in the lists (`GET /api/drivers`, `/api/cars`, `/api/teams`). `DELETE /api/drivers/{id}/connections`, and the same for cars and teams, takes away the UUIDs others know them by; nothing else changes at first. The next package with one of these asks again (`open`, with the one here among the `candidates`), also one of a third installation, until a choice says who it is (experimental, race control, also outside setup). If that is another one, every result of the package that came from another installation names that one from then on, and so do the entrants, the members of a team and a driver's usual car; the preview gives these as `updated`, and for a result the `differences` `drivers`, `cars` and `teams` with who it was (`only_here`) and is (`only_there`). What was driven here keeps whom it names, and so do the entrants of its race day and series.

**Teams in the overview of a race evening.** In `GET /api/evenings/{id}` (experimental) the `key` of a team put together for a race is made of its drivers' ids (`n3+7`), up to 0.2.0 of its name, so that two teams of the same name stay apart.

**The lap log.** `GET /api/laps` (experimental, race control) lists every lap driven on the track, newest first, also those of runs thrown away and those driven without a run (`kind` `free`, never with a driver).

- **Pages:** at most 500 laps each (`limit`); `older` of one page is `before` of the next, `null` on the last.
- **Filters** of the list, `GET /api/laps/totals` and `GET /api/laps/export.csv`: `from` and `to` (UTC, by when a lap ended), `track`, `lane`, `driver` (an id, or `unknown`), `car`, `kind`, `state` and `origin`. `GET /api/laps/passes` sums the passes that did not count by lane and reason.
- **Unknown is `null`**, never a guess. A lap with `laps` over 1 stands for laps known only by their number, so add up `laps` instead of counting entries.
- **Deleting:** `DELETE /api/laps?from=…&to=…` (administrators) deletes a period for good; `GET /api/laps/deletion` with the same period says before what would go. The totals carry what was deleted in `deleted`.

**Rain at random.** A race profile's `rain.random` gives average times in seconds: `average_dry_s` (from the start or the end of rain until it rains), `average_rain_s`, `shortest_rain_s` and `shortest_dry_s`; `null` is rain only when race control calls it. An average below its shortest time or below `warning_s` is refused (`invalid_profile`). `POST /api/races` and `PUT /api/races/{id}` still take the fields of 0.3.0 (`every_s`, `chance`, `shortest_s`, `longest_s`) and convert them to the averages that come closest; profiles are always given with the average times.

**The UUID of a profile.** The document of every track and race profile has `uuid`, which profile it is on every installation and whatever its name; its `id` is its file name here only. Clients read it and never set it: `POST` gives a new profile a new one, and `PUT` keeps the one the profile has, whatever is sent (an invalid one is refused with `invalid_profile`); it may be left out. Only the import (`POST /api/tracks/import`, `/api/races/import`) takes the file's, also when it replaces a profile, unless another profile here has it already: then a new profile gets a new one, and a replaced one keeps its own.

**The track of a result.** The `track` of a saved result has, besides `id` and `name`, the `uuid` of the track profile and its `lanes` in order, each with its `color` (`#rrggbb`) and, if known, `name` and `length_cm`: enough to show the result where the profile is not known. Results saved up to 0.3.0 and those of another race program have no lanes. For a result of a track here, `id` and `uuid` are those the track profile has now, also if it had others when the result was saved. The `id` of its `race_profile` is that of the race profile here also for a result that came with the package of a series; if there is none here, it is the UUID the profile has there. `GET /api/results/{id}` gives `own_track`, the id of the track profile here that it was driven on, or `null` for a track of another installation, whose `id` says nothing here, and `track_logo`, where the logo of the track is served with its version, or `null`: `/api/tracks/{id}/logo?v=…`, or `/api/foreign-tracks/{uuid}/logo?v=…` for a track of another installation that came with the package of a series. `export.csv` has the columns `track` and `track_uuid` before the laps. The statistics give a track of another installation by its own name and the id `foreign:` with its UUID, for results without one `foreign:` with its name as before; the filter `track` takes these ids and those of the track profiles.

**Names of penalties.** A penalty's `name` (the catalog entry it came from, or what it is for) has at most 60 characters, trimmed, in `give_penalty` over the WebSocket or `POST /api/commands` (refused with `invalid`) and in `POST /api/results/{id}/penalties` (`bad_request`); so has a name in a race profile's `penalties.catalog` that `POST /api/races`, `PUT /api/races/{id}` or the import saves (`invalid_profile`). Race profiles written before the limit are still read with longer names: such a name stays when its profile is changed or replaced by an import, and a penalty may be given with it while it is in the catalog of the race profile (the chosen one, or the result's).

**Penalties and corrections in a heat.** A penalty or correction given or taken back in a saved heat of a race in heats (`POST /api/results/{id}/penalties`, `POST /api/results/{id}/corrections` and their `DELETE`) also changes the overall result of its run and the standings after its heats (`standings_after`), worked out anew from all heats. The answer is the heat, with `overall` as `{"id": 12, "worked_out": true, "reason": null}`: the id of the overall result and whether it was worked out. If not, it is as it was, and `reason` is `heats_missing` (not all heats are saved) or `does_not_fit` (the saved heats do not give it, e.g. one of an older version with other rules). `overall` is `null` in every other answer, and if the run has no overall result.

**A result's race evening.** `GET /api/results/{id}` gives `evening`, the race evening whose section counts the result's run, as `{"id": 3, "name": "Club night", "section": 2}` (the section counted from 0), or `null`. One of a series also has `series` with the series' `name` and the `number` of its round. Every result of that run has it, the heats of a race in heats as well as its overall result; a run that a repeated section replaced, or of a deleted evening, has none. `GET /api/evenings/{id}` gives that evening.

**Planning race evenings.** (The UI calls a race evening a race day and its template a plan.) `GET /api/evenings` (experimental) lists every race evening, now also those planned (`started_at` is `null`), each with its `status` (`planned`, `cancelled`, `under_way`, `done`), its `title` and its `day` (date, track, who drives, plan and, for one of a series, the `round`). For race control:

- `POST /api/evenings/plan` plans 1 to 100 at once, all or none: of their own, or with `series` as rounds of that series.
- `PUT /api/evenings/{id}` changes one whole. Without `entrants` or `plan` it follows those of its series (`PUT /api/series/{id}/entrants` and `/plan`) until it begins; `own_entrants` and `own_plan` say whether it has its own.
- `PUT /api/evenings/{id}/cancelled` cancels it, `PUT /api/evenings/{id}/series` puts it into a series or, with `null`, takes it out; with `evening` (as `PUT /api/evenings/{id}` takes it) it is changed in the same step, all or nothing.
- `DELETE /api/evenings/{id}` deletes it with its round in its series; up to 0.3.0 the round stayed. The results stay either way. While its series is closed, it is refused with `series_closed` (409); up to 0.3.0 it was not.
- A race evening on a track of another installation, without a profile here, has `track` `null` and `day.foreign_track` with its `uuid` and `name` (left out otherwise); so has its round in `GET /api/series/{id}`. `GET /api/evenings/{id}` gives `track_logo` as a result has it. When planning or changing one, a `track` takes its place. Without `track`, `foreign_track` takes the UUID of one known here (`unknown_track` otherwise) or `null` for none; if it is left out, the evening stays on it.
- Every round of a series is one race evening, also one added with `POST /api/series/{id}/rounds`. One without a name of its own is headed `Day 1`, `Day 2` and so on in the series' CSV (`GET /api/series/{id}/export.csv`); up to 0.3.0 it was `Round 1`.

**Beginning a race evening.** `POST /api/evenings/{id}/begin` (experimental, race control) sets up a planned evening: `track`, `entrants` (who is there, with their cars) and `plan` are each as planned when missing. It is all or nothing; refused, nothing in setup changed. `POST /api/evenings/{id}/reopen` opens one that closed again, with `section` to repeat that one; not one driven on a track of another installation (`evening_driven_elsewhere`).

- The snapshot's `evening` has its `status` (`under_way`, or `done` once its last section was driven, until another run or evening begins), its `date`, its `track` (the id of the track profile, or `null`), the `series` with the round it is, and `problems`, a list of why its race does not count or its section could not be set up. Once it is `done`, `set_aside` is `true` as soon as something else is set up (left out before): SlotPilot's displays show the finished evening until then.
- Its final race goes to its round by itself. Setup has no choice of a series any more: `PUT /api/series/choice` of 0.3.0 is gone, assign a single race with `POST /api/series/{id}/assign` once it is saved. The snapshot's `series_choice` is now the series and round of the evening.

**The package of a race series.** `POST /api/series/{id}/package` (experimental, race control) answers a ZIP file that takes the series to another SlotPilot: with its race evenings, the drivers, cars and teams they name, every result of their runs, the tracks and the race profiles. [`schemas/slotpilot.series-package.v1.schema.json`](https://github.com/element54/slotpilot/blob/main/schemas/slotpilot.series-package.v1.schema.json) describes it. It is `POST` since the service notes which state of everything went out. While a race evening of the series is under way it is refused (`series_under_way`). The package holds names, photos, melodies and birth dates, so give it only to whoever may have them.

**Trying requests out.** The Swagger UI at `/api/docs` of your running service (e.g. http://localhost:8080/api/docs) sends the requests you try to that service, with your browser's login or a token entered under Authorize; the copy on GitHub Pages ([of the newest release](https://element54.github.io/slotpilot/latest/api/); each release has its own beside its handbook) only shows the reference. To find an operation, type a part of its path or of its group's name (e.g. `laps`) into **Filter by tag or path** above the list: the page holds only the operations in sight, so the browser's own search does not find the others.

Read the run under way and the saved results, without a login (`no_run` with 404 while nothing runs):

```sh
curl http://localhost:8080/api/run
curl http://localhost:8080/api/results
curl http://localhost:8080/api/results/1/export.csv
```

Start the chosen race with a race control token, then call chaos, which needs none:

```sh
curl -X POST -H "Authorization: Bearer $SLOTPILOT_TOKEN" -H 'Content-Type: application/json' \
  -d '{"type": "start"}' http://localhost:8080/api/commands
curl -X POST -H 'Content-Type: application/json' -d '{"type": "chaos"}' http://localhost:8080/api/commands
```

Follow the race live, in JavaScript (a browser, or Node.js 22 or later, which has `WebSocket` built in):

```js
const ws = new WebSocket('ws://localhost:8080/ws');
ws.onmessage = ({ data }) => {
  const msg = JSON.parse(data);
  if (msg.type === 'snapshot') {
    const rows = msg.standings.map((s) => `lane ${s.lane + 1}: ${s.laps} laps, best ${s.best_lap_ms ?? '-'} ms`);
    console.log(msg.state, (msg.elapsed_ms / 1000).toFixed(1), 's |', rows.join(' | '));
  } else if (msg.type === 'announcements') {
    for (const event of msg.events) console.log('event:', event.kind);
  }
};
```

A stream overlay is a page of another site, e.g. a browser source in the streaming program. It reads the WebSocket and the public endpoints without a login; the browser sends no cookies. Its pause button works only if an administrator has allowed the page's address (e.g. `http://overlay.local:3000`) on the **API tokens** page, and only with an API token of race control in `Authorization: Bearer`, which anyone who opens the page can read. Since a browser cannot send that header on a WebSocket, the page sends commands with `fetch` to `POST /api/commands`:

```html
<!doctype html>
<meta charset="utf-8">
<title>Race overlay</title>
<p id="record"></p>
<pre id="standings"></pre>
<button id="pause">Pause</button>
<script>
  const service = 'http://192.168.1.20:8080'; // where SlotPilot runs
  const token = 'sp_…'; // an API token with the role race control, for the button only
  const show = (id, text) => (document.getElementById(id).textContent = text);

  // Public: no login, no token.
  fetch(`${service}/api/records`)
    .then((answer) => answer.json())
    .then((tracks) => show('record', tracks.map((t) => `${t.track.name}: ${t.fastest.time_s} s`).join(', ')));
  const ws = new WebSocket(`${service.replace('http', 'ws')}/ws`);
  ws.onmessage = ({ data }) => {
    const msg = JSON.parse(data);
    if (msg.type === 'snapshot') {
      show('standings', msg.standings.map((s) => `lane ${s.lane + 1}: ${s.laps} laps`).join('\n'));
    }
  };

  // Race control: only from an address allowed on the API tokens page, with the token.
  document.getElementById('pause').onclick = async () => {
    const answer = await fetch(`${service}/api/commands`, {
      method: 'POST',
      headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
      body: JSON.stringify({ type: 'pause' }),
    });
    if (!answer.ok) console.warn('refused:', (await answer.json()).type.split('#')[1]);
  };
</script>
```

Replay saved result 1 for your own client at twice the speed, then steer it without a login; it stops at its end, paused (a jump beyond the end goes there):

```js
const ws = new WebSocket('ws://localhost:8080/ws?replay=1&speed=2');
ws.onmessage = ({ data }) => {
  const msg = JSON.parse(data);
  if (msg.type === 'replay' && msg.replay) {
    const { at_ms, length_ms, snapshot, events } = msg.replay;
    console.log(`${at_ms} of ${length_ms} ms`, snapshot.state, ...events.map((e) => e.kind));
  } else if (msg.type === 'error') {
    console.log('refused:', msg.code);
  }
};
// After 5 s on at 4 times the speed from the second minute, after 10 s paused.
setTimeout(() => ws.send(JSON.stringify({ type: 'replay_control', at_ms: 60000, speed: 4 })), 5000);
setTimeout(() => ws.send(JSON.stringify({ type: 'replay_control', paused: true })), 10000);
```

Or look at a single moment of it, one minute in (`length_ms`, `parts` and the `snapshot` then):

```sh
curl 'http://localhost:8080/api/results/1/replay?at_ms=60000'
```

Show the sample race paused at its first scene, as previews of the race views do:

```js
const { scenes } = await (await fetch('http://localhost:8080/api/preview/sample')).json();
const ws = new WebSocket(`ws://localhost:8080/ws?replay=0&at_ms=${scenes[0].at_ms}&paused=true`);
```
<!-- ANCHOR_END: body -->
