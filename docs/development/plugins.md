# Plugins

A plugin is an extension package of the kind `plugin`: race views and blocks of its own, JavaScript modules of the package that the browser loads, and settings of its own that an administrator fills in. It shares the package format, the `extensions/` folder, the checks, import, export and delete with themes, layouts and certificate designs ([extensions.md](extensions.md#extension-packages)); this file describes what is its own.

So far the store reads, checks and lists plugins. Approving and switching them, serving their files and loading their views and blocks in the browser follow; until then a plugin is listed among the packages and stays off (`Kind::on_by_default`, [extensions.md](extensions.md#on-and-off)).

Where it lives:

- `crates/slotpilot-store/src/plugin_file.rs`: what a plugin carries (`PluginFile`) and its rules, with `plugin_file/http_target.rs` (the HTTP targets) and the tests in `plugin_file/tests.rs`;
- `crates/slotpilot-store/src/form.rs`: forms a package describes (`Form`), the settings of a plugin and those of its views and blocks; the UI's side is `ui/src/lib/form/described.ts` ([ui.md](ui.md), "Forms from a description");
- `crates/slotpilot-store/src/extensions.rs`: the kind `plugin`, the files a plugin may hold (`file_kind_in`), the checksum of a package, `Extensions::plugins()` and `plugin(id)`;
- `schemas/slotpilot.extension.v1.schema.json` (`$defs/plugin` and the defs it uses) with the examples `schemas/examples/extension.v1.plugin*.json` and `extension.v1.invalid-plugin-*.json`;
- the handbook's page `docs/user/src/reference/plugin-format.md`, kept in step with this file.

## The manifest

```json
{
  "format": "slotpilot.extension", "api": 1, "kind": "plugin", "id": "lap-board", "name": "Lap board", "version": "1.0.0",
  "plugin": {
    "role": "read",
    "features": [],
    "settings": [ { "type": "text", "key": "club", "label": { "en": "Club name", "de": "Vereinsname" } } ],
    "views": [ { "title": "Lap board", "module": "web/board.js", "lanes": true },
               { "name": "split", "title": "Split board", "module": "web/split.mjs", "shape": "tall", "settings": [] } ],
    "blocks": [ { "name": "laps", "title": "Last laps", "module": "web/laps-block.js",
                  "size": { "min": [2, 1], "preferred": [4, 3] }, "lanes": true, "settings": [] } ]
  }
}
```

`PluginFile::from_value` reads the part `plugin`:

- `role` (`Role`): `read`, `race_control` or `admin`, `read` if left out. All three are known (another value is `bad_value`); only `read` is granted by this version.
- `features`: the additions to the interface the plugin needs ([below](#versions-and-features)), names of a lowercase letter and up to 39 of `a-z 0-9 _` (`is_feature`), at most `MAX_FEATURES`.
- `settings`: the plugin's own settings, a `Form` of the kinds `SETTING_KINDS` (`text`, `number`, `choice`, `switch`, `secret`).
- `views` (`PluginView`, at most `MAX_VIEWS`): `name` (optional, of the form of a package's id; at most one view without one), `title` and `note` (`Text`, up to `MAX_TITLE_CHARS` and `MAX_NOTE_CHARS`), `module`, `shape` (`wide`, `tall`, `phone`; `wide` if left out), `lanes` (`false` if left out) and `settings` (a `Form` of `VIEW_SETTING_KINDS`: `text`, `number`, `choice`, `color`, `switch`, the UI's `viewSettingKinds`). `PluginView::view_id(package)` is its id among the race views: the package's id for the view without a name, else `<package id>.<name>`.
- `blocks` (`PluginBlock`, at most `MAX_BLOCKS`): `name` (required), `title`, `note`, `module`, `size` (`BlockSize`, `[columns, rows]` each from 1 to `MAX_GRID`: `min` and `preferred`, both or neither; `[1, 1]` and `[3, 2]` if left out), `lanes` and `settings` as a view's. `PluginBlock::block_type(package)` is `<package id>.<name>`, the form of a plugin's block type in a layout (`layout_file::is_block_type`, [views.md](views.md#blocks)).
- `http`: HTTP targets ([below](#http-targets)), at most `MAX_HTTP_TARGETS`.
- `service` and `format`: known keys, refused ([below](#what-a-later-version-runs)).

A module is a path of the package (`check_path`) to a `.js` or `.mjs` file (`wrong_file_kind` otherwise), and must be in the package (`missing_file`, through `Manifest::files()`, which lists every module with its field). Names are given once among the views and once among the blocks; a plugin brings at least one view or block (`bad_value` at `plugin`). Every other key, in the part, a view, a block, a size, a field or an option, is `unknown_value`. Fields are named as in the manifest: `plugin.views[1].settings[0].default`.

Serialized (`PluginFile` is `Serialize`), a plugin is written with every default filled in and reads back the same; `http` is left out while empty.

## What a later version runs

The format holds parts this version does not run: code in the service (`service`), a race format of its own (`format`), HTTP requests (`http`), secret settings (a field of the kind `secret` in the plugin's settings) and rights beyond `read`. A manifest that asks for any of them is refused with `feature_missing` and the field that asks (`plugin.service`, `plugin.format`, `plugin.role`, `plugin.http[0]`, `plugin.settings[2]`), and a detail that says this version cannot do it yet. So a plugin made for a later version says why it does not load here, and a later version adds each part without breaking a plugin of this one.

`from_value` checks in three passes: first the form of every value (so a broken HTTP target is `bad_value` even though targets are refused), then what a later version runs (in the order above, then unknown features), then that there is a view or a block (so a plugin with only a service is told `feature_missing`, not `bad_value`).

## Versions and features

`api` is the version of the extension interface ([extensions.md](extensions.md#extension-packages)). Data packages of an older version are brought up to date; code cannot be, so a plugin loads only for `EXTENSION_API` exactly (`api_mismatch`, told before `api_too_new` and only for plugins).

The version rises only with a change that breaks packages. An addition keeps it: a later version adds a name to `plugin_file::FEATURES` (and the UI to its list of features), and a plugin that needs the addition names it in `features`. A plugin that names a feature this version does not have is `feature_missing`. Version 1 is the first, so `FEATURES` is empty: any feature named is refused for now.

## Forms

`form::form(value, at, kinds)` reads a form as the UI's `described.ts` describes one: a list of fields and groups (`{"type": "group", "key", "label", "help", "fields"}`, none within another), each field with `type` (a `FieldKind` among `kinds`), `key` (`is_key`: a lowercase letter and up to 31 of `a-z 0-9 _`), `label`, `help`, `required`, `placeholder` (`COMMON_KEYS`) and the keys of its kind (`FieldKind::own_keys`):

| Kind | Own keys | Checked |
| --- | --- | --- |
| `text` | `default`, `max_length` | `max_length` 1 to `MAX_LENGTH`; the default within it and `MAX_TEXT_CHARS` |
| `number` | `default`, `min`, `max`, `step`, `unit` | `min` not above `max`, `step` above 0, the default within both and `min` (or 0) plus a whole number of steps |
| `choice` | `default`, `options` | 1 to `MAX_OPTIONS` options `{value, label}`, each value 1 to `MAX_OPTION_CHARS` and once, the default one of them |
| `color` | `default`, `alpha` | the default hex (`theme::is_color`), 8 digits only with `alpha` (`bad_color`) |
| `switch` | `default` | `true` or `false` |
| `secret` | `max_length` | as a text; no default |

Every key (of a field or a group) is given once in a form, and a form has at most `MAX_FIELDS` fields, those of its groups counted. Texts for people (`Text`) are one text, not blank, or one per language code (`en`, `pt-BR`, at most `MAX_LANGUAGES`), with a limit of characters per place (`MAX_LABEL_CHARS` for labels, options and units, `MAX_TEXT_CHARS` for help and placeholders). A `Form` is written back as it was read (`Serialize`; `Form::fields()` gives every field, those of groups in their place).

The UI knows `font` and `image` too, for the theme editor only; no package describes them. `ui/src/lib/form/described.test.ts` holds both sides in step: it reads `form.rs` and compares the kinds and each kind's keys with the field interfaces of `described.ts` (listed in the test as `Record<keyof …, true>`, so a key added to an interface fails to compile until it is listed), `VIEW_SETTING_KINDS` with `viewSettingKinds` and the key's form with `SETTING_KEY`, and checks that the settings of the plugin example are taken by the UI (`settingsFit`, no problem with the defaults).

## HTTP targets

`HttpTarget::parse` reads a target as a plugin names it: `http://` or `https://`, a host (a host name or an IPv4 address, lower-cased) with maybe a port, or `{key}` for the whole host, and a path from `/`. A target ending with `/` allows every path below it; one without allows only its own path. A target may not have a user name or password, `%`, a query, a fragment, `.` or `..` segments, `//`, characters an address must encode, or a `{key}` anywhere but as the whole host (also not with a port: the setting's value brings one). `{key}` must name a text setting of the plugin.

`HttpTarget::allows(url, setting)` tells whether an address asked for is allowed: the scheme, the host and the port (the scheme's default if none is given) exactly the target's, or those of the setting's value (a host and maybe a port); no user name or password; the path normalised (percent-encoded letters, digits and `-._~` decoded, other encodings upper-cased) and then equal to the target's or, for one ending with `/`, starting with it, which ends at a segment's boundary. A path with an empty segment, a `.` or `..` segment in any spelling (`%2e`), an encoded `/` or `\`, or a `\` is refused rather than resolved, so no server can read it otherwise than the check did.

This version reads and checks targets but refuses a plugin that names one; nothing sends requests yet.

## The checksum

Every checked package has `CheckedPackage::checksum`, the SHA-256 over its files ([extensions.md](extensions.md#rules-and-limits)), and `PluginEntry::checksum()` gives a plugin's. It names one version of a plugin's code exactly: the same files give the same checksum wherever they come from, and any change to a file, a name or the set of files changes it.

## The files of a plugin

Besides what any package may hold, a plugin may hold scripts (`.js`, `.mjs`) and stylesheets (`.css`), UTF-8, up to `MAX_CODE_BYTES`; sounds (`.ogg`, `.mp3`, `.wav`), beginning as their type (`AudioType::detect`), up to `MAX_SOUND_BYTES`; and data (`.json`), JSON, up to `MAX_DATA_BYTES` ([extensions.md](extensions.md#rules-and-limits)). No other kind of package may hold these. `Extensions::package_file` does not serve them yet.

## The schema

`$defs/plugin` describes what this version loads, and refuses what a later version runs as the parser does: `role` only `read`, `features` and `http` empty (`maxItems: 0`), `service` and `format` unknown, no `secret` among the plugin's settings. When a later version runs them, the schema widens without breaking a valid manifest. The fields of forms are `$defs/field_<kind>`, the forms `plugin_settings` and `view_settings`, the texts `text_label`, `text_title`, `text_note` and `text_help`. Only the parser compares values with each other (names and keys given once, fields counted across groups, a block's sizes, a default within its field's rules); `crates/slotpilot-store/tests/schema.rs` holds schema and parser in step on the examples and on variations, and compares the schema's limits, kinds and keys with the code's.
