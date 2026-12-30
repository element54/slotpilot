# Errors

This page lists the codes of SlotPilot's errors and what they mean, for programs that use its [API](api.md).

## Problems

When the HTTP API under `/api/` refuses a request, it answers with an error status and a problem as the body (Problem Details for HTTP APIs, [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457)), as `application/problem+json`:

```json
{
  "type": "https://element54.github.io/slotpilot/latest/reference/errors.html#unknown_driver",
  "title": "Unknown driver",
  "status": 404,
  "detail": "No driver with that id."
}
```

- `type` says what went wrong: the address of the code's entry on this page. The code is the part after `#`; compare either the whole address or the code. The address stays the same from version to version.
- `title` is a short English title, the same for every answer with the code.
- `status` is the HTTP status of the answer. Each code has exactly one.
- `detail` is an English sentence on this case, or else what the code means.
- Some problems carry more: `retry_after_s` (after how many seconds to try again, with `too_many_attempts`, as the `Retry-After` header says too), `file` (the file the problem is in), `reason` (why, as a word for programs, where a code has several reasons) and `field` (the field whose value is not taken).

`title` and `detail` are for logs and for people reading them; a program decides by the code, and the SlotPilot UI shows texts of its own in its language.

## Codes of the API

Each code with its HTTP status and what it means, in alphabetical order. Each operation of the API lists the codes it may answer, in the [OpenAPI specification](api.md). Besides, any operation may answer `internal`, `bad_request` for a path or query parameter that does not parse, and `too_large` for a body over its limit.

### ambiguous_driver

**409 Conflict.** Several drivers may be the driver of the imported file, by the name: race control has to say who it is.

### backup_failed

**500 Internal Server Error.** The backup before an import, or before taking one back, could not be made, so nothing was changed. The log says why, e.g. a full disk.

### backup_too_large

**413 Content Too Large.** The backup is larger than the service accepts.

### backup_too_new

**409 Conflict.** The backup was made by a newer SlotPilot.

### backup_too_old

