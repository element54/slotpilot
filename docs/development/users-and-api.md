# Users and the API

How users, logins and roles work, how the HTTP API is described (OpenAPI) and how programs log in with API tokens.

## Overview

People log in with a local user name and password and get a session cookie; programs log in with API tokens that administrators make. Where the code lives:

- `slotpilot-store` keeps users, sessions, tokens and settings in the SQLite database.
- The server's `auth.rs` checks passwords and roles, and every endpoint reads the caller's login the same way, whether cookie or token.
- The HTTP API under `/api/` is described by an OpenAPI specification made from the code (`openapi.rs`), from which the UI's types are generated; tests hold the code to the conventions below.
- The UI mirrors the roles in `ui/src/lib/permissions.ts` to show and hide controls and menu entries.

Sections:

- [Users and logins](#users-and-logins): the database, the UUIDs of what goes to other installations, passwords and sessions, the first administrator, API tokens and credentials, race control open to everyone, roles, and the side menu, the analysis page and the paths of the app's pages.
- [HTTP API description](#http-api-description): making the specification, the types in the UI, conventions, errors, stability, tests, WebSocket messages, security schemes, CORS and commands over HTTP.
- [API tokens page](#api-tokens-page): where administrators make and revoke tokens.

## Users and logins

Users log in with a password; what they may do depends on their role. Programs use API tokens with a role instead, and administrators may open race control to everyone.

### The database

`slotpilot-store` keeps the SQLite database (`db.rs`: `Database`):

- A new database gets `BASE_SCHEMA`, the tables as SlotPilot 0.1.0 left them (schema version `OLDEST_VERSION`, 9), with the rows 0.1.0 put in; then the `MIGRATIONS` since, by `PRAGMA user_version`, only ever appended.
- The migrations of the versions before 0.1.0 were folded into `BASE_SCHEMA`: a database of schema version 1 to 8 is refused (`DbError::TooOld`, with the hint to start 0.2.0 on it once first; a backup holding one is `backup_too_old`), and so is one of a version this SlotPilot does not know (`TooNew`).
- Code per module, e.g. `users.rs`, `settings.rs`.
- `tests/installed.rs` reads what SlotPilot 0.1.0 wrote. Its data in `tests/data/v0.1.0/` (made as [testing.md](testing.md#store-files-and-databases-of-installed-versions) describes):
  - its default profiles and the full example track profile as its writer saved them;
  - an exported result with a penalty and a correction;
  - a database at schema version 9 with users, drivers, a car, a team, a lane, a preset, results and the command log.

  The profiles load and stay as they are, the result reads and matches its schema, the database migrates and reads, and gets the schema of a new database. So do a database of 0.2.0 (schema version 12, `tests/data/v0.2.0/schema.sql`) and one of 0.3.0 (19, `tests/data/v0.3.0/schema.sql`); version 13 added the drivers' birth dates, and version 19 gives the remembered devices of the Cockpit-XP connectors their new ids (`COCKPITXP_IDS` in `device_pins.rs`), so their pins stay known, version 20 marks the laps of the lap log off pace, and version 21 makes race evenings plannable and gives every round of a series one (`PLANNED_EVENINGS` in `evening_plan.rs`, [Planned evenings](results.md#planned-evenings)), and version 23 joins those evenings with the rounds their race was assigned to by hand (`EVENINGS_ASSIGNED_BY_HAND`), and version 24 gives everything that can go to another installation a UUID ([UUIDs](#uuids-changes-and-deletions)), and version 25 lets a race day be on a track of another installation ([Tracks of other installations](series-package.md#tracks-of-other-installations)), and version 26 keeps the race profiles that are the same as one here, the files a package still has to put in place and the matches taken back ([Taking it over](series-package.md#taking-it-over)); a restored backup goes through the same migrations.

### UUIDs, changes and deletions

A driver, car, team, series, race day or result that goes from one installation to another and back is recognised by a UUID, never by its name. `identity.rs` keeps it and what a preview needs to know. The ids the database assigns stay what the program and its API go by; the UUIDs are neither in the API nor in the export files of drivers and cars.

- **Its own UUID** (`uuid`): random (version 4), given when the item is made, by the migration to what was there (`UUIDS`), and never changed by editing. One made from another installation's takes over theirs right after it is made, in the same `atomically` step (`give_uuid`).
- **Further UUIDs** (`add_uuid`, `further_uuids`, `remove_uuid`, `disconnect` for all of an item, which [stay noted as dropped](series-package.md#who-is-who)): the same driver, car or team made on several installations, as race control matched them. `item_of_uuid` finds an item by any of its UUIDs; one UUID is of at most one item of its kind (`UuidError::Taken`). `items_of_uuids` answers more than one item when what is one elsewhere is several here.
- **A race day** is an evening: a round of a series and its evening are one and share the UUID of the evening, which outlives the round when it leaves the series (`evening_of_round`). An evening that takes the place of one only planned has that one's UUIDs as further ones, and its versions, so whoever knows the planned one finds it; an evening that began and is replaced stands alone with its own.
- **The last change** (`changed_at`, UTC): made, edited or driven here. `None` is not known: not changed since the update that brought this. Saving without a change is none. Members of a team, the name of a run and the round of an evening count as changes of the team, the results and the race day; what the lap log notes on a result does not. What is taken from another installation keeps their time (`set_changed_at`, last of all, since every change sets it to now).
- **Which state is newer** (`identity/lineage.rs`): between more than two installations neither the time of a change nor the state last sent can tell. So every state of an item that is sent has a random version id, and the item carries the versions it went through (`Versions`, the latest last, at most `MAX_VERSIONS`, 200) into the file. The hash of its content at the latest version stays here and tells whether it was changed since.
  - `versions_to_send` when a file is written: an item changed since its latest version, or never sent, gets a new one.
  - `changed_where` when one is read: `Nowhere`, both have the same content; `Here`, their latest version is among the ones here, so they have nothing newer; `There`, the latest here is among theirs and nothing was changed here since; `Both` else, also for items never exchanged: somebody has to decide.
  - `settle_versions` once the item is written, with what became of it (`Taken`): the item then has the versions of both. Where one of two states was chosen over the other, keeping the one here gives it a new version, so everyone else takes it without being asked; where theirs was taken, their latest is the latest here. Nothing is noted for an item left undecided.
  - A list cut off at its limit, or a backup restored, leads at worst to a question, never to a state lost unasked.
- **The hash** (`content_hash`) is of the item in the form it has in the file ([the package of a series](series-package.md#the-format)), and never compared with one made elsewhere:
  - without the time of its last change, its versions, its further UUIDs and any id of the database;
  - what it refers to named by the UUID it has here, so what comes from there is translated first;
  - a field added later left out while it has its default, or all sent before looks changed.
- **Deletions** (`deleted_here`): when an item with a UUID, its own or a further one, was deleted here. It is forgotten once an item with that UUID is here again. Results of a run thrown away and what an undone data import takes with it count as deleted too.

The tables: `items` (kind, id and last change), `item_uuids`, `deleted_items` and `item_versions`. **Triggers** on the tables of the items keep the first three, so nothing written past the functions of a module is missed, a cascade of a foreign key included. Two things to mind:

- A migration that makes one of these tables anew drops its triggers and has to make them again, and one that drops a column has to drop the trigger naming it first; a new column that is part of the item goes into its trigger.
- Photos, car images and melodies are files the database does not see: whoever writes or removes one calls `mark_changed`.

A restored backup brings its UUIDs along. One from before this version gets new ones: installations that already know its items by the old ones are matched again.

### Passwords, sessions and refused logins

The server's `auth.rs` hashes passwords (Argon2id), makes session tokens (stored as SHA-256 hashes) and checks roles.

- A refused login is logged with the user's stored name only when that user exists, else as "an unknown user" (`Auth::refused_login`), so a password typed into the name field or a forged log line never reaches the log.
- The login throttle (`LoginThrottle`: a few free attempts per client, then waits doubling up to a minute):
  - counts an IPv6 client by its /64 network and an IPv4 address in IPv6 form as that address;
  - keeps at most `MAX_CLIENTS` (4096), forgetting the one longest quiet first.

`api.rs` is the JSON HTTP API under `/api/`, used by the client `Api` in `ui/src/lib/api/`:

- `me`, `setup`, `login`, `logout`, `me/password`, `users`;
- `settings` for administrators (how long a new login lasts, 1 hour to 30 days, set on the login settings page `/login-settings`, `ui/src/LoginSettingsPage.svelte`).

The login is the `slotpilot_session` cookie (`HttpOnly; SameSite=Strict`).

The login form is `ui/src/AuthForm.svelte` (also the first administrator's form, `mode="setup"`). When the service refuses a login, it empties the password field and puts the focus there, keeping the name; a login that did not reach the service (`network`) and the first administrator's form keep what was typed (`retypePassword` in `ui/src/lib/authForm.ts`).

### The first administrator and a forgotten password

Until the first administrator exists, every address (race views and presets too) shows only the page that creates them: `main.ts` mounts `ui/src/SetupPage.svelte` (logic in `ui/src/lib/setup.ts`) when `/api/me` says `setup`. After it the address asked for opens.

Race control, profile selection and simulated passes need a login (administrator or race control); watching does not.

`slotpilot-server reset-password <username>` (`cargo run -p slotpilot-server -- reset-password <username>` in a checkout) resets a forgotten password:

- It works on the service machine with or without the service running, and does not start it.
- It prints a new random password and ends all of that user's sessions.

### API tokens

Programs log in with API tokens instead. `api_tokens.rs` in the store keeps per token:

- id, name, role;
- the SHA-256 hash of the secret (never the secret);
- created at and by whom (the user's name);
- last used, optional expiry.

Times are kept as Unix seconds. `Auth::create_token` makes a token as `sp_` and 64 hex digits (256 random bits), answered once.

### Credentials

A request's credential is the token of an `Authorization: Bearer` header if there is one, else the session cookie. Every endpoint reads a login through `credential` in `api.rs`; `session_token` only reads the cookie for it.

- A bearer header wins even when its token fails (then there is no login).
- Only API tokens go as bearer and only session tokens in the cookie.
- `Auth::caller` tells them apart by form and gives a `Caller` (a `User`, or the `ApiToken` with its role), so every endpoint takes both through the same `require`/`require_role`.
- A token not revoked and not expired has its role exactly as a session would, and its use is written at most once a minute (`last_used_at`).

### Race control open to everyone

The login settings (`/api/settings`, `open_race_control`, kept as the `open_race_control` setting, `on` or else off; a checkbox with a warning on the login settings page) can open race control to everyone.

- Then `Auth::require`/`require_role` give a request without a valid login `Caller::Anyone`, through `Auth::caller_or_anyone`: race control's role, no name.
  - `giver` is `None`, so the command log and the event log keep `by: null`, shown as without a login, as chaos without one.
- `caller` itself and `status` stay about real logins.
  - `/api/me` answers `logged_out` with `open_race_control`, which `roleOf` in `permissions.ts` turns into race control.
  - `pageAllowed`/`menuFor` take `loggedIn` so login stays offered and the account page does not.
- What needs more than race control answers `unauthorized` to `Anyone`, not `forbidden`, and so do `login_only` cases.
- `POST /api/commands` and the WebSocket use `caller_or_anyone` too, the WebSocket only if the upgrade came from a page of the service or a program (`websocket_open_counts`), never from a page of another site.

### What only a person may do

- What only a person may do answers `login_only` (403) to a token: changing one's own password and managing tokens (so a token cannot make others).
- That holds a token of race control to its role; **an administrator's token is as powerful as an administrator**. It may create users and set their passwords and roles (`require_admin`, not a login), and restore a backup, and so get a login of its own, with which it may do everything `login_only` keeps from it. Give one only to a program you trust as you trust an administrator.
- `logout` ends only a cookie's session.
- `GET /api/me` answers `{state: token, token: {id, name, role}}` for a token.

### Token API

`token_api.rs` serves (tag `tokens`, experimental):

- `GET`/`POST /api/tokens`: `POST` takes `{name, role, expires_in_days}` (1–3650 days or never, `invalid_expiry`) and answers `{token, secret}`.
- `DELETE /api/tokens/{id}` (`unknown_token`).

- A revoked token counts no more from the next request or WebSocket command on.
- Expired tokens stay listed (`expired`) until revoked.
- A backup carries the tokens in the database: after a restore the backup's tokens count, ones made since do not and ones revoked since come back.

### Same-origin rule and the WebSocket

- `same_origin_only` refuses changing requests whose `Origin` is another site unless they carry a bearer header (a foreign page cannot send a token without knowing it, while its browser would add the cookie).
- Every browser gets the WebSocket's snapshots and status.
- A message that changes something is accepted only if the upgrade request brought a valid login with a sufficient role (`websocket_credential`):
  - an API token as `Authorization: Bearer` from anywhere, which browsers cannot send;
  - or the session cookie only from pages of the service.
- It is checked again for each message (`app/commands.rs` gets the caller's role; refused messages get the error `unauthorized`).
- After login or logout the UI opens a new WebSocket.
- Pages of other sites may show the app's pages in a frame: their content security policy has no `frame-ancestors` and there is no `X-Frame-Options` ([architecture.md](architecture.md#the-content-security-policy-of-the-pages)). The session cookie is `SameSite=Strict`, so a page framed by another site has no login: it shows what everyone may see.

### Roles

What each role may do is in `required_role` in `app/commands.rs` and the `Auth` methods. `ui/src/lib/permissions.ts` mirrors it for showing and hiding controls.

Each variant of `ClientMessage` ends its doc comment, which becomes its description in the component `Command`, with the role `required_role` gives (`Role: none.` or `Role: race control.`). `every_command_says_the_role_it_needs` checks one message of each kind against both, so a new command needs a sample there.

### Side menu

The race control app's pages sit in a collapsible side menu (`ui/src/SideMenu.svelte`, `ui/src/lib/menu.ts`), which starts as this browser left it, else open unless the window is narrow or low (`initialMenuOpen`, `LITTLE_ROOM_FOR_MENU`), in four foldable sections, in this order, each with foldable groups by task (`layout` in `menu.ts`):

1. `public` (**Public**): **Race** and **Set up a display**, then the groups `evaluation` (**Evaluation**: **Results**, **Records**, **Statistics**, **Event log**) and `competitions` (**Competitions**: **Series & race days**);
2. `views` (**Displays**): the presets marked for the menu (`in_menu`), by name, each a link to `/preset/<slug>` with the icon of its view; without one the section is left out ([ui.md](ui.md#presets-in-the-menu));
3. `race_control` (**Race control**), flat: **Drivers**, **Teams**, **Cars**, **Sign-up**, **Race profiles**, **Slide show**, **Race control log**;
4. `admin` (**Admin**), only in groups:
   - `track_devices` (**Track & devices**): **Track profiles**, **OSRP devices**, **Test track profile**, **Test connector**;
   - `access` (**Access**): **Users**, **Login**, **API tokens**;
   - `output` (**Appearance & output**): **Extensions**, **Results & printing** (`result_settings`), **Speech output**;
   - `system` (**System**): **Network**, **Browser settings**, **Backup**, **Data import**, **Service**.

Below the sections come **Handbook** (`/docs/` in a new tab) and **About SlotPilot** (`lastEntry`, [ui.md](ui.md#about-page)). The menu's foot holds the account (name and role, a link to **Change password**) and **Log out**, or **Log in**; then the interface language and the colour scheme switch (`SideMenu.svelte`).

In every section the loose entries come before the groups, so an entry is never read as part of the group above it (a test holds every section to it). Section titles are in capitals; a group's title is written as is, and its entries are indented with a thin line on the left (`SideMenu.svelte`). Both fold as `details.fold` (`app.css`).

Views, admin and the admin groups start folded (`foldedByDefault`); the public groups start open.

- The browser keeps what was opened or closed (`menu-folds` in `localStorage`), and whatever holds the page shown opens on load. `parseFolds` drops folds the menu no longer has (the groups `settings` and `tools` of older versions), so the next fold stored leaves them out.
- The menu itself starts as this browser left it (`menu` in `localStorage`, `open` or `closed`, read by `initialMenuOpen`), else open on wide screens only.
- Each role sees only the pages it may open: `pageNeeds` names the action each page needs (`null`: anyone), `pageAllowed` checks it with `can` of `permissions.ts`, and `menuFor` drops the entries not allowed, then empty groups and sections.
- A request a page makes that is refused with `unauthorized` or `forbidden` (`loginMayHaveChanged`, through `failureText`) has the app read the login again (`onloginchange`), so a login that expired asks to log in again and a role another administrator lowered takes the menu and the page with it. The users page asks before administrators lower their own role (`lowers` of `permissions.ts`).

### The analysis page

The analysis (`/analysis?result=<id>`, `ui/src/AnalysisPage.svelte`, `analysisUrl` and the shaping of the result in `ui/src/lib/analysis.ts`) is a page of the app, not a race view.

- It has no menu entry: it opens from the results and the log.
- The lines have the colours of the lanes. Drivers of a qualifying by turns may share a lane: from the second on `lineDashes` gives each a dash of its own, in the legend, too.
- Without a result the results open, and old `/view/analysis` links open the chooser.

### Paths

Pages are links with paths of their own (`/results`, `/track-test`, …, `/` for the race; `pageUrl` and `placeFromPath` in `menu.ts`), so the same menu works in the race views.

- The service answers every path whose last part has no dot, outside `/api` and `/ws`, with the app's `index.html` (`ui.rs`).
- Race views and presets have paths too (`/view/<id>` with the id of a view such as `slotpilot-tv`, `/preset/<slug>`; see [race views](ui.md#race-views)).
- Old `?page=`, `?view=` and `?preset=` links are not read any more.

## HTTP API description

The HTTP API is described in an OpenAPI specification made from the code, so the description cannot drift from the routes served; tests hold every endpoint to a set of conventions.

### Making the specification

`openapi.rs` makes an OpenAPI 3.1 specification from the code with `utoipa` and `utoipa-axum` and serves it public at `GET /api/openapi.json` (title SlotPilot, the workspace version).

Swagger UI is at `/api/docs` (`utoipa-swagger-ui` with `vendored`):

- Its files are built into the binary, no download while building. They come from Swagger UI's release archive in `crates/slotpilot-server/third-party/swagger-ui/`, a crate that stands in for the one on crates.io, which carries an older Swagger UI; its README says how to raise it.
- The online validator is off, `validator_url("none")`, so the page loads nothing from the internet.
- Its filter is on (`filter(true)`), by tag or a part of the path, not by summary. From 150 operations on, Swagger UI keeps only those in sight in the page, so the browser's own search does not find the others.
- The API page of the online docs has the same settings in `docs/user/online/swagger-initializer.js`; `the_online_docs_set_up_swagger_ui_alike` checks them.

How a module is described:

- A described module hands out an `OpenApiRouter` built with `routes!`. Its handlers carry `#[utoipa::path]` (path, tag, responses) and the types they take and give `ToSchema` (doc comments become descriptions).
- `main.rs` merges those routers (with their states) into the one passed to `openapi::serve`, so the specification is made from exactly the routes served.
- Every HTTP module is described. Each has `routes()` (the described `OpenApiRouter` without its state, which `openapi::specification()` merges for tests) and `router(state)` (with `same_origin_only` and the state, merged in `main.rs`).
- Per-route layers go on the `routes!` result (`UtoipaMethodRouterExt::layer`).
- A body limit above axum's default (2 MiB) goes on through `large_bodies` in `api.rs` with the least role the route's changes need, never as a `DefaultBodyLimit` of its own.
  - It checks the caller's login before anything reads the body (`GET` and `HEAD` pass, since photos and logos are served to everyone at the same path), so that nobody without the role can make the service take in, hold or parse a large body. A refused request gets `unauthorized` or `forbidden` whatever its body.
  - The module's `router(state)` adds `login_check(auth)`; without it such a route answers `internal`.
  - `raised_body_limits_check_the_login_first` fails for a `DefaultBodyLimit` anywhere else. The guests' sign-up takes no login and bounds its uploads itself.
  - Routes that take the bare `Body` (firmware, extension packages, backups) read it themselves, after the same check.

### Types in the UI

The UI's types of the HTTP API are generated from the specification, never written by hand:

- `schemas/openapi.json` is a checked-in copy of the specification.
  - The test `the_specification_file_is_up_to_date` in `openapi.rs` fails when it is stale.
  - `UPDATE_OPENAPI=1 cargo test -p slotpilot-server the_specification_file` writes it anew, which a version bump needs too, since it carries the version.
- `pnpm gen:api` in `ui/` turns it into `ui/src/lib/api-types.ts` with `openapi-typescript` (a dev dependency) and `--default-non-nullable false`, so a field with a default stays optional.
  - Prettier formats the result.
  - It is checked in and never edited.
- `ui/src/lib/api/` exports the names the rest of the UI uses as aliases of the generated components and checks request bodies with `satisfies Schemas['…']`.
  - `Api` in `client.ts` is the client: one class with a method per request and the private `#request` and `#send`, which send a request through the fetch it was made with (`#fetch`) and read its answer or refusal. A module per area of the API (`users.ts`, `roster.ts`, `results.ts`, `controllers.ts`, …) holds the area's aliases, constants and helpers. `index.ts` exports what the rest of the UI uses. The tests are a file per area, with the fake fetch they share in `testApi.ts`.
  - The aliases: `type Schemas = components['schemas']` (`schemas.ts`), then `export type Driver = Schemas['Driver']`; parts by indexed access, `Required<…>` for an input whose optional fields the UI always sends.
  - `profiles/` (the profile files) and `wiring.ts` (the controller's levels, features and pins) do the same.
  - So does `about.ts`, which imports `./api-types.ts` with its extension because the build scripts read it with Node's module resolution.
- The WebSocket's messages are components of the same specification (see [WebSocket messages](#websocket-messages)), so `pnpm gen:api` makes their types too.
  - `protocol.ts` exports the names the UI uses (`Snapshot`, `Status`, `Standing`, `ClientMessage` = `Command`, …) as aliases of them, with the runtime helpers (`isRace`, `parseServerMessage`) beside them.
  - Type tests in `protocol.test.ts` hold the message kinds and race control's button commands (`RaceCommand`) to the specification.

[testing.md](testing.md#the-openapi-file-and-the-generated-types) has the steps after a change to the API.

### Conventions

Checked by `the_specification_is_valid`:

- One tag per area (`about`, `auth`, `users`, `tokens`, `results`, `records`, `laps`, `statistics`, `series`, `evenings`, `slideshow`, `signups`, `run`, `race`, `drivers`, `cars`, `teams`, `profiles`, `presets`, `preview`, `speech`, `diagnostics`, `controller`, `backup`, `extensions`, `themes`, `layouts`, `views`, `plugins`, `certificates`, `service`, `settings`), each listed with a description in `ApiDoc`.
- An `operation_id` in camelCase that reads well in generated clients (`listDrivers`, `getResult`).
- A doc comment whose first line is the summary and whose description ends with the role needed (`Role: none.`, `Role: any login.`, `Role: race control.`, `Role: administrator.`).
- Every status code that can occur, with its error codes in the description (`NeedsLogin` and `OtherSite` in `openapi.rs` are the shared 401/403 sets).
- Binary bodies are content types without a schema (photos, melodies, WAV, ZIP); CSV and SVG are strings; voice uploads `multipart/form-data`.

### Optional fields and objects

- In answers an `Option` field is either always sent (serde writes `null`: `#[schema(required = true)]`) or left out when empty (`skip_serializing_if`: `#[schema(nullable = false)]`).
  - It is never described as optional and nullable, which utoipa does by default.
  - `answer_fields_are_either_required_or_never_null` checks every component only answers use, with its enum variants and array items (request bodies may take a field missing or `null`).
- A JSON object of any members is `schema_with` a function giving `additionalProperties: true` (as a preset's settings), not `value_type = Object`, which generators read as an object that holds nothing.
- Renamed DTOs keep their wire shape and get a clear component name with `#[schema(as = …)]`.
- Avoid `#[serde(flatten)]` of a `deny_unknown_fields` type in an answer (it becomes an `allOf` no answer matches) and write the fields out.

### File formats

The file formats of `schemas/` (track and race profile, result, drivers and cars files) are not described again.

- `file_schema!` marker types (`TrackProfileFormat`, `RaceProfileFormat`, `ResultFormat`, `DriversFormat`, `CarsFormat`) stand for them in `body =` and `value_type =`.
- `finish` puts the hand-written schemas in as components (`TrackProfile`, `RaceProfile`, `RaceResult`, `DriversFile`, `CarsFile`) without `$schema`.
- Each `$defs` entry becomes a component of its own in camel case (`TrackProfileLane`, `RaceProfileChangeBreach`, …) with the references rewritten.

Write those schemas so generators read them: next to `properties`, put a rule of required fields (`anyOf`/`oneOf` of `required` only) inside `allOf`, or split the variant, since TypeScript generators otherwise widen the type to anything.

### Store types

Types of `slotpilot-store` in requests and answers derive `ToSchema` behind the store's feature `openapi` (`#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]`, `utoipa` an optional dependency). The server enables it, as it does for `slotpilot-cc-osrp` (`Transport`).

The API uses such types directly rather than a DTO copy of the same shape. `slotpilot-core` stays without `utoipa`.

### Errors

Every error answer of the API is a problem after RFC 9457 (`Problem` in `api.rs`, the component `Problem`), sent as `application/problem+json` (`PROBLEM_JSON`):

```json
{"type": "https://element54.github.io/slotpilot/latest/reference/errors.html#unknown_driver",
 "title": "Unknown driver", "status": 404, "detail": "No driver with that id."}
```

- `type` is `ERRORS_URL#<code>` (`ErrorCode::type_url`): the code's heading on the handbook's page `reference/errors.md`, under `latest/` so that it stays the same from version to version. There is no field with the bare code and no `instance`.
- `title` is the code's fixed English title, `status` its HTTP status, `detail` an English sentence on the case, or else the code's meaning. Both texts are for logs and other programs; the UI shows its own texts per code, only after that of `invalid_profile` the rule the service names in `detail` (`ApiError.detail`, `apiErrorText`).
- Optional fields: `retry_after_s` (with `too_many_attempts`, together with the `Retry-After` header), `file` (the file the problem is in), `reason` (a word for programs, where a code has several reasons) and `field` (the field whose value is not taken).
- The WebSocket keeps its own error message, `{"type": "error", "code": …}` (`WsErrorCode`), since `type` there is the kind of every message. Its codes are on the same handbook page, in a section of their own.

The codes:

- They are defined once with their HTTP status, title and meaning in the `error_codes!` list in `api.rs` (`ErrorCode`, e.g. `UnknownDriver = (NOT_FOUND, "Unknown driver")` under its doc comment; the component `ErrorCode` lists each with status and meaning). A code has exactly one status.
  - `ui/src/lib/api/errors.ts` takes the list from the generated types and keeps every code in a record the compiler checks, with a text per code in the i18n catalogues. `problemCode` reads the code from `type`: a `type` of another address, an unknown code or a body that is no problem reads as `internal`.
- A new code also gets its heading `### <code>` with status and meaning on `docs/user/src/reference/errors.md`; `the_handbook_explains_every_code` fails while one of the API or the WebSocket has none (or the page has one too many).
- Name every code an answer may carry in backticks in its description.
  - `finish` (`error_bodies`) gives every answer of status 400 and up the problem as `application/problem+json`, its `type` narrowed to the codes named.
  - `every_error_answer_is_a_problem` fails for an error answer that names none or a code of another status.
- Handlers answer errors with `ApiError`.
  - `ApiError::Code(code)` answers the code with its meaning as `detail`.
  - `with_detail`, `with_file`, `with_reason` and `with_field` add the details to any `ApiError` (`ApiError::Refused`), e.g. `ApiError::Code(ErrorCode::InvalidProfile).with_file("tracks/home.json").with_reason("type_mismatch")`.
  - They take JSON bodies as `Result<Json<T>, JsonRejection>` and turn the rejection into `ApiError` with `?` (`bad_request`, or `too_large` over the body limit).
  - They map other rejections they take themselves by status (`Result<Bytes, BytesRejection>` for a photo, `MultipartError` for a voice) to their own codes.
  - Never take a bare `Json<T>`, whose rejection is plain text with 415 or 422.
- What axum still answers on its own under `/api/`, `json_errors.rs` turns into the problem with the code for its status (every error answer there that is no problem yet) (`bad_request`, `too_large`, `not_found`, `method_not_allowed`; `ui.rs` answers any path under `/api/` 404).
  - These are a path or query parameter that does not parse, a form that is none, a body over a limit, no such endpoint, a method not taken.
  - It wraps the HTTP side in `main.rs` inside CORS.

### Stability

Every operation carries `extensions(("x-stability" = json!("stable")))` or `"experimental"` in its `#[utoipa::path]` (shown in Swagger UI, `show_extensions`), and `every_operation_says_how_stable_it_is` fails without one.

- `stable` promises that from 1.0 on a change that breaks programs comes only with a new major version, announced before (before 1.0, with a new minor version).
- `experimental` may change or go in any release.

The info description and `docs/API.md` say the same in the same words.

Which to choose:

| Choose | For | Such as |
|---|---|---|
| `stable` | what other programs are likely to build on and what is unlikely to change soon | reading the run, results and their exports, records, about, the specification, login, users, drivers, cars, profiles, presets |
| `experimental` | what is still moving or serves the service's own pages | diagnostics, the connector test, latency, OSRP devices, backup, API tokens, teams, settings and voices, speech and its preparation, penalties and corrections of saved results, which follow race control's commands, extensions, themes, plugins and the look, previews |

When unsure, `experimental`, since a promise is easier to give later than to take back.

### Tests

- `the_specification_is_valid`: what utoipa made reads back as `utoipa::openapi::OpenApi`, every schema is valid JSON Schema 2020-12 and its references resolve, unique operationIds, tags, summaries and roles.
- `profiles_and_results_match_their_components`: the default profiles against the embedded schemas.
- Per module `answers_match…` tests check real answers with `openapi::assert_matches` (`jsonschema`, a dev-dependency).
- `every_route_is_described` finds every route the code adds by a path literal of its own (`.route("/api/…", …)`, `.nest`, `…_service`; outside comments and tests), which bypasses the specification.
  - It fails for any but the WebSocket (`/ws`, no part of the HTTP API) and the handbook (`/docs`).

### WebSocket messages

The WebSocket's messages are components too (`ServerMessage`, `Snapshot`, `Status`, `Announcement`, `WsErrorCode`, …, listed in `ApiDoc`). `answer_fields_are_either_required_or_never_null` treats them as answers, and tests check hand-built and real messages against `ServerMessage` with `openapi::assert_matches`.

### Security schemes

`finish` (`security` in `openapi.rs`) adds `cookieAuth` (apiKey in the cookie `slotpilot_session`) and `bearerAuth` (http bearer).

- Every operation whose description does not say `Role: none.` gets both as alternatives (`security: [{cookieAuth: []}, {bearerAuth: []}]`); public ones none.
- `LOGIN_OPTIONAL` (`getMe`, `runCommand`) also gets `{}`, a login taken but not needed.
- `operations_that_need_a_login_take_the_cookie_or_a_token` holds it to the role lines, so Swagger UI's Authorize sends a token with its calls.

### CORS

`cors.rs` (`tower-http`) handles requests from pages of other origins in two ways.

**Public reads.** `GET` and `HEAD` on the endpoints anyone may read without a login answer with `Access-Control-Allow-Origin: *` and never `Access-Control-Allow-Credentials`. Preflight requests there allow only `GET` and `HEAD`. These endpoints are `PUBLIC_READS`:

- the specification, about;
- results with their exports, records, statistics;
- the race series with their tables and exports and the points schemes;
- the race evenings with their templates, overviews and exports;
- the slide show with its images;
- the run under way;
- driver photos, car images, winner melodies of drivers and teams and track profile logos;
- speech and voices, QR codes, the address for displays;
- the presets and a preset by slug;
- the sample race of the previews;
- a guest's sign-up form, status, codes and Wi-Fi QR code;
- the certificate settings, the print settings and the logo for printouts, the certificate designs and a design;
- the layouts and a layout, and the race views of packages displays read (`/api/views`);
- the look: the theme per area, the themes and a theme, and the files of extension packages (fonts, images, the modules of plugins), also by checksum.

**Allowed origins.** Besides, administrators allow web addresses (origins) whose pages may call every endpoint under `/api/` with any method.

- `GET`/`PUT /api/settings/cors` (`{origins}`):
  - kept as the `cors_origins` setting (the store's `settings.rs`), at most 32 (`MAX_ORIGINS` in `cors.rs`);
  - each normalised by `normalize_origin` to what browsers send in `Origin`, else `invalid_origin`;
  - by a user's login only, `login_only` for a token, so a token of race control cannot widen where it is used (an administrator's can, by way of a login of its own, see [What only a person may do](#what-only-a-person-may-do)).
- The list is on the API tokens page (`ui/src/CorsOrigins.svelte`), each change saved at once.
- A request from such an origin gets that exact origin back (`AllowOrigin::exact`).
  - Preflight allows every method and header (the headers asked for named back, `AllowHeaders::mirror_request`, since browsers never take `*` to cover `Authorization`).
  - Still never credentials: such pages must use an API token, since `same_origin_only` keeps refusing the cookie from another site.
- The middleware (`cross_origins`, with the `Auth`) reads the list from the database for each cross-origin request, so a restored backup's list applies at once.

Every other endpoint and method from other origins gets no CORS headers.

A new public endpoint goes into `PUBLIC_READS`, one needing a login never. A test in `cors.rs` holds both ways:

- every `GET` of the specification whose description ends with `Role: none.` to the list (exceptions, with their reason, in `NOT_PUBLIC_READS`: `/api/me`);
- every listed one to such a `GET`.

### Commands over HTTP

`command_api.rs` serves `POST /api/commands` (tag `race`, `runCommand`, experimental, since the commands move with the WebSocket). For each request it:

1. takes the WebSocket's message (`ClientMessage`, `ToSchema` as the component `Command`, a `oneOf` with a fixed `type` and no discriminator; what it holds derives `ToSchema` too, e.g. `Penalty`, `Correction`, `MiniRace` from the store);
2. runs it through `App::command` (which `App::handle` calls after parsing) with the caller as its `Sender` (`Sender::of`: the role and the name of the login, from the session cookie or an API token);
3. answers 204.

- `probe_ack` is refused (`websocket_only`, 400).
- Chaos needs no login.
- `same_origin_only` applies.

A refusal keeps the WebSocket's `ErrorCode` under the HTTP code of the same name, mapped explicitly in `refusal`. The WebSocket's `ErrorCode` (`protocol/messages.rs`, the component `WsErrorCode`) is an enum apart from the HTTP `ErrorCode`, since `bad_message` is named otherwise on the wire.

| WebSocket code | HTTP answer |
|---|---|
| `bad_message` | `bad_request` (400) |
| `unauthorized` | `unauthorized` (401) without a login, `forbidden` (403) with a role too low |
| `unknown_lane`, `unknown_profile`, `unknown_driver`, `unknown_car`, `unknown_team` | 404 |
| `driver_twice`, `invalid`, `mark_too_large` | 400 |
| `not_allowed`, `not_connected`, `not_simulated`, `chaos_switch_on`, `not_ready`, `no_entrants`, `drivers_without_lane`, `no_profiles`, `update_running`, `import_running` | 409 |

A new WebSocket code needs a mapping there and its HTTP code named in the operation's answers (`every_refusal_keeps_its_code_and_is_described`).

The UI keeps sending its commands over the WebSocket.

## API tokens page

Administrators make and revoke API tokens on a page of their own.

The page is `/api-tokens` (administrators; `ui/src/TokensPage.svelte`, logic in `ui/src/lib/tokens.ts`):

- the tokens in a `DataTable`;
- a form at `/api-tokens/new` (name, role, expiry from `expiryChoices`);
- the new secret shown once above the table with a copy button, a warning and an example call (the secret is selected for copying by hand where the clipboard is unavailable, plain HTTP on the LAN);
- revoking through `confirmDialog` (danger);
- a hint how programs send a token, linking to `/api/docs`.
