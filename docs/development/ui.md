# Browser UI

This page explains how the browser UI works: race views and presets, the slide show and the winner screen, speech, race control's command buttons and keys, list pages, help, icons, the about page, the extensions page with its editors, shared pieces, printing, forms from a description and UI texts.

## Overview

The UI is one Svelte app in `ui/`: `ui/src/main.ts` picks by path a race view, a preset, the guests' sign-up page, the interface's sample page or the app of race control with its side menu and pages. Where its parts live:

- **Race control's app:** `ui/src/App.svelte` is the shell with the routing, the side menu, the login, the header, race control's command bar, keys and notices, and what lives as long as the app (the connection, the name of the next run). The race page is `ui/src/RacePage.svelte`: before the start the setup, `ui/src/RaceSetup.svelte` ([Setup on the race page](#setup-on-the-race-page)), from the start on the run, `ui/src/RaceRun.svelte` ([The race page during a run](#the-race-page-during-a-run)); and the list of keys. Setup's field of the length below the race profile is `ui/src/SetupLength.svelte` (the status's `setup_length`, words and commands in `ui/src/lib/setupLength.ts`; sent once the field is left, see [The length in setup](racing.md#the-length-in-setup)).
- **Race views** live in `ui/src/views/` with their logic in `ui/src/lib/views/`; they follow the snapshot the service sends and need no login. What each view is and can do is in the directory of the views ([views.md](views.md)).
- **Sound:** the service speaks announcements (`speech.rs`, Piper or eSpeak NG) or leaves them to the browser, and the browser adds signal tones.
- **Slide show and winner screen** cover a race view while it is idle or a run is over.
- **Shared pieces:** list pages, editors, settings pages, dialogs and notices share one component and one look each, with global classes in `app.css`.
- **Look:** colours, fonts and images are the named design values of `app.css`, never fixed colours, with base values per colour scheme and per area (display or interface), and the theme chosen for each area on top, applied before a page mounts and switched live; see [extensions.md](extensions.md#applying-a-theme).
- **Texts** are in the catalogues `ui/src/lib/i18n/de.ts` and `en.ts`, and dates and numbers are written by `ui/src/lib/format.ts`.
- **Side menu:** the app's pages in sections and groups by task, folded per browser, and the **Displays** section of the presets marked for the menu ([users-and-api.md](users-and-api.md#side-menu), [Presets in the menu](#presets-in-the-menu)). The app's menu starts as this browser left it, else open on wide screens (`initialMenuOpen` in `menu.ts`, `localStorage` `menu`); a race view's starts closed ([Access, fonts and navigation](#access-fonts-and-navigation)).

Sections:

- Sound and idle screens: [Speech](#speech), [Slide show](#slide-show), [Winner screen](#winner-screen).
- Displays: [Presets](#presets) with the view chooser, [Race views](#race-views), [Race control's command buttons](#race-controls-command-buttons) with the keys.
- The app's pages: [List pages](#list-pages) (tables, building blocks, notices, dialogs, settings pages, editors), [Help](#help), [Icons](#icons), [About page](#about-page), [Extensions page](#extensions-page).
- Everywhere: [Shared UI pieces](#shared-ui-pieces) with formatting, [Printing](#printing), [Forms from a description](#forms-from-a-description), [UI texts](#ui-texts).

## Speech

Race views speak announcements of race events, either with a voice of the service or with the browser's own speech, and play short signal tones.

### Names

Announcements call a driver by the spoken name, else by the first name, never by the last name and never with a year of birth (`spokenDriver` and `laneSpokenLabel` in `ui/src/lib/lanes.ts`).

### Synthesis and cache

`speech.rs` synthesises with the engines found when the service starts; which of them speaks is up to the [speech table](#speech-table):

- Piper (`SLOTPILOT_PIPER` or PATH; voices as `<data dir>/voices/<lang>/*.onnx` with `.onnx.json`);
- eSpeak NG (`SLOTPILOT_ESPEAK` or PATH).

Every engine implements `SpeechEngine` (`speech_engine.rs`): whether it is ready, which voices it has, and `utterance`, which gets the text as it is shown and gives back how the engine writes it (`written`) and the work that speaks it into a WAV file until told to stop. The two at hand are programs, run by a `Runner` (`speech_programs.rs`). One that asks a server or keeps a process running needs none; nothing outside the engine knows how it works. The cache key is made of engine, voice, language and `written`, so speech written otherwise is made anew. How to add one: [Adding a speech engine](#adding-a-speech-engine).

Each engine has a queue of its own (`speech_queue.rs`), so a slow or hanging one does not hold up the other:

- It makes one text at a time, for at most 8 announcements running or waiting; more get `speech_busy`.
- Requests for the same text share one run of the engine, and its failure too: nobody tries again on their own.
- How long a request waits is its `Patience`: `InAll`, for an entry of the speech table, counts the waiting behind others as well; `Engine`, for speech prepared ahead and requests that name no entry, waits for its turn however long that takes and then 30 s for the engine.
- The engine is stopped when the last request that waits for it gives up, and when the service ends (`Speech::close`). On Unix a program runs in a process group of its own, which is stopped as a whole, as the program may be a script that starts the engine (`ProcessRunner`); on Windows only the program itself is stopped. The queue's thread then waits for its end and removes the file written in part; a file gets its `.wav` name only once it is complete.
- A display that breaks off its request, e.g. because a newer announcement makes it needless, gives up at once: axum drops the handler when the connection closes, and with it `Connected` (`speech_api.rs`), which tells the queue that the `Caller` has gone. So the next text begins, unless others wait for the same one. Such a request (`SpeechError::Gone`) is no failure by itself, though the time the engine worked for it adds up ([below](#speech-table)), and it is not noted as too late. Behind a proxy that keeps its connection to the service open, the request runs on until its time is up.
- Announcements stop a preparation under way in the same engine, unless it is making the text they need; that they wait for.
- Of all the announcements that share a run, one is told to report how it went (`reports` of `Spoken` and `Failure`), so a run counts once. It is always one for an entry (`InAll`): a request that names none would keep the report to itself. Speech from the cache, and time that ran out behind others, is not reported.
- A probe of the service ([below](#speech-table)) gives way to announcements as a preparation does, once. The second try is firm: it comes next after the run under way, and announcements wait for it. Time they lose to it is time lost behind others.
- `Speech::forget_cache` waits for every engine and lets none begin until the cache is cleared.

Speech is cached in `<data dir>/speech-cache/`:

- It survives a restart and holds at most 2000 files.
- Those asked for longest ago go first, as a hit refreshes the file's time.
- Making room also removes the `.part` files left when the service ended while an engine wrote them, never one being written (`Parts`).

Speech said once is asked for with `once=1` (`saidOnce` in `ui/src/lib/prepare.ts`: anything with a lap time) and goes to `speech-cache/once/` (the newest 50).

So it never fills the cache, but displays asking at the same moment still share one synthesis (`Keep` in `speech.rs`).

### Prepared announcements

Announcements without times are prepared ahead:

- Race control's browser works out the list for the lanes with a driver in every UI language (`prepareItems`, sent by `PrepareSender` when it changes, `PUT /api/speech/prepare`, race control).
- `speech_prepare.rs` (`Preparer`) keeps it in `<data dir>/speech-prepared.json`.
  - It speaks it on a thread of its own into `speech-cache/prepared/`, outside the limit, only while no announcement waits (`Speech::idle`). A text that gave way to an announcement (`SpeechError::Interrupted`) is made after it.
  - Each text is spoken by the first entry of the speech table that a display would ask for its language (`SpeechTable::voice_to_prepare`), whatever `voice` the list names (earlier versions sent one). If the browser comes first, or nobody speaks, nothing is prepared in that language. Entries further down are not prepared for.
  - It deletes files no longer listed or of another voice.
- A cleared cache comes back within a minute.

An announcement of an entry that came too late (`reason` `timeout`, [below](#speech-table)) is made for the next time, by the voice that was too late:

- `SpeechTable::speak` notes it (`speech_late.rs`), in memory only: at most 50 texts, the oldest make room. Lap times (`once=1`) are not noted, nor requests without `entry`.
- The preparer makes these first, before the rest of the list, under the same terms: only while no announcement waits, and with 30 s for the engine. They go to the ordinary cache with its limit (`Keep::Later`), as the preparer deletes from `prepared/` what is not listed; a text that is listed goes to `prepared/`.
- Each is tried once. If that fails, the voice rests in that language for a minute (its other texts wait), so a broken or hanging engine is not kept busy. An entry's pause does not stop them: a slow engine needs them most then, as a paused entry gives out only what is there. They neither count as failures nor end a pause.
- Other settings, other voices or a cleared cache drop them.

The speech setting `prepare` (default on) switches both. The preparer reads it and the table from the settings each time, so it follows a restored backup too, within a minute. Off, nothing more is prepared, made up for or deleted, and what was prepared is still used.

`GET`/`DELETE /api/settings/speech/cache` (administrators) give the cache's size with the preparation's progress and clear it, shown on the general tab.

### Endpoints and modules

- `speech_api.rs` serves `GET /api/speech` and `/api/speech/voices` without login. With `entry` one entry of the speech table speaks ([below](#speech-table)); without, the `voice` named or else the first entry of the service that can.
- Only an answer to a request that names a `voice` may be kept by the browser; what an entry says changes with the table, which the address does not tell (`no-store`).
- `qr.rs` serves `GET /api/qr` (SVG).
- The views speak via `ui/src/lib/speechEntries.ts` (who speaks) and `speech.ts` (the queue and the sounds).
- Which events a display speaks is in `ui/src/lib/views/say.ts`, which must list every announcement kind (checked at compile time).

### Speech output settings

Administrators set the speech output for every display on the speech output page (`ui/src/SpeechSettingsPage.svelte`, `ui/src/lib/speechSettings.ts`; tabs `general` (the [speech table](#speech-table)), `events`, `pronunciation`, `install` (**Piper voices**) and `test`, the last three described below).

- Storage: `SpeechSettings` in the store's `settings.rs` (setting `speech`: `speak`, `entries` and `fallback_after_s` of the [speech table](#speech-table), `muted` event kinds, `short` event kinds spoken in their short form, `prepare`, `pronunciations`).
- API: `speech_settings_api.rs` serves `GET`/`PUT /api/settings/speech` (administrators): the settings as stored, with `GET` also the `engines` found and the entries `paused` after errors. The table is checked by `check_entries` (`bad_request`). A Piper voice must speak its entry's language now (`unknown_voice`), unless the stored table has that voice for that language already: a voice that is missing must not keep the other settings from being saved.
- It is sent in the status's `speech` (`SpeechDto`): the entries that are on, without their voices but with the languages each has a voice for (`speaks`, `speech_voices.rs`; `null` for the browser). So a display knows from the start whom it need not ask.
  - `speaks` looks at the languages of the UI (`DISPLAY_LANGUAGES`, held to `i18n.ts` by a test) and those that an entry or a voice is for, as eSpeak NG has no list.
  - `App` keeps the voices as last read (`refresh_voices`), as the status goes out with every lap. It reads them when one was installed or deleted (`Speech::on_voices_changed`), after a restored backup, and every 30 s for those put into the folder by hand.

#### Speech table

Who speaks is a table of entries in the order of preference (`speech_entries.rs` in the store): each is Piper (with a voice or the first of the language), eSpeak NG or the browser, for one language or all, on or off. `speak` switches them all off; `fallback_after_s` (1 to 15, default 5; a time saved before the default was raised from 3 stays) is how long an entry may take before the next one speaks.

The display goes through the table ([below](#what-a-display-speaks)), as only it knows whether its browser speaks. It asks the service for one entry at a time, `GET /api/speech?entry=<id>` (`SpeechTable::speak` in `speech_table.rs`), and learns from the answer why it should ask the next:

| Answer | Why |
|---|---|
| `speech_unavailable` | the engine or the voice is missing, the entry is for another language, or an entry before it has the same voice |
| `speech_failed`, `reason` `timeout` | not done `fallback_after_s` after the request came in, waiting behind others included |
| `speech_failed`, `reason` `error` | the engine failed |
| `speech_failed`, `reason` `paused` | it failed too often lately and was not asked |
| `speech_busy` | too many wait for the engine |
| `unknown_speech_entry` | no entry of the service with that id is on; the table may just have changed |

- A voice that is missing is not replaced by another of the same entry: that is what the next entry is for.
- An entry whose voice for a language is that of an entry before it that is on does not count for that language (`own_voice` in `speech_voices.rs`): it is left out of `speaks` and answers `speech_unavailable`. A table made of former settings often has such a pair, "German: voice A" and "all languages, automatic", and a display would wait for the same voice twice. The entry stays in the table, as it is needed once voice A is missing.
- A display with nobody to ask after an entry says so with `last=1`. The entry then has 15 s and is asked even if it is paused.
- The service counts the failures (`speech_health.rs`), by entry and language and for all displays together. A run that fails or takes too long is one; a run that speaks within `fallback_after_s` ends the count. Time lost behind others, requests without `entry`, speech prepared ahead and languages that no display, entry or voice has count for nothing.
- Failures alone never pause an entry, since anyone on the network may ask for texts that no engine speaks in time. After three in a row the service finds out by itself, with a **probe** (`Speech::probe`): the engine says a short fixed text (`PROBE_TEXT`) with the entry's voice, always anew and never into the cache.
  - The probe has `fallback_after_s` of the engine's time; waiting for its turn does not count. It waits that long for a moment without announcements and gives way to one, but then takes its turn before them, as laps may leave no such moment.
  - If it fails, the entry is paused for a minute. Then the next probe decides, not an announcement, so none is lost for trying. Only a probe ends a pause.
  - If it goes well, the count starts again and the entry is not probed for a minute, so requests cannot keep the service probing.
  - One thread makes the probes, one at a time for the whole table (`SpeechTable::probe_while_due`). It ends when no entry is suspect or paused.
- A paused entry still gives out what is in the cache, and is asked with `last=1`.
- Laps shorter than `fallback_after_s` break off every request before its time is up, so an engine that hangs would never fail. Therefore the time an entry worked for texts broken off adds up, by language, until it speaks; whenever that makes up the entry's limit (`fallback_after_s`, or 15 s with `last=1`), it is one failure and the sum starts again. Waiting behind others and work for speech prepared ahead do not add up, and displays that all leave the same text count its time once.
- Other settings, other voices or a cleared cache end every pause.
- The log says when an entry is paused and when it speaks again, never the text.

Settings kept by 0.1.0 to 0.3.0 had one choice of who speaks (`output`) and a voice per language (`voices`) instead. They are read as the table that speaks as they did (`from_former`) and written as a table with the next change; the database's schema stays. An entry of an unknown kind, from a later version, is left out with a line in the log.

The general tab edits the table: a `DataTable` without search or sorting, `SpeechEntryForm.svelte` below it for the fields of one entry, saved with the page's Save. Save is refused while the fields of an entry are open and not applied. The logic is in `ui/src/lib/speechTable.ts`, its words in `speechSettings.ts` (`entryName`, `statusText`, `tableNotes`):

- `entriesProblem` and `draftProblem` check by the rules of `check_entries` in `speech_entries.rs`. Change both together; their tests have the same cases.
- `addEntry` and `changeEntry` edit it. An entry gets its id once (`newEntryId`: `piper`, `piper-2` …) and keeps it.
- `entryStatus` says how an entry does, from the engines and voices found, so for unsaved rows too. Only the pauses come from the service, asked again every 3 s with the cache's size, and they count only for an entry as it was saved. `sameVoiceAt` finds the entry before it with the same voice by the rule of `own_voice`; change both together.
- `tableWarnings` says what is wrong as a whole, e.g. a language of the displays that only their browser speaks. It does not know `speak`, so the page asks it only while announcements are spoken. `tableNotes` makes warnings only of what leaves a display silent; a computer without Piper, usual on Windows, is a `.hint`.
- `trialOf` says in which language and voice **Listen** tries an entry, saved or not. It asks `/api/speech` with `voice`, so it counts for no pause.

Rows are moved with arrows by `ui/src/lib/reorder.ts` (`moveChoice`, as for the slide show); `arrowAfterMove` says which arrow then has the focus.

`output` in the status is what comes closest to the table in the former terms; pages opened before an update read it, and `voices`, which is always empty. Nothing in the UI reads them any more: the displays and the view chooser go by `speak` and `entries`.

### Pronunciation

`pronunciations` is set by language: word to how it is written for Piper, whole words in any case (`pronunciation.rs`).

- Piper applies it itself (`Piper::utterance`), so it is in the cache key and changes need no cleared cache; `Speech::pronounce_by` gives it the current settings.
- It changes only what Piper gets, not eSpeak NG, the browser or any text shown, and is not in the status.

The German defaults (`default_pronunciations` in the store) apply until the settings are first saved with a list. Check new announcement words with `espeak-ng -q --ipa -v de`, whose phonemes Piper's voices speak. The tab is `ui/src/PronunciationPanel.svelte` (`ui/src/lib/pronunciations.ts`); it speaks a word in the voice of the first Piper entry for its language (`piperVoice`).

### What a display speaks

A display speaks only what its own `say` and the service allow (`spokenKinds`). What a view plays for an event, which events its log shows and which it hands to the view's `onAnnouncement` (every event of its lanes, with its text or none) are `eventSound` and `heardEvents` in `ui/src/lib/views/announce.ts` ([views.md](views.md#the-view-interface)). Off or muted silences the speech only, never tones or the start lights.

Who speaks it, `EntrySpeaker` in `ui/src/lib/speechEntries.ts` finds out for each announcement anew. It goes through the entries of the [speech table](#speech-table) for the display's language in their order until one speaks; links and presets carry no voice.

- **An entry of the service** is asked with `Api.speakEntry`, and the WAV file that comes is played. Any error leads to the next entry. If the service does not answer, or not within a second past the entry's time, its other entries are left out and only the browser is left.
- **The browser** speaks through the Web Speech API (`browserSound`, its default voice for the language; it may use online voices, which is allowed). It fails with an error or if it has not begun after `fallback_after_s`. The display counts its failures as the service counts those of its own entries: three in a row pause it for a minute.
- **The last entry that can speak** on this display has 15 s, and the service is told so with `last=1`. Entries after it do not count if they cannot speak here: the browser without speech or paused, or an entry without a voice for the language (`speaks`).
- An entry without a voice is not asked at all.
- The answer to a request may be newer than the status: an entry that answered `speech_unavailable` is not asked again for a minute, or until the entries, what they speak or `fallback_after_s` change.
- The first three entries that can speak (a paused one does not count) always have their turn, even if the first two use up their time. No entry begins later than 5 s past the time of two entries (15 s with the default, 35 s with 15 s) after the first: a late announcement is worse than none. So a fourth has its turn only if those before it failed sooner.
  - The time an announcement waits for others once it is ready does not count.
  - Announcements do not pile up meanwhile: a newer one drops those it makes needless, also the one whose entries are being asked, and of the others at most five wait (`SpeechQueue`).
- If the browser allows no sound yet, no entry is to blame: none after it is asked, and nothing is counted. The click that turns sound on also unlocks the browser's speech (`unlockBrowserSpeech`).
- An announcement that a newer one makes needless gives way until it is heard: also while the browser has been told to speak but has not begun (`onbegin` of `Sound.play`).
- `EntrySpeaker.clip` gives `null` if nobody can speak on this display. Its `onstep` hears how it went with each entry (`EntryStep`).

The view chooser says below the sound settings what to expect (`speechHint` in `ui/src/lib/speech.ts`, texts `view.voice.*`), from the entries for the view's language, whether they have a voice (`speaks`) and whether the chooser's own browser can speak:

- `off`: speech is switched off;
- `browser`: the browser speaks only because the entries before it have no voice;
- `no_browser`: only the browser is to speak, and it cannot;
- `none`: nobody can speak, also without an entry for the language.

Otherwise it says nothing, also where the browser is first or alone and speaks. It does not know pauses.

Events in `short` are spoken in their short form: the drivers' names but no times, positions or numbers (`shortKinds`, `hasShortForm`, the `spokenText` argument `short`, texts `announce_short.*`). The text notices stay in full.

### Installing voices

Administrators install Piper voices on the same page (tab `install`, `ui/src/VoiceInstallPanel.svelte`). It acts at once, no save; a download opens `VoiceDownloadDialog.svelte` with its progress and outcome, which may be closed while the service goes on.

`voice_install.rs` (`VoiceInstaller`):

- reads the catalogue `voices.json` of the official Piper voice collection (`DEFAULT_BASE_URL`, `SLOTPILOT_VOICES_URL` overrides; kept an hour) through `Fetch`:
  - `HttpFetch`: ureq with rustls on ring, given to the agent, not ureq's default aws-lc with its long C build;
  - a fake in tests;
- downloads one voice at a time on a thread of its own into hidden temporary files in `voices/<language>/`, checks size and MD5 from the catalogue and only then renames config and model into place;
- installs uploads (model and config, the language from the config's `language.family` or `espeak.voice`);
- deletes;
- clears the speech cache after each change (`Speech::forget_cache`).

A name that exists is refused (`voice_exists`), never overwritten.

`voice_api.rs` serves it for administrators under `/api/settings/speech/`:

- `GET catalog` (`catalog_unavailable`);
- `GET installed` (with the download's progress, polled by the page);
- `POST voices/{id}/download`;
- `POST voices/upload` (multipart `model` and `config`);
- `DELETE voices/{id}`. Entries of the speech table that name the voice stay, so it has its place again once it is back; the question before deleting names them (`placesOfVoice`).

The UI offers only the catalogue's voices of the UI languages (`uiCatalog`). Nothing reaches the internet unless an administrator asks.

### Adding a speech engine

An engine of the service says whether it is ready, which voices it has and how it speaks a text. The table, the time an entry has, the pause after failures, the queue, the cache and the preparation work for every engine without a change. The browser is no engine: the displays speak with it themselves.

**The engine**, in the service:

1. Add a value to `Engine` (`speech_engine.rs`). Its `name` is a part of the cache keys and never changes. Its JSON name must be the same as that of the entry's kind (step 5), as the UI matches the two.
2. Implement `SpeechEngine` in a file of its own:
   - `ready`: whether it can be used at all.
   - `voices`: the voices that can speak now, the default of each language first. It is called for every announcement, so it must not ask a server; keep a list.
   - `utterance`: takes the text as it is shown and gives an `Utterance`, or `None` if the engine cannot speak now. It must be quick too.
   - `describe`: a few words for the start-up log.
3. The work is the closure given to `Utterance::new`. It runs on the queue's thread and may block:
   - It writes a whole WAV file to the path it gets. An empty file or an error counts as a failure.
   - It looks at `Stop` every few milliseconds. Once that is set it returns an error and leaves nothing at work: no process, no request, no open file.
   - It keeps no time limit of its own; the queue sets `Stop` when the time is up.
   - An engine that is a program uses `Runner` and `locate` (`speech_programs.rs`) and gives the text on standard input, never as an argument.
4. Add it to the list in `Speech::new` (`speech.rs`). The order there counts only for a request that names no entry and that no entry of the table can speak.

**The text** is the engine's own affair. If it reads something wrong, such as numbers or a name, its `utterance` writes that differently, as `Piper` does with the pronunciations. What it made of the text goes into `written`, which is a part of the cache key beside the engine, the voice's id and the language. So `written` must hold everything else that changes the sound, for example a speed that can be set. What is missing there keeps playing from the cache after a change.

**The entry**, in the store and the service:

5. Add a variant with its settings to `SpeechEntryKind` (`speech_entries.rs`). If the settings need rules, add them to `check_entries` and to `entriesProblem` in `ui/src/lib/speechTable.ts`, with the same test cases. A new kind changes no stored table. An older version leaves such an entry out and logs it.
6. `entry_voice` (`speech_voices.rs`) says which engine and voice speak for the entry.
7. `SpeechKind` and `SpeechDto` (`protocol/status.rs`) tell the displays the kind and the languages with a voice, and nothing else of the entry: they need no login.
8. `speech_settings_api.rs`: `Engines`, filled by `Speech::engines`, says whether the engine was found. `voices_known` checks the voice an entry names.
9. Make the API types and the type file for plugins anew ([Types in the UI](users-and-api.md#types-in-the-ui)).

The compiler finds the places in steps 1, 6 and 7, not those in steps 4 and 8.

**The UI.** The displays need no change: every kind but `browser` is asked of the service. The settings page does, and the type check does not find all of it:

- `ui/src/lib/speechTable.ts`: `speechKinds` (what the form offers), `engineFound`, which takes every kind but Piper and the browser for eSpeak NG, and for a kind with voices or settings also `draftOf`, `withKind`, `entryOf`, `malformed`, `isSame` and `entryVoice`;
- `ui/src/SpeechEntryForm.svelte`: the fields of the kind, and the column **Voice** in `SpeechSettingsPage.svelte`;
- `voiceLabel` in `ui/src/lib/speechSettings.ts`;
- the texts `speech_settings.kind.*` and `speech_settings.kind_hint.*` in every language.

**Keys and passwords** never go into the entry. The table is in the database, the database is in every backup, and `GET /api/settings/speech` gives the table out. They do not belong in the status, the log or an error message either. There is no place for them yet: an engine that needs one has to bring a place that no backup holds, such as an environment variable of the service.

An engine that asks a server on the internet raises two more questions:

- SlotPilot works [fully offline](architecture.md#fully-offline), so such an engine may speak only if an administrator adds it to the table. It never belongs in `default_entries`.
- `GET /api/speech` needs no login. Anyone on the network can have it speak any text, which costs money with a paid service. Protect it first.

**Tests** need no real engine: `speech.rs` has one made for a test (`Speech::with_engines`), and `step_speech` gives programs that run on command. Then describe the kind in the handbook ([Who speaks](../user/src/race-control/announcements.md#who-speaks)).

### Speech queue

A display's speech queue (`SpeechQueue`, at most 5 waiting) drops waiting announcements that a newer spoken one makes needless (`supersedes` in `ui/src/lib/views/supersede.ts`, which must list every announcement kind).

- Such newer ones: a newer best lap, lead change, warning of an empty tank on the same lane, resume after a pause, the end of a run after its lap news, ….
- The events of one message are judged together (`pushAll`).
- The one playing gives way too as long as it does not speak yet, for instance while the entries are asked (`Clip.giveWay`): its speech is left out, its tone ends. Once it speaks it always ends.
- The order stays: an announcement never overtakes one before it.
- The notices stay complete.

Only the announcement playing and the next one are loaded, the next one once the one playing has loaded (`Clip.load`). They would otherwise use up each other's time in the service's queue, and what is dropped before its turn is never made.

`stop()` breaks off the request, stops the sound, frees its file and asks no other entry. The view clears the queue when the connection is lost, a race starts anew, a replay begins, ends or jumps, and when its sound is switched off.

### Test tab

The page's last tab (`test`, `ui/src/SpeechTestPanel.svelte`, logic in `ui/src/lib/speechTest.ts`) says a sample announcement with sample drivers, or a text of one's own, in this browser and in one of the UI's languages.

- It goes through the saved table with the `EntrySpeaker` of the displays (`testClip`), a new one for each test: what a test found, e.g. an entry without a voice or a browser that fails, is not remembered for the next one.
- The service cannot tell it from a display, so its failures count and may call for a probe. **Listen** on the general tab names a voice instead and counts for nothing.
- The report has a row for each entry of the table, also those that are off or for another language (`testRows`, from the `EntryStep`s so far). While the test runs it shows whose turn it is. `tookTooLong` marks an entry that spoke after more than `fallback_after_s`, which only the last one that can speak may.
- Unsaved changes do not count, short forms and pronunciations included; the page tells the panel that there are some (`unsaved`).

### Signal tones

Signal tones (Web Audio, made in `ui/src/lib/tones.ts`) are chosen per event apart from speech; the chooser shows both per event in the groups of `soundGroups.ts`.

- `ui/src/lib/views/signals.ts` maps every announcement kind to a tone or none (checked at compile time) and holds the choice.
  - The beeps of the start lights are among it as `start_lights`.
  - Link parameter `tones`, preset field `tones`; all but the lap click by default; `say` holds only announcements.
- A tone and the speech of an event play as one clip in the speech queue, the tone first.
- The start lights' tones are the `start_lights` entry of `tones`: a beep per step of the countdown, a beep for the start and the horn of a Le Mans start (`lightsTone` in `ui/src/lib/startLights.ts`, `lightsBeep` in `tones.ts`; see [In the browser](racing.md#in-the-browser)). They play at once, outside the speech queue.
- In a pursuit race the same choice plays the beeps of each shown lane's own countdown (`laneCountdownTones`, see [Pursuit races](racing.md#pursuit-races)): a `step` beep at 3, 2 and 1 s left and the `go` beep at its green. `ViewPage.svelte` plays the tones of each snapshot once (`StartTones`), against the snapshot before, so lanes and lights at the same moment beep once. The first snapshot plays nothing, nor the first after a lost connection (`StartTones.forget`), which would otherwise play a late start when the connection is back after green.

## Slide show

Race views that are idle show a slide show of recent results, records, series tables, highlights, fun facts, a quiz question, the sign-up and own images.

### Settings and content

The store's `slideshow.rs` holds the settings (`SlideshowSettings`, the `slideshow` setting as JSON read over the defaults by `over_defaults`, so no migration):

- `slides`: every `SlideKind` once in its order with `on`, kinds missing appended, unknown ones dropped;
- `slide_s` 10, 3–300;
- `wait_s` 60, 0–3600;
- `checked` with `SlideshowProblem`.

It also holds the pure pieces of the slides:

- `recent_results`: the newest `RECENT_RESULTS` 3 races, mini races and overall results of a race in heats, never imported ones.
  - Each comes with its podium of up to three not disqualified with laps and its best lap.
  - A team's name stands before its driver's.
- `highlights` from the statistics' `run_facts`:
  - most wins and most podiums since the start of the local year;
  - most laps and the most consistent driver (the smallest mean spread of runs driven alone) since the start of the local month;
  - `period_starts` asks SQLite's `localtime`.

### Own images

Own images are `photos/slides/<n>.<ext>` (`SlideImages`, `Photos` keyed by `SlideImageId`, numbered after the last, at most `MAX_SLIDE_IMAGES` 50). They are stored, made safe and served as a driver's photo, so backups hold them.

### Fun facts

The store's `fun_facts.rs` finds the facts, the server's `fun_facts.rs` keeps them and says which is on, and the UI's `lib/views/funFacts.ts` puts them in words.

**Finding them.** `fun_facts(&FactSource)` gives those that fit today, from the `ActivitySource` (the results and the lap log summed up, see [Activity](results.md#activity)), the lanes' lengths, the scale and the time:

- Each kind is a function in a file of the module, `fn(&Known) -> Facts`, listed in `KINDS`. `Known` holds what they share: the activity of all time and a `Career` per driver who may be named.
- It gives values as a variant of `FunFact` (tagged by `kind`), never sentences, each with what it is about (a driver's id, a year). Kind and subject are the fact's id, which stays while its numbers change.
- Of a kind that fits many, at most `A_DAY` 3 a day are taken. They and the order of the day are drawn by a hash of the day, so they are the same all day and after a restart; the facts of a kind are spread evenly over the day's order.

Rules for all kinds:

- They count as the activity and the statistics do (`fun_facts/tests.rs` holds them to the same numbers), so results of other installations and runs on the simulator are out.
- Whoever is not known or goes by a stand-in ("Guest 2", `slotpilot_import::is_placeholder`) has no `Career` and is never named. Drivers come as `ResultDriver` with the year of birth where namesakes need it.
- Nobody is shown up: no facts on who is last or was punished; `nemesis` is told of the one who wins, and only if the other wins races too.
- Laps under half the usual time of their track (`UsualLaps::shortest_ms`, half the median from 100 laps on) are the most of nothing; laps over three times of it do not count for the driving time and the speed.
- A driver's best lap is that of the statistics (`Drove::best_s`), so also one a result of the past [only names](results.md#the-tracks-own-past): else a step forward could be told of somebody who was faster before.
- What is not known is not claimed: a lane fact needs nine in ten laps on known lanes, a time of day needs a known clock, a tie has no winner.
- The track is named only if laps were driven on several.

| Kind | What | At least |
|---|---|---|
| `distance` | the way of all cars, ever and this year, and of the ten drivers with the most laps, compared with a well-known one | 1,000 laps and 10 km, a driver 500 and 5 km; at most one lap in ten without a length |
| `milestone` | a round number of laps, races or wins of a driver, or of races of the track, in the last 30 days or soon | laps from 1,000, races from 25, wins from 10; soon: 2 % of the laps or 3 races left, driven in the last 60 days |
| `on_this_day` | a race day this day of the year | a race of two starters, a year ago; a winner only if one alone won most |
| `first_race` | a driver's first race this day of the year | 10 races since |
| `busiest_day` | the day with the most laps | 500 laps, 20 days with laps, at most 5 % of them too short |
| `most_starters` | the biggest field | 5 starters, 20 races |
| `winning_streak` | the most wins in a row | 3, by one driver alone |
| `most_laps_in_a_day` | of one driver | 200, 20 days of drivers |
| `photo_finish` | the closest finish | under 1 s, 20 finishes known; equal times are left out, as they may be a time copied |
| `rivals` | two about as often ahead of each other | 10 races over a year, each ahead in 40 % |
| `nemesis` | one mostly ahead of the other | 12 races, ahead in 75 %; the other ahead twice and with 3 wins |
| `favourite_lane` | the lane a driver drives most | 300 laps on a track of 3 lanes, 30 % and twice an even share |
| `most_improved` | the best lap better by most this month, else last month | 100 laps before, 20 in the month, 1 to 12 % better |
| `comeback` | back after a long break | a year and 5 race days missed, 3 race days before, 3 since or back for 60 days at most |
| `most_loyal` | there on most race days, in 12 months and ever | 10 race days and half of them; ever 30, there on 20 |
| `lap_twins` | two or three with the same best lap | 50 laps each |
| `lucky_lane` | the lane that wins most often | 30 races with all lanes known, 20 starts per lane, a quarter more often than the lanes together |
| `driving_time` | all timed laps one after the other | 10 hours |
| `busiest_time` | the weekday with the most laps and its busiest hour | 2,000 laps on 20 days; the hour with half the clocks known |
| `scaled_speed` | the mean speed at the size of the original | 1,000 timed laps with a length, a scale |
| `sixty_seconds` | laps and way in a minute of a race | 100 whole minutes of races |
| `round_lap` | when lap 10,000 and other round ones were driven, and on which lane | the lane only if the clock of all laps that day is known |
| `busiest_minute` | the most laps in a minute of a run | 10 laps, 5,000 with a known clock |
| `most_driven_lane` | per track | 1,000 laps, 10 % more than an even share |
| `longest_drive` | the most minutes in a row with a lap on a lane | 15 minutes |
| `catch_up` | places gained from the end of the first lap to the result | 3 places, 10 laps, 10 races whose lead is known; all as good are told, no record is claimed |
| `lead_changes` | the race with the most | 5, 20 races whose lead is known |
| `start_to_finish` | most races won without giving the lead away | 3 wins, 20 races whose lead is known |
| `fastest_reaction` | from the green to the first pass in a race, per track | 20 reactions of 0.1 to 1.5 s without a false start |
| `chaos_record` | the race interrupted most often, naming nobody | 5 pauses that ended, one of them chaos; 20 races |
| `undisturbed_race` | the longest without chaos, pause or lost connection | 10 minutes, 20 races, 5 of the others disturbed |
| `fastest_pit_stop` | with new tires or fuel | half a tank or new tires, 10 such stops |
| `last_drop` | the least fuel left at the finish | 0.05 to 5 %, refuelled on the way, never empty, 10 finishes with the fuel known |
| `rain_king` | most wins in races it rained in | 3 wins, 5 such races |

The last nine come from `RaceMoments` (`race_moments.rs`), what the events and gauges of a race or heat tell, worked out with the `run_facts`:

- Only a result with a `Start` event has them, so none of another race program: that nothing happened in it is not known.
- `lead` is `None` where the laps as timed do not tell the result: another ranking than by distance, corrections, a disqualification, laps deducted, a gap at the start or the metre lap at the end (over heats, the cars begin anywhere on the track).
- Chaos called on a race view is logged as a pause, so `chaos_record` counts and words both together.

A 29 February has its anniversary on a 29 February only. The lengths of what a way is compared with are in `ComparisonPlace::LENGTHS`, each with its source. The scale is the one all cars and race profiles have that have one (`one_scale`), else none.

**Which is on.** The server's `FunFactsState` keeps the facts until the day, the results, a lane's length or the scale changes, and for `MIN_AGE` 10 minutes when only the lap log does; one request finds them, others wait. `FactRotation` then turns them, the same for all displays:

- The one on stays for a round of the slides less half a slide (`hold` in `slideshow_api.rs`), so displays that ask at about the same time get the same one, and one that asks once a round gets another each time.
- None comes again until all had their turn, and the last three kinds wait if others are left.
- A round (`Round`) has a fact and a quiz question, both begun at the same time and never of the same kind. `hold` is told which of the two are on, as a question lasts longer than a slide.
- It is kept in memory only: after a restart the order of the day begins anew.

**Adding a kind:**

1. Add a variant with its values to `FunFact`, a function that finds it to the file that fits best, with its least amounts as constants, and a line to `KINDS`.
2. Test it in `fun_facts/tests.rs` with numbers worked out by hand, also just below the least amount, with a tie and with somebody unknown.
3. Make the OpenAPI specification and the types anew ([Types in the UI](users-and-api.md#types-in-the-ui)); the type check then asks for the case in `factText`. Add its texts (`fun_fact.*`) in every language and an example to `funFacts.test.ts`.
4. Add it to the table above and to the handbook's [Slide show](../user/src/race-control/slide-show.md#fun-facts) page.

### Quiz

`fun_facts/quiz.rs` makes a `Quiz` of a fact that suits one: the fact, three or four answers and which is right (`Found::quiz`). `quizText` in the UI's `lib/views/quiz.ts` asks the question, writes a number answer by putting it into the fact, and explains with the fact's own sentence.

- **No wrong answer may be right too.** Only facts with one alone on top are asked for, so not `catch_up` or `last_drop`. Numbers are 1.6 times apart (1.35 for the speed) and at least 2. Whoever reacted as fast in any run is no answer to `fastest_reaction`, nor is a lane with too few starts to `lucky_lane`.
- **Nobody is embarrassed:** wrong drivers are three of the eight with the most races, with 3 race days and 100 laps each, and never a namesake.
- **The same everywhere:** the answers are drawn and shuffled by the hash of the day; numbers stay in ascending order, the right one at a place drawn.
- **Times:** `SlideshowSettings::quiz_seconds` gives the question three fifths of a slide, 8 to 20 s, and the answer the rest, at least 6 s.

To ask for another kind, add it to `quiz` in `quiz.rs` and its question to `quiz.ts` and the texts (`quiz.*`).

### API

The server's `slideshow_api.rs` (tag `slideshow`, experimental):

- `GET /api/slideshow?track=` (public, in `PUBLIC_READS`) answers, with content only for slides that are on:
  - the settings, the records of that track, `results`;
  - the tables of the open series that have rows (`open_series_tables`, by name);
  - `highlights`, its facts through the shared `StatisticsState`;
  - `fun_fact`: the fact of this round, `null` while none fits (see [Fun facts](#fun-facts));
  - `quiz`: the question of this round with `question_s` and `answer_s`, `null` while none fits;
  - `signup`: the key and the Wi-Fi's name while the sign-up is open and its slide `signup` is on;
  - and always the `images` with versioned addresses.
- `PUT /api/slideshow/settings`, `POST /api/slideshow/images` and `DELETE /api/slideshow/images/{id}` (race control; `invalid_slideshow`, `too_many_slide_images`, `unknown_slide_image`, the photo codes).
- `GET /api/slideshow/images/{id}` (public).

### In the views

`ui/src/lib/views/slideshow.ts` decides:

- `isIdle`: setup, no start lights, no podium or heat podium, no race evening open, no run offered for recovery;
- `hasSlideshow`: designs with lanes but the phone, so not the chaos button or the bracket;
- `slidesOf`: the slides in the order set, one per open series and per image, one with the fun fact, one with the quiz question, those empty left out;
- `runSlideshow`:
  1. asks the service when idle begins;
  2. waits `wait_s`;
  3. shows each slide `slide_s`, a quiz question `question_s` and then with its answer `answer_s`;
  4. asks again after each round, keeping what it had if that fails, `RETRY_MS` when there is nothing.

`ViewPage.svelte` runs it while idle and shows `views/SlideshowScreen.svelte` (in `ResultFrame.svelte`'s look, race control's buttons at the bottom); the start lights end it at once. Drivers of the same race with the same name show their year of birth on every slide (`shownName`).

Where race control's buttons show, `views/NextLine.svelte` stands above them: what the start begins (`setUpText`) and the lanes with their drivers (`nextDrivers`, `NextSeats.svelte`), up to four beside each other, else in two rows. It is part of the frame's footer, so the slide gets smaller instead of being covered; its own sizes follow the window, not `--v` of the frame, which depends on the footer's height. A closed race day keeps the slide show away until something else is set up ([results.md](results.md#an-evening-under-way-in-the-ui)).

A display switches it off with `slideshow=off` (preset field `slideshow`, missing means on; `ViewSettings.slideshow`, a checkbox on **Set up a display** where `hasSlideshow`).

Race control's page `ui/src/SlideshowSettingsPage.svelte` (`/slideshow`, `manage_slideshow`) sets slides, order and times and adds and removes images with `ImageUpload.svelte`; displays take changes at their next round.

## Winner screen

Once a race, mini race, qualifying or race in heats is over, every race view shows the winners on a podium or the winner's card beside the list.

### Long numbers

The lists of the winner screen and of a heat's finish screen (`HeatScreen.svelte`) have the class `columns` of `ResultFrame.svelte`: their lines share their columns (CSS subgrid), each as wide as its longest value, so nothing sticks out of a line. A browser without subgrid (Chrome before 117) gives each line these columns for itself: nothing sticks out either, but the lines need not align. Where long numbers, as "+12 marks" after a metre lap, would leave the names too little room, all numbers of the list shrink alike (`numbersShare` in `ui/src/lib/views/resultColumns.ts`, by the lengths of the texts). On a screen taller than wide the heat's list then puts the best lap below the gap, and in the winner's card a long margin takes two tiles.

### Podium in the snapshot

The snapshot's `podium` is `PodiumDto` in `protocol/podium.rs`, built by `Session::podium` through the server's `podium.rs` from the run's result as `results.rs` builds it:

- `race_result`;
- `qualifying_result` with `ranking: qualifying`;
- or `meeting_result` for a race in heats, whose entries have no lane.

It is set only while a race, mini race, qualifying or race in heats is `over`, never for practice or between heats. Entries carry the drivers as `DriverRef` and the cars as `CarRef` (photos) and `time_ms`/`best_lap_ms`.

A run ended without drivers and without laps has a `podium` without entries: nobody won, so no winner screen covers the view (`resultScreen` in `ui/src/lib/views/heatScreen.ts`), which stays as at the end.

### Series table

`series` (`PodiumSeriesDto`) is left out unless the run's race result is assigned to a series.

- It is the series' table after the run, each row with its points and those `gained` in that round, and the series' `kind`, which says whether the rows' ids are drivers' or saved teams' (`series_api::podium_series`, cached by run and `results_stamp` in `App::podium_series`).
- It is shown on the winner screen as a tile of at most 5 rows, the display's own drivers kept, or in a series of teams their saved teams (`winnerRows` in `ui/src/lib/series.ts`, `ownCompetitors`, which takes only the ids of the series' kind, since drivers and teams count their ids apart).

### Track record

`track_record` is the record a lap of the run beat (`RunRecord::record`, set in `check_track_record` with the record before the run as `previous_ms`).

- It is kept when the result is saved.
- It has no lane in a race in heats.
- It is rebuilt by a replay from the record the journal kept.

### Screen and layout

`ui/src/views/WinnerScreen.svelte` covers the design in `ViewPage.svelte` (also the phone, whose parts stack on a portrait screen; the vintage design in its own colours). Logic is in `ui/src/lib/views/podium.ts`:

- `podiumLayout`: up to `PODIUM_PLACES` drivers on the podium, second–first–third by `podiumSteps`, else the list;
- `gapText`;
- `recordName`: who drove a track record of the run, the driver, else the team on its lane (never the winner's name, which in a team race is the team's);
- `isOwnEntry` tints the drivers of the display's lanes.

The car's image (`.car-image` in `app.css`, landscape) stands beside the driver's round photo, large on the winner's card, small in the list. Without a photo it stands alone, and only without both a place on the podium has initials.

The winner screen is on unless the link says `winner=off` (preset field `winner`, `ViewSettings.winner`, a checkbox on **Set up a display**).

### Fanfare and winner melody

Its fanfare is the existing `race_over`/`meeting_over` signal tone. When the winner (place 1, not disqualified) has a melody, the tone maker of `eventClip` (`EventSounds.tone` gets the event) plays it instead (`winnerMelody`, `melodyClip` in `ui/src/lib/melody.ts`):

- at most `MELODY_SECONDS` 15 s, the last 3 s faded out;
- in the fanfare's place in the queue, so the speech follows as before;
- a melody that cannot be played ends.

The link turns it off with `own_sounds=off` (preset field `own_sounds`, missing means on; `ViewSettings.ownSounds`, a checkbox in the sound section of **Set up a display**).

Only the fanfare of the winner screen is replaced; a heat's end and every other tone stay.

### Confetti

When the winner screen appears, a burst of confetti falls over it, trickling on, for 15 s (`ui/src/views/Confetti.svelte`).

- It is a canvas that clicks go through.
- Its colours are the winner's lane colour and the screen's gold, accent and fastest colours, so the vintage design has its own.
- It is not on a heat's finish screen, has no setting of its own, and shows nothing with `prefers-reduced-motion`.

## Presets

A preset stores the settings of a race view in the service so a display opens it by link or QR code.

### Storage and API

- `presets.rs` in the store (settings kept as opaque JSON; the service never reads or converts them).
- `preset_api.rs` under `/api/presets`:
  - creating, changing and deleting for race control and administrators;
  - listing them and `GET /api/presets/{slug}` are public, both in `PUBLIC_READS`, since the view chooser lists them without a login and a preset holds nothing secret;
  - `in_menu` beside the settings, a column of `view_presets` (0 for presets saved before it): whether the side menu lists the preset. A write without it leaves it as it is (`Database::set_preset_in_menu` only when the body has it); a new preset is not listed.
- Every change through the API calls `PresetState.changed`, which is `App::presets_changed`: it raises the revision of the presets and sends the status, which carries it as `presets_revision`. Like the views' it starts at the time of the start in milliseconds, so compare it for being different; `App::restore` raises it too. It is a revision of its own, not `views_revision`, since a new revision of the views mounts a layout shown anew on every display.
- `/preset/<slug>` opens one (`presetUrl`): `PresetView.svelte` loads it, then the theme it names (`openPreset` in `ui/src/lib/views/preset.ts`, with the deadline of the look), and mounts the view only after that.

### The stored form

`presetSettings` writes the settings with snake-case fields:

- `design`, `lanes` from 0, `mode`, `theme`, `language`, `sound`, `say`, `tones`, `speed`, `winner`, `start_lights`, `controls`, `own_sounds`, `slideshow`, `rain`, `ghost`;
- `track_logo`: whether the one logo shows ([views.md](views.md#the-logo)), named from when it was the track's logo alone;
- `options`, the view's own settings, only when there are any to write ([views.md](views.md#own-settings-in-links-and-presets)): a preset of a view without them is stored as before.

`viewFromPreset` reads them back, giving a missing or broken value its default and ignoring unknown fields; a preset without `options` has none. What the fields hold:

- `design` is the view's id (`slotpilot-tv`). A preset saved before the ids had the prefix names it by its older name (`tv`), which is read as the id (`resolveViewId`) and written as the id on the next save. An unknown one gives the first view; one that may be a package's waits for the views of packages ([views.md](views.md#waiting-for-packages)).
- `mode` is the colour scheme (`light`, `dark` or `null`).
- `theme` is the display's own theme (an id, `standard`, or `null` for the installation's).

Presets saved before themes held the colour scheme in `theme`. Reading is the migration: without a valid `mode`, a `theme` of `light` or `dark` becomes the `mode` and the preset has no theme of its own (`route.test.ts` holds it). Nothing is rewritten in the database; the next save from the chooser writes the new form. An older SlotPilot reads a preset saved in the new form without its colour scheme and ignores its theme.

### View chooser

The view chooser (`ui/src/views/ViewChooser.svelte`, the page **Set up a display** with the tabs **Presets** and **Set up a view**) is a page of the app with the side menu like any other (`/view`, in the menu's public section below the race), not a race view. It has two tabs (`ui/src/lib/views/chooser.ts`).

The **Presets** tab is shown first unless there are none or they cannot be loaded. `PresetList.svelte` shows them in a `DataTable`, the one loaded into the other tab marked (`picked`). Each row has open (a link, `presetUrl`), QR code, and with `manage_presets`:

- **Show in menu**, a checkbox in a column of its own that writes `in_menu` at once and loads the presets again;
- edit, which loads it into the other tab to change and save again;
- rename, which keeps its settings;
- delete.

Edit, rename and update leave `in_menu` out of their writes, so it stays.

### Presets in the menu

The side menu's views section ("Displays") is made of the presets marked for it (`menu.ts`, `sections()`), held by `menuPresets` in `ui/src/lib/menuPresets.svelte.ts`:

- `presetsForMenu` keeps those with `in_menu`, by name ignoring case, then by slug, as the service lists them.
- App.svelte and ViewPage.svelte pass each status's `presets_revision` to `follow`, which loads `GET /api/presets` when it differs from the one asked last (the first status gives the first load); once per revision, again after a load that failed, which leaves the menu as it was.
- The view chooser puts in the presets it loaded after each of its changes (`put`), so the menu follows at once; a load answered after that is dropped.
- `all` keeps every preset, also those not in the menu, for the choice of [what shows after the start](#after-the-start).
- `menuFor` reads `menuPresets.shown` as state, so the menu, drawn from it in the template, is drawn again. A preset entry links to `presetUrl(slug)` (`entryUrl`), as the presets tab's open does, a page of its own; it is current while the address is the preset's (`SideMenu`'s `current` is `{path}` on a race view).

Setting up a view goes in numbered sections:

1. The view from tiles in groups (`viewGroups()` of the directory, [views.md](views.md#the-directory); every view in exactly one group, checked at compile time and by a test):
   - big screens tv, tower and boards;
   - drivers cockpit, columns and phone;
   - analog sport, chrono and vintage;
   - others chaos and bracket;
   - own layouts (`own`): the layouts of packages, in the order of the directory, a group shown only while there are any.

   `DesignTiles.svelte` shows them as radio buttons, named by their entries (`names.tile`, `names.note`), with a sketch of each view drawn in the page's colours: a view built in by `DesignPreview.svelte` (by the view's id), a layout by `LayoutSketch.svelte` from its entry's `layoutPackage`.

   A layout's sketch is no live preview: `layoutSketch(layout, variant)` (`ui/src/lib/blockLayouts/sketch.ts`) places each block of the variant as a rectangle on the grid:
   - the wide variant on a tile; a missing variant falls back as on a screen, to `tall`, then `wide`;
   - with the padding and gaps, in a box whose longer side is 160 px like the other sketches;
   - every row and column an equal share (also those sized by their content, which only the drawn blocks know);
   - each rectangle in the colour of its block's group in the editor's palette (`race`, `times`, `extras`, `design`, `commands`, `plugin`, mixed from the theme's colours); a type no block has gets a dashed outline.

   A link that names no view starts on `defaultView()`, the TV big screen; a view without lanes shows its entry's `hint` below the tiles.
2. The lanes.
3. The display options (colour scheme, theme, language, speeds and the switches the design has). The theme offers "As set: <name>" (`null`, the installation's display theme by `appearance.name('display')`), Standard, then the built-in and the own themes without a problem from `GET /api/themes` (`themeChoices`); a chosen theme that is missing or has a problem stays chosen, marked missing, with a warning.
4. The sound (`SoundSettings.svelte`):
   - the events in the groups of `ui/src/lib/views/soundGroups.ts`, each event and the start lights' tones in exactly one group;
   - each group opens and closes, with how many announcements and tones are on and switches for the group;
   - above them all announcements and all tones on, off or to their defaults.

Lanes and sound are only for views with lanes, the switches for the slide show, rain and the ghost only for those whose entry has them, all read from the view's entry ([views.md](views.md#who-reads-the-directory)). A view with own settings gets a section for them after the display options, a form from its entry's description (`DescribedForm.svelte`, [views.md](views.md#own-settings-in-links-and-presets)); those built in have none, so it never shows for them.

### Actions and QR codes

Beside the sections are the actions (`ChooserActions.svelte`, a sticky column at the right, a bar at the bottom below a width of 720 px of the container `chooser`):

- the view's name (`names.title`) with a line on lanes, winner screen, ghost, sound and the view's own theme (`viewSummary`, by the entry's `lanes` and `ghost`);
- open, the link with copy, the QR code;
- saving as a preset under a name asked in `PresetNameDialog.svelte` (`dialog.modal`).

A preset loaded for editing or just saved is updated directly (keeping its name) or saved again as a new one, and its own link and QR code show.

Every QR code there is a button that opens `ui/src/QrDialog.svelte`: the code over the whole page as large as the window allows with the name and address below (closed by a click, **Esc** or its close button).

`/api/qr` is SVG, so it stays sharp at any size.

## Race views

The race views show a race on displays and phones in ten designs, without a login.

### Routes

`ui/src/main.ts` picks by path (`parseRoute` in `ui/src/lib/views/route.ts`):

- a view: `/view/slotpilot-tv|slotpilot-tower|…|slotpilot-chaos?lanes=1,3&mode=dark|light&theme=<id>&lang=de|en`, the path the id of a view of the directory ([views.md](views.md#the-directory)), built by `viewUrl`;
  - a link by a view's older name, its id before the prefix (`/view/tv`, also `/view/tv/`), opens the same view; the view then puts the address by its id into the address bar, the query as it was (`canonicalViewAddress`, not in a preview, [views.md](views.md#ids-and-aliases));
  - lanes are 1-based, all lanes if left out;
  - the view's own settings, if its entry has any, come last as `o.<key>=<value>` ([views.md](views.md#own-settings-in-links-and-presets));
  - the phone view instead asks and keeps the choice in `localStorage`;
- a preset (`/preset/<slug>`);
- the guests' sign-up page (`/signup?key=…`, `SignupGuestPage.svelte`);
- the sample page of the interface (`/design-sample?mode=dark|light`, `DesignSamplePage.svelte`), which previews show ([extensions.md](extensions.md#the-sample-page));
- or else the app of race control, which also has the view chooser (`/view`, also for a view no package has, once the views of packages are known: the page `view_chooser` in `menu.ts`, `chooserDraft` reading the link's settings before the address loses its query).

A view's link with `preview=1` shows it as a preview in a frame, which acts on nothing: no login, keys, swipes, chaos, sound or slide show, no menu, and its link stays as it is ([extensions.md](extensions.md#a-race-view-as-a-preview)).

A view's link with `replay=<result id>` replays that result on this display alone, `replay=0` the sample race built into the service, at `replay_at` and `replay_paused=on` to show one of its scenes ([results.md](results.md#the-sample-race)).

`mode=dark|light` is the colour scheme; without it a view takes this browser's.

`theme=<id>` is the display's own theme ([extensions.md](extensions.md#a-views-own-theme)):

- `standard` for the standard, any other id a theme's;
- without it the view shows the theme the installation set for the display, and so does a link whose theme is missing, has a problem or is no id at all;
- an old link's `theme=dark|light` is not recognised: it names a theme `dark` that cannot exist (`light` and `dark` are reserved ids), so the view shows the installation's theme in this browser's colour scheme.

Before mounting, `main.ts` names the page's area (a view and a preset are the display, every other page the interface) and its colour scheme on `<html>` ([extensions.md](extensions.md#naming-the-area)).

Views live in `ui/src/views/`, their logic in `ui/src/lib/views/`. The frame of every view, `ViewPage.svelte`, picks the screen it shows by `shownScreen` (`ui/src/lib/views/host.ts`: the view, or the lane choice, a result screen, the slide show or a message) and mounts the view through its interface in `ViewHost.svelte`, the designs built in by the adapter in `ui/src/views/builtinViews.ts`, the phone, the chaos button and the bracket with their commands from what only built-in views get (`BuiltinViewApi.commands`, [views.md](views.md#the-view-interface)); a view that fails to mount leaves the message "This view cannot be shown." ([views.md](views.md#what-the-frame-keeps), [Mounting](views.md#mounting)).

### Data for the views

For the cockpit and the fuel gauge:

- each standing carries its last laps (`recent_laps_ms`, at most `RECENT_LAPS`), how many laps have a time (`timed_laps`: the last of `recent_laps_ms` is that one; `laps` counts after penalties and with laps added by hand, so it can differ) the number of the best lap among them (`best_lap_number`, of equal laps the first, worked out from every lap with each snapshot, so right after a correction and a restart) and the best lap before the last (`previous_best_lap_ms`);
- the snapshot carries the track record (`track_record_ms`, [results.md](results.md#the-track-record-during-a-run));
- a tank carries its range (`laps_left`) and the race profile's low level (`low_level`).

### Driver names

A driver's name is written by `DriverName.svelte` in every view, on the finish screen of a heat and on the winner screen; elsewhere in the views on one line. Logic in `names.ts`:

- the last name smaller below the first;
- where the view has no second line (`nameLines` in `tower.ts`) or the last name would be too small to read, the first name alone, as "Max M." when another driver of the run has the same one;
- long names shrink before they are cut (`least` says how far; the winner's card and the podium go further);
- a team's name takes two lines, however small, before it is cut;
- a driver nobody knows (`driver_unknown`, only in the replay of an imported result) is **Unknown** instead of the lane's name, unless a team drove (`unknownDriver` and `isDriven` in `lib/lanes.ts`);
- the year of birth the service gives with drivers of the same name (`ViewName.year`) stands behind the last line shown and is never cut; see [drivers-cars-teams.md](drivers-cars-teams.md#birth-dates-and-drivers-of-the-same-name).

### Finish mark

A driver at the finish gets the same mark in every design (`FinishMark.svelte`: chequered flags, the text and, where the place does not already stand large beside it, the place).

- `ViewRow.finished`, never for a disqualified driver.
- In qualifying once the driver has driven their own run to its end (`QualifyingStanding::finished`, which stays during later runs), not for a run race control ended before, and with the place so far.

The design places it where it covers no value and moves nothing, with its size in `--finish-size` (the vintage board and the lane boards also set `--finish-bg`/`--finish-fg`). Its field is the global `.lane-mark` in `ui/src/app.css`, shared with the lane start mark.

### Lane start mark

A lane's start mark (`ui/src/views/LaneStartMark.svelte`) stands in the place of the finish mark in every design with lanes, in the same field and size, when the lane has no finish mark.

- `laneStart(snapshot, lane)` in `ui/src/lib/startLights.ts` says what it shows (`LaneStart`), `null` for nothing. It reads only `start_lights`, `state`, `standings`, `elapsed_ms`, `ready` and the lanes' `green_in_ms` in `track.lanes` (`LaneStartSource`).
- `falseStart`: red with "False start" and a red lamp on both sides while the lane is in the snapshot's `start_lights.false_starts` (see [False starts](racing.md#false-starts)).
- `greenInMs`: in a pursuit race, the running time left until the lane's own green (`green_in_ms` of the snapshot's lane, held during a pause), with "Start in" and a yellow lamp on both sides in the colours of the finish mark, e.g. "Start in 3.2": tenths rounded up, from a minute `1:05.3` (`formatGreenIn`), not localised like the other marks' numbers (see [Pursuit races](racing.md#pursuit-races)).
- `reaction` (`LaneReaction{ms, best}`): the driver's reaction time with "Reaction" and a green lamp on both sides, in the colours of the finish mark, for `REACTION_SHOWN_MS` (5 s) of the race clock from the standing's `reaction_at_ms` (shown while `0 ≤ elapsed_ms − reaction_at_ms < 5000`; see [Reaction times](racing.md#reaction-times)). The best of the start (`best_reaction`) says "Best start" in the colour of the fastest lap. Only the drivers of the latest start have `reaction_at_ms`, and a replay of a saved result has none, so neither shows a reaction.
- `ready` (`ReadyState`, only while the lane has nothing of the above): in setup (`state` `setup`), before a race's first start that asks who is ready (the snapshot's `ready`, see [Ready buttons](racing.md#ready-buttons)), "Ready" with a green lamp on both sides in the colours of the finish mark, or "Not ready" outlined, with empty lamps and a little faded, so the lanes still missing stand out (`readyState` in `ui/src/lib/ready.ts`). Never between heats: until the countdown calls up the next heat the views still show the heat driven last, while the lanes asked are those of the next heat, so a mark there would put the next driver's state under the last one; race control's list shows them, and the views only announce `all_ready`.
- The mark shows one state at a time, a false start before the countdown, the countdown before a reaction, a reaction before ready; each further state of a lane's start becomes a field of `LaneStart` and a branch of `LaneStartMark.svelte` in its place in that order.
- Race control's race page shows the mark too, under each lane's name in its standings (`.lane-start` in `RaceStandings.svelte`, `--finish-size` at the size of the lines below the name), but only the countdown: `laneCountdown(snapshot, lane)` gives a `LaneStart` with just `greenInMs`, `null` without one; false starts and the best start reach the page as notices of their announcements. The page plays no tones, so the countdown does not beep there.
- It shows also with `start_lights=off` and while the big start lights cover the view half-transparently; after a start called off, the start lights hide and only the marks stay for those 3 s.

### Designs

Every design reads the theme's fonts, the leader's colour and the page background the same way: text in `--font-view`, times, laps and positions in `--font-numbers` (`.mono`), titles in `--font-headings`, position 1 in `var(--leader, <the view's own colour>)`, the root on `--page-bg`. Without a theme each of them is what the view showed before. Which view reads which value: [extensions.md](extensions.md#what-the-race-views-read).

- `columns` (made of blocks: `views/blocks/CockpitColumns.svelte` and `TrackPower.svelte`; see [views.md](views.md#the-cockpit-in-columns-made-of-blocks)) shows the cockpit's values in one column per lane side by side, with the recent laps newest first and the track power and the weather once in a bar below.
  - It uses the cockpit's helpers and cards (`DriverCards.svelte`, `LapCompare.svelte`; the view sets their sizes through CSS variables).
- The `sport` gauges (made of blocks: `views/blocks/SportHeader.svelte` and `SportDials.svelte`; see [views.md](views.md#the-sports-gauges-made-of-blocks)) share one lap time scale around the fastest lap (`ui/src/lib/views/sport.ts`, SVG helpers in `dial.ts`).
  - They place the fuel gauge and the lap count by the card's shape (container queries: beside the dial, in the corners below it, or in a row under it).
- The `tower` works out its columns in draft pixels from the shape of its board's area, in the tower the window (`tower.ts`, `towerColumns`; the block `tower-list`, [views.md](views.md#the-timing-tower-made-of-blocks)):
  - the driver's name keeps a least width;
  - the tank narrows first, then the others;
  - the interval goes when that is not enough.
- The `chrono` stopwatches (made of blocks: `views/blocks/ChronoHeader.svelte` and `ChronoWatches.svelte`; see [views.md](views.md#the-chronograph-made-of-blocks)) time the lap under way in the browser from the snapshot in which the laps timed changed (`chrono.ts`, `RunningLaps`, by `timed_laps`, so a lap penalty or laps added by hand neither restart nor lose the lap under way; for show only). The driver cockpit and the block `last-laps` number the recent laps by `timed_laps` too (`recentLaps` in `cockpit.ts`).
  - A lap that began in a gap of the snapshots, as after a lost connection, is worked out from the known laps or not timed.
  - They rest on the last lap once none is under way (finished, disqualified, knocked out, not in the qualifying run, run over).
- The `vintage` board (made of blocks: `views/blocks/VintageBoard.svelte` and `VintageClock.svelte`; see [views.md](views.md#the-vintage-board-made-of-blocks)) compares the last lap with the average of the recent laps (`vintage.ts`) and has its own internal design values (`--vintage-*`).
- The lane `boards` (made of blocks; see [views.md](views.md#the-lane-boards-made-of-blocks)) show on a board per lane every value the other views show, and also the number of the best lap (`best_lap_number`) and the track record.
- The `phone` view lets anyone call chaos, which pauses the race; pause and resume need race control (both through `commands` of `BuiltinViewApi`, [views.md](views.md#the-view-interface)).
  - Its lanes come from the link, else from the choice on this phone (`laneChoiceOf` in `ui/src/lib/views/host.ts`, kept under `phone.lanes` in `localStorage`); without either it asks, and a link's lanes cannot be changed there.
  - A resume that is held back is disabled with race control's reason (`toggleHeldBy` in `ui/src/lib/views/phone.ts`).
  - A command the service refused is shown on the phone too.
  - It warns of a lost connection as the chaos button does (see [The warning of a lost connection](#the-warning-of-a-lost-connection)), but sounds only while a run is under way, and has no arming screen.
- `chaos` (`ui/src/views/ChaosView.svelte`, logic in `ui/src/lib/views/chaos.ts`) turns a phone into a chaos button:
  - the race's state in a bar;
  - the rest one button that calls chaos without a lane at the first touch while something runs or the start lights count down, flashing and vibrating where the phone can; anyone may press it, also without a login, but it calls nothing in a preview or while a replay shows (`commands.chaos()`);
  - for race control its command buttons take the button's place while nothing runs (see [Race control's command buttons](#race-controls-command-buttons));
  - it opens with a screen to arm it and warns of a lost connection with tone and vibration (see [The warning of a lost connection](#the-warning-of-a-lost-connection));
  - it has no lanes, race sounds (announcements, signal tones, start light tones), start lights or winner screen, so the chooser hides those settings for it (`showsLanes` in `route.ts`);
  - the same component is the block `chaos-button` of a layout (`block`: it fills its field), as `PhoneView.svelte` is the block `phone` ([views.md](views.md#the-blocks-of-commands));
  - the screen stays on, as on every race view (see [A screen kept on](#a-screen-kept-on)).

### A screen kept on

Every race view keeps its screen on while it shows, a display as much as a phone, which cannot warn of a lost connection with its screen off. The frame does it (`ViewPage.svelte`), never in a preview (`keepsAwake`), through `keepAwake` in `ui/src/lib/keepAwake.ts`, tested with a fake browser (`AwakeEnv`):

- **Wake lock.** The Screen Wake Lock where the browser offers one (HTTPS or localhost only). It asks for one lock at a time, and again whenever the page shows again and whenever the system lets the lock go while the page shows (the lock's `release` event, e.g. to save power); a lock let go before it was handed is asked for again.
- **Fallback.** Without the API, or when the browser refuses the lock, a silent looping video out of sight (`ui/public/keep-awake.webm` and `keep-awake.mp4`), which browsers keep the screen on for as well; it tries to play again with each touch. Where neither works, the screen goes off as it would, without a message.

### The warning of a lost connection

A marshal's phone must say when a press would do nothing. The chaos button and the phone view (`warnsOfLostConnection`) therefore warn when the page loses its connection; the rules are in `ui/src/lib/views/connectionAlarm.ts` (`ConnectionAlarm`, tested with fake timers), `ViewPage.svelte` wires them.

- **When it starts.** `Connection.connected` is false from the moment the page declares the connection lost: a socket that closed, or 6 s without a word from the service ([architecture.md](architecture.md#dead-connections)). The warning starts once that has lasted 2 s without a break (`WARN_AFTER_MS`), counted from when the connection went (or from when the design began to watch, e.g. on the page's start), not from each reconnect attempt. The gap of a new socket after a login, or a reconnect right after a short stall, raises none.
- **What it does.** The whole screen turns red with "No connection" and what does not work (`LostWarning.svelte`, z-index 13: over the view, its buttons and the lost connection's notice, below the menu). The chaos button is also inactive then (`chaosButton(…, lost)`), also for keys.
- **The alarm.** While the warning shows and it is to be heard, an alarm tone (a high-low siren, `alertTone('lost')` in `tones.ts`) plays and the phone vibrates three long pulses (`ALARM_VIBRATION`), at once and every 5 s (`ALARM_REPEAT_MS`) until the connection is back. It ignores the display's sound settings: it is a warning, and the chaos button has none.
- **When it is to be heard** (`alarmAudible`): on the chaos button always, whatever the race does, since it is a device of its own and the marshal must know before the next run; on the phone view only while a run is under way as last heard of: running, paused, or the start lights counting down. Between runs the phone's warning is only seen.
- **When it ends.** With the connection back the red screen goes; if the alarm sounded during the loss, a short rising tone (`alertTone('restored')`) and a short vibration (`RESTORED_VIBRATION`) say so. A design that stops watching (switched to another) ends it quietly.
- **Arming.** Browsers let a page sound and vibrate only after a touch (and the Vibration API needs one; some phones' browsers have no Vibration API at all: there tone and screen only).
  - The chaos button therefore opens with a full-screen "Tap to arm" (`ArmScreen.svelte`, over everything, the menu too). Its tap (taken on `click`, so nothing below gets the rest of the touch) unlocks the audio (`unlockAudio`), plays a short soft tone and vibrates briefly, and never calls chaos.
  - It covers race control's command buttons as well, so the page behaves the same for everyone: one tap, then everything works as before (the command buttons keep their own 3 s lock when they appear).
  - On the other designs the first touch or key anywhere unlocks silently; until then the phone's warning is visual only.
  - Arming lasts for the page's life (also when another design is chosen); a reload asks again.
- **Limits.** A locked screen or a page in the background cannot warn (browsers freeze its timers and stop its sound), which is why every race view keeps the screen on. Commands pressed in the 2 s before the warning are dropped as before, with the lost connection's notice.

### Speeds

Speeds (`ui/src/lib/views/speed.ts`: off, the model's own or scaled up; link parameter `speed=off|real`, preset field `speed`, scaled up by default) show where the lane has a length, in qualifying one at a time that of the qualifying lane.

### Ghost lap

The ghost lap of the driver views and the lane boards (`cockpit`, `columns`, `phone`, `boards`: those with `ghost` in the directory, `hasGhost`) lets a driver drive against a reference lap. Logic is in `ui/src/lib/views/ghost.ts`; `ui/src/views/GhostBar.svelte` shows it under the last lap, on the phone under the times.

It is off by default and switched on per display with what it drives against:

- link parameter `ghost=run|track|record`, missing or `off` off;
- preset field `ghost`, `ViewSettings.ghost`;
- in the chooser a checkbox with a select of the reference.

The references:

- `run`: the own best lap of the run;
- `track`: the own best on the track (the saved laps and this run's, the faster);
- `record`: the track record (saved or set in this run, with its holder's name).

A reference that does not exist yet falls back to the next of track, run, record in turn (`fallbackOrder`), and the bar says which it drives against.

It runs only in practice and qualifying (`ghostRuns`) and never in a replay (the saved laps would include the replayed run itself and later ones).

SlotPilot knows where a car is only at start/finish and its timing points, so the ghost runs on the clock of the lap under way:

- Each standing in practice and qualifying carries `lap_clock` (races carry it too, timed as the race times the lap, for the chronograph: [racing.md](racing.md#the-lap-under-way)):
  - how long the lap under way has run since its pass at start/finish;
  - the split at each timing point passed;
  - `last_whole`, whether the last counted lap was timed whole, without a pause or a start in it.

  `LapTiming` keeps the lap under way per lane (`lap_clock`), and the snapshot gives none while the run does not run.
- Each standing also carries `best_sectors_ms` (the sector times of its best lap of the run).
- The saved laps (track record and each driver's best on the track, with sector times) come from `GET /api/records/ghosts?track=`, which `ViewPage.svelte` loads again whenever the track or the run's state changes.

The bar:

- fills in the reference's time from the pass at start/finish (run on in the browser between snapshots for at most `GHOST_RUN_ON_MS`);
- ticks where the reference's splits lie;
- marks the car at the last timing point passed;
- shows the gap of the latest comparison:
  - at a timing point the split against the reference's;
  - at start/finish the last lap (only when whole) against the reference as it was before that lap, only if that was of the same kind as the one the bar names (`ghostReferences`): the first lap timed in the run shows no gap against "best in the run", rather than one against the track's best or the record;
  - once the ghost has finished its lap the time the driver is late.

A pause empties it until the next pass at start/finish after the resume, and the first lap from the start is not timed by it. It has no sound of its own.

### Access, fonts and navigation

The views need no login and are read-only without one (race control's buttons below), and use the locally shipped fonts in `ui/public/fonts/` (OFL), listed in `schemas/slotpilot.bundled-fonts.json` ([extensions.md](extensions.md#bundled-fonts)).

Every view has the side menu, closed at first, its button shown only for a few seconds after the mouse moves or the screen is touched.

The arrow keys left/right and swipes step through the designs in a circle (`stepDesign` in `ui/src/lib/views/switch.ts`, over `rotationOf()` of the directory: the views with `rotation`, all but `chaos` and `bracket`, which are never stepped to or from).

- A swipe begun on a slider, a choice or the replay bar, or in the phone's lane choice, is left to them (`swipesFrom`).
- Stepping keeps lanes, colour scheme, language and sound.
- It replaces the address with the new view's link (a preset is left for a plain `/view/<id>` link).

## Race control's command buttons

Race control starts, pauses, resumes and ends runs with the same buttons on the race page, over the race views, on the chaos button's screen and in a block of a layout.

`ui/src/RaceCommands.svelte` (which commands, what holds them back, the question before ending or discarding: `ui/src/lib/raceControl.ts` on `commands.ts`) stands in three places:

- **Race page:** in a bar with the state badge and the race clock below the header, sticky at the top (other pages keep both in the header). The clock runs on between the snapshots as the race views' does ([views.md](views.md#the-race-clock-between-snapshots)).
- **Race views** (`ui/src/views/ViewCommands.svelte`, when it shows: `ui/src/lib/views/raceCommands.ts`):
  - shown to a login as race control or above, all of them while the race does not run (setup, countdown, pause, between runs, over);
  - folded during a run (`foldedCommands`, the `fold` of `RaceCommands.svelte`): the pause and **Controls** (`aria-expanded`), which brings out the others, the rain too. `FoldTimer` (`ui/src/lib/views/foldTimer.ts`) folds them again 8 s after the last use; it does not count while a dialog (`openModals` in `ui/src/lib/modals.svelte.ts`, counted by `Modal.svelte`) or the menu is open or the keyboard focus (`:focus-visible`) is in them;
  - over the view or, with the winner screen, as its `footer`, so one screen is enough for a race;
  - beside the phone's own pause and resume they are folded too, without those two (`elsewhere`), and not there in a countdown.
- **`chaos`:** it takes the chaos button's place (`ui/src/views/ChaosCommands.svelte`, one button below the other, two columns on a phone on its side) while nothing runs.
  - Not during a run or any countdown, nor while a chaos switch is on (`showsRaceCommands`).
  - There everything, also the link to a run to recover, is locked for 3 seconds whenever it appears, so that hasty taps on chaos do not hit e.g. resume (`lockCommands` in `ui/src/lib/views/chaos.ts`; the component is made anew each time, so no snapshot begins the lock again).
- **Layouts:** a layout with the block `race-control` in every variant has the buttons in that block (`RaceControlBlock.svelte`), at any time while race control is logged in, also during a run, and never over the layout; one with the phone or the chaos button in every variant has them as those views do; any other layout has them over it as the TV big screen. The blocks give commands only as the login allows ([views.md](views.md#the-blocks-of-commands)).

Each button says what it acts on (`ui/src/lib/commandText.ts`, also for the questions before a command and the dialog of `EndRaceDialog.svelte`): the part under way or next by its number or driver ("End heat 2", "Start group 3", "Discard Mia's run"), or the race, qualifying or practice, called the whole where it has such parts (`partsOf` in `ui/src/lib/meeting.ts`; "End whole race"). `RaceCommands.svelte` keeps the two sorts apart by a wider gap, upright on a phone by a new row. A button breaks its text where the i18n text has a line break (`commandLines`), so that a row of them stays short; a question joins the lines (`commandText`).

In the views it says beside the buttons what the race page says in notices (why a start is held back, a command refused).

While a run waits to be recovered, it links to the race page instead of offering a start, which would throw that run away.

Commands that cannot be undone ask first, the same on the race page, over the views and by key: `giveCommand` (`ui/src/lib/raceControl.ts`) asks what `commandQuestion` says (`end`, `discard`, `discard_heat`, `restart`). Ending while the metre laps wait for their entry (state `metre_laps`) has a question of its own: it names what is lost, and its button says "End race without metre laps". An earlier end, and a race in heats, with metre laps still missing (`open_metre_lap_lanes`, `meeting.open_metre_laps`) asks for those instead, in a dialog of its own (`askMetreLaps` in `ui/src/lib/confirm.ts`, `EndRaceDialog.svelte`).

A button of these clicked by mouse or finger gives up the focus (`releaseFocus` in `ui/src/lib/shortcuts.ts`, for all of them on their row in `RaceCommands.svelte`), so that the next space bar pauses instead of pressing it again, also after a question it asked was cancelled; pressed by the keyboard it keeps it. The sound button of a view does the same. So do the buttons of the list of drivers during a practice that move, remove or add someone (`LaneSetup.svelte`), on the race page and in the dialog of the views; pressed by the keyboard, one that moves a driver hands the focus to the one that undoes it.

Before a start that not everyone is ready for while the race profile waits for everyone (`holdingStart` in `ui/src/lib/ready.ts`), `giveCommand` asks "Not everyone is ready (Lane 2 waits) – start anyway?" (`notReadyQuestion`, by the lanes' names) and then sends `start` with `anyway: true`; the shortcut Enter asks the same. Race control's race page shows who is ready in setup at the lanes or at the first heat's seats ([Setup on the race page](#setup-on-the-race-page)), between heats at the next heat's seats in the plan, each with a button to mark the lane ready or not ready (`set_ready`) for race control.

**The metre laps** are asked for in a dialog over the view (`views/MetreLapDialog.svelte`, the same `MetreLapForm.svelte` as in the race page's panel):

- It opens by itself wherever race control's buttons may be (`viewAsksMetreLaps`), so not in a preview, a replay, without a login or on the chaos button, and only if somebody owes a metre lap (`owesMetreLaps`). It waits while another dialog is open.
- `MetreLapPrompt` (`ui/src/lib/views/metreLapDialog.svelte.ts`) keeps what **Later** said for the heat in `sessionStorage` until the race leaves the state `metre_laps`; a button before race control's others opens it again. It closes as soon as the metre laps are in, whoever entered them.
- What was meant for the race as it opened confirms nothing (0.7 s). After the metre laps `StartHold` (`ui/src/lib/startHold.svelte.ts`) holds a start back for 1.5 s, all of race control's buttons and the key **Enter**; so it does once a result was left, whose button stood where Start is now, once the drivers' dialog was closed in setup by a key on its button, and once a heat or run was ended, thrown away or begun anew by a command given here (`gave`): one Enter too many, or one that comes after another device was faster, starts no heat.
- While any dialog is open, a view takes no keys but the space bar ([Dialogs](#dialogs)), and a swipe over a dialog or race control's buttons switches no view (`swipesFrom`).

**Driver changes of teams** are made in a dialog over the view (`views/DriverChangeDialog.svelte`), opened by a button beside the pause that does not fold during a run:

- `driverChangeLanes` (`ui/src/lib/driverChange.ts`) gives its rows, one per lane with a team of several drivers; the button is there while there are any. `allowsDriverChange` says when a change is allowed, for the race page's standings too.
- Every driver keeps their place in the row, the one at the controller marked and no button, so that a double tap does not change back.
- The button stands out while a planned change is due (`isChangeDue`, `next_change.in_ms` 0, so with the procedure `pit`). The snapshot has no driving times and none of the rules' limits, so the dialog shows only the planned change.
- It closes once the change is in if only one lane has a team, else on Esc or **Close**, and when no change is allowed any more (the end, a countdown).
- The space bar pauses the race from the dialog ([Dialogs](#dialogs)). It neither resumes nor picks the driver in focus; Enter does.

**Beside the commands** a race view offers race control what the race page has elsewhere, only when the race page would (`offersBeside` in `ui/src/lib/views/raceCommands.ts`), and neither on the chaos button nor in a countdown:

- **Note positions** (`notesPositions`) between the heats, while `positionFields` names a car: `views/PositionsDialog.svelte` with the form of the race page's panel, `PositionsForm.svelte`. It closes once the positions are sent or the next heat begins. Sending them holds a start back as the metre laps do (`StartHold.hold`), since on the race page the fields stay and take one Enter too many.
- **Draw again** (`drawAgain`) in setup: the groups or the order of a qualifying by turns (`draw_qualifying_order`), or the start order of a race in heats if it is drawn (`draw_start_order`). As on the race page nothing is asked first. Swapping two drivers stays on the race page.

**Who drives** is changed in a dialog over the view (`views/DriversDialog.svelte`) with the race page's own list (`RaceDrivers.svelte`, below):

- `RaceCommands.svelte` has a button for it with `drivers`, beside the first command and never folded. It says how many wait for a lane and who (`waitingForLane` in `ui/src/lib/field.ts`; nobody where everyone drives in turn). The notice that too many drivers are chosen for a start leads there too.
- `viewChangesDrivers` says when: wherever race control's buttons show, in setup until the start lights count down and in a practice until its time is up, chaos included. Not between heats or groups. Once that is over, whoever ended it, the dialog closes; on the chaos button a run that goes on closes it as well, since the button comes back.
- The dialog shows what lies hidden behind it: whether the practice runs, a command refused, a lost connection. Only its list scrolls. The focus begins at the list, not in a field, so that no tablet brings out its keyboard; the button pressed by mouse or finger keeps no focus, so that the next space bar pauses.
- Escape closes an open list of a combo box first, then the dialog. The space bar pauses a practice from the dialog, unless a field has the focus ([Dialogs](#dialogs)).

Race control's shortcuts **Enter**, **Space** and **Esc** work in the views too, also during a run (`keyCommand`), but not on `chaos` nor on a layout that has race control's buttons in place of its chaos button; while a display still asks about its sound only a pause does. With the side menu open only the space bar does, and only to pause.

### After the start

Beside the start button on the race page, race control chooses what its browser shows after a start (`ui/src/AfterStart.svelte`, logic in `ui/src/lib/afterStart.ts`): stay (default) or a preset, also one not in the menu. Without any preset it says so, with a link to **Set up a display**, once they are loaded (`menuPresets.loaded`).

- **Kept** in `localStorage` as `after-start`: `stay` or `preset:<slug>`. The field shows what the kept choice stands for now (`shownAfterStart`), and a start goes there (`afterStartUrl`): a preset that is gone, or not loaded yet, is to stay, and so is a race view (`view:<id>`), which older versions offered. A renamed preset keeps its slug and so stays chosen.
- **What counts as a start** is the command `start`: by button or **Enter**, in setup and between runs and heats. A restart does not count: it only goes back to setup, and the start after it does. Starts by a start button at the track, over the API or from a race view move no browser.
- **Whether it was accepted:** the service answers a command only when it refuses it. `App.svelte`'s `send` tells the component of each `start` sent, after any question before it was answered, and `StartWatch` follows the connection:
  - accepted is a start that shows in the snapshot (the lights count down or the run runs) within `ANSWER_LIMIT_MS` and is not refused within `REFUSAL_LIMIT_MS` after that. The second wait is for the case that someone else started a moment before: their start shows first, the refusal of this one comes behind it;
  - a refusal, a lost connection, a start called off at once, or leaving the race page ends the waiting, so a later start of someone else moves nobody.
- **Going there** is `location.assign`, in the same tab, so the browser's back button returns to the race page, which waits for nothing then.
- **Place:** `RaceCommands.svelte` takes it as `besideFirst`, beside the first button, which is the start wherever there is one. It stays mounted while the buttons change, as it waits for the answer when the start button has gone already.

### Setup on the race page

While the snapshot's `state` is `setup` and no start lights count down, the race page shows `ui/src/RaceSetup.svelte` in place of the standings, which have nothing to tell before the start. The race page is up to 1640 px wide (`main.race` in `App.svelte`).

- **Left:** the box **Race** with the kind, the profiles, the length or the mini race's settings and the run's name (`choose_profiles`); below it the race evening ([`EveningPanel.svelte`, or `NextDay.svelte` without one open](results.md#an-evening-under-way-in-the-ui)).
- **Right:** `RaceDrivers.svelte`, which loads what to choose from and is also what the page of a practice under way and the dialog of the race views show. It has `LaneSetup.svelte`, a row per lane (`LaneAssign.svelte`, its data from `laneRows` in `ui/src/lib/laneRows.ts`): driver or team, car, start gap of a pursuit race, whether the lane is ready, and a button that brings the field to add a driver. The columns for start gaps and ready show only when a lane has something in them. What a Carrera Control Unit reports of a tank in setup stands below the car. In a race in heats and a qualifying [by turns](racing.md#qualifying-by-turns) `MeetingSetup.svelte` lists everyone in the field there instead, in start order; whose lanes are drawn has none to choose.
- **The list of drivers** is the same in both ([The field](drivers-cars-teams.md#the-field), the status's `field`): `FieldAdd.svelte` is the line below it (a pick box that adds at once, the whole club, emptying the list), `EntrantRow.svelte` a row of somebody without a row of their lane (in a race in heats everyone, else those who wait, under **Without a lane**). What a pick does, whom the club adds and the notice of drivers left out are in `ui/src/lib/field.ts`: `pickOnLane` lets somebody of the field change places (`place_entrant`), anyone else come in (`assign_lane`). `leftOutNotice` is a notice of the page and through `blockedBy` the reason at the start button.
- **Below, over the whole width,** in a race in heats or a qualifying by turns: the heat plan (`HeatPlan.svelte`), whose first heat is marked as next (`nextHeat` in `ui/src/lib/meeting.ts`) and says at each seat who is ready; of a tournament the bracket above it, the plan folded unless it tells who is ready.
- **Ready:** `ReadyToggle.svelte` is the badge, for race control a button (`set_ready`); `ReadyCount.svelte` the count with the help in the box's head.
- **Without the right to assign drivers**, or until they are loaded, both boxes on the right get no `roster` (`ui/src/lib/rosterChoice.svelte.ts` loads it) and show the same rows as text.
- **During a practice** `RaceDrivers.svelte` changes who drives on the page of the run ([Practice in turns](racing.md#practice-in-turns)).
- **Width:** `RaceSetup.svelte` is a container, as the side menu takes room or not: two columns from 1000 px, else one below the other, the race evening last. The tables of the right column (`.setup-table`) are containers of their own: below 1000 px the start gap goes below the driver, below 860 px the ready and team buttons show only their icon (`.compact-text`, still read out), below 560 px each row stands on several lines.

### The race page during a run

From the start lights on the race page shows `ui/src/RaceRun.svelte`:

- **Left:** the standings (`RaceStandings.svelte`), in a practice who has which lane and who waits ([Practice in turns](racing.md#practice-in-turns)), and in a race in heats or a qualifying by turns the heat plan ([Race control's page](racing.md#race-controls-page)).
- **Right:** the form open for a penalty or a correction, the metre laps (`MetreLapPanel.svelte`), between heats where the cars stand (`PositionsPanel.svelte`), the standings over all heats or groups or of everyone in a practice, the penalties and corrections of the run on show (`RaceEntries.svelte`, its data from `raceEntries` in `ui/src/lib/raceEntries.ts`) and the race evening. Who sees none of these has the standings over the whole width.
- **Below, over the whole width,** the bracket of a tournament.

**Penalties and corrections** are given at the driver's row (`give_penalties`, `correct_laps`), whose buttons open `RaceFormPanel.svelte`:

- The form belongs to the lane, driver or team, heat and run it was opened for (`ui/src/lib/raceForm.ts`): it stays with them when places change, sends that heat, and closes once the row is gone (`formFits`) or the run begins anew (`sameRun`: clock and laps start again). Its row stands out.
- It takes the focus at the kind, not at a button of the catalog, so that holding Enter on the row's button gives nothing. Escape in it closes it and does not pause the race. Once sent or closed, the focus goes back to the row's button.
- A row that moves would lose the focus in the browser; the standings give it back, as the next Space would pause the race.
- While the start lights count down the buttons are hidden but keep their room.

**Width:** `RaceRun.svelte` is a container with two columns from 1000 px, else the form, the metre laps and the positions stand above the standings and the rest below. The standings are a container too: with less room the buttons show only their icon, then the type is smaller and the photos go (the class `compact`, by the measured width: below 860 px, with the buttons beside a tank or tires below 1200 px), and below 690 px each row stands on several lines. Tank and tires share a column. The buttons at the end of a row must stay in sight at every width: the name's column has a smallest width and breaks long words, and with less room the word beside a bar goes below it.

**Command bar** (`.controls` in `App.svelte`): it stays at the top while the page scrolls, and tells its height as `--below-controls`, so what is scrolled to stays clear of it.

- In a window up to 640 px high it is one row where it fits, with smaller buttons and the run's name in small type below the clock; on a phone upright the name stands there too, whole.
- From the start on it has a line for the short notices of race events (`noticesInBar`), so that none covers a button or a form of the page. The line keeps its height while it is empty, shows the newest first and scrolls sideways. Elsewhere, and for visitors, the notices float at the bottom right.

### Keys on the race page

Race control's shortcuts (`ui/src/lib/shortcuts.ts`):

| Key | Does |
|---|---|
| **Enter** | start, next run or heat |
| **Space** | pause and resume |
| **Esc** | pause, as chaos |
| `?` | the list of shortcuts |

Ending, discarding and restarting deliberately have none.

Logged in, the keyboard also plays the simulator (`ui/src/lib/simkeys.ts`; which key does what on race control's page: `SimKeys.keyDown` and `keyUp`):

| Keys | Do |
|---|---|
| 1 to 8 | simulate a pass of that lane; holding the key keeps the car on the sensor, e.g. to refuel |
| The top letter row from Q (`KeyQ` to `KeyI` by position, so Q W E R T Z U I on a German keyboard; `sectorKey`) | pass that lane's next timing point in turn (`sim_sector`); on a lane with a speed trap of sensors also a trap, which takes 60 to 140 ms |
| **Alt** with a digit | hold the car at that lane's refuel sensor or in its refuel zone: pressing is the entry, releasing the exit; nothing on lanes that refuel at start/finish or not at all |
| **Shift** with a digit | press that lane's chaos button, **Shift** + **0** one without a lane (`chaosKey`) |
| **S** (`KeyS` by position) | hold the simulator's first start button long enough (`startButtonKey`, `sim_start_button`) |
| **Z X C V B N M ,** (by position, `KeyZ` … `Comma`; **Y X C …** on a German keyboard) | press the ready button of lane 1 to 8 (`readyKey`, `sim_ready`) |

### Start lights that stay dark

A start light at the track shows only the start modes of its type and the green of a start by race control and a Le Mans start (see [Lamps at the controller](racing.md#lamps-at-the-controller)), and only with the lamps they need wired. Two places tell which light shows what, from the status (`DeviceDto.start_lights`, the devices of the chosen track profile in its order, each light with its `type` and its wired `lamps`), since race control cannot read track profiles. The logic is in `ui/src/lib/startModes.ts`:

- `howShown(light, mode)` is the rule: `shown`, `partly` or `dark`. A light of another type is dark. Of the right type, it shows the mode whole when the lamps the mode needs are wired, in part when only some lamps the mode lights are, and stays dark when none is (`NEEDS`):

  | Start mode | Light type | Shown whole with | In part with any of |
  |---|---|---|---|
  | **Five-light start** | **Five-light start lights** | any red (fewer reds count down on those there and start with lights out) | the green |
  | **Traffic light** | **Traffic light** | red, yellow and green | red, yellow, green |
  | **Drag tree Sportsman** | **Drag tree** | ambers 1 to 3 and green | an amber, green |
  | **Drag tree Pro** | **Drag tree** | any amber (all come on together) and green | an amber, green |
  | **Start by race control**, **Le Mans start** | any | green | none: dark without green |

  A drag tree's red shows only a false start, so it counts for neither. A light shown in part is named as such rather than as shown or dark: it shows something of the start, but not all.
- `hardwareLights` numbers the lights over all devices as the track profile editor does, and `splitLights` parts them into those that show a mode, those that show it in part and those that stay dark.
- **Race profile editor:** below each occasion's start mode a hint names the lights that show it, those that show it in part and those that stay dark (`modeHint`, "Shown by: start light 1 (Five-light start lights, Due). Shown in part, as lamps are not wired: … Stays dark: …"); none for no start mode or a track without start lights.
- **Race page:** before a race or heat, a qualifying run or a mini race (in setup and between runs, not while the lights count down; `nextStartOccasion`) race control sees a notice of the lights that stay dark at that start and of those that show it only in part (`darkLightsNotice`). On a Carrera Control Unit (`onControlUnit` in `ui/src/lib/controller.ts`) the start is always the five-light start its lights count down (`nextStartMode` with `controlUnit`), and the mini race's setup has no start lights choice but says so (`race.carrera_cu.lights`).

### Track power that cannot be switched off

While a device reports that the track has power past its relays (`power_bypassed`, a Bepfe-Impulselektronik whose bridge switch is on), race control sees a warning on every page, in setup and during a run, one per device (`powerBypassNotices` in `ui/src/lib/deviceStatus.ts`), as neither a pause nor chaos stops the cars. The track test says it beside the device's state.

### A Carrera Control Unit in race control

From the status, race control shows a Control Unit's state with its dot (`controlUnitText` in `ui/src/lib/controlUnit.ts`: firmware, start lights in words, fuel switch, pit lane adapter) and, as notices, which fuel applies to the run under way or the next, and as warnings a switch changed during the run (which keeps how it began) and the Control Unit's fuel without a pit lane adapter (`controlUnitNotices`). The track test shows the same line among the device's facts. The race profile editor's hints are in [profiles.md](profiles.md#race-profile-editor).
  - The start mode comes from the race profile, which `App.svelte` reads for it (`GET /api/races/{id}`, again on every page change, as it may just have been edited; `nextStartMode` reads the occasion as files of every version have it), or for a mini race from the status's `mini.start_lights` (`f1`).
  - Nothing shows while the profile is not read, nor in practice or before resuming.

## List pages

List pages, forms, editors, settings pages, notices and dialogs each have one component and one look.

### Tables

List pages (results, records, statistics, series and race days, the event log, the analysis, drivers, teams, cars, race and track profiles, the lap log, the race control log, users, API tokens, the extensions page, OSRP devices, and the entries, events and voices of the speech output) use the whole width (`isWidePage` in `menu.ts`; other pages keep `main`'s readable width) and one table component, `ui/src/DataTable.svelte`, which the presets of **Set up a display** use too:

- columns as `Column`s (sort value, search text, numeric);
- a search over all columns and headings that sort, with the logic in `ui/src/lib/table.ts`;
- the page passes its buttons (new, export, import) as `toolbar` and renders cells in a `cell` snippet;
- `loading` says the rows are still being loaded.
- `rowOpen` makes the whole row open what it lists:
  - a click anywhere on the row calls it (`opensRow` in `table.ts`), but not one on a link, button, field or label in the row, which keep their own click, nor one with another mouse button or a key held, nor one that ends selecting text;
  - such rows have the class `opens`, whose pointer `app.css` sets once for all tables (the hover background is every row's);
  - the row gets no tab stop and no key handler: the keyboard and the middle button use the link in one of its cells (or, for an editor, its edit button), so a page passes `rowOpen` only where a row has one;
  - it is used by the results, race days, series, stored plans (for those who may edit them), records (the run's analysis), statistics (drivers, teams, cars), drivers and cars, teams, track and race profiles (the editor), the OSRP devices (the device's page), the themes tab (the theme's preview beside the list, with the eye in the row for the keyboard) and the Installed tab (the package's details);
  - tables whose rows have no single place to open (users, API tokens, logs, speech settings, voices, and the presets, whose link leaves the page for the race view) or whose tabs have a preview of their own (certificates, layouts, plugins) have none.

- Anything still loading says `state.loading` in a `.muted` paragraph with `role="status"`.
- Every other table sits in a `.table-frame` (`app.css`), with these modifiers:
  - `compact` for long lists;
  - `fit` for narrow tables;
  - `whole-fields` where its cells hold selects with short choices or text fields for names, which then never get squeezed: a form's field is as wide as its cell, and a width in percent lets the table squeeze the column below the text:
    - a select keeps the width of its longest choice;
    - a text field right in a cell is at least `9.5em`, which still leaves the track profile's device table whole beside the side menu at 1280 px, as its Connection column holds the kind with the connection below it;
    - up to 640 px, where the table scrolls anyway, such a text field grows to its whole value with `field-sizing: content`, so a long name is never cut off on a phone.
- A second line below a cell's value (a device's connection below its kind) is a `.cell-detail`: smaller and muted, and it breaks anywhere, so a long address wraps instead of widening the table.
- The track profile's lane table instead sizes its selects to the choice made (`field-sizing`), as its longest choices would make it needlessly wide.
- The track profile's lane tables (`TrackLanesTab.svelte`) show each lane on several lines where the tab has less room than their columns take (measured, `settingsWidth` and `pinsWidth`; the class `lines`), so nothing in them is only reached by scrolling sideways:
  - the settings keep the lane, its name, colour, minimum lap time, length and delete button on the first line below the headings; refuelling, timing points and top speed follow below, each with a label of its own (`.field-label`);
  - the pins stand below their labels, only those the lane uses;
  - on a phone each lane is a card (`cards`);
  - the cells are always the same, so it stays one table for a screen reader, which reads out the headings that are not shown.
- A row's buttons stand in a `.row-actions` in the last cell. They stay on one line, and from 700 px on in sight at the table's end where the table is wider than its frame.
- The buttons of a row, in a table or a list, are icons only: `IconButton`, `DeleteButton` for deleting and removing, or a link with `.button.icon-only`.
  - The label is the tooltip and the accessible name (`title` and `aria-label`). It is never left out: a touch screen shows no tooltip, and a screen reader reads nothing else.
  - The same action has the same icon in every list: `Pencil` edits, `TextCursorInput` renames, `Copy` copies, `CopyPlus` copies something built in as one's own, `Eye` previews, `Trash` deletes or removes.
  - The text stays beside the icon only for a decision where a mistake hurts: accepting, merging or rejecting a guest's sign-up, taking back a penalty or a correction (`RevocableList.svelte`, `RaceEntries.svelte`), downloading a voice, driving a race day and opening it again.
  - Buttons for the whole page or panel (a toolbar, a form's Save, the actions below a preview) are no row buttons and keep their text.
- A checkbox or radio button that has a cell for itself (no `label` to tap) is larger with touch.
- Every tab list is `ui/src/Tabs.svelte` (keys in `ui/src/lib/tabs.ts`).

### Global building blocks

Forms and pages share global building blocks in `app.css`; components add only what is their own.

- `.panel.wide` for a panel as wide as the page's content, as on the OSRP devices page and the connector test: the fields in it (labels, `.pair`, a `fieldset` without a table over the whole width) are at most 1200 px wide and stand at the left, its tables use the whole width;
- `.form`, `fieldset`, `fieldset.plain` and `fieldset.contents` (no box, only to switch its fields off together), `legend`, `label.check`, `.buttons`, `.muted`, `.hint` (no line longer than about 120 characters), `.num`, `.mono` (also every `code`);
- `.pair` for fields side by side, level with each other also where one label takes two lines; below each other up to 480 px;
- `.inline-fields` for words, fields and buttons that read as one line ("Counts from a stop of [1] s", a section of an evening template): a number is `6em` wide, a select as its choices, another field as `--field-width` says, where a form's fields otherwise take the whole width;
- `dl.facts` with `flow` for values with buttons beside them;
- `dl.figures` for key figures as tiles, `wide` for those with longer lines (the statistics);
- `.fields` for labels outside a panel;
- `.subhead` for an h3 in a panel;
- `button.small` for quick switches beside other content (a group's all on and all off);
- `.section-head` for race control's small headings;
- `.panel.marked` for a panel that waits for race control's input (metre laps, a penalty), with a lane's colour at its edge (`--lane-color`);
- `.panel-head` for a panel's title with something for the whole panel at its end (a count, a choice);
- `.form.field-grid` for a form's fields in two columns, `.full` for one over both; `.with-button` for a field with a button beside it;
- `.setup-table` on a `.table-frame` for race control's tables of setup, with fields in their rows ([Setup on the race page](#setup-on-the-race-page));
- `a.title` for the title of a result, a series or an evening as a link to it (the results list, a series' calendar, an evening's sections, the statistics' best laps); `a.alone` for another link that stands by itself, with the same room around it for a finger;
- `.below-name` for a second, smaller and muted line below a name outside a table (in one it is `.cell-detail`);
- `.lane-dot` for a lane's colour (`--lane-color`) before its name or number in a table cell, as in the event log;
- `.lane-swatch` for a lane's number on its colour (`--lane-color`) before its name where lanes are chosen: the lane choice of **Set up a display** and the phone's;
- the race views' `.view-head` and `.view-message`.

A new kind of piece also goes on the sample page of the interface (`DesignSamplePage.svelte`, [extensions.md](extensions.md#the-sample-page)), so theme previews show it.

### Polling and list state

A page that asks the service again and again uses `poll` (`ui/src/lib/poll.ts`; `$effect(() => poll(…))`):

- never twice at once;
- resting while the tab is hidden unless `whileHidden`, as the connector test needs.

A list page keeps its lists, error and notice in a `ListPage` (`ui/src/lib/listPage.svelte.ts`):

- `change` runs a change, then loads the lists again with `changeThenReload` from `ui/src/lib/change.ts`, whether it worked or not, clearing the error and notice before.
- `message` is both for `Notice`, the error first.

### Outcomes

The outcome of something the user did (saved, deleted, imported, tested, failed) is always `ui/src/Notice.svelte`: an `Outcome` made with `ok(text)` or `fail(text)` from `ui/src/lib/notice.ts`, a paragraph where the action's button is or above a list page's form (`overEditor`).

- A success is `.success` with `role="status"` and goes after 4 s (`SUCCESS_SHOWN_MS`).
- An error is `.error` with `role="alert"` and stays until the next action clears or replaces it.
- States and live notices (the connection, race control's notices, a download's or a firmware update's progress and end, a restore done) are not outcomes and stay as they are.

### Errors and warnings

- Other errors are `.error` (a list of problems `ul.error`) with `role="alert"`.
- A field whose value is refused gets `aria-invalid`, its border then red in every form (global in `app.css`).
- Warnings that keep nothing from going on are `.warning` (a list `ul.warning`).

### Dialogs

Every dialog is `ui/src/Modal.svelte` (`showModal`; the global `dialog.modal` look, 440 px, an h2 `title` or a `label`):

- **Esc** closes it and stops there, so it is no race control shortcut.
- The **space bar** stops the cars that go on behind it (`StopBehindDialog.svelte`, `spaceBehindDialog`; once on the race page and once in a race view, for race control). It calls a countdown off too.
  - It works wherever the focus is but in a field that takes a space, and never presses a button there: a question such as "End?" stays open and unanswered. A press that follows does nothing, so it does not resume; **Enter** answers.
  - Where nothing can be stopped or resumed, it is the dialog's own as usual.
- The focus moves into it (`initialFocus` or the browser's first control) and back where it was once it closes or its component goes away (`focusReturn` in `ui/src/lib/modal.ts`).
- Buttons go last in `.buttons`, Cancel first, the primary one last.

It is used for the questions, the package choice, the approval of a package's plugins, the preset name, the voice download, the list of shortcuts, and the QR code in its own full-screen look (`kind`).

### Questions and deleting

Questions before something that cannot be undone go through `confirmDialog`, never `window.confirm` (`ui/src/lib/confirm.ts`, `ConfirmDialog.svelte`, on `Modal`):

- `danger` for deleting or throwing away, Cancel focused then;
- `detail` for a line below the question.

Deleting something stored always asks, with `confirmDelete(t, name, consequence)`: "Delete “name”?" with a line on what follows where that matters, a red Delete button. `confirmDeleteOr` adds a gentler way out (cancelling a race day).

- The words are in `ui/src/lib/deleteQuestion.ts`; `deleteChoice` gives the same buttons for a question of its own, as a result's or a slide show image's.
- Removing a row from a form being edited asks nothing, since Cancel undoes it. The one exception is a device of a track profile (`DevicesPanel.svelte`): removing it asks as a delete does (`confirmDelete`, with what goes with it), as its start lights go with it and pins naming it lose their device.
- The icon of deleting is Lucide's `Trash` everywhere, and an icon-only delete button is `ui/src/DeleteButton.svelte`.

### Settings pages

A settings page is `ui/src/SettingsForm.svelte` (login, network, browser, result, slide show and speech output settings, the automatic backups and the sign-up desk; the race control log's retention as a part of its page, `sub`):

- the heading with an optional help button;
- `load` once with "Loading …" until it is done;
- the fields in a fieldset disabled while loading or saving;
- one primary Save that takes no second click (`EditorForm`, `saving`);
- the outcome as a `Notice` below it (`onsave` answers nothing once saved, an `Outcome` of its own or `null` when it did not save; `saveResult` in `ui/src/lib/settingsForm.ts`);
- unsaved changes guarded as in an editor (`form`, the leave guard below).

It has one width, `.panel.settings` (640 px):

- also for the panels beside one: the allowed web addresses, the slide show's images;
- `wide` for the speech output's tables, whose Save shows only on the tabs it saves, `saves`.

Visible explanations there are `.hint`.

### Editor frame

Creating and editing show the form instead of the table, always in the editor frame `ui/src/EditorPanel.svelte` (never a hand-made `.editor-head` or Save row):

- its head is the back button ("Back to the list", `backLabel` where a page needs its own) and the heading;
- its footer is Save (primary, check icon) and Cancel (cross icon);
- `wide` for the profile editors: their tables use the page's whole width, while their fields end at 1200 px, as in every form in a `.panel.wide` (the editors of extensions, the speech output, [Global building blocks](#global-building-blocks));
- `panel={false}` for a detail view outside a panel (the statistics of a driver, car or team), which then has no footer.

`.panel.editor` and `.editor-head` are in `app.css`. Panels are centred on the page when narrower than it; notices above a form get `over-editor`.

The page keeps its form's state in an `EditorForm` (`ui/src/lib/editorForm.svelte.ts`, given what the form holds) and hands the frame `onsave`.

- `onsave` gives true once saved; the frame goes back then, or calls `onsaved`, as the series page opens the series.
- Save takes no second click or Enter while it runs (`saving`, shown on the button), and the fields take nothing meanwhile: they sit in a `fieldset.contents` (no box of its own), disabled and `inert` while it saves, as what is typed then would count as saved.

### Unsaved changes

Unsaved changes are the form compared as JSON with what was filled or last saved, not fields touched. While there are any, Back, Cancel and the app ask before throwing them away (`confirmDialog`, danger, "Discard changes?" with Discard and Keep editing):

- The frame registers a guard in `ui/src/lib/leaveGuard.ts` (`guardLeaving`; `guard` for a question of its own first, as the OSRP device page's while an update waits for the device).
- `App.svelte` asks it (`confirmLeaving` in `confirm.ts`) before the side menu, a form opened in place, a logout and the browser's back and forward buttons change what is shown (staying puts the address back).
- `warnBeforeUnload` has the browser ask before the tab is closed or reloaded.

A new editor gets all of this through the frame.

### Editor paths and history

Editors open under a path of their own: `/<page>/new` and `/<page>/<id>/<action>`. Actions:

- `edit`;
- `copy` for profiles;
- `password` for users;
- `view` for a saved result, a series and a race day;
- `start` for the attendance page of a planned race day;
- `certificates` for those three;
- `import` for the package of a series: from its page, and at `/race-days/series/new/import` from the lists;
- `manage` for an OSRP device;
- `driver`, `car` and `team` for the statistics' detail pages.

Results, OSRP devices and statistics have no `new`.

The action comes last, since ids may have a dot. Paths are read by `placeFromPath` and built by `pageUrl(page, editor, tab)` in `menu.ts`.

A page may have its tabs in the path too (`pageTabs` in `menu.ts`: the page of series and race days and the extensions page): `/<page>/<tab>`, with the tab's forms below it, `/<page>/<tab>/new` and `/<page>/<tab>/<id>/<action>` (`tabActions`). The page's own path opens its first tab; a tab or form not known shows the first tab or the tab's list. `Place.tab` is set only for such a page; `App.svelte` keeps it beside the `Editor`, and choosing another tab is a new entry of the history.

`App.svelte` holds the `Editor` and hands it to the page with `onopen` and `onclose`.

The page fills its form once its list is loaded, once per editor, and goes back to the table for an id it does not know (`EditorFill` in `listPage.svelte.ts`, followed in an `$effect`; it takes the filled form as clean).

Moving between pages and forms adds to the browser's history (`pushState`, `popstate`), so its back button works.

- Closing a form opened from the table goes back in the history.
- Redirects (a page not allowed, a logout) replace the address.

## Series packages

The page of a series exports its package (`SeriesPackageBar.svelte`); `ui/src/seriesPackage/Import.svelte` takes one over ([series-package.md](series-package.md) has the format). The file, the matching and the preview are steps on one page, for race control in setup.

| File | Content |
|---|---|
| `lib/seriesPackage.ts` | The logic without state: the steps, who is who here, two on the same one, the choices sent, the parts and sums of a preview |
| `lib/seriesPackageImport.svelte.ts` | `PackageImport`: the upload, the choices, the preview and the import |
| `lib/seriesPackageTexts.ts` | Texts put together: what tells two of a name apart, sums, values and changes |
| `lib/testSeriesPackage.ts` | Packages and previews for tests |
| `seriesPackage/` | A component per step, a row of the matching, a conflict |

- **Matching** is only a step if somebody of the package is not known here. The rows stay in the group they came in (open, recognised, close to somebody here, new) whatever is chosen, so none jumps away. The two folds are open only while one of theirs is chosen twice.
- **Close to somebody here** (`lookalikes`) is one that would be new, while somebody here has nearly the same name or the same birth date, or the same name with another birth date. The service suggests none for them, so their row says who is close and stands open instead of in the fold of the new ones. The row of an open one says it too, as after a connection was released.
- The service gets a choice for everybody not known, also where the suggestion stayed: what is shown is what is done.
- **The preview** is asked again 300 ms after the last change in it. Until then it cannot be imported, as the import names the preview's `state`.
- On `series_package_outdated` the page reads who is known and the lists of drivers, cars and teams again, keeps the choices that still fit and makes the preview again, or goes back to the matching if somebody is open now.
- A race day without a name is "Day n" by its place in the preview, as on the page of its series.
- A picture or melody of the package is served below its upload; that of the one here is found in the lists by its id.
- **Race days on a track of another installation** show its name (`dayTrack` in `lib/raceDay.ts`). In the form of the day it is one more entry of the track's choice, until another is saved: `trackChoice` and `trackInput` always send `foreign_track`, as one left out would stay. Such a day begins on a track chosen here, and the attendance page says where it was planned. The logo of the track here is never on its printouts (`dayTrackLogo`).
- **A connection** made by a match is taken back in the form of the driver, car or team (`Connection.svelte`, there only while `connected`). That is done at once and leaves what is typed in the form alone.
- **Nothing stays in the browser**, as a package holds birth dates: leaving the page deletes the upload, and so does another file. An import under way goes on without the page and deletes it afterwards.

## Help

Explanations sit in help buttons beside what they explain, and the app links to the handbook.

### Help buttons

An explanation of a field, checkbox, section or column is a help button beside it, `ui/src/HelpTip.svelte`:

- `text` from the catalogues, line breaks kept, or a snippet;
- `topic` names the button, "Help: …";
- logic in `ui/src/lib/helpTip.ts`, look `.help-tip*` in `app.css`.

How it opens:

- Its text shows while the mouse is over it or the keyboard's focus is on it.
- A click or tap keeps it open until the next click, a click elsewhere or **Esc**.
- It opens one at a time, in the top layer and inside the window, so tables' scrolling frames never clip it.

It never sits inside a `<label>`:

- beside a checkbox's label both go in a `.with-help` row;
- beside a field's label the field becomes `.labelled` with a `<label for>` in a `.with-help` row;
- in a `legend`, heading or table heading it follows the text.

### Hints and tooltips

A visible `.hint` stays only for:

- what would otherwise be set wrong (a change applying later during a run, hardware and safety warnings, data that will be lost or shown once, what a choice does right now);
- states, values and live notices.

An empty list says so in a `.muted` paragraph, as `DataTable` does. A short visible line may keep its details behind a help button.

Tooltips (`title`) only name things (icon buttons, sorting, marks), say what a command button does or why a control is disabled; explanations never hide in them.

### Handbook links

The handbook (`/docs/`) is linked in one place, `ui/src/lib/help.ts`:

- `handbookPages` maps every page of the app (`Page` in `menu.ts`) and the setup page (`HelpPlace`) to a handbook page (`<path of its .md in docs/user/src/>.html`, the closest chapter where none fits better).
  - Where the handbook page covers more than that place, the link is `<path>.html#<anchor>` and opens the section about it (several do, e.g. `log` → `race-control/results-and-analysis.html#event-log-of-a-run`).
- `tabHandbookPages` does the same per tab for the places in `PlaceTabs`, each typed by its tab type, so a new tab does not compile without its link: the extensions page (`Tab`, from its path), backup (`BackupTab`), speech settings (`SpeechTab`), the track profile editor (`TrackTab`) and statistics (`StatisticsTab`). E.g. `plugins` → `operations/plugins.html`, the backup's `restore` → `operations/backup-and-restore.html#restoring-a-backup`.
- `handbookUrl(place, open?)` builds the link: with `open` a `HelpTab` (`{ place, tab }`) of the same place, the tab's; else the page's.
- `help.test.ts` holds it (the tabs' links too):
  - to every route kind of `parseRoute` (none for race views, presets and the guests' sign-up page);
  - to the pages `docs/user/src/SUMMARY.md` lists;
  - and each `#<anchor>` to the headings of that page's Markdown. The test derives an anchor as mdBook does: the heading's text without links, `*` and backticks, in lower case, spaces as `-`, only letters, digits, `-` and `_` kept; headings in code blocks skipped and a repeated one numbered `-1`, `-2`, ….

`ui/src/HandbookLink.svelte` is the "?" (`a.button.icon-only`, Lucide `circle-question-mark`, opening it in a new tab):

- at the end of the app's header in `App.svelte`, with the tab shown (`helpTab`):
  - on the extensions page and that of series and race days the tab of the path, the first where it names none; on the latter the import of a series package has a link of its own (`raceDaysHelp`);
  - on the other pages of `PlaceTabs` the tab they keep themselves and report with `ontabshown` (an `$effect`); `App` keeps it as `reportedTab`. The track profiles page reports `null` while no profile is edited, statistics on a driver's, car's or team's page, so the link goes to the page's section. A tab reported by another page counts for nothing, as `HelpTab` names its place;
- as `corner`, in the top right of the setup page.

The race views, presets and the guests' sign-up page have none; race control's sign-up desk has one. The side menu's Handbook entry, above About, opens `/docs/` in a new tab.

## Icons

Icons are Lucide (`@lucide/svelte`, ISC; imported one by one from `@lucide/svelte/icons/<name>`, inline SVG, offline; its licence goes into every package's `third-party/`).

- `ui/src/lib/icons.ts` maps every page and race command to one (`pageIcons`, `commandIcon`); a race view's icon is `icon` of its entry in the directory ([views.md](views.md#the-directory)).
- `app.css` sizes `svg.lucide` to the text and has `.icon-only` and `.visually-hidden`.
- Icons go beside a text, never instead of it, except in table rows and similar small controls: `ui/src/IconButton.svelte` (icon only, the label as tooltip and accessible name; `submit` for the button that sends its form, `primary` for its look; `busy` turns a circle in its place while something takes long, `aria-busy`, still where less motion is asked for).
- The race view designs themselves have no icons.

## About page

The about page (`/about`) shows SlotPilot's version, repository and licence, and the licences of everything shipped with it. Its logo is always SlotPilot's, whatever the theme (`<Logo slotpilot />`, as on the setup of the first administrator).

### Page and API

It is for everyone, the last entry of the side menu below the sections (`lastEntry` in `menu.ts`; `ui/src/AboutPage.svelte`, `ui/src/lib/about.ts`): logo, version, repository and licence, and a tab with the third-party licences.

`about_api.rs` serves `GET /api/about` (`version`, `commit`, `repository` from `[workspace.package]`) and `GET /api/about/licenses`, both public.

### Crate licences

The server's `build.rs` writes the commit (`git rev-parse`) and the licences of every crate linked into the service or the tray on the target to `OUT_DIR`:

- `cargo metadata`, normal dependencies only;
- licence files read from each crate's folder;
- plus those of bundled C sources, tables or copied code deeper in a crate listed in `BUNDLED_LICENSE_FILES`, a listed file missing being an error;
- plus the texts of crates published without them, checked in under `crates/slotpilot-server/third-party/crates/`:
  - `packages.json` names the crates and the version each text belongs to, the README there the repositories they come from;
  - tests in `about_api.rs` fail when a crate of the list has no text, or when an entry (also of a crate for macOS only) is of another version than `Cargo.lock`;
- identical texts once.

### Swagger UI

Swagger UI is embedded files, no crate linked with the service, so `build.rs` adds it as a package of its own (`swagger-ui`, Apache-2.0):

- it finds the `utoipa-swagger-ui-vendored` crate that `utoipa-swagger-ui` builds with, reads `LICENSE` and `NOTICE` and the version from the ZIP in it;
- it adds the notices of the JavaScript libraries bundled in Swagger UI.
  - They are checked in under `crates/slotpilot-server/third-party/swagger-ui/`, beside the ZIP, with the version they belong to in `VERSION`; the README there says where each comes from.
  - The build stops when the embedded Swagger UI is of another version, so an update of it needs the `*.LICENSE.txt` files of the new version.

It also writes all of them to `OUT_DIR/third-party/`, from where `packaging/build.sh` (which reads the build script's `out_dir` from `cargo build --message-format=json-render-diagnostics`) copies them into the packages' `third-party/`.

### Handbook files

The handbook's files from mdBook (its theme, highlight.js, elasticlunr, mark.js, clipboard.js, Font Awesome icons, an Octicons icon, the fonts Open Sans and Source Code Pro) are added the same way:

- `crates/slotpilot-server/third-party/mdbook/packages.json` lists each with version, licence, repository and its licence files beside it;
  - the colour schemes that three highlighting themes come from are in the `mdbook` entry;
  - the README there says where each text comes from;
- `build.rs` reads them (`handbook_packages`) and writes them to `OUT_DIR/third-party/` as `handbook-<file>`;
- `packaging/check-mdbook.sh` stops when the `mdbook` that builds the book is of another version than the entry `mdbook`.
  - So an update of mdBook needs a check of what the new version copies into the book, and both renewed (and the version in the workflows).

### UI licences

The UI's build writes `licenses.json` next to it in the same format (`ui/build/licenses.ts`, a Vite plugin: every node_modules package in the bundle, plus the fonts named in `vite.config.ts`).

The same plugin checks the packages in the bundle, as `cargo deny` checks the crates ([testing.md](testing.md#dependencies-licences-of-the-uis-packages)): the build fails on one whose `package.json` states no licence, whose licence `licensePolicy` in `vite.config.ts` does not allow, or that comes without a licence file.

The one exception is the HEIC decoder `libheif-js` (libheif with libde265), under LGPL-3.0. It reads HEIC photos in the browser and is used unmodified, as a separate library: a chunk of its own, loaded only when a HEIC photo is chosen. Its licence ships with it: the list for the about page has the package's `LICENSE` (the LGPL) and, named in `licensePolicy.files`, libheif's own `libheif/LICENSE`, which adds the GNU GPL the LGPL builds on; `packaging/build.sh` puts both into every package's `third-party/` folder (`libheif-js-LICENSE.txt`, `libheif-LICENSE.txt`). A build fails when such a named file is missing, e.g. after an update of the package.

Without a build (as with `pnpm dev`) that part shows no list.

## Extensions page

The extensions page (`/extensions`, `ui/src/ExtensionsPage.svelte`) is for administrators (`manage_settings`): **Admin** → **Appearance & output** → **Extensions**. Its logic is in `ui/src/lib/extensions.ts`; the service's side is in [extensions.md](extensions.md#the-http-api).

- **Upload** of a package as a ZIP (`FilePicker` in the toolbar of the Installed tab): `uploadPackage` sends it without `replace`, and on `extension_exists` asks (`confirmDialog`) before sending it again with `replace`. A package with plugins added or replaced is offered to be approved (`offerApproval`, see "Approving the plugins of a package" below), a change of its own after the upload; the notice says whether they run, or that they wait because the new version asks for more (`approvalNotice`). When approving fails, the error says first that the package is there.
- **Refusals** are readable: `extensionErrorText` adds to the code's text the reason (`extensions.reason.<reason>`, one text per reason the service names, `PROBLEM_REASONS`, which fails to compile when the API's list has one more), the file and the value, and for a refused choice the area. A reason this UI does not know shows the code's text alone, a problem in a list the service's English `detail`. The same texts (`problemText`) say why a listed package or theme is not loaded.
- **Ids.** Every list names parts by `<package>/<part>`. Export and delete go by package and are on the Installed tab only, as does removing a part; the tabs of the kinds choose, edit, copy, make and switch parts. Editing is offered for parts of packages made with the editors (`own`), copying for every part without a problem.
- **Packages of one's own.** Whatever makes a theme, a layout or a certificate design first asks where it goes: Save of a new one or a copy in an editor, the layouts tab's New, Copy and templates, and **Copy as own design**.
  - `choosePackage(t, name, packages)` (`ui/src/lib/packageChoice.ts`) mounts `ui/src/PackageDialog.svelte` on the app's dialog with **Into a new package** (a name field, at first the part's name) and **Into a package made here** (a select of `ownPackages(extensions)`: `own` and without a problem, by name; off with a hint when there is none).
  - It answers the `PackageTarget` the service takes (`packageTarget`: `{name}` or `{id}`), `null` on Cancel, which makes nothing.
  - The page passes the packages to the tabs and editors (`packages`). An editor asks on every Save until the part is made, so a refused choice can be changed.
  - A part made in a package that has others gets its files moved off the paths the package has (`lib/packageFiles.ts`): `filesMade` takes the renames of a copy's files (`pathRenames` of the paths the source named and the part names now, in the same order) and moves files chosen in the editor off the paths of the part and of `other_files` (`freeName`); `withPaths` writes the new paths into the draft (`draftMade` of the layout and certificate editors); the editors' `freePath` keeps clear of `others` (the detail's `other_files`) too.
- **Tabs** (`Tabs.svelte`) are in the path: first `installed` (`ui/src/InstalledTab.svelte`, the packages, below), which `/extensions` opens, then one per kind of part this version loads:
  - `themes` (`ui/src/ThemesTab.svelte`), `certificates` (`ui/src/CertificatesTab.svelte`), `layouts` (`ui/src/LayoutsTab.svelte`) and `plugins` (`ui/src/PluginsTab.svelte`);
  - `installed` and `plugins` have no forms in their path (`tabsWithoutNew`, empty `tabActions`).
- **Loading.** The page loads the lists of all at once, and again after every change: `GET /api/extensions`, `GET /api/themes`, `GET /api/appearance`, `GET /api/certificate-designs`, `GET /api/settings/certificates` (the design certificates are printed with), the layouts with their layouts (`loadLayouts`), `GET /api/plugins` and `GET /api/presets` (for what a delete takes from presets); one of them failing fails the whole page.

The themes tab (`ui/src/ThemesTab.svelte`, its own logic in `ui/src/lib/themesTab.ts`, tested in `themesTab.test.ts`):

- **Theme per area** is one line at the top, a select per area (no form, no save button): the standard, the built-in themes and those of packages without a problem (`themeChoices`).
  - It shows what applies (`choiceOf`), so a chosen theme that is gone or broken shows as the standard with a warning below it (`unappliedAreas`: `chosen` differs from the theme that applies).
  - A theme picked is saved at once through the page's `change` (`PUT /api/settings/appearance` with `choiceWith(appearance, area, id)`: the other area keeps what applies, the standard sent as `null`, `chosenOf`); a refusal puts the select back. Until the answer came (`using`), the selects and the preview's use buttons are off, since the next choice is made from the look that answer brings.
- **The list** is a `DataTable` per group (`themeGroups`):
  - **Built in** (the standard first);
  - **Own themes** (packages made with the editor, `own`; shown also when empty, with **New theme** at its head);
  - **From packages** (uploaded or copied in by hand; only when there are some).

  Columns: name, **Used for** (a badge per area that has it chosen, `areasUsing`) and the state (the standard as the default, a problem in words, `problemText`). No search; a fixed table layout lines the columns up from one group to the next. A click on a row (`rowOpen`) or its eye opens the preview; the row shown is marked (`picked`).
- **The preview** sits beside the list (below it under 1100 px, scrolled into sight): one `PreviewFrame` ([extensions.md](extensions.md#the-preview-frame)) of the theme clicked, loaded with `GET /api/themes/<id>` (`<package>/<part>`, or a built-in theme's id; the standard without asking).
  - It shows an area (at first the one that has it chosen, `previewArea`) in a colour scheme (at first the page's): the display on a race view of `replayEntries()` (the views with lanes) at a scene of `GET /api/preview/sample` (loaded at the first preview) or live, the interface on the sample page.
  - Its buttons (`themeActions`): use it for an area that does not show it (as the choice at the top), edit (`mayEdit`: `own`, without a problem), copy (any theme without a problem: the standard, the built-in ones and those of uploaded packages too) and a link that opens the TV big screen with the theme in a new tab (`themeDisplayUrl`, `theme=<id>`).
  - A theme with a problem shows its problem only.
- **The editor** has the paths `/extensions/themes/new`, `/extensions/themes/<id>/edit` and `/extensions/themes/<id>/copy` (`tabActions.themes`, with `new`; a part's id as two parts of the path, `/extensions/themes/club/colours/edit`, `editorPath`, `editorFrom` of `lib/menu.ts`) and takes the page's place, as the forms of other list pages do ([The theme editor](#the-theme-editor)).

The names of the built-in themes are UI texts (`themes.builtin.<id>`, the manifest's English name the fallback): `themeName` gives them in the list, the view chooser and the logo's `alt` (with the page's `lang`, `languageOf`).

The certificates tab (texts `certificate_designs.*`):

- **The design chosen** for certificates is named above the list (`certificateDesignName`: a built-in design in the UI language, `certificates.design.<name>`, one of a package by its name). It is what `GET /api/settings/certificates` gives, the design that applies: one of a package that is gone or has a problem is `classic` there.
- **The list** is a `DataTable` of `GET /api/certificate-designs`: name, id, page (upright or across; none for a design with a problem), version, **Chosen** for the design chosen, a problem in words (`problemText`), and edit (for a design of a package made with the editor, `own`) and copy for a design without a problem. **New design** sits in the table's toolbar. The designs built in are not listed; a new design starts on the starter layout.
- **Preview** beside the list: one design without a problem, picked in a select (`previewDesign`: the one picked while it is listed without a problem, else the chosen one, else the first), loaded with `GET /api/certificate-designs/{package}/{part}` and drawn by `certificates/OwnDesign.svelte` as print draws it, at a quarter of its size, with the editor's sample data (`sampleCertificate` of a race, a driver) and the logo a certificate would show (the first that loads of `certificateLogos`, see [Printing](#printing); `FirstLogo`).
- **Designs to copy** below them: all five designs built in, each a field design (`copyableBuiltins`, `lib/certificateDesign/builtinCopy.ts`). Each is in a panel with:
  - its page drawn as in the preview at a fifth of its size (the logo of the same chain, without a design's own);
  - its name in the UI language, and **Chosen** when certificates are printed with it;
  - **Copy as own design**: `copyBuiltinDesign` makes a design of one's own that looks the same, its images included ([results.md](results.md#certificates)), in the package chosen (on a refusal a new package goes again, one that was there only loses the copy). Then the editor opens on it (`/extensions/certificates/<id>/edit`), as a layout copied from a view built in does on the layouts tab. The button is off while a copy is made.
- **The editor** has the paths `/extensions/certificates/new`, `/extensions/certificates/<id>/edit` and `/extensions/certificates/<id>/copy` (`tabActions.certificates`, with `new`) and takes the page's place, as the theme editor does ([Editing certificate designs](#editing-certificate-designs)).
- The tab and the editor link `/fonts/certificates.css`, the bundled fonts certificates may use, as the print view does, so that a design shows in them.

### The Installed tab

The Installed tab (texts `installed.*`) lists every package; its logic is in `ui/src/lib/installed.ts` (tested in `installed.test.ts`).

- **The rows** (`installedRows`) are the packages of `GET /api/extensions` in their order, then the themes built in (the standard and the built-in ones of `GET /api/themes`), each as a package of one theme named in the UI language (`themeName`), so that they can be exported too (a built-in theme as `neon.zip`, the standard as the template `my-theme`). `InstalledRow.builtin` marks those: no size, no delete (`packageActions`).
  - A package folder under the id of a theme built in (`underBuiltin`, e.g. one left from before that theme was built in) is left aside by the service, which exports the theme built in for that id and deletes neither: its row has only its details, says so as its state (`rowStatus`) and offers no removal of parts. The table keys rows by `rowKey`, a theme built in as `builtin:<id>`, so the two rows stay apart.
- **The columns** of the `DataTable`: name with the id below it, version, author, contents, size (`formatSize`), source (made here for `own`, uploaded, built in) and state.
  - Contents (`contentsText`): the counts per kind in the order of the manifest's lists, with plurals, `installed.count.<kind>`; "Unknown" when no part can be read.
  - State (`packageStatus`): the problem in words (`problemText`); for a package without a problem that none of the lists has (`otherPackages`), that this version does not load it, i.e. parts of a kind not known; plugins not approved.
  - The problem texts (`extensions.reason.<reason>`) name no kind, as they serve every package.
- **The buttons**: details, export (`GET /api/extensions/{id}/export.zip`) and delete (`DELETE /api/extensions/{id}`). Deleting asks the one question of every delete (`confirmDelete`) with `deleteDetail` below it:
  - what goes, by kind with the parts' names ("It removes 2 themes (Day, Night), 1 layout (TV)."; a folder whose parts cannot be read as a whole);
  - then each theme an area has chosen (`areasUsing` of `appearance.chosen`) and the certificate design chosen (`GET /api/settings/certificates`), which fall back to the standard and Classic;
  - then, by name, the presets (`GET /api/presets`) that lose something of it (`presetsUsing`, each with what it loses; nothing in the service changes the preset):
    - a view: their `design` is one of its layouts or a view of one of its plugins (the part's id, or that with the view's name after a dot); they show the standard view afterwards (`defaultView`, as `resolvePending` decides a preset's view not known);
    - a theme: their own `theme` is one of its themes (the part's id); they show the theme set for all displays afterwards, as `showOwnTheme` does for a theme the service no longer has ([extensions.md](extensions.md#a-views-own-theme));

    one sentence each for those that lose a view, a theme or both (`installed.delete_preset[s].view|theme|both`), so a preset that loses both is named once, with both. Without such a preset the question says nothing of presets.

  Links that name a layout or a view of a plugin are not counted, as the service keeps none.
- **The details** open in a panel below the list, on a click on the row (`rowOpen`) or on its details button, which the keyboard reaches; once more closes them. They show:
  - the description, author and interface, and the problem;
  - the parts (kind and name, each a link to its tab, `partTab`, shown in place on a plain click; for a package made here without a problem, `mayRemoveParts`, each with **Remove**);
  - for a package with plugins, each plugin's views, blocks and rights (`approvalItems`), whether they are approved, and **Approve plugins …** (asking first, [below](#approving-the-plugins-of-a-package)) or **Withdraw approval** (`PUT /api/extensions/{id}/approval` with `false`, without a question: the plugins stop running).

- **Removing a part** of a package made here (**Remove** in the details) asks first (`removePartQuestion`): "Remove “Day” from the package “Club”?" with its files and what in use goes with it below (as for a package: the themes, the certificate design and the presets that show that part as their view or theme); its last part asks "Delete the package?" with what `deleteDetail` says. Then `removeExtensionPart(id, deletePackage)` (`DELETE /api/extensions/{id}/parts/{part}`, with `delete_package=true` for the last).

### Approving the plugins of a package

The plugins of a package are approved together: one question names them all. `confirmApproval` (`lib/confirm.ts`) mounts `ui/src/PluginApproval.svelte` on the app's dialog. The question:

- names the package with its name and version;
- lists each plugin of it (`approvalItems`: its race views and blocks in the page's language and the rights it asks for, `plugins.role.<role>`); after a replace that withdrew the approval it says so and marks each plugin the upload answer names (`approval_withdrawn`) as **New** or **Asks for more rights** (`change`);
- says that those that are on run and each is switched on its tab;
- warns that their code runs in the browser of every display and page that shows them, with the login of whoever is signed in there, so only trusted plugins should be approved (cancel has the focus).

The page asks it (`askApproval`, with the plugins of the package from `GET /api/plugins`, `packagePlugins`) from three places:

- the Installed tab's details (**Approve plugins …**), which then sends `PUT /api/extensions/{id}/approval`;
- the plugins tab, when a plugin of a package not approved is switched on (`letRun`: approves the package, then switches the plugin on if it is off; the package's other plugins that are on run as well, as the question named them);
- after an upload (`offerApproval`): for a package with plugins that is not approved already and has a plugin that can be used (`canSwitchOn`); a new plugin is on, so on yes they run. A replaced package keeps its approval unless the new version brings a new plugin or asks for more rights; then the service withdrew it, and the question comes at once with `approval_withdrawn` to mark the plugins.

### The layouts tab

The layouts tab (texts `layouts.*`) lists the layouts of the packages, race views made of blocks (the format in [views.md](views.md#the-layout-format-in-the-ui), the service's side in [extensions.md](extensions.md#layouts)). Its logic is in `ui/src/lib/blockLayouts/tab.ts` (tested in `tab.test.ts`).

- **The list** is a `DataTable` of `loadLayouts(api)`: `GET /api/layouts`, and for each layout without a problem its layout from `GET /api/layouts/{package}/{part}` (`ListedLayout.layout`, `null` for one with a problem or one that cannot be read). Each row has a **sketch** (`views/LayoutSketch.svelte`, the same as on the chooser's tiles, no live preview), name, id, variants, version, a switch **On** (`PUT /api/extensions/{id}/parts/{part}/enabled`, `setExtensionEnabled`; a refusal puts the switch back), the problem in words (`problemText`) and its buttons.
- **What a screen may do** (`layoutActions(layout, width, editor)`, `mayMakeAt(width)`): every screen lists, previews and switches; from `EDIT_MIN_WIDTH` (`canEditAt` of [the layout editor](#the-layout-editor)) also **New layout** in the toolbar, copy per row, and the templates below the list. Narrower screens show a hint instead (`layouts.narrow`). A layout with a problem can be neither previewed, edited nor copied.
- **Edit**, for a layout of a package made with the editor (`own`), opens the layout editor: the extensions page gives the tab `onedit`, which opens `/extensions/layouts/<package>/<part>/edit`. `tabActions.layouts` is `edit`, and `/extensions/layouts/new` opens it on the starter layout, made only by Save.
- **Making a layout** happens at once, on the tab, in the package chosen (`choosePackage`, above):
  - **New layout** sends `newLayout(t)` (the name "New layout"; the service starts it on the starter layout and picks a free id);
  - **Copy** sends `copyOfLayout` (`{name: "<name> (copy)", copy_of}`, the images too);
  - **Copy as own layout** of a template sends `templateCopy` (the layout alone, `layoutChange(builtinDraft(...))`, drawn as a grid).

  A copy's name is shortened to keep `MAX_NAME`. After it, the tab opens the editor on it (`onedit`).
- **The templates** (`layoutTemplates`) are the views built in whose entry has a `layout`, those made of blocks (all eight views of a grid: the TV big screen, the timing tower, the driver cockpit, the cockpit in columns, the sports gauges, the chronograph, the vintage board and the lane boards; the phone, the chaos button and the bracket have none), each with its sketch, its name and **Copy as own layout**.
- **The preview** opens on click (the sketch or the eye of a row), one at a time, in a panel below the list: the sketches of every variant, and for a layout that is on and in the directory of views (`layoutPreview`: `live`) the race view itself in a `PreviewFrame` (across, 1920 × 1080) at a scene of the sample race or live, in the page's colour scheme.
  - A layout that is off, one with a problem, or one the directory does not have yet (`waiting`, until `views_revision` brings it) says so instead.

### The plugins tab

The plugins tab (texts `plugins.*`) lists the plugins of the packages, with race views and blocks of their own (the service's side in [plugins.md](plugins.md)). Its logic is in `ui/src/lib/plugins.ts` (tested in `plugins.test.ts`).

- **The list** is a `DataTable` of `GET /api/plugins`, those with a problem too: name with the id below it, version, what it brings (`brought`: the titles of its views and blocks in the page's language, `textIn`), a switch **On** that shows whether it runs (`runs`: on and its package's plugins approved), the problem in words (`problemText`) and its buttons, settings and log.
- **Switching on** a plugin of a package whose plugins are not approved asks first, for the whole package ([Approving the plugins of a package](#approving-the-plugins-of-a-package)); only on yes does it run (`letRun`: `PUT /api/extensions/{id}/approval`, then `PUT /api/extensions/{id}/parts/{part}/enabled` if it is off). A plugin of an approved package is switched on and off without a question. A plugin the service cannot read (`canSwitchOn`) cannot be switched on; switching off asks nothing.
- **What a screen may do** (`pluginActions(plugin, width)`, `mayChangeAt(width)`, from `EDIT_MIN_WIDTH` as on the layouts tab): every screen lists, switches and reads the log; wider ones also change the settings (only a plugin with a form and no problem). Narrower screens show a hint instead (`plugins.narrow`). Uploading is on the Installed tab ([The Installed tab](#the-installed-tab)).
- **The settings** open in a panel below the list: a `DescribedForm` of the plugin's form (`settingsForm`, the API's loose `FormDescription` read as that of `described.ts`), filled with `formValues(form, plugin.settings)`.
  - Save checks the form's own problems first (`formProblems`), then sends `settingsToSend` (`formResult`, the empty fields left out so their defaults apply) with `PUT /api/plugins/{package}/{part}/settings`.
  - A refusal `plugin_settings_invalid` shows at its field (`settingsRefusal`): the reason in the words of the form, `form.problem.<code>` with the field's limit (`max_length`, or the service's 10000; `min`, `max`, `step`), and `plugins.problem.wrong_type` and `plugins.problem.unknown_key` for the two reasons the form itself never finds.
  - A reason not known, or a limit the form no longer has, says only that the value is not taken.
- **The log** opens in the same place, one panel at a time: a `.log-box` with time, level, text and the place in the plugin's file (`logPlace`, `file:line:column`).
  - While it is open it asks `GET /api/plugins/{package}/{part}/log?after=<n>` every `LOG_POLL_MS` (2 s, `poll`, resting while the tab is hidden) and adds what came (`appendLog`: each entry once, the last `LOG_ENTRIES`, 1000, as the service keeps); it follows the end unless scrolled up.
  - A service started again numbers its log from 1, so an open log shows new lines only after it is opened again.

### The theme editor

`ui/src/ThemeEditor.svelte` makes a theme, copies one or changes one of one's own; its logic is in `ui/src/lib/themeEditor.ts` (tested in `themeEditor.test.ts`), the contrast check in `ui/src/lib/contrast.ts`, the texts are the group `themes.editor.*` (with a label per design value, `themes.editor.value.<name>`, and per group, `themes.editor.group.<group>`).

- **The frame** is the `EditorPanel` (wide, `novalidate`), so Back and Cancel, the side menu and the browser ask before unsaved changes are lost (`EditorForm` over the draft; a file chosen counts by its `blob:` address). The address names what it edits:
  - `new` starts empty;
  - `copy` loads the theme with `GET /api/themes/<id>` and names the draft "<name> (copy)" (the standard gives an empty draft, a built-in theme its values and files);
  - `edit` loads one's own theme; a built-in one is refused there (`builtin_theme`) and a theme that cannot be loaded goes back to the list with the refusal above it.
- **The draft** (`ThemeDraft`, `draftFrom(theme, name)`) is the name and the values of four forms made from a description (`DescribedForm`, see [Forms from a description](#forms-from-a-description)), one per tab (`editorDescriptions()`):
  - **Light** and **Dark**: the public colours of `designValueForm` per colour scheme (the `gauge` and display-only `flip` groups included);
  - **Fonts**: the three fonts (a font whose base differs per area names both bases);
  - **Images**: a logo and a background image per colour scheme (keyed by their slots, `logo-light` …) and how the background fills the page (`background-fit`).

  The placeholders are the base values, so an empty field shows what applies. **Back to the standard** empties a tab (`baseValuesOf`; images are removed, which deletes the stored ones on save); a colour's Reset empties one field.
- **The preview** (`PreviewFrame`) beside the form shows `draftTheme(draft, source)`: the draft as a `Theme` with the id `draft`, `version: null`, new files at their `blob:` addresses, a font whose file is kept with all the files of the theme loaded, and without what is being typed and no value yet (a half colour, a family not known), so the rest keeps showing.
  - Area, race view, scene or live and colour scheme are chosen beside it; the Light and Dark tabs switch the colour scheme.
  - The editor owns the `blob:` addresses of its draft (`draftUrls`) and releases them when it closes.
- **Contrast**: `contrastWarnings(colours, scheme)` of `lib/contrast.ts` measures the contrast as the Web Content Accessibility Guidelines do (relative luminance, `(L1 + 0.05) / (L2 + 0.05)`) for text on the page's background and on surfaces, the accent's text on the accent, and links on both backgrounds (`CONTRAST_PAIRS`), with the base for what the theme leaves out; a see-through colour is laid over what is behind it. Below 4.5 : 1 the tab warns; it keeps nothing from being saved.
- **Saving** checks first: the forms' own problems (`formProblems`), the rules of a theme as the service checks them (`draftProblems`, through `themeProblems` of `lib/appearance/validate.ts`) and the name (1 to 60 characters); the first tab with a problem opens and the fields show it. Then `saveTheme(api, target, draft)`:
  1. makes the theme if it is new (`createTheme(name, copyOf, package)`, in the package chosen; from then on saving again changes it);
  2. puts and deletes its files (`fileSteps`: images chosen or removed, a new font file as the font's first with its family);
  3. **then** sends the values (`themeChange`: a font left empty goes back to the base, a bundled family has no files, a new file is the font's one file, a kept file stays as it is).

  Files come first because a family of one's own without its file is refused (`unknown_family`).
- **A refusal** of `theme_invalid` shows at its field (`refusalPlace`, `fieldPlace`: `dark.accent` → the Dark tab's Accent, `fonts.text.family` → Fonts, `logo.light` → Images, `name` → the name), with the reason's text (`reasonOnlyText`), as long as the field holds what was refused; the page's notice says it too.
- **The track logo as the logo**: while the active track profile (the race's snapshot, passed down from `App.svelte`) has a logo (`trackLogoOffer`), each logo field has **Use the track logo**. It loads `GET /api/tracks/{id}/logo` and puts the file into the field as a draft (`trackLogoDraft`); saving puts it into `logo-light` or `logo-dark` like any image chosen.

### Editing certificate designs

`ui/src/CertificateEditor.svelte` makes a certificate design, copies one of one's own or changes one; its logic is in `ui/src/lib/certificateEditor.ts` ([The certificate design editor](#the-certificate-design-editor)), the page in `ui/src/CertificateCanvas.svelte` ([The certificate page](#the-certificate-page)), the texts are the group `certificate_designs.editor.*`.

- **The frame** is the `EditorPanel` (wide, `novalidate`) over the draft (`EditorForm`), so Back, Cancel, the side menu and the browser ask before unsaved changes are lost, as in the theme editor. The address names what it edits:
  - `new` starts on the starter layout with an empty name;
  - `copy` loads the design with `GET /api/certificate-designs/{package}/{part}` and names the draft "<name> (copy)" (`copyName`, `certificate_designs.editor.copy_name`);
  - `edit` loads it to change it.

  A design that cannot be loaded (unknown, or with a problem: `certificate_design_unusable`) goes back to the list with the refusal above it. The draft is filled once per address (`fill`, called `untrack`ed in the `$effect` that follows `editor`): a new design's starter texts are in the UI language it was opened in and stay so when the language changes, which would otherwise start the draft anew and lose what was done. The layout editor fills its draft alike.
- **The page** is on the left (sticky beside the form from 1200 px, no larger than fits the window's height with the sample data below it, but at least 480 px wide; above the form on narrower screens): the draft drawn by `CertificateCanvas` (`draftDetail`) with the sample data and the logo a certificate would show (the first that loads of `certificateLogos`, see [Printing](#printing); `loadPrintSettings`, `FirstLogo`). Below it:
  - the **sample data** (`sampleCertificate`: a race, a series or a race evening, a team, a long name);
  - the warnings: the texts that run out of their field with the sample data (the canvas's `onoverflow`, also marked in the field list) and, without a background image, the texts whose colour has less than 4.5 : 1 contrast to the paper (`lowContrastFields`). Neither keeps the design from being saved.
- **The form** on the right: the name, then three tabs.
  - **Fields**:
    - the list in drawing order (a field further down lies on top; a large field on top can hide smaller ones on the page, so the list and **Tab** are the way to reach them), each to select, move up or down (`moveField`) and remove (`removeField`, without asking: Cancel undoes it);
    - a kind and **Add field** (`editorField`: a new text field gets `certificate_designs.editor.new_text`), for an image **Add image** with a file picker (`addImageField`, the field and its file at once);
    - the form of the field selected: its kind (`withKind`), and per group of `fieldForm(field, page, families, t)` the values as the form components show them (`form/NumberField`, `ChoiceField`, `ColorField`, `FieldFrame`; a free text in a textarea, an image field's file through `ImageUpload`), read and written by `fieldValue` and `withFieldValue`;
    - the font, a choice of the design's own families, the bundled and the generic ones; **Font from a file** adds a font of its own named after the file (`addFontFile`) and chooses it.

    The form is the way for what dragging cannot do: exact values in mm, and a free position where the window manager takes **Alt**-drag for itself.
  - **Page**: upright or across (`withPage` keeps every field on the page), paper colour, background image and the design's own logo (`setBackground`, `setLogo`, each through `ImageUpload` with the image kept as chosen, `checkedFile` for its kind and size).
  - **Fonts**: the design's own families with their files, each file's weights and style (`setFontFile`), a file removed (`removeFontFile`), a file added to a family or as a new family (at most `MAX_FONTS`).
- **Saving** checks first with `draftProblems`; the first problem's place opens (its tab, its field selected) and every field shows its problem, the form's own (a number out of range, a colour not in hex) at once. Then the design is saved, and a refusal shows at its place as long as the place holds what was refused; the page's notice says it too (see **Saving** and **A refusal** in [The certificate design editor](#the-certificate-design-editor), and **Files chosen** there for the `blob:` addresses).

### The certificate design editor

The editor of certificate designs of one's own keeps its logic in `ui/src/lib/certificateEditor.ts` (tested in `certificateEditor.test.ts`), so the components only show it. Its functions are pure: each takes a draft or a design and gives a new one.

- **The draft** (`CertificateDraft`) is:
  - the name;
  - the design as `GET /api/certificate-designs/{package}/{part}` gives it (`CertificateLayout`, files named by their paths in the package);
  - the saved files' addresses by path (`saved`, the detail's `files`);
  - the files chosen since (`added`: the blob and its `blob:` address, by the path it will be saved at).

  `draftFrom(detail, name)` copies a design to edit or copy; `starterDraft(name, t)` is a new one on the starter layout the service makes too (logo, title, event, place, name, drivers, car, values, location and date, signature; portrait). `designChange` is what `PUT /api/certificate-designs/{package}/{part}` takes: the trimmed name and the whole design.
- **Drawing the draft**: `draftDetail(draft)` is a `CertificateDesignDetail` (id `draft`) whose `files` hold the saved addresses and the `blob:` ones of the files chosen, so the page draws the draft as print draws a design; `fileUrl(draft, path)` gives one address.
- **Files chosen** get a path of their own that no file of the draft has, in any case (`images/background.<ext>`, `images/logo.<ext>`, `images/<name>.<ext>` after an image field's file name, `fonts/<family>-<n>.<ext>`, with `-2` and on where taken). The extension comes from the file's name, an image's else from its type; a file of another kind leaves the draft as it was.
  - The functions: `setBackground`, `setLogo` (`null` removes either), `setFieldImage`, `addFontFile` (the family added when new, optional weight and style), `setFontFile` (a font file's weights and style), `removeFontFile` (the family goes with its last file).
  - A saved file is never overwritten, so a failed save leaves the saved design whole.
  - The editor owns the `blob:` addresses: `tidyFiles` drops the files chosen that the design no longer names (replaced, or their field removed) and gives their addresses to release, `draftUrls` lists all of them for when the editor closes.
- **Fields**: `newField(kind, page, {text, file})` makes a field (the kinds are `fieldKinds` of `lib/certificateDesign/validate.ts`, texts first, then images, then `line` and `box`) with the defaults of its kind in the middle of the page:
  - the default look: Inter 400, black, centred, the minimum and wrapping size half the size, every other key of the format at its default;
  - `values` in a row with labels half the size, `signature` with the caption `{signature}` under a line in the text's colour, an image in the middle of its field, a line 0.3 mm thick.

  `withKind` changes a field's kind where it is (a field following another keeps following it) and keeps how its text looks. Then `addField` (on top, at most `MAX_FIELDS`, `canAddField`), `replaceField`, `removeField` and `moveField` (the order is the drawing order). `editorField` is a new field as the editor adds it (a text field with a text in the UI language), and `addImageField` adds an image field with its file at once. `fieldName` is a field's short name (as in `frameLabel`), `copyName` names a copy.
- **Geometry** in mm, to a tenth (`Frame`; the page's size is `pageSize` of `lib/certificateDesign/validate.ts`), on the shared [frame geometry](#frame-geometry) (edges in tenths of a mm, so sums stay exact):
  - `moveFrame` and `resizeFrame` at one of eight `HANDLES` snap to the 1 mm grid (`free`, with **Alt**, to a tenth) and keep a field at least 1 mm wide and high and on the page;
  - `dragFrame` takes the pixels dragged at a scale (pixels per mm, `pxToMm`, `mmToPx`); `nudgeFrame` moves by 1 mm per arrow key, 10 mm with **Shift**;
  - `withPage` turns the page and keeps every field on it (no larger than the page, pushed back onto it; a field following another keeps following it);
  - `framed(field, frame, top)` puts a field at a frame the page drew at `top`: a field at its `y` takes the frame's, one following another keeps following it and takes the move down into its gap;
  - hits and handles are those of [Frame geometry](#frame-geometry), passed on; `frameLabel` is a field's accessible name: its kind (`certificate.field.<kind>`), a text field with the start of its text, and its place and size in mm.
- **Sample data** (`sampleCertificate({kind, team, longName}, language, t)`): a race, a series or an evening, a driver or a team, a usual or a long name. The values come from the functions print uses (`statsOf`, `seriesCertificatesOf`, `eveningCertificatesOf`), the texts from `certificate.sample.*` and `certificate.signature`; the driver's photo and the car's image are neutral `data:` pictures (`SAMPLE_PHOTO`, `SAMPLE_CAR_IMAGE`), no photo for a team and no car outside a race.
- **The form of a field**: `fieldForm(field, page, families, t)` describes a field's values for the form components as `DescribedGroup`s:
  - `frame`: x, y (for a field following another its `gap` instead), width and height in mm on the page, and its turn;
  - `text`: the text of a free text field or a signature's caption (its help names the placeholders), font family, weight and style, size, smallest size and wrapping size in pt as the rules allow, colour, alignment across and down, line height, letter spacing, its balancing and capitals, a place's `scale_by_digits`;
  - `shadow` (`shadow.x`, `shadow.y`, `shadow.color`) and `box` (the box behind the text, `box.fill` to `box.padding_y`);
  - `values` (layout, the labels' size, colour, letter spacing and capitals, the room between value and label, the lines and their room, labels above, the room between the cells, the icons' size), with `cell` (the box round each value, `cell.*`) or `line` (the signature line's colour and thickness) for those kinds;
  - `image` with the file of an image field, `fit` and where it sits, and `frame_box` (its frame, `box.*`);
  - or `shape` with a line's colour and thickness or a box's colour, border, corners and slant.

  A place's suffix and word, a values block's label font and `per_value`, and whom a field follows are not in the form and stay as the design has them. The families offered are the design's own (`certificate_designs.editor.own_font`), the bundled and the generic ones, and a family no longer there stays offered so its problem shows.
- **Reading and writing values**: `fieldValue` and `withFieldValue` read and set a value by the form's key:
  - `family`, `weight` and `style` in the field's `font`;
  - `shadow.x`, `box.radius`, `cell.fill` in that object of the field, an emptied one left out and the object with it once it holds nothing;
  - a key the kind has not leaves the field as it is; a value is set as given, so the checks name what is wrong.

  `formKeyOf` shows a problem of a field's `font` at its family, and `fieldPlace` names one of a shadow or a box by its form key (`box.radius`).
- **Contrast**: `lowContrastFields` lists the text fields whose colour (or the labels' of values) has less contrast to the paper than `MIN_CONTRAST` of `lib/contrast.ts`, none with a background image.
- **Checks before saving**: `draftProblems(draft)` gives each problem at its place (a `DesignPlace`, see below): the name (1 to 60 characters, not blank, no control characters, as the service checks it) and the design by `certificateProblems(design, 'design')` of `lib/certificateDesign/validate.ts`, the rules the service keeps under the API's field names. Whether the files named are there only the service can tell.
- **Saving**: `saveDesign(api, target, draft, created)`:
  1. makes the design first if it is new (`createCertificateDesign(name, copyOf, package)`, in the package chosen; `created` gets the id and the draft as made, `draftMade`, so saving again changes it);
  2. puts the files chosen that the design names (`fileSteps`);
  3. sends the design (`updateCertificateDesign`), which removes the files it no longer names.

  When a step is refused, the files it put are deleted again (the service keeps a file put but never named) and the refusal is thrown.
- **A refusal** of `certificate_design_invalid` shows at its place (`refusalPlace(error, draft, t)`, a `DesignPlace`):
  - `name`;
  - a value of the design (`design.paper`, `design.background.file` …);
  - a font of its own (`design.fonts[1]…`);
  - a field and its value (`design.fields[3].x`; `certificate.` as the rules in the browser name it works too);
  - or, for a refused file, the place that names its `file`.

  The text is the reason's (`reasonOnlyText`), else the code's.

### The certificate page

`ui/src/CertificateCanvas.svelte` is the page of the certificate design editor: the design drawn by `OwnDesign` (the same piece print draws with, so the page is what prints), scaled to the width there is, with a frame on every field where `OwnDesign` draws it (its `onlayout`: a field following another is framed where it follows to with the sample data). It only shows and tells; the editor changes its draft.

- **Props**: the `DesignProps` of the sample (certificate, texts, subtitle, photo, car image, logo, language, `t`), `design` (`draftDetail(draft)`), `selected` (bindable, the index of the selected field or `null`), `origin`, and the callbacks `onframe(index, frame, top)` (a field moved or resized, while it is dragged and per arrow key; `top` where the page drew it, for `framed`), `onremove(index)` (**Delete**) and `onoverflow(fields)` (the fields whose text runs out of them, whenever that changes).
- **Scale**: the page is laid out in mm and scaled with a `transform` to the container's width less a 12 px margin; `scale` is in pixels per mm, the unit `dragFrame` takes. The page itself clips (`overflow: hidden`), so the frames and handles lie on a layer of their own over the page and its margin, and a handle on the page's edge shows whole.
- **Pointer** (mouse, pen and touch alike):
  - a press on the layer asks `pickAt` (a handle within 7 px, 16 px for a finger), selects that field, focuses its frame and captures the pointer;
  - past 3 px (8 px for a finger) the drag moves or resizes through `dragFrame`, on the 1 mm grid, to a tenth with **Alt**;
  - **Esc** or a cancelled pointer puts the field back where it was; a press on the bare page selects nothing;
  - hovering shows the cursor of what a press would take.

  Frames and handles have `touch-action: none`; the bare page still scrolls on a touch screen.
- **Keyboard**: every frame is a button in the drawing order, so **Tab** goes through the fields; focus selects. The arrow keys move by 1 mm, by 10 mm with **Shift** (`nudgeFrame`), **Delete** (and **Backspace**) asks to remove the field and moves the focus on to the next, **Esc** lets go of it.
- **Accessible names**: the layer is a group named `certificate.canvas.page` and described by `certificate.canvas.help`; each frame is named by `frameLabel` and marked `aria-current` when selected. The drawn page is `aria-hidden`, since the frames name what is on it.
- **Overflow**: `OwnDesign` reports after each measuring whether a text runs out of its field (`onoverflow`); such a frame is red with a mark in its corner and described by `certificate.canvas.overflow`.
- **Colours**: the paper is white whatever the look, as it prints; the frames, handles and marks over it take the look's design values, as the layout editor's do: `--accent` for frames and handles (`--accent-fg` for the halo and the handle's inside), `--button-danger` for what is wrong.

### Frame geometry

`ui/src/lib/frameGeometry.ts` (tested in `frameGeometry.test.ts`) is the geometry the editors share for frames they move and resize: the certificate design editor in tenths of a mm on the page, the layout editor in cells of a grid. Each editor turns its own units into whole numbers and back; the rules of moving and resizing are here once.

- **Frames and edges**: `Frame` (`x`, `y`, `width`, `height`), `Point`, `Edges` (`left`, `top`, `right`, `bottom`), `frameOf` the frame between edges, and `Room`, the space frames stay in from 0, 0 with the least width and height of a frame.
- **Moving and resizing**: `movedEdges(edges, left, top, room)` puts a frame at a place, its size kept and the frame in the room; `resizedEdges(edges, handle, target, room)` moves only the edges a handle moves (`HANDLES`: the corners and the middles of the edges, clockwise from the top left) to where `target` has them, at least `room.min` from the opposite edge and in the room. The editor snaps the target first (to whole mm or a tenth, to the lines of a grid). `arrowStep(key)` is the step of an arrow key.
- **Hits and handles**: `handlePoint` (where a handle is), `handleAt(frame, point, reach)` (the nearest handle within `reach`, inside a small frame at most a quarter of its shorter side, so it can still be moved), `frameAt` (the frame drawn last at a point; a frame that is `null` is not drawn), `pickAt` (a handle of the selected frame first, else the frame to move), `handleCursor` (the CSS cursor of a handle) and `holds`.

### The layout editor

The editor of layouts (race views made of blocks; the layouts tab of the extensions page; the service's side is in [extensions.md](extensions.md#layouts), the format in the UI in [views.md](views.md#the-layout-format-in-the-ui)) keeps its logic in `ui/src/lib/layoutEditor.ts` (tested in `layoutEditor.test.ts`), so the components only show it. As in the certificate design editor, its functions are pure: each takes a draft, a layout, a variant or a block and gives a new one. Its texts are the group `layout_editor.*`.

- **Only on wide screens**: `canEditAt(width)` is true from `EDIT_MIN_WIDTH` (900 px); narrower screens list, preview, switch on and off and export layouts, but do not edit them: the editor shows only a hint there, no form.
- **The draft** (`LayoutDraft`) is:
  - the name;
  - the layout as `GET /api/layouts/{package}/{part}` gives it (`LayoutFile`, images named by their paths in the package);
  - the saved images' addresses by path (`saved`, the detail's `files`);
  - the images chosen since (`added`: the blob and its `blob:` address, by the path it will be saved at).

  `draftFrom(detail, name)` copies a layout to edit or copy (through `readLayout`, every value given); `starterDraft(name)` starts on the starter layout the service makes too; `builtinDraft(builtin, name)` starts on the layout of a race view built in (`layoutToCopy`: the layout alone, drawn as a grid); `copyName` names a copy (`layout_editor.copy_name`). `layoutChange` is what `PUT /api/layouts/{package}/{part}` takes: the trimmed name and the whole layout.
- **The preview** gets `previewDetail(draft)`: a `LayoutDetail` (id `draft`) whose `files` hold the saved addresses and the `blob:` ones of the images chosen, or `null` while the layout breaks a rule, so the preview keeps the last one that kept them. Its canvas is then stale: dimmed and `inert`, and the editor ignores what it reports, since its blocks are no longer the draft's and an arrow key or **Delete** there would overwrite or remove the draft's block at the same index.
- **Images**: `setBlockImage(draft, variant, index, image)` gives a block of the kinds `image` and `logo` an image chosen, or removes it (`null`); another block or a file that is no image leaves the draft as it was.
  - An image chosen gets a path of its own that no image of the draft has, in any case (`images/<name>.<ext>` after the file's name, else after the block's type, with `-2` and on where taken; a saved image is never overwritten). The helpers that name a file are those of the certificate design editor.
  - `namedPaths` lists the images the blocks of every variant name, and `fileUrl` gives one address.
  - `tidyFiles` drops the images chosen no block names any more and gives their addresses to release, `draftUrls` lists all of them for when the editor closes.
- **Variants**: `withVariant` sets one (the variants kept in their order), `addVariant(layout, name, from)` adds one as a copy of another (`wide` where the layout lacks `from`), `removeVariant` removes `tall` or `phone`, never `wide`.
- **Blocks** of a variant:
  - `newBlock(entry, variant, at)` is a block of a palette entry at its preferred size (no larger than the grid), at the cell it was dropped on (kept on the grid) or else on the first free cells row by row (`freeSpot`), else at the top left over the others;
  - `addBlock` (on top, at most `MAX_BLOCKS`, `canAddBlock`), `replaceBlock`, `removeBlock` and `moveBlock` (the order is the drawing order);
  - `missingBlocks` lists the blocks there is no entry of (a plugin's that is gone, off or too old), which the editor marks; they are no problem, a display leaves their cells empty;
  - `paletteGroups` puts the entries of the directory of the blocks into the palette's groups in their order;
  - `blockTitle` is a block's title in the UI language (`view.block_missing` with its type for a missing one), `blockLabel` its accessible name with its column and row from 1 and its size in cells.
- **A block's settings**: the form is the entry's own description (`entry.settings`); `blockValues(block, entry)` gives it the values the layout has where they are valid, the defaults for the rest (`blockOptions`), and `withBlockValues(block, entry, values)` writes back only the values that differ from the default and keeps settings the block does not know (of a newer version of a plugin, say).
- **The grid**:
  - `withGridSize` changes the columns and rows (1 to 24) and keeps every block on the grid (no larger, pushed back onto it) and only the rows and columns that fit their content that are still there; `withFit` makes a row or column take the size of its content or not;
  - `gridForm(t)` describes the grid's form (columns, rows, the space at the top and bottom, at the left and right and between cells, in pixels at the variant's size of reference, which the group's help says once for all three), read and written by `gridValue` and `withGridValue` (a value against the rules is set as given, so the checks name it);
  - `placeForm(variant, t)` describes a block's place, its column and row counted from 1, its width and height in cells, read and written by `placeValue` and `withPlaceValue`: the way to exact cells without dragging.
- **The grid as drawn**: dragging snaps to the lines of the grid as the preview draws it, and rows and columns that fit their content are known only by measuring. The preview reports a `PreviewMeasure` in its CSS pixels: the variant it shows, where each of its columns and rows starts and ends (`Span`s) and the frame of each block.
  - `gridOf(measure, name, variant, area)` takes the measured grid while it is of the variant edited and has its columns and rows, else reckons it as if every row and column shared the room equally (`uniformGrid`, from the size of reference, the padding and the gap);
  - `cellsFrame` is the frame of a block's cells; `blockFrames` takes the frames the preview reported for the variant's blocks, else those of their cells;
  - `pickBlock` (`pickAt` over those frames) picks a handle of the block selected, else the block drawn last at a point;
  - `cellAt` is the cell at a point (the nearest in a gap or outside the grid), where a block dropped from the palette goes.
- **Dragging**: `dragBlock(start, handle, dx, dy, grid)` moves a block, its top left corner onto the start of the nearest column and row, or resizes it at one of the eight handles, the edges it moves onto the nearest lines of the grid; a block stays at least a cell and on the grid (`movedEdges`, `resizedEdges`). `nudgeBlock` moves a block a cell per arrow key, and with **Shift** resizes it by a cell at its right or bottom edge.
- **Checks before saving**: `draftProblems(draft)` gives each problem at its place (a `LayoutPlace`): the name (1 to 60 characters, not blank, no control characters, as the service checks it) and the layout by `layoutProblems(layout, 'layout')` of `lib/blockLayouts/validate.ts`, the rules the service keeps under the API's field names. Whether the images named are there only the service can tell.
- **Saving**: `saveLayout(api, target, draft, created)`:
  1. makes the layout first if it is new (`createLayout`: the starter layout, or a copy of `copyOf` with its images, in the package chosen; `created` gets the id and the draft as made, `draftMade`, so saving again changes it);
  2. puts the images chosen that the layout names (`fileSteps`);
  3. sends the layout (`updateLayout`), which removes the images it no longer names.

  When a step is refused, the images it put are deleted again (the service keeps an image put but never named) and the refusal is thrown.
- **A refusal** of `layout_invalid` shows at its place (`refusalPlace(error, draft, t)`, a `LayoutPlace` by `fieldPlace`):
  - `name`, or the layout as a whole;
  - a variant and a value of its grid (`layout.variants.tall.fit_rows[2]`);
  - a block and its value (`layout.variants.wide.blocks[3].x`; a setting with its key, `…settings.fit`);
  - or, for a refused image, the block that shows its `file`.

  The text is the reason's (`reasonOnlyText`), else the code's.
- **Rows and columns without size**: `emptyFits(measure, name, variant)` names the rows and columns that fit their content but were drawn under a pixel (most blocks have no size of their own and fill what they are given, so such a track hides them), which the editor warns of; nothing while the preview has not measured the variant's grid.

The components only show this logic:

- **`ui/src/LayoutEditor.svelte`** is in the place of the extensions page, as the other editors, in an `EditorPanel` (wide, `novalidate`; narrow screens, saving and refusals as above).
  - **The address** names what it edits: `<package>/<part>/edit` loads the layout (`GET /api/layouts/{package}/{part}`; one that cannot be loaded goes back to the list with the refusal above it), `new` starts on the starter layout and makes it only on Save (`saveLayout` with no target; the tab itself makes new layouts and copies at once and opens them by `edit`).
  - **The preview** on the left: the real race view in a `PreviewFrame` (`/view/slotpilot-layout-draft?preview=1`, [extensions.md](extensions.md#previews-of-other-extensions)) at the size of the variant edited, at a scene of the sample race or live, in the page's colour scheme, as high as the window leaves.
  - **Above the preview** the variants (a button each; Add for a missing one, as a copy of the one shown; Remove for upright and phone) and the scene.
  - **Below the preview** what to look at: a draft that breaks a rule (the preview keeps the last that kept them, and the drag layer is faded and takes no pointer until it is fixed), blocks there is none of, and rows and columns without size (`emptyFits`).
  - **On the right** the name and two tabs, **Blocks** and **Grid**.
  - **Blocks**: the palette (`paletteGroups`, the groups' names `layout_editor.palette.<group>`, each block's note as its tooltip), whose buttons add a block on the first free cells or are dragged onto the preview (`PALETTE_DRAG`, the type as data), where it lands on the cell under the pointer (`newBlock` at `cellAt`). Then the blocks of the variant in drawing order, to select, move up or down and remove, a block with a problem or one there is none of marked.
  - **The block selected**: its note, its place (`placeForm`), its image for `image` and `logo` (`ImageUpload`, checked as the service checks it, `setBlockImage`) and its settings (`DescribedForm` over the entry's description, `blockValues` in, `withBlockValues` out).
  - **The block `text`**: below each of its texts (`TEXT_KEYS`) a list to insert a placeholder from (`PlaceholderPicker.svelte`, `placeholderChoices`), and what is wrong with a text's placeholders at once at its field (`textProblem`). The pick goes in at the field's cursor, in place of the text selected (`insertPlaceholder` in `lib/placeholders.ts`), or at the end while the field never had a cursor, and the cursor goes back into the field after it. Choosing in the list takes the focus from the field, so the picker notes the cursor as it moves (`select`, `keyup`, `click`, `input`, `blur`) on the field it finds by the id `extra` hands it. A wrong placeholder keeps no layout from being saved, since a display shows such a text as written ([views.md](views.md#the-blocks-of-design)).
  - **Grid**: `gridForm` and a checkbox per row and column that fits its content (`withFit`), with a hint that most blocks have no size of their own.
  - **Saving** checks first (`draftProblems`; the first problem's variant, block and tab open, the fields show it), then `saveLayout`; a refusal shows at its place (`refusalPlace`) while the place holds what was refused.
- **`ui/src/LayoutCanvas.svelte`** is the drag layer the editor lays over the frame (`overlay`): the lines of the grid as the preview drew it (`gridOf`) and a frame per block where the preview drew it (`blockFrames`), at least 10 px each way so a block in a track without size can still be taken.
  - **Pointer**: a press picks a handle of the block selected or the block drawn last there (`pickBlock`, within 7 px for a mouse, 16 for touch, turned into the page's pixels by the scale); dragging moves or resizes it, snapping to the lines of the grid measured when the drag began (`dragBlock`); **Esc** or a drag the browser breaks off puts it back.
  - **Keyboard**: each frame is a button named by `blockLabel`: **Tab** selects, the arrows move a cell, with **Shift** resize (`nudgeBlock`), **Delete** removes.
  - A block there is none of is hatched red with a mark.
  - The layer only tells (`onblock`, `onremove`, `onadd`); the editor changes its draft, and the preview then reports where it drew it.

## Shared UI pieces

Shared UI pieces have one look each:

- **Copy field:** a link or secret to copy is `ui/src/CopyField.svelte`.
  - A read-only field that selects itself and a Copy button that says "Copied" for 2 s (`lib/copy.ts`); without a clipboard it selects the text.
  - Used for the API token's secret, the view chooser's and the preset's links.
- **File picker:** every file choice is `ui/src/FilePicker.svelte`.
  - A button that opens a hidden file input, so Tab, Enter and Space and the focus ring work.
  - `compact` for an icon, `chosen` shows the file a form keeps.
  - `folder` for a whole folder, offered only where the browser can (`canPickFolders`, `lib/files.ts`).
  - Never a bare file input or a label around one.
- **Downloads:** `downloadText` or `downloadUrl` in `ui/src/lib/transfer.ts`.
- **Folding sections:** a section that opens and closes is `details.fold` (`app.css`, the side menu's turning arrow), and where its head holds buttons a toggle button `button.fold-toggle` with `aria-expanded` (the sound groups).
- **Steps:** something done in steps shows them with `ui/src/Steps.svelte`: a tick on those done, each a button if it can be opened now; on a narrow screen only the step shown is named. Used by the [data import](data-import.md#in-the-ui).
- **Status dot:** a device's dot is `ui/src/StatusDot.svelte` (`role="img"` named by the state in words, also its tooltip).
- **State badge:** the race's state as a pill with a dot is `ui/src/views/StateBadge.svelte` (`.state-badge` in `app.css`, green running, yellow paused, a chequered dot at the finish), in the head of the TV big screen and as the block `status` ([views.md](views.md#the-blocks-of-the-race)).

### Formatting

Dates, numbers, sizes and times are written by `ui/src/lib/format.ts`, nowhere else:

- `formatDate`: a calendar day `YYYY-MM-DD` the same day in every time zone, or a moment's local day; `medium`, `long`, `weekday`;
- `formatMonth`, `formatWhen`;
- `formatNumber`: the UI language's notation; decimals fixed or `upTo`, grouping optional;
- `localDecimal`, `formatSize`;
- the racing times with a dot: `formatLapTime`, `formatSeconds`, `formatSpread`, `formatStand`, `formatRaceClock`, `formatClock` `01:05`, and `formatCountdown` `1:05`, short for a driver change on a driver's card.

## Printing

Paper is white: every page prints in the light colour scheme and in the standard look, whatever the screen shows. This holds for the printouts of a result, a race evening, a series and the guests' sign-up poster.

- **Light.** `printInLight(window, document)` in `ui/src/lib/print.ts`, installed once by `main.ts` before any page mounts, sets `data-theme='light'` on `<html>` at `beforeprint` and puts back the scheme before at `afterprint` (removes it, if none was set). The print button (`window.print()`) and the browser's own print both send these events. Installing it twice acts once.
- **No theme.** The two styles of the look, `appearance-display` and `appearance-interface`, have `media="screen"` (`writeStyle` in `ui/src/lib/appearance/state.svelte.ts`), so a theme's colours, fonts and background never reach paper (its light logo does, as an image at the end of the chain of logos, below); that covers the installation's theme, a view's own and a preview's, which all go through `writeStyle`.
- **White paper.** In print `app.css` makes `html` and `body` white, so the light scheme's grey page background (`--bg`) does not print.
- **No controls, nothing floating.** In print `app.css` hides, on every page; `print.test.ts` holds this:
  - `header`, `.no-print` and every button with only an icon (`button.icon-only`, `.button.icon-only`, so `IconButton` too), such as the one that unassigns a result from a series;
  - what a race under way or the connection says: the messages (`.notice`), the race events that float at the window's bottom (`.notices`), race control's bar with the weather (`nav.controls`) and the replay's bar (`.replay-panel`);
  - what lies over the page: dialogs (`dialog`), help boxes (`.help-tip-box`) and the lists of combo boxes (`.combo-list`).
- **The logo at the top.** `PrintHeader.svelte` shows a printout's logo at the top right, at most 20 mm high, on the sheet of a result (`ResultsPage`), a race day (`DayView`) and a series (`SeriesView`).
  - It has the class `.print-only` (`app.css`: hidden on the screen, shown on paper).
  - The sign-up poster (`SignupsPage`) shows it above its title on the screen too (`screen`), since its sheet is the print preview; there it stands centred like the rest of the poster.
  - It gets a chain of logos (`logos`) and shows the first that loads: one that cannot be loaded (`onerror`, say a deleted track profile) gives way to the next. As the chain ends with SlotPilot's, there is always a logo; only when none loads does nothing show, with no gap left.

  Which logos, in `ui/src/lib/printLogo.ts` (pure functions, `printLogo.test.ts`):
  - `printoutLogos(settings, trackLogo, themeLogo)`: the logo for printouts (`PrintSettings.logo`), `trackLogo`, `themeLogo` and SlotPilot's light logo (`SLOTPILOT_PRINT_LOGO`), each left out when there is none (an empty address counts as none). `themeLogo` is the light logo of the display's theme, `appearance.logo('display', 'light')`: every page loads the look of both areas (`lib/appearance/state.svelte.ts`), so the printing pages, which show the interface's theme, have the display's too. A theme with one logo gives it for both schemes; the standard theme has none, so SlotPilot's follows.
  - `printTrackLogo(settings, saved?)`: a saved result's printout and certificates take the logo of the track it was driven on (its `track_logo`, also for a track of another installation), a race day on such a track that of it (`dayTrackLogo`), every other printout that of the chosen track profile (`PrintSettings.track_logo`).
  - `certificateLogos(designLogo, settings, trackLogo, themeLogo)`: a certificate design's own logo first, then as `printoutLogos`. The five designs built in have no logo of SlotPilot's of their own; their logo place shows this chain.
  - `loadedLogo(chain, loaded, failed)`: for the certificates' print view, which loads every image itself: where the first logo not known to fail was loaded from, `null` while it still loads, so a later logo never shows first.
  - `firstThatLoads(chain, loads)`: tries the logos in turn; `FirstLogo` (`ui/src/lib/firstLogo.svelte.ts`) keeps its answer as state for the previews of certificate designs (the tab and the editor), tried again when the chain changes.
  - `loadPrintSettings(api)`: `api.printSettings()`, `null` when the service cannot answer. Each page reads it again whenever another result, evening or series (or the poster) shows.
- **Certificates** print as their design looks: their colours and fonts are fixed, not design values ([results.md](results.md#certificates)).
- **No component handles printing itself.** `print.test.ts` checks that no `.svelte` file listens to `beforeprint` or `afterprint`; `print.test.ts` and `state.test.ts` hold the rest.

Playwright's `page.emulateMedia({ media: 'print' })` applies the print styles but sends no `beforeprint`: a script that wants the light scheme dispatches the event itself (`window.dispatchEvent(new Event('beforeprint'))`).

### The logo for printouts

Administrators set the logo for printouts on the page **Results & printing** (`ui/src/ResultSettingsPage.svelte`; **Admin** → **Appearance & output** → **Results & printing**), below the outlier threshold (the service's side: [results.md](results.md#printouts)):

- **Picking.** `ImageUpload` prepares the image as for a track profile's logo and the form keeps it as an `ImageChange` (`ui/src/lib/imageChange.ts`) with its `blob:` address, released when replaced or when the page goes; nothing is sent before Save, which waits while an image is prepared.
- **Saving.** `saveResultSettings` in `ui/src/lib/resultSettings.ts` sends the threshold first and then the logo (`putPrintLogo` for a new one, `deletePrintLogo` for one removed, nothing for one kept), so a threshold refused sends no logo. The answer, `PrintSettings`, is the new saved address.
- **Unsaved changes.** The form compares the threshold and the logo as shown (`resultSettingsForm`), so choosing, replacing and removing count and removing none does not.
- **What prints now.** Without a logo of its own, `printedLogo` says what printouts show instead, shown small beside the words: the next logo of the chain in [Printing](#printing) (the chosen track profile's, `PrintSettings.track_logo`, then the display theme's, then SlotPilot's).

## Forms from a description

A form can be made from a description instead of by hand: a list of fields as plain JSON, as a plugin's manifest carries it for its settings ([plugins.md](plugins.md#forms)). Such forms are the theme editor's (made from the design values), the own settings of a view on the view chooser, a block's settings in the layout editor and a plugin's settings on the plugins tab. The logic is in `ui/src/lib/form/described.ts` (with its tests), the form is `ui/src/DescribedForm.svelte` with one component per kind in `ui/src/form/`, the texts are the group `form.*`.

### The description

A description (`FormDescription`) is a list of fields and groups (`{type: 'group', key, label, help?, fields}`, one level, shown as a fieldset). Every field has `key`, `type`, `label`, and may have `help`, `required`, `placeholder` and `default`. A label, help, placeholder, unit or option label is a `Text`: one string for every language, or one per language (`{de, en, …}`), shown in the UI's language, else in English, else in any (`textIn`).

| `type` | Holds while edited | Its own options | Control |
|---|---|---|---|
| `text` | a string | `max_length` (characters) | a text field |
| `number` | a number or `null` | `min`, `max`, `step` (counted from `min`), `unit` | a number field with the unit after it |
| `choice` | an option's value or `''` | `options[{value, label}]` | a select, with an empty choice while none is chosen or the field may stay empty |
| `color` | a hex colour or `''` | `alpha` (`#rrggbbaa` allowed) | the browser's colour picker, the hex value, with `alpha` an opacity slider, and Reset |
| `font` | `FontValue` (`{family, file}`) or `null` | `files` (own file allowed, the default), `accept`, `max_bytes` | a select of the bundled fonts (`lib/bundledFonts.ts`) and the generic families, or an own file (`FilePicker`) with the name it goes by |
| `image` | `FileValue` (`{saved, change}`) | `accept`, `max_bytes` | `ImageUpload` |
| `secret` | a string, always empty at first | `max_length` | a password field |
| `switch` | `true` or `false`, off unless `default` says otherwise | none | a checkbox with the role of a switch, its label after it (`label.check`) |

### Values, problems and the result

- `defaultValues(description)` gives what a form holds before anything is given; `formValues(description, given)` fills in what is stored: text, numbers, choices and colours as they are, an image by its address, a font as a family or `{family, file}` with the file's address. What is no value of its kind falls back to the default.
- **Secrets** are never shown back: `formValues` leaves them empty, and `secretsStored(description, given)` names those with a value stored. Their field then says so, and a required secret may stay empty while one is stored. `formResult` gives a secret only once one was typed.
- `fieldProblem` and `formProblems` say what is wrong (`FieldProblem`, `code` with `params`, its text `form.problem.<code>` through `problemText`, numbers in the language's notation):
  - an empty value only where the field is `required` (an image counts as empty when none is shown);
  - a text or secret longer than `max_length`;
  - a number that is none, below `min`, above `max` or off its `step`s;
  - a colour that is not `#rgb`, `#rrggbb` or, with `alpha`, `#rrggbbaa`;
  - a choice that is none of the options;
  - a font that is neither bundled nor generic, or an own font without a file or with a name other than letters, digits, spaces, `_` and `-` (at most 60).
- A **switch** is never empty: off is a value, so `required` means nothing for it, and `formResult` gives it on and off alike (off must hold against a default of on). A stored value other than yes or no gives its default; a value other than `true` or `false` is a problem (`unknown_choice`). Links carry it as `on` or `off` ([views.md](views.md#own-settings-in-links-and-presets)).
- `formResult(description, values)` gives the value of every field that holds one, the empty ones left out (so the default applies). An image is given whenever there is or was one, as its `FileValue`, so that the caller sends a new one or removes the stored one.

### Files

Images and font files are kept as drafts until the form is saved: a `FileValue` is the stored file's address (`saved`) and what is to happen to it (`change`, an `ImageChange` of `lib/imageChange.ts`, a new file with its `blob:` address for the preview). A field releases the `blob:` address it replaces; the one it holds stays until the caller is done with it.

- A file chosen is checked by its first bytes, not its name (`checkedFile`, `fileProblem`): an image is PNG, JPEG, WebP or SVG (`photoKind` of `lib/photo.ts`), a font WOFF2, WOFF, TrueType or OpenType, and its kind must be one the field's `accept` offers, its size at most `max_bytes`.
- Files are never converted or scaled, so a theme exports what was chosen; an SVG drawing is typed as one. `ImageUpload` takes this check through its `prepare`, instead of preparing a photo.
- An own font is named after its file at first (`familyFromFileName`). Leaving it for a bundled font and coming back keeps the file.

### The form

`DescribedForm.svelte` takes:

- `t`, `language` and `description`;
- `values` (bound; the caller's state) and `stored` (the secrets stored);
- `showProblems`;
- `errors` (problems found elsewhere by key, e.g. a refusal of the service, shown at their field over its own);
- `extra` (a snippet rendered below a field's control, e.g. a button that fills it; it gets the field and the control's id).

Every field has its label above it and its help below as a `.hint`, with the global classes of forms (`.form`, `.labelled`, `fieldset`, `legend`); an image field, being several controls, is a group named by its label, and a switch has its label after it on one line (`FieldFrame` with `check`).

A field's problem shows as an `.error` once it was changed or left, or for all of them with `showProblems` (after Save was tried); the control is then `aria-invalid` and names the problem with `aria-describedby`. The caller asks `formProblems` whether it may save.

### The design values as a form

`designValueForm({scheme, area?, kinds?, label?, groupLabel?})` describes the public design values of `schemas/slotpilot.design-values.json` (see [extensions.md](extensions.md)) for one colour scheme: a group per group of the list, in its order, a field per value keyed by its name, internal values and sizes left out.

- Colours may have opacity; fonts offer the bundled ones and own files up to 5 MiB; images take PNG, JPEG, WebP and SVG up to 10 MiB, the limits the service takes for a theme.
- The placeholder is the value's base in the colour scheme, of the `area` asked for (the display unless given), else of the other area. A font stack loses its quotes; a base that is another value (`var(--button-danger)`) names that value ("Same as …"). A value without a base (`base: null`) says that the view decides.
- Labels are the values' and groups' names unless `label` and `groupLabel` give texts; `textInEveryLanguage` makes a `Text` of a UI text.
- The description is plain data in every language (it survives JSON), so it does not change with the UI's language.

## UI texts

UI texts live in `ui/src/lib/i18n/de.ts` and `en.ts` (the English catalogue must have every German key; TypeScript checks it).

The interface language is chosen at the foot of the side menu (`onlanguage` of `SideMenu.svelte`) and kept in this browser: `App.svelte` stores it as `language` in `localStorage` and sets `<html lang>`. Without a choice, `detectLanguage` (`ui/src/lib/i18n.ts`, through `browserLanguage` of `lib/look.ts`) takes the first language of `navigator.languages` that the UI has, else English. The colour scheme switch beside it is kept as `theme` ([extensions.md](extensions.md#naming-the-area)).

Each thing has one name per language:

- in German e.g. Lauf (a run and a heat), Serie, Renntag (a race evening in the code and the API; „Tag 3“ for a round of a series) and Ablauf (its plan, a template in the API), Einrichtung, Auto, Streckenrekord, Fehlstart, Rufname, Login/einloggen (Anmeldung only for the guests' sign-up), Ereignisprotokoll (a run's events; Log for technical logs), Tanken and Tankinhalt, Geisterauto, Messpunkt, Sektor and Sektorzeit, importieren and Import for whatever comes in from a file (results, drivers, profiles, data of another race program, a series package; never einlesen);
- in English e.g. Preset, series, race day ("Day 3") and plan.

A test in `i18n.test.ts` fails when `de.ts` uses a dropped synonym again (Heat, Fahrzeug, Bahnrekord, Setup, Rennabend, Wertungslauf, …); the handbook's glossary lists the German term of each.

A text that names a limit of the service (the most laps of a correction, the longest name, the largest file of a package …) never writes the number out: it has a placeholder by the limit's name in the limits file (`{lap_adjustment}`, `{user_name_chars}`; a size in MiB as `{extension_image_mib}`, the melody's as `{melody_mb}`), and the place that shows it passes `limitParams` of `ui/src/lib/limits.ts` (`apiErrorText` does for every refusal). A parameter that is a `LocalNumber` (`localNumber` in `i18n.ts`) is written in the language's notation, `10,000` in English and `10.000` in German; a plain number stays as it is. `limitTexts.test.ts` shows such texts with made-up limits, and fails when a text writes out a number that is one of the service's limits (from 10 up), apart from those it lists as meaning something else (percentages, font weights, the latency allowed …).

Colours are CSS variables in `ui/src/app.css` (the design values, [extensions.md](extensions.md)); components use only those, a lighter or see-through shade made with `color-mix` (as the editors' frames over their canvas). The one exception is paper, white in every look: printouts and the certificate editor's page. The app's pages take text sizes from the scale there too (`--text-2xs` … `--text-3xl`); the race views scale with the screen and keep their own.