**409 Conflict.** The backup was made by a SlotPilot before 0.1.0, whose database this version no longer brings up to date. Restore it into SlotPilot 0.2.0 first and make a new backup there, or restore a backup of 0.1.0 or later (see [Updating from a version before 0.1.0](../operations/updates.md#updating-from-a-version-before-010)).

### bad_request

**400 Bad Request.** The request is not as expected: its body (e.g. not the expected JSON), a path or a query parameter.

### builtin_theme

**409 Conflict.** The standard theme and the themes built into SlotPilot can be neither changed nor deleted; copy one to change it.

### catalog_unavailable

**502 Bad Gateway.** The Piper voice catalogue on the internet cannot be read.

### certificate_design_invalid

**400 Bad Request.** A certificate design, its name or a file put into it is not taken. `field` names the value in the body of the change (`name`, `design.paper`, `design.fields[3].x`, `design.background.file`), `file` the file, and `reason` says why, with the reasons of [extension_invalid](#extension_invalid), mostly:

- `bad_value`, `bad_color`, `unknown_value`, `bad_family`, `unknown_family`, `unknown_placeholder`;
- `bad_id`: an id of a field;
- `bad_manifest`: a design that is not an object;
- `missing_file`: a file named that was not put into the design first, or a file taken out that the design still names;
- `forbidden_file`: a path that is no image or font; `wrong_file_kind`, `bad_path`, `unsafe_path`;
- `type_mismatch`: content that does not fit the path's extension; `image_too_large`.

### certificate_design_unusable

**409 Conflict.** The certificate design has a problem and can be neither chosen nor printed; `reason` says which, as the list of extensions does.

### chaos_switch_on

**409 Conflict.** A chaos switch is on: nothing starts or resumes until it is off.

### correction_not_allowed

**409 Conflict.** This kind of result takes no corrections: practice and the overall result of a race in heats.

### device_busy

**409 Conflict.** The OSRP devices page is still working with a device, which a connector test would cut off: try again in a moment.

### device_in_test

**409 Conflict.** A connector test has the OSRP device found, or one that may be it: it can be managed again once the test is over.

### device_not_read

**502 Bad Gateway.** The device was asked for its inputs and outputs, but could not be opened or did not say; `reason` names why, as a device's `error` does in the status, e.g. `port` or `no_answer`.

### device_refused

**502 Bad Gateway.** The device refused or did not answer.

### download_running

**409 Conflict.** A voice download runs already.

### driver_twice

**400 Bad Request.** A driver is listed twice in a team or among the drivers of the next run.

### drivers_without_lane

**409 Conflict.** More drivers are chosen than the track has lanes, and this kind of run would leave some out. Choose a race profile with heats, take drivers out or start a practice.

### empty_name

**400 Bad Request.** A name must not be empty.

### evening_driven_elsewhere

**409 Conflict.** The race day was driven on a track of another installation, so it is not opened again here.

### evening_finished

**409 Conflict.** The race day is finished.

### evening_not_planned

**409 Conflict.** The race day is not planned any more: it began, its race was driven or it was cancelled.

### evening_open

**409 Conflict.** Another race day is open: finish it first.

### evening_run_under_way

**409 Conflict.** A run of the race day is under way.

### extension_exists

**409 Conflict.** An extension package with this id is in the data folder already; upload it again with `?replace=true` to replace it.

### extension_invalid

**400 Bad Request.** The extension package breaks a rule of the package format. `reason` says which, as a word for programs, and `file` names the file of the package and `field` the value of the manifest, where known:

- the archive: `not_a_zip`, `too_many_entries`, `unpacked_too_large`;
- a file: `file_too_large`, `image_too_large`, `unsafe_path` (a path that leaves the package, or a link), `bad_path`, `duplicate_path` (two paths that differ only in case), `forbidden_file` (a type the package may not hold, such as `.js` in a package without a plugin), `type_mismatch` (content that does not fit the extension), `unreadable`;
- the manifest: `no_manifest`, `bad_manifest`, `wrong_format`, `api_too_new` (made for a newer SlotPilot), `kind_unsupported` (parts of a kind this version does not know), `api_mismatch` (a package with a plugin made for another version of the extension interface), `feature_missing` (a plugin that asks for something this version cannot do yet, such as code in the service or HTTP requests: `field` names what), `bad_id` (also a part's id given twice in the package), `id_mismatch`, `reserved_id` (an id that belongs to SlotPilot, such as `standard` or one starting with `slotpilot-`);
- a theme, layout, certificate design or plugin, named in `field` by its place in the manifest (`themes[0].dark.accent`): `unknown_value`, `bad_color` (colours only in hex), `bad_family`, `unknown_family`, `bad_value`, `unknown_placeholder` (a text of a certificate design that names a placeholder the format does not know, or has a brace without its partner), `missing_file`, `wrong_file_kind` (see [Theme format](theme-format.md#checks), [Layout format](layout-format.md#checks), [Certificate format](certificate-format.md#checks) and [Plugin format](plugin-format.md#checks)).

The same reasons are the `code` of a package's `problem` in the list of packages.

### extension_kind_unsupported

**400 Bad Request.** An extension package with parts of a kind this version of SlotPilot does not know, e.g. one added by a later version.

### extension_last_part

**409 Conflict.** The part is the last of its extension package: removing it would leave the package empty, so it goes only with the whole package (`delete_package=true`).

### extension_not_switchable

**409 Conflict.** The part of the extension package cannot be switched off and on: only layouts and plugins can, not themes or certificate designs; or the package has no plugins to approve.

### extension_read_only

**409 Conflict.** The theme, layout or certificate design belongs to an uploaded package, not to a package made here: it can be copied into a new package or one made here, not changed. Nor can a part be added to or removed from such a package.

### firmware_on_trial

**409 Conflict.** The OSRP device still runs the firmware of its last update on trial: it takes another only once it kept that one (or restarted).

### forbidden

**403 Forbidden.** The role may not do this, or the request comes from another site.

### foreign_configuration

**409 Conflict.** The OSRP device holds a configuration that is not SlotPilot's, e.g. of another program: it is left as it is.

### image_too_large

**413 Content Too Large.** The firmware image is larger than the service or the device takes.

### import_records_damaged

**500 Internal Server Error.** What an earlier data import brought cannot be read any more, so nothing was changed: going on would delete its races. The log names the number of that import. Take it back, which still works if it is the only one damaged, or restore a backup.

### import_running

**409 Conflict.** Data of another race program or the package of a series is being imported, or an import taken back: nothing starts and no second import runs until it is over.

### import_too_large

**413 Content Too Large.** The files for a data import are larger, or more, than the service accepts.

### internal

**500 Internal Server Error.** Something went wrong in the service; its log says what.

### invalid

**400 Bad Request.** The settings do not make a valid race, e.g. a mini race of 0 laps.

### invalid_backup

**400 Bad Request.** The file is not a SlotPilot backup, or a broken one.

### invalid_backup_settings

**400 Bad Request.** The settings of automatic backups are not usable: a time that is not `HH:MM`, fewer than 1 or more than 1000 to keep, or a folder that is not an absolute path.

### invalid_birth_date

**400 Bad Request.** A birth date is a real date, written as `YYYY-MM-DD`, not before 1900 and not in the future.

### invalid_device_name

**400 Bad Request.** A name the OSRP device would not take: longer than 32 bytes, or with a quote, a backslash or a control character.

### invalid_display_address

**400 Bad Request.** An address for displays must be `http://` or `https://`, a host and maybe a port, nothing else.

### invalid_evening

**400 Bad Request.** A race day has 1 to 40 sections, each with a race profile, and its date is `YYYY-MM-DD`; 1 to 100 race days are planned at once.

### invalid_expiry

**400 Bad Request.** An API token expires after 1 to 3650 days, or never.

### invalid_import_choice

**400 Bad Request.** What was chosen for a data import does not go together. `reason` says why: `no_day`, `unknown_key` (a name or track that is not in the files), `name_circle` (a name is the same as itself), `unknown_driver`, `unknown_team`, `unknown_track`, `track_not_clear` (too little is known of the track for a track profile) or `records` (they need a track profile and a shortest lap time).

### invalid_import_source

**400 Bad Request.** The files uploaded cannot be read as the source format chosen. `reason` says why: `files_missing`, `several_copies` (the same files in several folders), `bad_archive`, `still_in_use` (the other program is still running), `encrypted` or `damaged`; `file` names the file, if it is one.

### invalid_lap_time

**409 Conflict.** The lap time must be above 0 and end before the next lap does.

### invalid_laps

**409 Conflict.** Laps to add or take off must not be 0 nor leave fewer than none.

### invalid_lifetime

**400 Bad Request.** A login must last from 1 hour to 30 days, in whole hours.

### invalid_name

**400 Bad Request.** The name of a user or API token must not be empty, longer than 40 characters or hold control characters.

### invalid_origin

**400 Bad Request.** A web address must be `http://` or `https://`, a host and maybe a port, nothing else; at most 32.

### invalid_profile

**400 Bad Request.** The profile breaks a rule of its file format; `detail` names the rule.

### invalid_result_file

**400 Bad Request.** Not a valid `slotpilot.result` file.

### invalid_roster

**400 Bad Request.** The file is not a roster file of drivers and cars, or a broken one.

### invalid_scale

**400 Bad Request.** A car's scale is 1:1 to 1:1000.

### invalid_scheme

**400 Bad Request.** A points scheme gives points for at most 100 places, at most 10000 points each, bonuses too.

### invalid_series

**400 Bad Request.** A series drops at most 100 results, and a race day's date is `YYYY-MM-DD`.

### invalid_series_package

**400 Bad Request.** The file is not the package of a series, or a damaged one. `reason` says why: `bad_archive` (no ZIP archive, or a damaged one), `not_a_package` (an archive of something else) or `bad_content` (a file in it does not have what it should); `file` names the file in it, if it is one.

### invalid_series_package_choice

**400 Bad Request.** What was chosen for the package of a series does not go together. `reason` says why: `open` (it has to be said who or what it is), `unknown_item` (the package has no such driver, car or team to say it of), `unknown_target` (nobody and nothing here has that id) or `same_target` (two of the package would be the same here); `field` is the UUID in the package.

### invalid_setting_value

**400 Bad Request.** A value the device's setting does not take.

### invalid_short_name

**400 Bad Request.** A short name has exactly 3 characters, without spaces.

### invalid_signup

**400 Bad Request.** What a guest entered is not taken: no first name, a name, maker or model over 40 characters (a spoken name over 60), control characters, or a new car without maker and model.

### invalid_signup_hours

**400 Bad Request.** The sign-up opens for 1 to 72 hours.

### invalid_slideshow

**400 Bad Request.** Slide show settings with a kind of slide twice or a time out of range.

### invalid_svg

**415 Unsupported Media Type.** An SVG image the service cannot read as SVG or make safe: not well-formed XML, no `svg` drawing, or a document type that declares entities.

### invalid_voice

**400 Bad Request.** The uploaded files are no Piper voice (a `.onnx` model and its config).

### invalid_wifi

**400 Bad Request.** The Wi-Fi's name must have 1 to 32 bytes, its password 8 to 63 characters (or none for an open network), without control characters.

### last_admin

**409 Conflict.** The last administrator cannot be deleted or demoted.

### last_profile

**409 Conflict.** The last track or race profile cannot be deleted.

### layout_invalid

**400 Bad Request.** A layout, its name or an image put into it is not taken. `field` names the value in the body (`name`, `layout.variants.wide.columns`, `layout.variants.wide.blocks[3].x`, `layout.variants.tall.blocks[1].image`), `file` the image, and `reason` says why, with the reasons of [extension_invalid](#extension_invalid), mostly:

- `bad_value`, `unknown_value`;
- `bad_manifest`: a layout that is not an object;
- `missing_file`: an image named that was not put into the layout first, or an image taken out that the layout still names;
- `forbidden_file`: a path that is no image; `bad_path`, `unsafe_path`;
- `type_mismatch`: content that does not fit the path's extension; `image_too_large`.

### layout_unusable

**409 Conflict.** The layout has a problem and can be neither shown, changed nor copied; `reason` says which, as the list of extensions does.

### login_only

**403 Forbidden.** Only a user's login may do this, not an API token.

### mark_too_large

**400 Bad Request.** A metre lap entered is no mark of the track: its track profile says how many marks a lap has, and the largest is one less.

### melody_too_large

**413 Content Too Large.** The melody is larger than the service accepts (2 MiB).

### method_not_allowed

**405 Method Not Allowed.** The endpoint does not take this method; `Allow` lists those it takes.

### name_taken

**409 Conflict.** A user of this name exists already.

### name_too_long

**400 Bad Request.** A name is longer than allowed.

### no_entrants

**409 Conflict.** A race in heats needs at least one driver.

### no_osrp_device

**409 Conflict.** No OSRP device answers on the serial port opened: something else is plugged in there, or nothing that speaks OSRP yet.

### no_profiles

**409 Conflict.** The profile folder has no usable track or race profile.

### no_relay

**409 Conflict.** The lane has no relay in the track profile.

### no_run

**404 Not Found.** Nothing runs: no live result.

### no_such_lap

**409 Conflict.** The entry has no such lap to correct.

### no_wifi

**404 Not Found.** No Wi-Fi is set for the sign-up.

### not_allowed

**409 Conflict.** The command does not fit the state of the race now.

### not_connected

**409 Conflict.** The track controller is not connected.

### not_countable

**409 Conflict.** Practice, a heat or a mini race counts for no series.

### not_found

**404 Not Found.** No such endpoint.

### not_in_setup

**409 Conflict.** Only in setup, not while a run is under way or offered for recovery.

### not_latest_correction

**409 Conflict.** Only the latest correction of an entry still in force can be taken back.

### not_ready

**409 Conflict.** The race profile starts a race or heat only once every lane with a driver is ready, and some are not: race control starts all the same with `anyway`.

### not_simulated

**409 Conflict.** The simulator is not the track's controller.

### not_update_image

**409 Conflict.** The firmware image cannot be sent as an update, e.g. an image of the Arduino Due linked to be flashed by cable.

### nothing_to_replay

**409 Conflict.** The saved result has nothing to play back: an overall result of a race in heats whose heats are not saved (imported, or deleted).

### old_firmware

**409 Conflict.** The OSRP device runs a firmware of an older OSRP, which SlotPilot no longer speaks: update it over USB with the firmware's own tool.

### old_osrp_image

**409 Conflict.** The firmware image is one of an older OSRP, which SlotPilot no longer speaks.

### own_account

**409 Conflict.** Administrators cannot delete their own account.

### password_too_long

**400 Bad Request.** The password is longer than allowed.

### password_too_short

**400 Bad Request.** The password is shorter than allowed.

### penalty_not_allowed

**409 Conflict.** This kind of penalty does not exist in this kind of result.

### penalty_revoked

**409 Conflict.** The penalty was already taken back.

### photo_too_large

**413 Content Too Large.** The photo is larger than the service accepts.

### plugin_settings_invalid

**400 Bad Request.** A value given for a setting of the plugin is not taken. `field` names its key and `reason` says why:

- `required`: a required setting without a default has no value;
- `too_long`: a text longer than its setting allows;
- `not_a_number`, `below_min`, `above_max`;
- `step`: a number that is not the setting's smallest value, or 0, plus a whole number of steps;
- `not_hex`: no colour in hex; `no_opacity`: a partly transparent colour where the setting takes none;
- `unknown_choice`: none of the options;
- `wrong_type`: a value of another kind than the setting's, such as a number for a text;
- `unknown_key`: the plugin has no such setting.

### plugin_unusable

**409 Conflict.** The plugin has a problem, so its settings cannot be changed; `reason` says which, as the list of extensions does.

### profile_device

**409 Conflict.** The OSRP device found is the one the chosen track profile uses: manage it as that one, never through a session of its own.

### profile_exists

**409 Conflict.** A profile with this id exists already.

### profile_in_use

**409 Conflict.** The chosen profile cannot be deleted.

### run_under_way

**409 Conflict.** The result belongs to the run under way; race control changes it.

### serial_only

**409 Conflict.** Only over a serial link (USB): a firmware update.

### series_closed

**409 Conflict.** The series is closed: open it again to change it.

### series_package_outdated

**409 Conflict.** Something here was changed since the preview of the package, or other choices were sent than it showed. Nothing was imported; a new preview shows how it is now.

### series_package_too_large

**413 Content Too Large.** The package of a series is larger, or has more in it, than one may: 2 GiB, also unpacked.

### series_package_too_new

**409 Conflict.** A newer SlotPilot wrote the package of the series: update this one first.

### series_too_large

**409 Conflict.** The series has more than the package of one may hold: at most 1000 race days, 5000 drivers, 20000 results and 2 GiB of files.

### series_under_way

**409 Conflict.** A race day of the series is under way: finish it first.

### setup_done

**409 Conflict.** The first administrator exists already.

### shutting_down

**409 Conflict.** The service stops or restarts already.

### signup_closed

**410 Gone.** Guests cannot sign up now: race control closed the sign-up, or the link is from an earlier opening.

### signup_decided

**409 Conflict.** The sign-up was accepted, merged or rejected already.

### speech_busy

**503 Service Unavailable.** Too many announcements wait to be spoken; try again later.

### speech_failed

**503 Service Unavailable.** The text was not spoken; `reason` says why: `timeout` (not done in time), `error` (the speech engine failed) or `paused` (the entry of the speech table failed several times and is skipped until a check by the service, made every minute, goes well).

### speech_unavailable

**503 Service Unavailable.** The service has no speech engine or no voice for the language; with `entry`, that entry of the speech table has none, or only the voice of an entry before it.

### test_not_running

**409 Conflict.** No connector test runs.

### test_running

**409 Conflict.** A connector test runs already.

### text_too_long

**400 Bad Request.** The text to speak is longer than the service accepts.

### theme_invalid

**400 Bad Request.** A value of the theme, its name or a file put into it is not taken. `field` names it, as in the manifest (`dark.accent`, `fonts.text.family`, `name`, `logo.light`, `fonts.text.files[0].file`), and `reason` says why, with the reasons of [extension_invalid](#extension_invalid): mostly `bad_value`, `bad_color`, `unknown_value`, `bad_family`, `unknown_family`, `missing_file` (a font file described that was not put into its slot first), `type_mismatch` (a file that is not an image or font as its slot wants), `file_too_large` and `image_too_large`.

### theme_unusable

**409 Conflict.** The theme has a problem and cannot be used; `reason` says which, as the list of extensions does.

### too_large

**413 Content Too Large.** The request body is larger than the service accepts.

### too_many_attempts

**429 Too Many Requests.** Too many failed logins; `retry_after_s` says when to try again.

### too_many_signups

**429 Too Many Requests.** Too many sign-ups in the last hour or at the same time, from this device or in all; try again later.

### too_many_slide_images

**409 Conflict.** The slide show has as many own images as it may (50).

### unauthorized

**401 Unauthorized.** No valid login.

### unknown_backup

**404 Not Found.** No backup file of the service has this name.

### unknown_car

**404 Not Found.** No car with that id.

### unknown_certificate_design

**404 Not Found.** No certificate design with that id: no part `<package>/<part>` of that kind of an extension package. The five designs built into SlotPilot are no packages.

### unknown_correction

**404 Not Found.** The result has no such correction.

### unknown_driver

**404 Not Found.** No driver with that id.

### unknown_entry

**404 Not Found.** The result has no such entry to penalise.

### unknown_evening

**404 Not Found.** No race day with that id.

### unknown_evening_template

**404 Not Found.** No stored plan with that id.

### unknown_extension

**404 Not Found.** No extension package with that id in the data folder.

### unknown_import

**404 Not Found.** No data import with that id; it may have been taken back.

### unknown_import_format

**404 Not Found.** There is no source format with that id.

### unknown_lane

**404 Not Found.** The track has no such lane.

### unknown_layout

**404 Not Found.** No layout with that id: no part `<package>/<part>` of that kind of an extension package (the race views built into SlotPilot are no packages).

### unknown_penalty

**404 Not Found.** The result has no such penalty.

### unknown_plugin

**404 Not Found.** No plugin with that id: no part `<package>/<part>` of that kind of an extension package.

### unknown_preset

**404 Not Found.** No view preset with that slug.

### unknown_profile

**404 Not Found.** No track or race profile with that id.

### unknown_race_profile

**404 Not Found.** A race profile of the race day's plan does not exist: change the plan or put the profile back.

### unknown_result

**404 Not Found.** No saved result with that id.

### unknown_round

**404 Not Found.** The series has no race day with that round id.

### unknown_scheme

**404 Not Found.** No saved points scheme with that id.

### unknown_section

**404 Not Found.** The race day has no section with that index.

### unknown_series

**404 Not Found.** No race series with that id.

### unknown_setting

**404 Not Found.** The OSRP device has no setting with that key.

### unknown_signup

**404 Not Found.** No sign-up with that id or token (decided ones are kept a week).

### unknown_slide_image

**404 Not Found.** No image of the slide show with that number.

### unknown_speech_entry

**404 Not Found.** The speech table has no entry of the service with that id that is on; it may just have been changed.

### unknown_team

**404 Not Found.** No team with that id.

### unknown_theme

**404 Not Found.** No theme with that id: neither the standard, nor one built into SlotPilot, nor a part `<package>/<part>` of that kind of an extension package.

### unknown_token

**404 Not Found.** No API token with that id.

### unknown_track

**404 Not Found.** The track profile of the race day does not exist: choose another or put it back. For `GET /api/foreign-tracks/{uuid}/logo`: no such track of another installation is known here, or it has no logo.

### unknown_upload

**404 Not Found.** The files uploaded for a data import, or the package of a series, are not there (any more): they are deleted an hour after they were last used.

### unknown_user

**404 Not Found.** No user with that id.

### unknown_voice

**404 Not Found.** A voice that cannot speak the language it was chosen for.

### unsupported

**409 Conflict.** The controller, or the connector under test, cannot do this.

### unsupported_melody

**415 Unsupported Media Type.** Winner melodies must be MP3, Ogg or WAV files.

### unsupported_photo

**415 Unsupported Media Type.** Photos must be JPEG, PNG, WebP or SVG.

### update_running

**409 Conflict.** A firmware update, or the upload of an image, runs already.

### updates_refused

**502 Bad Gateway.** GitHub, asked for new versions of SlotPilot, refuses to answer: too many requests came from this internet connection. Try again in an hour.

### updates_unreachable

**502 Bad Gateway.** GitHub, asked for new versions of SlotPilot, cannot be reached: the computer the service runs on has no internet, or GitHub did not answer in time.

### updates_unreadable

**502 Bad Gateway.** GitHub, asked for new versions of SlotPilot, answered something this version cannot read; the service's log says what.

### voice_exists

**409 Conflict.** A voice of this name is installed already.

### voice_too_large

**413 Content Too Large.** The voice is larger than the service accepts.

### websocket_only

**400 Bad Request.** The command is taken over the WebSocket only.

### wrong_board

**409 Conflict.** The firmware image is made for another board.

### wrong_credentials

**401 Unauthorized.** Wrong user name or password.

### wrong_entrants

**409 Conflict.** A race or a driver of the field with a team in a driver series, or without a saved team in a team series.

## WebSocket

A command over the WebSocket that is refused is answered only to its sender, with the message `{"type": "error", "code": "<code>"}`. These are its codes; `POST /api/commands` answers the problem of the API's code of the same name instead (`bad_message` is `bad_request` there, `too_late` is `not_allowed`, and `unauthorized` is `forbidden` for a login whose role is too low).

### bad_message

The message could not be read.

### chaos_switch_on

A chaos switch is on: nothing starts or resumes until it is off.

### driver_twice

A driver is listed twice in a team or among the drivers of the next run.

### drivers_without_lane

More drivers are chosen than the track has lanes, and this kind of run would leave some out. Choose a race profile with heats, take drivers out or start a practice.

### import_running

Data of another race program or the package of a series is being imported, or an import taken back: nothing starts or resumes until it is over.

### invalid

The settings do not make a valid race, e.g. a mini race of 0 laps; or a correction or penalty adds or takes off more than 10,000 laps at once.

### mark_too_large

A metre lap entered is no mark of the track: its track profile says how many marks a lap has, and the largest is one less. Nothing was entered; send the metre laps again.

### no_entrants

A race in heats needs at least one driver.

### no_profiles

The profile folder has no usable track or race profile.

### not_allowed

The command does not fit the current race state.

### not_connected

The track controller is not connected, so nothing can start.

### not_ready

The race profile starts a race or heat only once every lane with a driver is ready, and some are not; `start` with `anyway` starts all the same.

### not_simulated

The simulator is not the track's controller.

### nothing_to_replay

The saved result has nothing to play back: an overall result of a race in heats whose heats are not saved (imported, or deleted).

### too_late

The command was held up on the way for seconds, as the Wi-Fi stalled, so it was not run; give it again if it still fits. Only to clients that named themselves with `display`, and never for `chaos`.

### unauthorized

The message changes something and needs a login with a role that may do it; the WebSocket was opened without one, or it has expired.

### unknown_car

No car with that id.

### unknown_driver

No driver with that id.

### unknown_lane

The lane does not exist.

### unknown_profile

No profile with that identifier.

### unknown_result

No saved result with that id.

### unknown_team

No team with that id.

### update_running

A firmware update of the controller runs: nothing starts or resumes until it is over.
