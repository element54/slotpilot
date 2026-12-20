# Plugins

A plugin is a part of an extension package, an entry of its list `plugins`: race views and blocks of its own, JavaScript modules of the package that the browser loads, and settings of its own that an administrator fills in. A package may hold several plugins beside themes, layouts and certificate designs; it shares the package format, the `extensions/` folder, the checks, import, export and delete with them ([extensions.md](extensions.md#extension-packages)); this file describes what is the plugins' own. A plugin's id is `<package>/<part>` ([extensions.md](extensions.md#the-ids-of-parts)).

The store reads, checks and lists plugins. The service:

- records the approval of a package's plugins and switches each plugin on and off;
- keeps their settings;
- serves the package's files by the checksum of its code;
- gives the plugins that run to the displays and keeps a log of each.

A new package's plugins are on but not approved ([extensions.md](extensions.md#on-and-off)): approving them, once for the whole package, is the administrator's confirmation that the code of its plugins may run in the browsers of the displays and pages that show them, the previews of the extensions page included, with the login of whoever looks at them, which the UI says before.

A plugin's rights (`role`) bind only code in the service, which this version does not run. Its code in the browser is not held to them: it runs in the page's window with the viewer's login, can do whatever that login may, and can carry data to other sites by navigating ([views.md](views.md#one-window-no-isolation)). This is a known limitation of this version; a real boundary would need the plugins' code in sandboxed frames of an origin of their own. A new version uploaded over it keeps the approval only if it brings no new plugin and none asks for more rights ([extensions.md](extensions.md#approval-on-replace)). A plugin runs while it is on and approved (its package's plugins are approved, and it was one of them then); the browser then loads its views and blocks ([views.md](views.md#views-and-blocks-of-plugins)).

Where it lives:

- `crates/slotpilot-store/src/plugin_file.rs`: what a plugin carries (`PluginFile`) and its rules, with `plugin_file/http_target.rs` (the HTTP targets) and the tests in `plugin_file/tests.rs`;
- `crates/slotpilot-store/src/form.rs`: forms a package describes (`Form`), the settings of a plugin and those of its views and blocks; the UI's side is `ui/src/lib/form/described.ts` ([ui.md](ui.md#forms-from-a-description)); `form/values.rs` checks the values given for a form;
- `crates/slotpilot-store/src/extensions/`: the list `plugins` (`manifest.rs`), the files a package with a plugin may hold (`file_kind_in`, `files.rs`), the checksum of a package (`check.rs`), `Extensions::plugins()` and `plugin(id)` (`listing.rs`), `set_plugins_approved` (`approvals.rs`) and `plugin_file(id, checksum, path)` (`serve.rs`);
- `crates/slotpilot-store/src/extension_state.rs`: whether a plugin is on and its settings, whether its package's plugins are approved, in the database;
- `crates/slotpilot-server/src/plugin_api.rs` (tests in `plugin_api/tests.rs`): the plugins for administrators, their settings and logs; `plugin_log.rs`: the logs; `views_api.rs`: the plugins displays get;
- `crates/slotpilot-server/src/extension_api.rs`: approving a package's plugins (`PUT /api/extensions/{id}/approval`), switching a plugin (`PUT /api/extensions/{id}/parts/{part}/enabled`) and serving the files ([extensions.md](extensions.md#the-http-api));
- `schemas/slotpilot.extension.v1.schema.json` (`$defs/plugin` and the defs it uses) with the examples `schemas/examples/extension.v1.plugin*.json` and `extension.v1.invalid-plugin-*.json`;
- `ui/src/InstalledTab.svelte` (uploading a package, its details with **Approve plugins …**), `ui/src/PluginApproval.svelte` (the question before approval) and `ui/src/PluginsTab.svelte` (on and off, settings, log): the administrators' side ([ui.md](ui.md#the-installed-tab), [ui.md](ui.md#approving-the-plugins-of-a-package), [ui.md](ui.md#the-plugins-tab));
- `ui/src/lib/views/pluginModules.ts`: loading and mounting the modules of its views and blocks in the browser, and reporting what fails to its log ([views.md](views.md#views-and-blocks-of-plugins));
- `ui/src/lib/plugin/index.ts`, `ui/scripts/plugin-types.ts` and `ui/public/slotpilot-plugin.d.ts`: the type file for plugins ([below](#the-type-file));
- `examples/plugins/`: the example plugins ([below](#the-example-plugins));
- the handbook's page `docs/user/src/reference/plugin-format.md`, kept in step with this file.

## The manifest

```json
{
  "format": "slotpilot.extension", "api": 1, "id": "lap-board", "name": "Lap board", "version": "1.0.0",
  "plugins": [{
    "id": "board", "name": "Lap board",
    "role": "read",
    "features": [],
    "settings": [ { "type": "text", "key": "club", "label": { "en": "Club name", "de": "Vereinsname" } } ],
    "views": [ { "title": "Lap board", "module": "web/board.js", "lanes": true },
               { "name": "split", "title": "Split board", "module": "web/split.mjs", "shape": "tall", "settings": [] } ],
    "blocks": [ { "name": "laps", "title": "Last laps", "module": "web/laps-block.js",
                  "size": { "min": [2, 1], "preferred": [4, 3] }, "lanes": true, "settings": [] } ]
  }]
}
```

`PluginFile::from_value` reads a plugin, the entry of `plugins` without its `id` and `name`:

- `role` (`Role`): `read`, `race_control` or `admin`, `read` if left out. All three are known (another value is `bad_value`); only `read` is granted by this version.
- `features`: the additions to the interface the plugin needs ([below](#versions-and-features)), names of a lowercase letter and up to 39 of `a-z 0-9 _` (`is_feature`), at most `MAX_FEATURES`.
- `settings`: the plugin's own settings, a `Form` of the kinds `SETTING_KINDS` (`text`, `number`, `choice`, `switch`, `secret`).
- `views` (`PluginView`, at most `MAX_VIEWS`): `name` (optional, of the form of a package's id; at most one view without one), `title` and `note` (`Text`, up to `MAX_TITLE_CHARS` and `MAX_NOTE_CHARS`), `module`, `shape` (`wide`, `tall`, `phone`; `wide` if left out), `lanes` (`false` if left out) and `settings` (a `Form` of `VIEW_SETTING_KINDS`: `text`, `number`, `choice`, `color`, `switch`, the UI's `viewSettingKinds`). `PluginView::view_id(plugin)` is its id among the race views: the plugin's id for the view without a name (`lap-board/board`), else `<plugin id>.<name>` (`lap-board/board.split`).
- `blocks` (`PluginBlock`, at most `MAX_BLOCKS`): `name` (required), `title`, `note`, `module`, `size` (`BlockSize`, `[columns, rows]` each from 1 to `MAX_GRID`: `min` and `preferred`, both or neither; `[1, 1]` and `[3, 2]` if left out), `lanes` and `settings` as a view's. `PluginBlock::block_type(plugin)` is `<plugin id>.<name>` (`lap-board/board.laps`), the form of a plugin's block type in a layout (`layout_file::is_block_type`, [views.md](views.md#blocks)).
- `http`: HTTP targets ([below](#http-targets)), at most `MAX_HTTP_TARGETS`.
- `service` and `format`: known keys, refused ([below](#what-a-later-version-runs)).

A module is a path of the package (`check_path`) to a `.js` or `.mjs` file (`wrong_file_kind` otherwise), and must be in the package (`missing_file`, through `Manifest::files()`, which lists every module with its field). Names are given once among the views and once among the blocks; a plugin brings at least one view or block (`bad_value` at `plugins[0]`). Every other key, in the part, a view, a block, a size, a field or an option, is `unknown_value`. Fields are named as in the manifest: `plugins[0].views[1].settings[0].default`.

Serialised (`PluginFile` is `Serialize`), a plugin is written with every default filled in and reads back the same; `http` is left out while empty.

## What a later version runs

The format holds parts this version does not run:

- code in the service (`service`);
- a race format of its own (`format`);
- HTTP requests (`http`);
- secret settings (a field of the kind `secret` in the plugin's settings);
- rights beyond `read`.

A manifest that asks for any of them is refused with `feature_missing` and the field that asks (`plugins[0].service`, `plugins[0].format`, `plugins[0].role`, `plugins[0].http[0]`, `plugins[0].settings[2]`), and a detail that says this version cannot do it yet. So a plugin made for a later version says why it does not load here, and a later version adds each part without breaking a plugin of this one.

`from_value` checks in three passes: first the form of every value (so a broken HTTP target is `bad_value` even though targets are refused), then what a later version runs (in the order above, then unknown features), then that there is a view or a block (so a plugin with only a service is told `feature_missing`, not `bad_value`).

## Versions and features

`api` is the version of the extension interface ([extensions.md](extensions.md#extension-packages)). Data packages of an older version are brought up to date; code cannot be, so a package with a plugin loads only for `EXTENSION_API` exactly (`api_mismatch`, told before `api_too_new` and only for packages with plugins).

Additions to the interface are features (`plugin_file::FEATURES`, the UI's `VIEW_FEATURES`); a plugin names those it needs in `features`, and this version, which has none, refuses any (`feature_missing`). When the version rises and what a feature is: [views.md](views.md#the-version).

## Forms

`form::form(value, at, kinds)` reads a form as the UI's `described.ts` describes one: a list of fields and groups (`{"type": "group", "key", "label", "help", "fields"}`, none within another), each field with `type` (a `FieldKind` among `kinds`), `key` (`is_key`: a lowercase letter and up to 31 of `a-z 0-9 _`), `label`, `help`, `required`, `placeholder` (`COMMON_KEYS`) and the keys of its kind (`FieldKind::own_keys`):

| Kind | Own keys | Checked |
|---|---|---|
| `text` | `default`, `max_length` | `max_length` 1 to `MAX_LENGTH`; the default within it and `MAX_TEXT_CHARS` |
| `number` | `default`, `min`, `max`, `step`, `unit` | `min` not above `max`, `step` above 0, the default within both and `min` (or 0) plus a whole number of steps |
| `choice` | `default`, `options` | 1 to `MAX_OPTIONS` options `{value, label}`, each value 1 to `MAX_OPTION_CHARS` and once, the default one of them |
| `color` | `default`, `alpha` | the default hex (`theme::is_color`), 8 digits only with `alpha` (`bad_color`) |
| `switch` | `default` | `true` or `false` |
| `secret` | `max_length` | as a text; no default |

Every key (of a field or a group) is given once in a form, and a form has at most `MAX_FIELDS` fields, those of its groups counted. Texts for people (`Text`) are one text, not blank, or one per language code (`en`, `pt-BR`, at most `MAX_LANGUAGES`), with a limit of characters per place (`MAX_LABEL_CHARS` for labels, options and units, `MAX_TEXT_CHARS` for help and placeholders). A `Form` is written back as it was read (`Serialize`; `Form::fields()` gives every field, those of groups in their place).

The UI knows `font` and `image` too, for the theme editor only; no package describes them. `ui/src/lib/form/described.test.ts` holds both sides in step: it reads `form.rs` and compares the kinds and each kind's keys with the field interfaces of `described.ts` (listed in the test as `Record<keyof …, true>`, so a key added to an interface fails to compile until it is listed), `VIEW_SETTING_KINDS` with `viewSettingKinds` and the key's form with `SETTING_KEY`, and checks that the settings of the plugin example are taken by the UI (`settingsFit`, no problem with the defaults).

## HTTP targets

`HttpTarget::parse` reads a target as a plugin names it: `http://` or `https://`, a host (a host name or an IPv4 address, lower-cased) with maybe a port, or `{key}` for the whole host, and a path from `/`. A target ending with `/` allows every path below it; one without allows only its own path. `{key}` must name a text setting of the plugin. A target may not have:

- a user name or password;
- `%`, a query or a fragment;
- `.` or `..` segments, or `//`;
- characters an address must encode;
- a `{key}` anywhere but as the whole host (also not with a port: the setting's value brings one).

`HttpTarget::allows(url, setting)` tells whether an address asked for is allowed:

- the scheme, the host and the port (the scheme's default if none is given) are exactly the target's, or those of the setting's value (a host and maybe a port);
- there is no user name or password;
- the path, normalised (percent-encoded letters, digits and `-._~` decoded, other encodings upper-cased), is equal to the target's or, for one ending with `/`, starts with it, which ends at a segment's boundary.

A path with an empty segment, a `.` or `..` segment in any spelling (`%2e`), an encoded `/` or `\`, or a `\` is refused rather than resolved, so no server can read it otherwise than the check did.

This version reads and checks targets but refuses a plugin that names one; nothing sends requests yet.

## The checksum

Every checked package has `CheckedPackage::checksum`, the SHA-256 over its files ([extensions.md](extensions.md#rules-and-limits)), and `PluginEntry::checksum()` gives that of a plugin's package. It names one version of the code of the package's plugins exactly: the same files give the same checksum wherever they come from, and any change to a file, a name or the set of files changes it.

## The files of a plugin

Besides what any package may hold, a package that holds a plugin may hold scripts (`.js`, `.mjs`) and stylesheets (`.css`), UTF-8, up to `MAX_CODE_BYTES`; sounds (`.ogg`, `.mp3`, `.wav`), beginning as their type (`AudioType::detect`), up to `MAX_SOUND_BYTES`; and data (`.json`), JSON, up to `MAX_DATA_BYTES` ([extensions.md](extensions.md#rules-and-limits)). A package without a plugin may hold none of these. `Extensions::package_file` serves none of them (it serves fonts and images of any package); they are served by the package's checksum ([below](#serving-a-plugins-files)). The plugins of a package share its files: two may import the same module.

## Settings

A plugin's settings are a `Form` of its manifest (`plugins[n].settings`); an administrator fills them in, and every display gets the values with the plugin. They are kept in the database, in the plugin's row of `extension_state` (its id `<package>/<part>`) under the key `settings` of `data` (`Database::put_extension_data`, which keeps whether the plugin is on), never in the package: an export carries none, and a package replaced by an upload keeps them.

`Form::check_values(values)` (`form/values.rs`) checks the values given by key as the UI's `fieldProblem` does, with the same codes (a test compares them with `ProblemCode` in `described.ts`), and gives those to keep. A value `null` or an empty text is none, so the field's default applies. The first problem in the order of the fields is the error, as a `ValueProblem {key, code, detail}`:

| Problem | Code |
|---|---|
| a key the form has no field for | `unknown_key` |
| no value for a required field without a default | `required` |
| a text longer than its `max_length` (or `MAX_LENGTH`) characters | `too_long` |
| a value of a field of numbers that is no number, or a number that breaks `min`, `max` or `step` | `not_a_number`, `below_min`, `above_max`, `step` |
| a choice that is none of its options | `unknown_choice` |
| a colour that is not hex, or partly transparent without `alpha` | `not_hex`, `no_opacity` |
| a value of another JSON type than its field's | `wrong_type` |

The form may change when the plugin is replaced, so what is stored is read through the form as it is now: `Form::kept_values(stored)` gives the stored values each field still takes (what administrators see and edit), `Form::values_in_effect(stored)` those with the defaults of the rest (what displays get; a switch without a default is off, a field with neither is left out). A value the form no longer takes stays stored, unused, until the settings are saved again, so a version that takes it again gives it again.

A plugin of this version has no secret settings (a field of the kind `secret` is refused, [above](#what-a-later-version-runs)), so the values go to every display; a later version keeps secrets apart.

## The plugins in the service

`plugin_api.rs` (tag `plugins`, all `experimental`, administrators only, `same_origin_only`):

| Endpoint | What it does |
|---|---|
| `GET /api/plugins` | `[Plugin]`: `Extensions::plugins()` with one read of `Database::extension_states()` |
| `GET /api/plugins/{package}/{part}` | a `Plugin`; `unknown_plugin` (404) for no such plugin |
| `PUT /api/plugins/{package}/{part}/settings` | the body is the values by key (`PluginSettingValues`): under the database's lock and the write lock, `check_values` against the plugin's form, then `put_extension_data`; a line in the log, `App::views_changed`; answers the `Plugin`. A `ValueProblem` is `plugin_settings_invalid` (400) with `reason` its code and `field` its key; a plugin with a problem `plugin_unusable` (409) with `reason` |
| `GET /api/plugins/{package}/{part}/log[?after=n]` | `{entries}` (`PluginLog`): the entries after `n` (all without) |
| `POST /api/plugins/{package}/{part}/log` | `{level, text, file?, line?, column?}` (`PluginLogReport`) into the log; 204 |

- **A `Plugin`** (`PluginDto`) is `{id, package, name, version, enabled, approved, checksum, problem?, plugin, settings}`:
  - `id` `<package>/<part>`, `version` its package's, `enabled` whether it is on, `approved` whether it is approved: its package's plugins are approved and it was one of them (it runs with both), `checksum` `PluginEntry::checksum()`, `settings` `kept_values` of the stored ones;
  - `plugin` (`PluginPart`): what the manifest carries, every default filled in, `null` with a problem: `role`, `features`, `settings` (the form), `views` (each a `PluginView` with its `id`, `PluginView::view_id`) and `blocks` (each a `PluginBlock` with its `type`, `PluginBlock::block_type`);
  - the schemas of views and blocks come from the store's types (`PluginView`, `PluginBlock`, `PluginBlockSize`, `PluginViewShape`, `PluginRole`, `FormText`, behind the store's feature `openapi`); a form is `FormDescription`, a list of objects with `type` and `key` (written by hand in `form.rs`), which the UI reads as its `FormDescription` of `described.ts`.
- **What displays get** is each plugin that runs ([above](#plugins); `ExtensionStates::plugin_runs`) and has no problem in `GET /api/views` (`views_api.rs`), sorted by id, as `ViewPlugin` (`plugin_api::view_plugin`): `{id, name, version, api, features, checksum, base, views, blocks, settings}`, `base` the address of its package's files (`/api/extensions/<package>/v/<checksum>/`), `settings` `values_in_effect`. Approving a package's plugins, switching a plugin, uploading or deleting a package and changing settings raise the revision of the views (`App::views_changed`), so displays read again.

## Serving a plugin's files

`GET /api/extensions/{id}/v/{checksum}/{*path}` (`extension_api.rs`, public, in `PUBLIC_READS`) serves a file of a package by `Extensions::plugin_file(id, checksum, path)`:

- **What is served:** only a file of a package without a problem that holds a plugin and whose checksum is the one in the address; any file of it but the manifest and texts (`FileKind::content_type`), only by the path rules, with no link on the way and inside the package, and only while its content is the one checked (its SHA-256 starts with the file's `hash`).
- **When:** then the service looks whether one of the package's plugins runs ([above](#plugins)).
- **Refusals:** anything else is `not_found`, no package `unknown_extension`.
- **Shared files:** the address names the package, not a plugin. The plugins of a package share its files, and a module imported by two of them is one module in the browser.

The answer:

- Its type is the file's: JavaScript modules `text/javascript; charset=utf-8`, so a browser imports them as modules; stylesheets, data, sounds, fonts and images as they are; an SVG image sanitised with the policy of photos. Every answer has `X-Content-Type-Options: nosniff` and `Cache-Control: public, max-age=31536000, immutable`: any change to the package's files changes its checksum, so an address never names other content, and one of an older version names nothing.
- The checksum is part of the path, not a query, so relative imports between the package's modules (`import './rows.js'`) stay at the same version.
- These headers belong to this route alone; the policy of the UI's pages does not touch it.

## The log of a plugin

`plugin_log.rs` keeps a log per plugin (by its id `<package>/<part>`) in memory (`PluginLogs`, in `App::plugin_logs`): the last `MAX_ENTRIES` (1000) entries `{n, at, level, text, file?, line?, column?}`, numbered from 1 per plugin, `at` in UTC; a text is cut after `MAX_TEXT_CHARS`, a file after `MAX_FILE_CHARS`. Every entry also goes to `tracing` (target `plugin`, with the field `plugin`), its text and file with control characters escaped (`one_line`: a line break from the browser forges no line of the service's log); the plugin's own log keeps them. A restart starts every log empty; deleting a package forgets the logs of its plugins, and removing a plugin as a part forgets its log and its settings.

The service writes when a plugin's package is uploaded (`version 1.0.0 uploaded`, with its problem if it has one; for a replaced package that was approved also `; still approved: no new plugin and no more rights` or `; approval withdrawn (new plugin: club/sun): its plugins run once the package is approved again`, [extensions.md](extensions.md#approval-on-replace)) and its plugins approved or the approval taken back, when the plugin is switched on or off and its settings changed.

`POST /api/plugins/{package}/{part}/log` is for SlotPilot's own code in the browser: when a plugin's module fails to load, to mount or to unmount on the page of a logged-in administrator, `PluginModules` reports the error with its file and line, once per page ([views.md](views.md#views-and-blocks-of-plugins)). It takes only an administrator's login from the service's own pages (`same_origin_only`), so neither displays without a login nor pages of other sites write into it.

## The schema

`$defs/plugin` describes what this version loads, and refuses what a later version runs as the parser does:

- `role` only `read`;
- `features` and `http` empty (`maxItems: 0`);
- `service` and `format` unknown;
- no `secret` among the plugin's settings.

When a later version runs them, the schema widens without breaking a valid manifest. The fields of forms are `$defs/field_<kind>`, the forms `plugin_settings` and `view_settings`, the texts `text_label`, `text_title`, `text_note` and `text_help`.

Only the parser compares values with each other (names and keys given once, fields counted across groups, a block's sizes, a default within its field's rules); `crates/slotpilot-store/tests/schema.rs` holds schema and parser in step on the examples and on variations, and compares the schema's limits, kinds and keys with the code's.

## The type file

`ui/public/slotpilot-plugin.d.ts` describes in TypeScript what the code of a plugin is given, so that an editor completes and checks a plugin's JavaScript: the interface of views and blocks (`ViewModule`, `ViewHandle`, `ViewApi` and its parts, `BlockModule`, `BlockApi`) and the race data they read (`Snapshot`, `Status`, `Announcement` and every type these name).

It is a static file of the UI, so every SlotPilot serves the file of its own version at `/slotpilot-plugin.d.ts` (`ui.rs` gives files ending in `.d.ts` the type `text/plain; charset=utf-8`, so a browser shows it rather than taking `.ts` for a video); it is no endpoint of the API.

- **Made, never edited.** `pnpm gen:plugin-types` (`ui/scripts/plugin-types.ts`, with the TypeScript compiler the UI has anyway) makes it:
  - **What it reads:** what `ui/src/lib/plugin/index.ts` exports, only types, in its order.
  - **How it copies:** each type with its doc comment, and every type it names, into one file without imports: interfaces and type aliases as they are written, and an alias that is a set of values (`'light' | 'dark'`, also one made with `typeof`) written out as them.
  - **Schemas:** a reference to a schema of the OpenAPI description (`Schemas['Snapshot']` in `protocol.ts`, `components["schemas"]["Standing"]` in `api-types.ts`) becomes the schema as a type of its own name, so the file holds only the schemas the interface reaches, never the whole description with the API's other types.
  - **When it stops:** a name given to two types, or a type of another kind, stops it with an error.
  - **Head:** Prettier formats the result. The head of the file says the version (`api` of the design values, which `VIEW_API` is) and the features (`VIEW_FEATURES`).
- **Held to the code.** `ui/scripts/plugin-types.test.ts` fails when the file is not what the script makes, so a change to `viewApi.ts`, `blockApi.ts` or the race data (after `pnpm gen:api`) needs `pnpm gen:plugin-types` and the new file in the same commit. It also compiles the file alone (strict, with the DOM's types: no problem, no import, no value) and checks the example plugins against it ([below](#the-example-plugins)).
- **What it covers.** Only what this version gives plugins: their views and blocks in the browser. A later version that runs a plugin's code in the service adds that part's types beside these, as further exports of `index.ts`; an addition keeps the version ([Versions and features](#versions-and-features)), so a plugin's checks against an older file stay valid.
- **How a plugin uses it.** Its modules are JavaScript with `// @ts-check` and JSDoc; a `jsconfig.json` in the folder above maps the module name `slotpilot-plugin` to the file (`"paths"`), and a module names the types with `/** @import { ViewApi, ViewHandle } from 'slotpilot-plugin' */`, which leaves nothing behind at run time.

## The example plugins

`examples/plugins/` holds example plugins, each a package in a folder of its id, ready to zip and upload as it is. `board-view` holds one plugin, `board-view/board`:

- **The view** `web/board.js`: a lap board with the club from the plugin's settings, the race clock, a row per lane shown with its settings `rows` and `best`, and the latest race event.
- **The block** `web/news.js`, a default export: the latest race event or the club, and the race clock if its setting `clock` says so.
- **Shared parts:** both import `web/shared.js` (a relative import) and use the stylesheet `web/board.css` beside them, loaded by a `<link>` from `import.meta.url`, so from the plugin's own files.
- **What they use:** the plugin's settings and their own, the live snapshot through `subscribe`, the race events through `onAnnouncement`, design values (`look.value`, read again when `look.revision` changes, and the theme's custom properties in the stylesheet), `format` for times and names, and a block's `area` and `unit`. Their elements come from the target's document (`target.ownerDocument`), and `unmount` takes away all they added and ends their listeners and timers.
- **The content security policy:** no inline script, no `eval`, nothing from other sites.
- **Type checks:** `examples/plugins/jsconfig.json` checks their modules against the type file, as a plugin's author would ([above](#the-type-file)); it is no part of a package.

The tests:

- `crates/slotpilot-store/tests/examples.rs`: every folder in `examples/plugins/` is a package without a problem (`check_package`), its manifest keeps the schema, and zipped with its folder at the top it uploads into a fresh data folder (`Extensions::import`) and lists each of its plugins without a problem and with the package's checksum.
- `ui/src/lib/plugin/examples.test.ts`: the modules are loaded as SlotPilot loads a plugin's module (`PluginModules.load`) and mounted with the published interface (`publishedView`, `publishedBlock`) of a sample view in a small stand-in for the DOM (Vitest runs without a browser): what they show, that they follow the race, the lanes, the look and their settings, the race events for ten seconds, and that after `unmount` nothing of theirs is left (no element, listener or timer).
- `ui/scripts/plugin-types.test.ts`: the modules type-check against the type file without a problem.

A new example is a folder beside `board-view`; the Rust test and the type check take it up by themselves, the mounting test needs its cases. `pnpm screenshots` installs `board-view` for the handbook's pictures of plugins ([building.md](building.md#screenshots)), and the handbook's page `reference/writing-plugins.md` follows it step by step, quoting its manifest and parts of its modules: keep them in step.
