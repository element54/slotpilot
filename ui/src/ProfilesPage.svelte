<script lang="ts">
  import { untrack } from 'svelte';
  import { formatWhen } from './lib/format';
  import ImageUpload from './ImageUpload.svelte';
  import { applyImageChange, keepImage, shownImage, type ImageChange } from './lib/imageChange';
  import { logoPlan } from './lib/trackLogo';
  import { confirmDelete } from './lib/confirm';
  import ClashList from './ClashList.svelte';
  import DataTable from './DataTable.svelte';
  import FilePicker from './FilePicker.svelte';
  import HelpTip from './HelpTip.svelte';
  import ScaleInput from './ScaleInput.svelte';
  import DevicePinInput from './DevicePinInput.svelte';
  import { type Api, type KnownPins, failureText } from './lib/api';
  import { pinHint, pinQueries } from './lib/wiring';
  import DevicesPanel from './DevicesPanel.svelte';
  import OccupancyPanel from './OccupancyPanel.svelte';
  import StartLightsList from './StartLightsList.svelte';
  import { isLightProblem } from './lib/startLightList';
  import { deviceStatuses } from './lib/deviceStatus';
  import { devicesSummary } from './lib/devices';
  import { deviceTestUrl } from './lib/connectorTest';
  import type { DeviceStatus } from './lib/protocol';
  import { modeHint } from './lib/startModes';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import type { Editor } from './lib/menu';
  import { EditorFill, ListPage } from './lib/listPage.svelte';
  import type { Column } from './lib/table';
  import {
    allChoices,
    downloadText,
    planProfileImport,
    type ClashChoice,
    type ProfileImport,
  } from './lib/transfer';
  import {
    MAX_LANES,
    MAX_STYLE_FACTOR,
    REFUEL_KINDS,
    MAX_TIMING_POINTS,
    SPEED_TRAP_KINDS,
    addChaosButton,
    addTimingPoint,
    laneRows,
    LANE_OFF_DELAY_MAX_S,
    MAX_BOUNCE,
    RACE_TABS,
    startModeChoices,
    removeTimingPoint,
    addLane,
    blocking,
    chooseMeeting,
    chooseRaceFormat,
    knockoutRace,
    knocksOut,
    PURSUIT_MAX_GAP_S,
    pursuitAllowed,
    raceFormat,
    chooseRaceClock,
    newRaceForm,
    pausesCostLaps,
    newTrackForm,
    raceFileFrom,
    raceFormFrom,
    raceProblems,
    fuelTireRows,
    styleShown,
    type FuelTireRow,
    rainTiresShown,
    remindersFromText,
    tidyReminders,
    removeChaosButton,
    removeLane,
    trackFileFrom,
    trackFormFrom,
    trackProblems,
    trackTabs,
    hasWiredDevice,
    connectionFile,
    type DeviceForm,
    type LaneForm,
    type TrackTab,
    type RaceTab,
    type StartModeChoice,
    type ChangeRuleForm,
    type PinForm,
    type Problem,
    type Profile,
    type RaceFile,
    type RaceForm,
    type SeenDevicePins,
    type TrackFile,
    type TrackForm,
  } from './lib/profiles';
  import IconButton from './IconButton.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import Tabs from './Tabs.svelte';
  import Minus from '@lucide/svelte/icons/minus';
  import EditorPanel from './EditorPanel.svelte';
  import Notice from './Notice.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import Download from '@lucide/svelte/icons/download';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Upload from '@lucide/svelte/icons/upload';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** Which profiles the page edits: track profiles (admins only) or
     * race profiles. */
    kind: 'tracks' | 'races';
    /** The form shown instead of the table, as the address names it
     * (`null`: the table). */
    editor: Editor | null;
    /** Opens a form, as a new address. */
    onopen: (editor: Editor) => void;
    /** Goes back to the table. */
    onclose: () => void;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
    /** The id of the track profile chosen for the session, whose devices
     * `devices` reports. */
    chosenTrack?: string | null;
    /** The devices of the chosen track profile as the service reports
     * them; shown for the profile edited if it is the chosen one. */
    devices?: DeviceStatus[];
    /** Told the tab shown, for the page's "?" link (lib/help.ts) while a track profile is edited; `null` otherwise. */
    ontabshown?: (tab: TrackTab | null) => void;
  }

  let {
    api,
    t,
    language,
    kind,
    editor,
    onopen,
    onclose,
    onloginchange,
    chosenTrack = null,
    devices = [],
    ontabshown,
  }: Props = $props();

  let tracks = $state<Profile<TrackFile>[]>([]);
  let races = $state<Profile<RaceFile>[]>([]);

  /** The track profile being edited (`null`: a new one) and the form. */
  let editingTrack = $state<string | null>(null);
  let track = $state<TrackForm>(newTrackForm());
  let trackTab = $state<TrackTab>('general');
  let raceTab = $state<RaceTab>('general');
  const trackTabList = $derived(trackTabs(track));
  // A tab the track has no use for (chaos buttons, start lights with only
  // the simulator) gives way to the first.
  $effect(() => {
    if (!trackTabList.includes(trackTab)) trackTab = 'general';
  });
  /** Whether saving was tried, so the form shows its problems. */
  let trackTried = $state(false);
  /** The profile a new track profile copies (its logo comes along). */
  let trackCopyOf = $state<string | null>(null);
  /** The track's logo as saved (for a copy, the original's), and what the
   * form changes about it (sent when the profile is saved). */
  let savedTrackLogo = $state<string | null>(null);
  let trackLogo = $state<ImageChange>(keepImage);
  /** Whether the logo is being prepared, so the profile waits for it. */
  let preparingLogo = $state(false);

  /** Changes the form's logo, letting go of a chosen one's address. */
  function changeTrackLogo(next: ImageChange) {
    // Not a dependency of the effect that fills the form.
    const before = untrack(() => trackLogo);
    if (before.kind === 'new') URL.revokeObjectURL(before.url);
    trackLogo = next;
  }

  $effect(() => () => changeTrackLogo(keepImage));

  /** The pins each device of the track named when it was last connected,
   * by device id, so the fields can show their names; a device missing
   * has none known (yet). */
  let knownPins = $state<Record<string, KnownPins>>({});
  const pinsKey = $derived(
    kind === 'tracks' ? JSON.stringify(pinQueries(track, editingTrack)) : '{}',
  );
  $effect(() => {
    const queries = JSON.parse(pinsKey) as Record<string, { track: string } | { device: string }>;
    knownPins = {};
    let current = true;
    for (const [device, query] of Object.entries(queries)) {
      api
        .knownPins(query)
        .then((known) => {
          if (current && known !== null) knownPins = { ...knownPins, [device]: known };
        })
        .catch(() => {
          // Without them the fields show numbers only.
        });
    }
    return () => {
      current = false;
    };
  });
  /** The pins last seen of each device, with when, for the fields and the
   * problems. */
  const seen = $derived<SeenDevicePins>(
    Object.fromEntries(
      Object.entries(knownPins).map(([device, known]) => [
        device,
        { pins: known.pins, seen: formatWhen(known.seen_at_s * 1000, language) },
      ]),
    ),
  );
  /** What is wrong with the track form: errors keep it from being saved,
   * warnings (pins a device lacked when last seen) do not. */
  const trackIssues = $derived(trackProblems(track, seen));
  const trackErrors = $derived(blocking(trackIssues));
  /** The problems shown: warnings at once, errors once saving was tried. */
  const shownTrackProblems = $derived(
    trackTried ? trackIssues : trackIssues.filter((problem) => problem.warning),
  );
  /** The problems listed below the form: those of start lights show at
   * their light instead while the start lights tab is open. */
  const listedTrackProblems = $derived(
    trackTab === 'lights'
      ? shownTrackProblems.filter((problem) => !isLightProblem(problem))
      : shownTrackProblems,
  );
  /** The devices' connections as the service reports them, only for the
   * profile chosen for the session (others are not connected). */
  const trackStatus = $derived(
    editingTrack !== null && editingTrack === chosenTrack ? deviceStatuses(devices, t) : undefined,
  );
  /** What the pin fields hold: with several devices "device · pin". */
  const pinHeading = $derived(
    t(track.devices.length > 1 ? 'profiles.occupancy.device_pin' : 'profiles.pin_number'),
  );

  let editingRace = $state<string | null>(null);
  let race = $state<RaceForm>(newRaceForm());
  let raceTried = $state(false);
  /** The reminder field being typed in, whose problem waits until it is
   * left (unless saving was tried). */
  let typingReminders = $state<string | null>(null);
  const raceIssues = $derived(raceProblems(race));

  /** The form as filled, to ask before its changes are lost. */
  const form = new EditorForm(() => (kind === 'tracks' ? [track, trackLogo] : race));

  const editors = new EditorFill({
    form,
    unknown: () => {
      lists.error = t('table.not_found');
      onclose();
    },
  });
  /** Whether the form shows instead of the table. */
  const formOpen = $derived(editor !== null && editors.ready);
  $effect(() => ontabshown?.(kind === 'tracks' && formOpen ? trackTab : null));

  $effect(() => {
    editors.follow(editor, lists.loaded, (shown) => {
      if (shown.kind === 'new') {
        if (kind === 'tracks') fillTrack(null);
        else fillRace(null);
        return true;
      }
      const copy = shown.kind === 'copy';
      const found =
        kind === 'tracks'
          ? tracks.find((row) => row.id === shown.id)
          : races.find((row) => row.id === shown.id);
      if (found === undefined || shown.kind === 'password') return false;
      if (kind === 'tracks') fillTrack(found as Profile<TrackFile>, copy);
      else fillRace(found as Profile<RaceFile>, copy);
      return true;
    });
  });

  const fileName = (row: Profile<TrackFile> | Profile<RaceFile>) => `${row.id}.json`;

  const trackColumns = $derived<Column<Profile<TrackFile>>[]>([
    { id: 'logo', label: '' },
    { id: 'lanes_colors', label: '' },
    { id: 'name', label: t('profiles.name'), sort: (row) => row.profile.name },
    { id: 'file', label: t('profiles.file'), sort: fileName },
    {
      id: 'lanes',
      label: t('profiles.lanes'),
      sort: (row) => row.profile.lanes.length,
      numeric: true,
    },
    {
      id: 'devices',
      label: t('profiles.tab.devices'),
      sort: (row) => devicesText(row.profile),
    },
    { id: 'actions', label: '' },
  ]);

  const raceColumns = $derived<Column<Profile<RaceFile>>[]>([
    { id: 'name', label: t('profiles.name'), sort: (row) => row.profile.name },
    { id: 'file', label: t('profiles.file'), sort: fileName },
    { id: 'summary', label: t('profiles.summary'), text: (row) => raceSummary(row.profile) },
    { id: 'actions', label: '' },
  ]);

  /** The main device by name and kind, and how many others there are. */
  function devicesText(file: TrackFile): string {
    const summary = devicesSummary(file);
    if (summary === null) return '';
    const main = t('profiles.devices.summary', {
      name: summary.name,
      kind: t(`profiles.controller.${summary.kind}`),
    });
    return summary.others === 0
      ? main
      : t('profiles.devices.summary_more', { main, count: summary.others });
  }

  /** Opens the connector test with the device's fields filled in, in a
   * new tab, so the form keeps what was changed and not saved yet. */
  function testDevice(device: DeviceForm) {
    const url = deviceTestUrl({
      device: device.id,
      name: device.name.trim() || device.id,
      connection: connectionFile(device),
      lanes: track.lanes.length,
    });
    window.open(url, '_blank', 'noopener');
  }

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** The lists as the service has them, what went wrong and what an
   * import did. */
  const lists = new ListPage(async () => {
    [tracks, races] = await Promise.all([api.tracks(), api.races()]);
  }, failed);

  void lists.change();

  /** A number input's value; `null` while empty or not a number. */
  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }

  function problemText(problem: Problem): string {
    return t(problem.key, problem.params);
  }

  /** Fills the track form with `existing` or a copy of it (`null`: a new
   * profile). */
  function fillTrack(existing: Profile<TrackFile> | null, copy = false) {
    editingTrack = existing === null || copy ? null : existing.id;
    trackCopyOf = existing !== null && copy ? existing.id : null;
    savedTrackLogo = existing?.logo ?? null;
    changeTrackLogo(keepImage);
    track = existing === null ? newTrackForm() : trackFormFrom(existing.profile);
    if (existing !== null && copy) {
      track.name = t('profiles.copy_name', { name: existing.profile.name });
    }
    trackTried = false;
    trackTab = 'general';
  }

  async function saveTrack(): Promise<boolean> {
    trackTried = true;
    if (trackErrors.length > 0 || preparingLogo) return false;
    const file = trackFileFrom(track);
    const id = editingTrack;
    const logo = trackLogo;
    const plan = logoPlan({ editing: id, copyOf: trackCopyOf }, savedTrackLogo, logo);
    return lists.change(async () => {
      const stored =
        id === null ? await api.createTrack(file, plan.logoFrom) : await api.updateTrack(id, file);
      // A new profile keeps its id from here on, so saving again changes it.
      editingTrack = stored.id;
      trackCopyOf = null;
      await applyImageChange(logo, plan.hadLogo, {
        upload: (blob) => api.uploadTrackLogo(stored.id, blob),
        remove: () => api.deleteTrackLogo(stored.id),
      });
    });
  }

  async function deleteTrack(existing: Profile<TrackFile>) {
    const logo = existing.logo ? t('profiles.delete_logo') : undefined;
    if (!(await confirmDelete(t, existing.profile.name, logo))) return;
    void lists.change(() => api.deleteTrack(existing.id));
  }

  /** Fills the race form with `existing` or a copy of it (`null`: a new
   * profile). */
  function fillRace(existing: Profile<RaceFile> | null, copy = false) {
    editingRace = existing === null || copy ? null : existing.id;
    race = existing === null ? newRaceForm() : raceFormFrom(existing.profile);
    if (existing !== null && copy) {
      race.name = t('profiles.copy_name', { name: existing.profile.name });
    }
    raceTried = false;
    raceTab = 'general';
  }

  async function saveRace(): Promise<boolean> {
    raceTried = true;
    if (raceIssues.length > 0) return false;
    const file = raceFileFrom(race);
    const id = editingRace;
    return lists.change(() => (id === null ? api.createRace(file) : api.updateRace(id, file)));
  }

  async function deleteRace(existing: Profile<RaceFile>) {
    if (!(await confirmDelete(t, existing.profile.name))) return;
    void lists.change(() => api.deleteRace(existing.id));
  }

  /** Offers a profile as its file, `<id>.json`; a track profile's with
   * its logo embedded, as the service exports it. */
  async function download(existing: Profile<TrackFile> | Profile<RaceFile>) {
    lists.error = null;
    let file: unknown = existing.profile;
    if (kind === 'tracks') {
      try {
        file = await api.exportTrack(existing.id);
      } catch (problem) {
        lists.error = failed(problem);
        return;
      }
    }
    downloadText(`${existing.id}.json`, `${JSON.stringify(file, null, 2)}\n`);
  }

  /** Profile files read for an import, some clashing with existing ones. */
  let pending = $state<{ plan: ProfileImport; profile: unknown }[] | null>(null);
  let choices = $state<Record<string, ClashChoice>>({});

  async function chooseImport(files: File[]) {
    lists.error = null;
    lists.notice = null;
    const format = kind === 'tracks' ? 'slotpilot.track' : 'slotpilot.race';
    const existing = kind === 'tracks' ? tracks : races;
    const read: { plan: ProfileImport; profile: unknown }[] = [];
    const refused: string[] = [];
    for (const file of files) {
      let profile: { format?: unknown; name?: unknown } | null = null;
      try {
        profile = JSON.parse(await file.text());
      } catch {
        profile = null;
      }
      if (profile?.format !== format || typeof profile.name !== 'string') {
        refused.push(file.name);
        continue;
      }
      read.push({ plan: planProfileImport(file.name, { name: profile.name }, existing), profile });
    }
    if (refused.length > 0) {
      lists.error = t('profiles.import_not_profile', { files: refused.join(', ') });
    }
    const clashing = read.filter((entry) => entry.plan.clash !== null);
    if (clashing.length === 0) {
      void runImport(read);
    } else {
      choices = allChoices(
        clashing.map((entry) => ({ key: entry.plan.id })),
        'skip',
      );
      pending = read;
    }
  }

  async function runImport(read: { plan: ProfileImport; profile: unknown }[]) {
    pending = null;
    if (read.length === 0) return;
    let imported = 0;
    await lists.change(async () => {
      for (const { plan, profile } of read) {
        if (plan.clash === null) {
          await api.importProfile(kind, plan.id, profile, false);
        } else if (choices[plan.id] === 'replace') {
          await api.importProfile(kind, plan.clash, profile, true);
        } else {
          continue;
        }
        imported += 1;
      }
    });
    lists.notice = t('profiles.imported', { count: imported });
  }

  function raceSummary(file: RaceFile): string {
    const every = file.meeting ? null : file.knockout?.every;
    if (every) {
      return every.kind === 'laps'
        ? t('mode.knockout_laps', { count: every.laps })
        : t('mode.knockout_time', {
            minutes: Math.round((every.duration_s / 60) * 100) / 100,
          });
    }
    return file.mode.kind === 'laps'
      ? t('mode.laps', { count: file.mode.laps })
      : t('mode.time', { minutes: Math.round((file.mode.duration_s / 60) * 100) / 100 });
  }

  const PENALTY_KINDS = ['time', 'laps', 'stop_and_go', 'disqualified'] as const;
</script>

<!-- One input or output of a lane: its number (empty: not wired) and the
     level at which it is active or on. -->
{#snippet knockoutFields(form: RaceForm)}
  <div class="pair">
    <div class="labelled">
      <span class="with-help">
        <label for="race-knockout-every">{t('profiles.knockout_every')}</label>
        <HelpTip {t} topic={t('profiles.knockout_every')} text={t('profiles.knockout_hint')} />
      </span>
      <select id="race-knockout-every" bind:value={form.knockoutEvery}>
        <option value="laps">{t('profiles.knockout_every.laps')}</option>
        <option value="time">{t('profiles.knockout_every.time')}</option>
      </select>
    </div>
    {#if form.knockoutEvery === 'laps'}
      <label>
        <span>{t('profiles.knockout_laps')}</span>
        <input
          type="number"
          min="1"
          step="1"
          value={form.knockoutLaps ?? ''}
          oninput={(e) => (form.knockoutLaps = numberOf(e.currentTarget))}
        />
      </label>
      <label>
        <span>{t('profiles.knockout_warn_laps')}</span>
        <input
          type="number"
          min="0"
          step="1"
          value={form.knockoutWarnLaps ?? ''}
          oninput={(e) => (form.knockoutWarnLaps = numberOf(e.currentTarget))}
        />
      </label>
    {:else}
      <label>
        <span>{t('profiles.knockout_min')}</span>
        <input
          type="number"
          min="0"
          step="any"
          value={form.knockoutMin ?? ''}
          oninput={(e) => (form.knockoutMin = numberOf(e.currentTarget))}
        />
      </label>
      <label>
        <span>{t('profiles.knockout_warn_s')}</span>
        <input
          type="number"
          min="0"
          step="1"
          value={form.knockoutWarnS ?? ''}
          oninput={(e) => (form.knockoutWarnS = numberOf(e.currentTarget))}
        />
      </label>
    {/if}
  </div>
{/snippet}

{#snippet pinCell(form: PinForm, label: string, level: MessageKey)}
  <!-- A pin of a lane in one cell: number and level side by side. -->
  {@const use = level === 'profiles.level.on' ? 'output' : 'input'}
  {@const hint = pinHint(seen[form.device]?.pins ?? [], form.number, use)}
  <div class="pin-cell">
    {@render devicePin(form, label, use)}
    <select bind:value={form.level} aria-label={`${label}: ${t(level)}`}>
      <option value="low">{t('profiles.level.low')}</option>
      <option value="high">{t('profiles.level.high')}</option>
    </select>
  </div>
  {#if hint !== null}
    <small class="pin-hint" class:missing={'missing' in hint}>
      {'label' in hint ? hint.label : t('profiles.pin_missing')}
    </small>
  {/if}
{/snippet}

{#snippet devicePin(form: PinForm, label: string, use: 'input' | 'output')}
  <!-- The pin as "device · pin"; with one device the plain pin field. -->
  <DevicePinInput
    {t}
    pin={form}
    onpin={(pin) => {
      form.device = pin.device;
      form.number = pin.number;
    }}
    devices={track.devices}
    {seen}
    {use}
    {label}
  />
{/snippet}

{#snippet pinHead(label: string, level: MessageKey)}
  <th scope="col">
    {label}
    <small>{pinHeading} · {t(level)}</small>
  </th>
{/snippet}

{#snippet notUsed()}
  <td class="not-used">–</td>
{/snippet}

{#snippet laneHead(lane: LaneForm, index: number)}
  <!-- The lane a row is about; stays in view when the table scrolls. -->
  <th scope="row">
    <span class="lane-head">
      <span class="lane-swatch" style:--lane-color={lane.color}></span>
      {t('profiles.lane', { number: index + 1 })}
    </span>
  </th>
{/snippet}

{#snippet lanePin(form: PinForm | undefined, index: number, name: string)}
  <!-- An input of a lane; a dash where the lane does not use it. -->
  {#if form}
    <td class="pin">
      {@render pinCell(
        form,
        `${t('profiles.lane', { number: index + 1 })}, ${name}`,
        'profiles.level.active',
      )}
    </td>
  {:else}
    {@render notUsed()}
  {/if}
{/snippet}

{#snippet laneSettings(rows: ReturnType<typeof laneRows>)}
  <div class="table-frame">
    <table class="lane-table">
      <thead>
        <tr>
          <th scope="col">{t('column.lane')}</th>
          <th scope="col">{t('profiles.lane_name')}</th>
          <th scope="col">{t('profiles.lane_color')}</th>
          <th scope="col">{t('profiles.min_lap_s')}</th>
          <th scope="col">{t('profiles.length_cm')}</th>
          <th scope="col">{t('profiles.refuel')}</th>
          <th scope="col">
            {t('profiles.timing_points_row')}<HelpTip
              {t}
              topic={t('profiles.timing_points_row')}
              text={t('profiles.timing_hint')}
            />
          </th>
          <th scope="col">{t('profiles.speed_trap')}</th>
          {#if rows.trapSensors}<th scope="col">{t('profiles.trap_distance_cm')}</th>{/if}
          {#if rows.trapSector}
            <th scope="col">{t('profiles.trap_sector')}</th>
            <th scope="col">{t('profiles.trap_length_cm')}</th>
          {/if}
          <th scope="col"><span class="visually-hidden">{t('profiles.remove_lane')}</span></th>
        </tr>
      </thead>
      <tbody>
        {#each track.lanes as lane, index (index)}
          {@const label = t('profiles.lane', { number: index + 1 })}
          <tr>
            {@render laneHead(lane, index)}
            <td class="name">
              <input
                bind:value={lane.name}
                aria-label={`${label}: ${t('profiles.lane_name')}`}
                placeholder={t('profiles.lane_name_hint', { number: index + 1 })}
                autocomplete="off"
              />
            </td>
            <td>
              <input
                type="color"
                bind:value={lane.color}
                aria-label={`${label}: ${t('profiles.lane_color')}`}
              />
            </td>
            <td>
              <input
                type="number"
                min="0.001"
                step="any"
                aria-label={`${label}: ${t('profiles.min_lap_s')}`}
                value={lane.minLapS ?? ''}
                oninput={(e) => (lane.minLapS = numberOf(e.currentTarget))}
              />
            </td>
            <td>
              <input
                type="number"
                min="1"
                step="1"
                placeholder={t('profiles.length_cm_hint')}
                aria-label={`${label}: ${t('profiles.length_cm')}`}
                value={lane.lengthCm ?? ''}
                oninput={(e) => (lane.lengthCm = numberOf(e.currentTarget))}
              />
            </td>
            <td class="choice">
              <select bind:value={lane.refuel} aria-label={`${label}: ${t('profiles.refuel')}`}>
                {#each REFUEL_KINDS as kind (kind)}
                  <option value={kind}>{t(`profiles.refuel.${kind}`)}</option>
                {/each}
              </select>
            </td>
            <td>
              <span class="stepper">
                <IconButton
                  icon={Minus}
                  label={t('profiles.remove_timing_point')}
                  disabled={lane.timingPoints.length === 0}
                  onclick={() =>
                    (track = removeTimingPoint(track, index, lane.timingPoints.length - 1))}
                />
                <span class="count">{lane.timingPoints.length}</span>
                <IconButton
                  icon={Plus}
                  label={t('profiles.add_timing_point')}
                  disabled={lane.timingPoints.length >= MAX_TIMING_POINTS}
                  onclick={() => (track = addTimingPoint(track, index))}
                />
              </span>
            </td>
            <td class="choice">
              <select bind:value={lane.trap} aria-label={`${label}: ${t('profiles.speed_trap')}`}>
                {#each SPEED_TRAP_KINDS as kind (kind)}
                  <option value={kind}>{t(`profiles.speed_trap.${kind}`)}</option>
                {/each}
              </select>
            </td>
            {#if rows.trapSensors}
              {#if lane.trap === 'sensors'}
                <td>
                  <input
                    type="number"
                    min="1"
                    step="1"
                    aria-label={`${label}: ${t('profiles.trap_distance_cm')}`}
                    value={lane.trapDistanceCm ?? ''}
                    oninput={(e) => (lane.trapDistanceCm = numberOf(e.currentTarget))}
                  />
                </td>
              {:else}
                {@render notUsed()}
              {/if}
            {/if}
            {#if rows.trapSector}
              {#if lane.trap === 'sector'}
                <td>
                  <input
                    type="number"
                    min="1"
                    max={lane.timingPoints.length + 1}
                    step="1"
                    aria-label={`${label}: ${t('profiles.trap_sector')}`}
                    value={lane.trapSector ?? ''}
                    oninput={(e) => (lane.trapSector = numberOf(e.currentTarget))}
                  />
                </td>
              {:else}
                {@render notUsed()}
              {/if}
              {#if lane.trap === 'sector'}
                <td>
                  <input
                    type="number"
                    min="1"
                    step="1"
                    aria-label={`${label}: ${t('profiles.trap_length_cm')}`}
                    value={lane.trapLengthCm ?? ''}
                    oninput={(e) => (lane.trapLengthCm = numberOf(e.currentTarget))}
                  />
                </td>
              {:else}
                {@render notUsed()}
              {/if}
            {/if}
            <td>
              <div class="row-actions">
                <DeleteButton
                  label={`${label}: ${t('profiles.remove_lane')}`}
                  disabled={track.lanes.length <= 1}
                  onclick={() => (track = removeLane(track, index))}
                />
              </div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/snippet}

{#snippet laneWiring()}
  <div class="table-frame">
    <table class="lane-table">
      <thead>
        <tr>
          <th scope="col">{t('column.lane')}</th>
          {@render pinHead(t('profiles.sensor'), 'profiles.level.active')}
          {@render pinHead(t('profiles.power'), 'profiles.level.on')}
          {@render pinHead(t('profiles.chaos'), 'profiles.level.active')}
          <th scope="col">
            {t('profiles.chaos_kind')}<HelpTip
              {t}
              topic={t('profiles.chaos_kind')}
              text={t('profiles.chaos_kind_hint')}
            />
          </th>
        </tr>
      </thead>
      <tbody>
        {#each track.lanes as lane, index (index)}
          {@const label = t('profiles.lane', { number: index + 1 })}
          <tr>
            {@render laneHead(lane, index)}
            {@render lanePin(lane.sensor, index, t('profiles.sensor'))}
            <td class="pin">
              {@render pinCell(lane.power, `${label}, ${t('profiles.power')}`, 'profiles.level.on')}
            </td>
            {@render lanePin(lane.chaos, index, t('profiles.chaos'))}
            <td class="chaos-kind">
              <select
                value={lane.chaos.switch ? 'switch' : 'button'}
                onchange={(e) => (lane.chaos.switch = e.currentTarget.value === 'switch')}
                aria-label={`${label}, ${t('profiles.chaos')}: ${t('profiles.chaos_kind')}`}
              >
                <option value="button">{t('profiles.chaos_kind.button')}</option>
                <option value="switch">{t('profiles.chaos_kind.switch')}</option>
              </select>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/snippet}

{#snippet laneMoreSensors(rows: ReturnType<typeof laneRows>)}
  <div class="table-frame">
    <table class="lane-table">
      <thead>
        <tr>
          <th scope="col">{t('column.lane')}</th>
          {#if rows.refuelSensor}
            {@render pinHead(t('profiles.refuel_sensor'), 'profiles.level.active')}
          {/if}
          {#if rows.refuelZone}
            {@render pinHead(t('profiles.refuel_entry'), 'profiles.level.active')}
            {@render pinHead(t('profiles.refuel_exit'), 'profiles.level.active')}
          {/if}
          {#each { length: rows.timingPoints }, p (p)}
            {@render pinHead(
              t('profiles.timing_point', { number: p + 1 }),
              'profiles.level.active',
            )}
          {/each}
          {#if rows.trapSensors}
            {@render pinHead(t('profiles.trap_entry'), 'profiles.level.active')}
            {@render pinHead(t('profiles.trap_exit'), 'profiles.level.active')}
          {/if}
        </tr>
      </thead>
      <tbody>
        {#each track.lanes as lane, index (index)}
          {@const zone = lane.refuel === 'zone'}
          {@const trap = lane.trap === 'sensors'}
          <tr>
            {@render laneHead(lane, index)}
            {#if rows.refuelSensor}
              {@render lanePin(
                lane.refuel === 'sensor' ? lane.refuelSensor : undefined,
                index,
                t('profiles.refuel_sensor'),
              )}
            {/if}
            {#if rows.refuelZone}
              {@render lanePin(
                zone ? lane.refuelEntry : undefined,
                index,
                t('profiles.refuel_entry'),
              )}
              {@render lanePin(
                zone ? lane.refuelExit : undefined,
                index,
                t('profiles.refuel_exit'),
              )}
            {/if}
            {#each { length: rows.timingPoints }, p (p)}
              {@render lanePin(
                lane.timingPoints[p],
                index,
                t('profiles.timing_point', { number: p + 1 }),
              )}
            {/each}
            {#if rows.trapSensors}
              {@render lanePin(trap ? lane.trapEntry : undefined, index, t('profiles.trap_entry'))}
              {@render lanePin(trap ? lane.trapExit : undefined, index, t('profiles.trap_exit'))}
            {/if}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/snippet}

{#snippet laneTable()}
  <!-- One row per lane, so that many lanes stay readable: their settings,
       their wiring and, once a lane has any, its further sensors. -->
  {@const rows = laneRows(track.lanes)}
  {@render laneSettings(rows)}
  <div>
    <button
      type="button"
      disabled={track.lanes.length >= MAX_LANES}
      onclick={() => (track = addLane(track))}
    >
      <Plus />{t('profiles.add_lane')}
    </button>
  </div>
  {#if hasWiredDevice(track)}
    <h3 class="subhead">{t('profiles.wiring')}</h3>
    {@render laneWiring()}
    {#if rows.refuelSensor || rows.refuelZone || rows.timingPoints > 0 || rows.trapSensors}
      <h3 class="subhead">{t('profiles.wiring_more')}</h3>
      {@render laneMoreSensors(rows)}
    {/if}
  {/if}
{/snippet}

{#snippet amountCell(
  kind: string,
  value: number | null,
  set: (value: number | null) => void,
  label: string,
)}
  <!-- How much of a time or lap penalty; other kinds have no amount. -->
  {#if kind === 'time' || kind === 'laps'}
    <td>{@render amountInput(kind, value, set, label)}</td>
  {:else}
    {@render notUsed()}
  {/if}
{/snippet}

{#snippet amountInput(
  kind: string,
  value: number | null,
  set: (value: number | null) => void,
  label: string,
)}
  <!-- The amount of a time or lap penalty with its unit; nothing for other
       kinds. -->
  {#if kind === 'time' || kind === 'laps'}
    <span class="amount-cell">
      <input
        type="number"
        min="0"
        step={kind === 'time' ? 'any' : '1'}
        aria-label={`${label}: ${t('profiles.penalty_amount')}`}
        value={value ?? ''}
        oninput={(e) => set(numberOf(e.currentTarget))}
      />
      <span class="muted">
        {kind === 'time' ? t('penalties.unit_seconds') : t('penalties.unit_laps')}
      </span>
    </span>
  {/if}
{/snippet}

{#snippet changeRuleRow(rule: ChangeRuleForm, label: string, min: number, step: string)}
  <tr>
    <th scope="row">{label}</th>
    <td>
      <input
        type="checkbox"
        bind:checked={rule.on}
        aria-label={`${label}: ${t('profiles.rule_on')}`}
      />
    </td>
    {#if rule.on}
      <td>
        <input
          type="number"
          {min}
          {step}
          aria-label={`${label}: ${t('profiles.rule_limit')}`}
          value={rule.limit ?? ''}
          oninput={(e) => (rule.limit = numberOf(e.currentTarget))}
        />
      </td>
      <td>
        <select bind:value={rule.then} aria-label={`${label}: ${t('profiles.change_rule.then')}`}>
          <option value="warn">{t('profiles.change_rule.warn')}</option>
          {#each PENALTY_KINDS as kind (kind)}
            <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
          {/each}
        </select>
      </td>
      {@render amountCell(rule.then, rule.amount, (v) => (rule.amount = v), label)}
    {:else}
      {@render notUsed()}
      {@render notUsed()}
      {@render notUsed()}
    {/if}
  </tr>
{/snippet}

{#snippet pinCells(form: PinForm, label: string, level: MessageKey)}
  <!-- The same fields as `pinCell`, as two cells of a table row. -->
  {@const use = level === 'profiles.level.on' ? 'output' : 'input'}
  {@const hint = pinHint(seen[form.device]?.pins ?? [], form.number, use)}
  <td>
    {@render devicePin(form, label, use)}
    {#if hint !== null}
      <small class="pin-hint" class:missing={'missing' in hint}>
        {'label' in hint ? hint.label : t('profiles.pin_missing')}
      </small>
    {/if}
  </td>
  <td>
    <select bind:value={form.level} aria-label={`${label}: ${t(level)}`}>
      <option value="low">{t('profiles.level.low')}</option>
      <option value="high">{t('profiles.level.high')}</option>
    </select>
  </td>
{/snippet}

<Notice notice={lists.message} overEditor={formOpen && 'wide'} />

{#if pending}
  {@const waiting = pending}
  <ClashList
    items={waiting
      .filter((entry) => entry.plan.clash !== null)
      .map((entry) => ({
        key: entry.plan.id,
        label: entry.plan.name,
        detail: t('profiles.clash_detail', { id: entry.plan.clash ?? '' }),
      }))}
    bind:choices
    {t}
    onconfirm={() => runImport(waiting)}
    oncancel={() => (pending = null)}
  />
{/if}

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Plus />{t(kind === 'tracks' ? 'profiles.new_track' : 'profiles.new_race')}
  </button>
  <FilePicker
    label={t('profiles.import')}
    icon={Upload}
    accept="application/json,.json"
    multiple
    onpick={(files) => void chooseImport(files)}
  />
{/snippet}

{#snippet rowActions(existing: Profile<TrackFile> | Profile<RaceFile>, remove: () => void)}
  <div class="row-actions">
    <IconButton
      icon={Download}
      label={t('profiles.download')}
      onclick={() => void download(existing)}
    />
    <IconButton
      icon={Pencil}
      label={t('profiles.edit')}
      onclick={() => onopen({ kind: 'edit', id: existing.id })}
    />
    <IconButton
      icon={Copy}
      label={t('profiles.copy')}
      onclick={() => onopen({ kind: 'copy', id: existing.id })}
    />
    <DeleteButton label={t('profiles.delete')} onclick={remove} />
  </div>
{/snippet}

{#if !formOpen}
  <section class="list-page">
    <h2>{t(kind === 'tracks' ? 'profiles.tracks' : 'profiles.races')}</h2>
    <p class="muted">{t('profiles.applies_later')}</p>
    {#if kind === 'tracks'}
      <DataTable
        rows={tracks}
        columns={trackColumns}
        key={(row) => row.id}
        {t}
        label={t('profiles.tracks')}
        empty={t('profiles.none')}
        loading={!lists.loaded && lists.error === null}
        toolbar={tools}
        initialSort={{ column: 'name', direction: 'asc' }}
        rowOpen={(existing) => onopen({ kind: 'edit', id: existing.id })}
      >
        {#snippet cell(existing, column)}
          {#if column.id === 'logo'}
            {#if existing.logo}
              <img class="thumb" src={existing.logo} alt="" />
            {/if}
          {:else if column.id === 'lanes_colors'}
            <span class="swatches" aria-hidden="true">
              {#each existing.profile.lanes as lane, index (index)}
                <span class="swatch" style:--lane-color={lane.color}></span>
              {/each}
            </span>
          {:else if column.id === 'name'}
            <strong>{existing.profile.name}</strong>
          {:else if column.id === 'file'}
            <span class="muted">{fileName(existing)}</span>
          {:else if column.id === 'lanes'}
            {existing.profile.lanes.length}
          {:else if column.id === 'devices'}
            {devicesText(existing.profile)}
          {:else}
            {@render rowActions(existing, () => deleteTrack(existing))}
          {/if}
        {/snippet}
      </DataTable>
    {:else}
      <DataTable
        rows={races}
        columns={raceColumns}
        key={(row) => row.id}
        {t}
        label={t('profiles.races')}
        empty={t('profiles.none')}
        loading={!lists.loaded && lists.error === null}
        toolbar={tools}
        initialSort={{ column: 'name', direction: 'asc' }}
        rowOpen={(existing) => onopen({ kind: 'edit', id: existing.id })}
      >
        {#snippet cell(existing, column)}
          {#if column.id === 'name'}
            <strong>{existing.profile.name}</strong>
          {:else if column.id === 'file'}
            <span class="muted">{fileName(existing)}</span>
          {:else if column.id === 'summary'}
            {raceSummary(existing.profile)}
          {:else}
            {@render rowActions(existing, () => deleteRace(existing))}
          {/if}
        {/snippet}
      </DataTable>
    {/if}
  </section>
{:else if kind === 'tracks'}
  <EditorPanel
    {t}
    title={editingTrack === null ? t('profiles.new_track') : t('profiles.edit_track')}
    {form}
    onsave={saveTrack}
    onback={onclose}
    saveDisabled={preparingLogo}
    wide
    novalidate
  >
    <p class="hint">{t('profiles.applies_later')}</p>
    <Tabs
      tabs={trackTabList.map((id) => ({ id, label: t(`profiles.tab.${id}`) }))}
      bind:selected={trackTab}
      label={t('profiles.tabs')}
      id="track"
    >
      <div class="tab-body">
        {#if trackTab === 'general'}
          <label>
            <span>{t('profiles.name')}</span>
            <input bind:value={track.name} autocomplete="off" />
          </label>
          <label>
            <span>{t('profiles.grid')}</span>
            <select bind:value={track.grid}>
              <option value="past_line">{t('profiles.grid.past_line')}</option>
              <option value="before_line">{t('profiles.grid.before_line')}</option>
            </select>
          </label>
          <fieldset>
            <legend>{t('profiles.bounce')}<HelpTip {t} text={t('profiles.bounce_hint')} /></legend>
            <div class="pair">
              <label>
                <span>{t('profiles.bounce_rejections')}</span>
                <input
                  type="number"
                  min="0"
                  max={MAX_BOUNCE}
                  step="1"
                  value={track.bounceRejections ?? ''}
                  oninput={(e) => (track.bounceRejections = numberOf(e.currentTarget))}
                />
              </label>
              <label>
                <span>{t('profiles.bounce_laps')}</span>
                <input
                  type="number"
                  min="1"
                  max={MAX_BOUNCE}
                  step="1"
                  value={track.bounceLaps ?? ''}
                  oninput={(e) => (track.bounceLaps = numberOf(e.currentTarget))}
                />
              </label>
            </div>
          </fieldset>
          <fieldset class="plain">
            <legend>{t('profiles.logo')}<HelpTip {t} text={t('profiles.logo_hint')} /></legend>
            <ImageUpload
              {t}
              image={shownImage(savedTrackLogo, trackLogo)}
              fallback={t('profiles.logo_none')}
              chooseLabel={t('profiles.logo_choose')}
              removeLabel={t('profiles.logo_remove')}
              onbusy={(busy) => (preparingLogo = busy)}
              onerror={(text) => (lists.error = text)}
              onpick={(image) =>
                changeTrackLogo({ kind: 'new', image, url: URL.createObjectURL(image) })}
              onremove={() => changeTrackLogo({ kind: 'remove' })}
            />
          </fieldset>
        {:else if trackTab === 'devices'}
          <DevicesPanel
            {api}
            {t}
            {language}
            bind:track
            known={knownPins}
            status={trackStatus}
            ontest={testDevice}
            {onloginchange}
          />
          <section class="occupancy">
            <h3 class="subhead">
              {t('profiles.occupancy.title')}<HelpTip {t} text={t('profiles.occupancy.hint')} />
            </h3>
            <OccupancyPanel {t} {track} {seen} />
          </section>
        {:else if trackTab === 'lanes'}
          {@render laneTable()}
        {:else if trackTab === 'chaos'}
          {#if track.chaosButtons.length > 0}
            <div class="table-frame whole-fields">
              <table class="pin-table">
                <thead>
                  <tr>
                    <th scope="col">{t('profiles.chaos_button_heading')}</th>
                    <th scope="col">{pinHeading}</th>
                    <th scope="col">{t('profiles.level.active')}</th>
                    <th scope="col">
                      {t('profiles.chaos_kind')}<HelpTip
                        {t}
                        topic={t('profiles.chaos_kind')}
                        text={t('profiles.chaos_kind_hint')}
                      />
                    </th>
                    <th scope="col">
                      <span class="visually-hidden">{t('profiles.remove_chaos_button')}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {#each track.chaosButtons as button, index (index)}
                    {@const label = t('profiles.chaos_button', { number: index + 1 })}
                    <tr>
                      <th scope="row">{label}</th>
                      {@render pinCells(button, label, 'profiles.level.active')}
                      <td>
                        <select
                          value={button.switch ? 'switch' : 'button'}
                          onchange={(e) => (button.switch = e.currentTarget.value === 'switch')}
                          aria-label={`${label}: ${t('profiles.chaos_kind')}`}
                        >
                          <option value="button">{t('profiles.chaos_kind.button')}</option>
                          <option value="switch">{t('profiles.chaos_kind.switch')}</option>
                        </select>
                      </td>
                      <td>
                        <div class="row-actions">
                          <DeleteButton
                            label={t('profiles.remove_chaos_button')}
                            onclick={() => (track = removeChaosButton(track, index))}
                          />
                        </div>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
          <div class="with-help">
            <button type="button" onclick={() => (track = addChaosButton(track))}>
              <Plus />{t('profiles.add_chaos_button')}
            </button>
            <HelpTip
              {t}
              topic={t('profiles.add_chaos_button')}
              text={t('profiles.chaos_buttons_hint')}
            />
          </div>
        {:else}
          <StartLightsList
            {t}
            form={track}
            onchange={(form) => (track = form)}
            {seen}
            problems={shownTrackProblems.filter(isLightProblem)}
          />
        {/if}
      </div>
    </Tabs>
    {#if blocking(listedTrackProblems).length > 0}
      <ul class="error" role="alert">
        {#each blocking(listedTrackProblems) as problem, index (index)}
          <li>{problemText(problem)}</li>
        {/each}
      </ul>
    {/if}
    {#if listedTrackProblems.some((problem) => problem.warning)}
      <ul class="warning">
        {#each listedTrackProblems.filter((problem) => problem.warning) as problem, index (index)}
          <li>{problemText(problem)}</li>
        {/each}
      </ul>
    {/if}
  </EditorPanel>
{:else}
  <EditorPanel
    {t}
    title={editingRace === null ? t('profiles.new_race') : t('profiles.edit_race')}
    {form}
    onsave={saveRace}
    onback={onclose}
    wide
    novalidate
  >
    <p class="hint">{t('profiles.applies_later')}</p>
    <Tabs
      tabs={RACE_TABS.map((id) => ({ id, label: t(`profiles.race_tab.${id}`) }))}
      bind:selected={raceTab}
      label={t('profiles.race_tabs')}
      id="race"
    >
      <div class="tab-body">
        {#snippet simField(
          label: string,
          value: number | null,
          set: (v: number | null) => void,
          min = 0,
          max?: number,
        )}
          <label>
            <span>{label}</span>
            <input
              type="number"
              {min}
              {max}
              step="any"
              value={value ?? ''}
              oninput={(e) => set(numberOf(e.currentTarget))}
            />
          </label>
        {/snippet}
        {#snippet remindersField(
          id: string,
          label: string,
          hint: string,
          value: string,
          set: (text: string) => void,
          problem: MessageKey,
        )}
          <!-- Levels typed as `50, 25, 10`; tidied when left, marked while
               they are no list. -->
          {@const shown =
            remindersFromText(value) === null && (raceTried || typingReminders !== id)}
          <input
            {id}
            class="reminders"
            autocomplete="off"
            aria-label={label}
            placeholder={t('profiles.reminders_none')}
            aria-invalid={shown || undefined}
            aria-describedby={shown ? `${id}-problem` : undefined}
            {value}
            oninput={(e) => {
              typingReminders = id;
              set(e.currentTarget.value);
            }}
            onblur={(e) => {
              typingReminders = null;
              set(tidyReminders(e.currentTarget.value));
            }}
          />
          <HelpTip {t} topic={label} text={hint} />
          {#if shown}
            <small id="{id}-problem" class="error" role="alert">{t(problem)}</small>
          {/if}
        {/snippet}
        {#snippet shortNumber(
          label: string,
          value: number | null,
          set: (v: number | null) => void,
          min = 0,
          max?: number,
          step = 'any',
        )}
          <input
            type="number"
            {min}
            {max}
            {step}
            aria-label={label}
            value={value ?? ''}
            oninput={(e) => set(numberOf(e.currentTarget))}
          />
        {/snippet}
        {#snippet supplyColumn(column: 'fuel' | 'tires', rows: FuelTireRow[])}
          <!-- A column of the fuel and tires table: on wide screens its cells
               sit in the grid beside the other column's (the fuel column's
               labels name the rows), on narrow ones it is a block of its own
               with its labels. -->
          {@const on = column === 'fuel' ? race.fuel : race.tires}
          {@const gridColumn = column === 'fuel' ? 2 : 3}
          <div class="supply-col {column}">
            <label class="check supply-head" style:grid-column={gridColumn}>
              {#if column === 'fuel'}
                <input
                  type="checkbox"
                  bind:checked={race.fuel}
                  aria-label={t('profiles.fuel_on')}
                />
              {:else}
                <input
                  type="checkbox"
                  bind:checked={race.tires}
                  aria-label={t('profiles.tires_on')}
                />
              {/if}
              <span>{t(column === 'fuel' ? 'profiles.fuel' : 'profiles.tires')}</span>
            </label>
            {#each rows as row, index (row)}
              {@const empty = !on && index > 0}
              {@const last = index === rows.length - 1}
              <span
                class="supply-label"
                class:empty
                class:off={!on}
                class:last
                style:grid-row={index + 2}
              >
                {t(`profiles.supply.${row}`)}
              </span>
              <div
                class="supply-cell"
                class:empty
                class:last
                style:grid-row={index + 2}
                style:grid-column={gridColumn}
              >
                {#if on}
                  {@render supplyCell(column, row)}
                {:else if index === 0}
                  <span class="muted">
                    {t(column === 'fuel' ? 'profiles.fuel_off' : 'profiles.tires_off')}
                  </span>
                {/if}
              </div>
            {/each}
          </div>
        {/snippet}
        {#snippet supplyCell(column: 'fuel' | 'tires', row: FuelTireRow)}
          {#if column === 'fuel'}
            {#if row === 'consumption'}
              {@render shortNumber(
                t('profiles.fuel_consumption'),
                race.fuelConsumption,
                (v) => (race.fuelConsumption = v),
                0,
                100,
              )}
            {:else if row === 'reminders'}
              {@render remindersField(
                'fuel-reminders',
                t('profiles.fuel_reminders'),
                t('profiles.fuel_reminders_hint'),
                race.fuelReminders,
                (text) => (race.fuelReminders = text),
                'profiles.problem.fuel_reminders',
              )}
            {:else if row === 'level'}
              <span>{t('profiles.supply.low_from')}</span>
              {@render shortNumber(
                t('profiles.fuel_low'),
                race.fuelLow,
                (v) => (race.fuelLow = v),
                0,
                100,
              )}
              <span class="muted">%</span>
            {:else if row === 'pit'}
              <select bind:value={race.fuelRefuel} aria-label={t('profiles.fuel_refuel')}>
                <option value="rate">{t('profiles.fuel_refuel.rate')}</option>
                <option value="amount">{t('profiles.fuel_refuel.amount')}</option>
                <option value="full">{t('profiles.fuel_refuel.full')}</option>
              </select>
              <HelpTip
                {t}
                topic={t('profiles.fuel_refuel')}
                text={t('profiles.fuel_refuel_hint')}
              />
              {#if race.fuelRefuel === 'rate'}
                <span class="group">
                  {@render shortNumber(
                    t('profiles.fuel_rate'),
                    race.fuelRate,
                    (v) => (race.fuelRate = v),
                  )}
                  <span class="muted">%/s</span>
                </span>
              {:else if race.fuelRefuel === 'amount'}
                <span class="group">
                  {@render shortNumber(
                    t('profiles.fuel_amount'),
                    race.fuelAmount,
                    (v) => (race.fuelAmount = v),
                    0,
                    100,
                  )}
                  <span class="muted">%</span>
                </span>
              {/if}
              <span class="group">
                <span>{t('profiles.supply.after')}</span>
                {@render shortNumber(
                  t('profiles.fuel_delay'),
                  race.fuelDelayS,
                  (v) => (race.fuelDelayS = v),
                  0,
                  undefined,
                  '0.1',
                )}
                <span class="muted">{t('penalties.unit_seconds')}</span>
              </span>
            {:else if row === 'consequence'}
              <select bind:value={race.fuelEmpty} aria-label={t('profiles.fuel_empty')}>
                <option value="laps_do_not_count">
                  {t('profiles.fuel_empty.laps_do_not_count')}
                </option>
                <option value="penalty">{t('profiles.fuel_empty.penalty')}</option>
              </select>
              {#if race.fuelEmpty === 'penalty'}
                <span class="group">
                  {@render shortNumber(
                    t('profiles.fuel_penalty'),
                    race.fuelPenaltyS,
                    (v) => (race.fuelPenaltyS = v),
                  )}
                  <span class="muted">{t('penalties.unit_seconds')}</span>
                </span>
              {/if}
            {:else if row === 'carried'}
              <label class="check">
                <input
                  type="checkbox"
                  bind:checked={race.fuelCarried}
                  aria-label={t('profiles.fuel_carried')}
                />
                <span>{t('profiles.supply.carried_fuel')}</span>
              </label>
              <HelpTip
                {t}
                topic={t('profiles.fuel_carried')}
                text={t('profiles.fuel_carried_hint')}
              />
            {:else if row === 'style'}
              <label class="check">
                <input
                  type="checkbox"
                  bind:checked={race.styleFuel}
                  aria-label={t('profiles.style_fuel')}
                />
                <span>{t('profiles.supply.style_fast')}</span>
              </label>
            {/if}
          {:else if row === 'consumption'}
            {@render shortNumber(
              t('profiles.tire_wear'),
              race.tireWear,
              (v) => (race.tireWear = v),
              0,
              100,
            )}
          {:else if row === 'reminders'}
            {@render remindersField(
              'tire-reminders',
              t('profiles.tire_reminders'),
              t('profiles.tire_reminders_hint'),
              race.tireReminders,
              (text) => (race.tireReminders = text),
              'profiles.problem.tire_reminders',
            )}
          {:else if row === 'level'}
            <span>{t('profiles.supply.worn_below')}</span>
            {@render shortNumber(
              t('profiles.tire_worn_level'),
              race.tireWornLevel,
              (v) => (race.tireWornLevel = v),
              0,
              100,
            )}
            <span class="muted">%</span>
          {:else if row === 'pit'}
            <span>{t('profiles.supply.change_takes')}</span>
            {@render shortNumber(
              t('profiles.tire_change'),
              race.tireChangeS,
              (v) => (race.tireChangeS = v),
            )}
            <span class="muted">{t('penalties.unit_seconds')}</span>
          {:else if row === 'consequence'}
            <select bind:value={race.tireWorn} aria-label={t('profiles.tire_worn')}>
              <option value="rising_penalty">{t('profiles.tire_worn.rising_penalty')}</option>
              <option value="laps_do_not_count">
                {t('profiles.tire_worn.laps_do_not_count')}
              </option>
              <option value="penalty">{t('profiles.tire_worn.penalty')}</option>
            </select>
            {#if race.tireWorn === 'penalty'}
              <span class="group">
                {@render shortNumber(
                  t('profiles.tire_penalty'),
                  race.tirePenaltyS,
                  (v) => (race.tirePenaltyS = v),
                )}
                <span class="muted">{t('penalties.unit_seconds')}</span>
              </span>
            {:else if race.tireWorn === 'rising_penalty'}
              <span class="group">
                {@render shortNumber(
                  t('profiles.tire_rising_at_level'),
                  race.tireRisingAtLevelS,
                  (v) => (race.tireRisingAtLevelS = v),
                )}
                <span class="muted">{t('penalties.unit_seconds')}</span>
              </span>
              <span class="group">
                <span>{t('profiles.supply.up_to')}</span>
                {@render shortNumber(
                  t('profiles.tire_rising_at_zero'),
                  race.tireRisingAtZeroS,
                  (v) => (race.tireRisingAtZeroS = v),
                )}
                <span class="muted">{t('profiles.supply.at_zero')}</span>
              </span>
            {/if}
          {:else if row === 'carried'}
            <label class="check">
              <input
                type="checkbox"
                bind:checked={race.tireCarried}
                aria-label={t('profiles.tire_carried')}
              />
              <span>{t('profiles.tires')}</span>
            </label>
            <HelpTip
              {t}
              topic={t('profiles.tire_carried')}
              text={t('profiles.tire_carried_hint')}
            />
          {:else if row === 'style'}
            <label class="check">
              <input
                type="checkbox"
                bind:checked={race.styleTires}
                aria-label={t('profiles.style_tires')}
              />
              <span>{t('profiles.supply.style_fast')}</span>
            </label>
          {/if}
        {/snippet}
        {#if raceTab === 'general'}
          <label>
            <span>{t('profiles.name')}</span>
            <input bind:value={race.name} autocomplete="off" />
          </label>
          <div class="combo-labelled">
            <label for="race-scale">{t('profiles.scale')}</label>
            <ScaleInput
              {t}
              id="race-scale"
              bind:value={race.scale}
              placeholder={t('profiles.scale_hint')}
              loadCars={() => api.cars()}
              checked={raceTried}
            />
          </div>
          <div class="with-help">
            <label class="check">
              <input type="checkbox" bind:checked={race.bounceNotice} />
              <span>{t('profiles.bounce_notice')}</span>
            </label>
            <HelpTip
              {t}
              topic={t('profiles.bounce_notice')}
              text={t('profiles.bounce_notice_hint')}
            />
          </div>
        {:else if raceTab === 'race'}
          <fieldset>
            <legend>{t('kind.race')}</legend>
            <div class="pair">
              <label>
                <span>{t('profiles.mode')}</span>
                <select
                  bind:value={() => raceFormat(race), (format) => chooseRaceFormat(race, format)}
                >
                  <option value="laps">{t('profiles.mode.laps')}</option>
                  <option value="time">{t('profiles.mode.time')}</option>
                  {#if race.meeting === 'none'}
                    <option value="knockout">{t('profiles.mode.knockout')}</option>
                  {/if}
                </select>
              </label>
              {#if knockoutRace(race)}
                <!-- No length: it ends when one driver is left. -->
              {:else if race.mode === 'laps'}
                <label>
                  <span>{t('profiles.laps')}</span>
                  <input
                    type="number"
                    min="1"
                    step="1"
                    value={race.laps ?? ''}
                    oninput={(e) => (race.laps = numberOf(e.currentTarget))}
                  />
                </label>
              {:else}
                <label>
                  <span>{t('profiles.duration_min')}</span>
                  <input
                    type="number"
                    min="0"
                    step="any"
                    value={race.durationMin ?? ''}
                    oninput={(e) => (race.durationMin = numberOf(e.currentTarget))}
                  />
                </label>
              {/if}
            </div>
            {#if knocksOut(race)}
              <!-- A knock-out race places by going out; a knock-out final's
                   fields are with the heats. -->
              {#if knockoutRace(race)}{@render knockoutFields(race)}{/if}
            {:else if race.meeting !== 'bracket'}
              <div class="labelled">
                <span class="with-help">
                  <label for="race-ranking">{t('profiles.ranking')}</label>
                  {#if race.ranking === 'consistency'}<HelpTip
                      {t}
                      topic={t('profiles.ranking')}
                      text={t('profiles.ranking.consistency_hint')}
                    />{/if}
                </span>
                <select id="race-ranking" bind:value={race.ranking}>
                  <option value="distance">{t('profiles.ranking.distance')}</option>
                  <option value="consistency">{t('profiles.ranking.consistency')}</option>
                </select>
              </div>
            {/if}
            {#if !knockoutRace(race)}
              <label>
                <span>{t('profiles.finish')}</span>
                <select bind:value={race.finish}>
                  <option value="each_driver">{t('profiles.finish.each_driver')}</option>
                  <option value="after_leader">{t('profiles.finish.after_leader')}</option>
                </select>
              </label>
            {/if}
            {#if pursuitAllowed(race)}
              <!-- Only a lap race of one run by distance; under another
                   format the choice is kept but not written. -->
              <div class="with-help">
                <label class="check">
                  <input type="checkbox" bind:checked={race.pursuit} />
                  <span>{t('profiles.pursuit')}</span>
                </label>
                <HelpTip {t} topic={t('profiles.pursuit')} text={t('profiles.pursuit.hint')} />
              </div>
              {#if race.pursuit}
                <div class="pair">
                  <label>
                    <span>{t('profiles.pursuit.order')}</span>
                    <select bind:value={race.pursuitOrder}>
                      <option value="pursuit">{t('profiles.pursuit.order.pursuit')}</option>
                      <option value="handicap">{t('profiles.pursuit.order.handicap')}</option>
                    </select>
                  </label>
                  <label>
                    <span>{t('profiles.pursuit.max_gap')}</span>
                    <input
                      type="number"
                      min="0"
                      max={PURSUIT_MAX_GAP_S}
                      step="any"
                      value={race.pursuitMaxGapS ?? ''}
                      oninput={(e) => (race.pursuitMaxGapS = numberOf(e.currentTarget))}
                    />
                  </label>
                </div>
              {/if}
            {/if}
            <div class="with-help">
              <label class="check">
                <input type="checkbox" bind:checked={race.laneOffOn} />
                <span>{t('profiles.lane_off')}</span>
              </label>
              <HelpTip {t} topic={t('profiles.lane_off')} text={t('profiles.lane_off_hint')} />
            </div>
            {#if race.laneOffOn}
              <label>
                <span>{t('profiles.lane_off_delay')}</span>
                <input
                  type="number"
                  min="0"
                  max={LANE_OFF_DELAY_MAX_S}
                  step="0.1"
                  value={race.laneOffDelayS ?? ''}
                  oninput={(e) => (race.laneOffDelayS = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </fieldset>
          <fieldset>
            <legend>{t('profiles.pause')}</legend>
            <div class="pair">
              <label>
                <span>{t('profiles.running_lap')}</span>
                <select bind:value={race.runningLap}>
                  <option value="continue">{t('profiles.running_lap.continue')}</option>
                  <option value="restart">{t('profiles.running_lap.restart')}</option>
                </select>
              </label>
              <label>
                <span>{t('profiles.race_clock')}</span>
                <select bind:value={() => race.raceClock, (clock) => chooseRaceClock(race, clock)}>
                  <option value="runs">{t('profiles.race_clock.runs')}</option>
                  <option value="stops">{t('profiles.race_clock.stops')}</option>
                </select>
              </label>
            </div>
            {#if pausesCostLaps(race)}
              <p class="hint">{t('profiles.race_clock_heats_hint')}</p>
            {/if}
          </fieldset>
        {:else if raceTab === 'practice'}
          <fieldset>
            <legend>{t('kind.practice')}</legend>
            <label>
              <span>{t('profiles.practice_ranking')}</span>
              <select bind:value={race.practiceRanking}>
                <option value="best_lap">{t('profiles.ranking.best_lap')}</option>
                <option value="laps">{t('profiles.ranking.laps')}</option>
              </select>
            </label>
            <label class="check">
              <input type="checkbox" bind:checked={race.practiceLimited} />
              <span>{t('profiles.practice_limited')}</span>
            </label>
            {#if race.practiceLimited}
              <label>
                <span>{t('profiles.practice_limit_min')}</span>
                <input
                  type="number"
                  min="0"
                  step="any"
                  value={race.practiceLimitMin ?? ''}
                  oninput={(e) => (race.practiceLimitMin = numberOf(e.currentTarget))}
                />
              </label>
            {/if}
          </fieldset>
          <fieldset>
            <legend>{t('kind.qualifying')}</legend>
            <div class="pair">
              <label>
                <span>{t('profiles.qualifying_length')}</span>
                <select bind:value={race.qualifyingMode}>
                  <option value="time">{t('profiles.duration_min')}</option>
                  <option value="laps">{t('profiles.laps')}</option>
                </select>
              </label>
              {#if race.qualifyingMode === 'laps'}
                <label>
                  <span>{t('profiles.laps')}</span>
                  <input
                    type="number"
                    min="1"
                    step="1"
                    value={race.qualifyingLaps ?? ''}
                    oninput={(e) => (race.qualifyingLaps = numberOf(e.currentTarget))}
                  />
                </label>
              {:else}
                <label>
                  <span>{t('profiles.duration_min')}</span>
                  <input
                    type="number"
                    min="0"
                    step="any"
                    value={race.qualifyingDurationMin ?? ''}
                    oninput={(e) => (race.qualifyingDurationMin = numberOf(e.currentTarget))}
                  />
                </label>
              {/if}
            </div>
            <div class="pair">
              <label>
                <span>{t('profiles.qualifying_format')}</span>
                <select bind:value={race.qualifyingFormat}>
                  <option value="simultaneous">{t('profiles.format.simultaneous')}</option>
                  <option value="one_at_a_time">{t('profiles.format.one_at_a_time')}</option>
                </select>
              </label>
              {#if race.qualifyingFormat === 'one_at_a_time'}
                <label>
                  <span>{t('profiles.qualifying_lane')}</span>
                  <input
                    type="number"
                    min="1"
                    max={MAX_LANES}
                    step="1"
                    value={race.qualifyingLane ?? ''}
                    oninput={(e) => (race.qualifyingLane = numberOf(e.currentTarget))}
                  />
                </label>
              {/if}
            </div>
          </fieldset>
        {:else if raceTab === 'meeting'}
          <fieldset>
            <legend>{t('profiles.meeting')}</legend>
            <div class="labelled">
              <span class="with-help">
                <label for="race-meeting">{t('profiles.meeting_format')}</label>
                {#if race.meeting === 'bracket'}<HelpTip
                    {t}
                    topic={t('profiles.meeting_format')}
                    text={t('profiles.meeting_bracket_hint')}
                  />{/if}
              </span>
              <select
                id="race-meeting"
                bind:value={() => race.meeting, (meeting) => chooseMeeting(race, meeting)}
              >
                <option value="none">{t('profiles.meeting.none')}</option>
                <option value="rotation">{t('profiles.meeting.rotation')}</option>
                <option value="heats_and_final">{t('profiles.meeting.heats_and_final')}</option>
                <option value="bracket">{t('profiles.meeting.bracket')}</option>
              </select>
            </div>
            {#if race.meeting === 'rotation'}
              <div class="labelled">
                <span class="with-help">
                  <label for="race-meeting-rotation">{t('profiles.meeting_rotation')}</label>
                  <HelpTip
                    {t}
                    topic={t('profiles.meeting_rotation')}
                    text={t('profiles.meeting_rotation_hint')}
                  />
                </span>
                <select id="race-meeting-rotation" bind:value={race.meetingRotation}>
                  <option value="sequential">{t('profiles.rotation.sequential')}</option>
                  <option value="alternating">{t('profiles.rotation.alternating')}</option>
                </select>
              </div>
            {:else if race.meeting === 'heats_and_final'}
              <div class="pair">
                <label>
                  <span>{t('profiles.meeting_seeding')}</span>
                  <select bind:value={race.meetingSeeding}>
                    <option value="consecutive">{t('profiles.seeding.consecutive')}</option>
                    <option value="spread">{t('profiles.seeding.spread')}</option>
                  </select>
                </label>
                <label>
                  <span>{t('profiles.meeting_heat_rotation')}</span>
                  <select bind:value={race.meetingHeatRotation}>
                    <option value="none">{t('profiles.rotation.none')}</option>
                    <option value="sequential">{t('profiles.rotation.sequential')}</option>
                    <option value="alternating">{t('profiles.rotation.alternating')}</option>
                  </select>
                </label>
              </div>
              <label class="check">
                <input type="checkbox" bind:checked={race.meetingFinalistsLimited} />
                <span>{t('profiles.meeting_finalists_limited')}</span>
              </label>
              <div class="pair">
                {#if race.meetingFinalistsLimited}
                  <label>
                    <span>{t('profiles.meeting_finalists')}</span>
                    <input
                      type="number"
                      min="1"
                      max={MAX_LANES}
                      step="1"
                      value={race.meetingFinalists ?? ''}
                      oninput={(e) => (race.meetingFinalists = numberOf(e.currentTarget))}
                    />
                  </label>
                {/if}
                <label>
                  <span>{t('profiles.meeting_final_rotation')}</span>
                  <select bind:value={race.meetingFinalRotation}>
                    <option value="none">{t('profiles.final_rotation.none')}</option>
                    <option value="sequential">{t('profiles.rotation.sequential')}</option>
                    <option value="alternating">{t('profiles.rotation.alternating')}</option>
                  </select>
                </label>
              </div>
              <div class="with-help">
                <label class="check">
                  <input type="checkbox" bind:checked={race.knockout} />
                  <span>{t('profiles.knockout_final')}</span>
                </label>
                <HelpTip
                  {t}
                  topic={t('profiles.knockout_final')}
                  text={t('profiles.knockout_final_hint')}
                />
              </div>
              {#if race.knockout}
                {@render knockoutFields(race)}
              {/if}
            {/if}
          </fieldset>
        {:else if raceTab === 'fuel'}
          {@const rows = fuelTireRows(race)}
          <fieldset>
            <legend>
              {t('profiles.fuel_tires')}<HelpTip {t} text={t('profiles.fuel_tires_hint')} />
            </legend>
            <div class="table-frame supply">
              <div class="supply-grid">
                <span class="supply-corner" aria-hidden="true"></span>
                {@render supplyColumn('fuel', rows)}
                {@render supplyColumn('tires', rows)}
              </div>
            </div>
            {#if styleShown(race)}
              <fieldset class="inset">
                <legend>
                  {t('profiles.style')}<HelpTip {t} text={t('profiles.style_hint')} />
                </legend>
                <div class="pair">
                  <label>
                    <span>{t('profiles.style_reference')}</span>
                    <select bind:value={race.styleReference}>
                      <option value="own_best">{t('profiles.style_reference.own_best')}</option>
                      <option value="fastest_of_all">
                        {t('profiles.style_reference.fastest_of_all')}
                      </option>
                    </select>
                  </label>
                  {@render simField(
                    t('profiles.style_fast_factor'),
                    race.styleFastFactor,
                    (v) => (race.styleFastFactor = v),
                    0,
                    MAX_STYLE_FACTOR,
                  )}
                </div>
                <div class="pair">
                  {@render simField(
                    t('profiles.style_slow_percent'),
                    race.styleSlowPercent,
                    (v) => (race.styleSlowPercent = v),
                    0,
                    100,
                  )}
                  {@render simField(
                    t('profiles.style_slow_factor'),
                    race.styleSlowFactor,
                    (v) => (race.styleSlowFactor = v),
                    0,
                    MAX_STYLE_FACTOR,
                  )}
                </div>
              </fieldset>
            {/if}
          </fieldset>
          <fieldset>
            <legend>
              {t('profiles.pit_stops')}<HelpTip {t} text={t('profiles.pit_stops_hint')} />
            </legend>
            <div class="pit-line">
              <span>{t('profiles.pit_counts_from')}</span>
              {@render shortNumber(
                t('profiles.pit_min_stand'),
                race.pitMinStandS,
                (v) => (race.pitMinStandS = v),
                0.001,
              )}
              <span class="muted">{t('penalties.unit_seconds')}</span>
            </div>
            <div class="pit-line">
              <label class="check">
                <input type="checkbox" bind:checked={race.pitMaxOn} />
                <span>{t('profiles.pit_max_on')}</span>
              </label>
              {#if race.pitMaxOn}
                <span class="group">
                  {@render shortNumber(
                    t('profiles.pit_max'),
                    race.pitMax,
                    (v) => (race.pitMax = v),
                    1,
                    undefined,
                    '1',
                  )}
                  <span>{t('profiles.pit_stops_then')}</span>
                </span>
                <select bind:value={race.pitMaxThen} aria-label={t('profiles.pit_max_then')}>
                  <option value="no_refuel">{t('profiles.pit_no_refuel')}</option>
                  {#each PENALTY_KINDS as kind (kind)}
                    <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                  {/each}
                </select>
                {@render amountInput(
                  race.pitMaxThen,
                  race.pitMaxAmount,
                  (v) => (race.pitMaxAmount = v),
                  t('profiles.pit_max_on'),
                )}
              {/if}
            </div>
            <div class="pit-line">
              <label class="check">
                <input type="checkbox" bind:checked={race.pitMinOn} />
                <span>{t('profiles.pit_min_on')}</span>
              </label>
              {#if race.pitMinOn}
                <span class="group">
                  <span>{t('profiles.pit_at_least')}</span>
                  {@render shortNumber(
                    t('profiles.pit_min'),
                    race.pitMin,
                    (v) => (race.pitMin = v),
                    1,
                    undefined,
                    '1',
                  )}
                </span>
                <span>{t('profiles.pit_min_penalty')}</span>
                <select bind:value={race.pitMinPenalty} aria-label={t('profiles.pit_min_penalty')}>
                  {#each PENALTY_KINDS as kind (kind)}
                    <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                  {/each}
                </select>
                {@render amountInput(
                  race.pitMinPenalty,
                  race.pitMinAmount,
                  (v) => (race.pitMinAmount = v),
                  t('profiles.pit_min_on'),
                )}
              {/if}
            </div>
          </fieldset>
        {:else if raceTab === 'rain'}
          <fieldset>
            <legend>{t('profiles.rain')}<HelpTip {t} text={t('profiles.rain_hint')} /></legend>
            <label class="check">
              <input type="checkbox" bind:checked={race.rain} />
              <span>{t('profiles.rain_on')}</span>
            </label>
            {#if race.rain}
              <div class="pair">
                {@render simField(
                  t('profiles.rain_warning'),
                  race.rainWarningS,
                  (v) => (race.rainWarningS = v),
                )}
              </div>
              <label class="check">
                <input type="checkbox" bind:checked={race.rainRandom} />
                <span>{t('profiles.rain_random')}</span>
              </label>
              {#if race.rainRandom}
                <div class="pair">
                  {@render simField(
                    t('profiles.rain_every'),
                    race.rainEveryMin,
                    (v) => (race.rainEveryMin = v),
                  )}
                  {@render simField(
                    t('profiles.rain_chance'),
                    race.rainChance,
                    (v) => (race.rainChance = v),
                    0,
                    100,
                  )}
                </div>
                <div class="pair">
                  {@render simField(
                    t('profiles.rain_shortest'),
                    race.rainShortestMin,
                    (v) => (race.rainShortestMin = v),
                  )}
                  {@render simField(
                    t('profiles.rain_longest'),
                    race.rainLongestMin,
                    (v) => (race.rainLongestMin = v),
                  )}
                </div>
              {/if}
            {/if}
            {#if rainTiresShown(race)}
              <h4>
                {t('profiles.rain_tires')}<HelpTip {t} text={t('profiles.rain_tires_hint')} />
              </h4>
              <div class="pair">
                {@render simField(
                  t('profiles.tire_wrong_type'),
                  race.tireWrongTypeS,
                  (v) => (race.tireWrongTypeS = v),
                )}
                {@render simField(
                  t('profiles.tire_rain_dry_factor'),
                  race.tireRainDryFactor,
                  (v) => (race.tireRainDryFactor = v),
                  1,
                  10,
                )}
              </div>
            {:else if race.rain && !race.tires}
              <p class="hint">{t('profiles.rain_tires_off')}</p>
            {/if}
          </fieldset>
        {:else if raceTab === 'lights'}
          <fieldset>
            <legend>{t('profiles.lights')}<HelpTip {t} text={t('profiles.lights_hint')} /></legend>
            <label class="check">
              <input type="checkbox" bind:checked={race.startLights} />
              <span>{t('profiles.lights_on')}</span>
            </label>
            {#if race.startLights}
              {#snippet lightHint(mode: StartModeChoice)}
                {@const hint = modeHint(mode, devices, t)}
                {#if hint}<p class="hint">{hint}</p>{/if}
              {/snippet}
              <label>
                <span>{t('profiles.lights_race')}</span>
                <select bind:value={race.lightsRace}>
                  {#each startModeChoices('race') as mode (mode)}
                    <option value={mode}>{t(`profiles.start_mode.${mode}`)}</option>
                  {/each}
                </select>
              </label>
              {@render lightHint(race.lightsRace)}
              <label>
                <span>{t('profiles.lights_qualifying')}</span>
                <select bind:value={race.lightsQualifying}>
                  {#each startModeChoices('qualifying') as mode (mode)}
                    <option value={mode}>{t(`profiles.start_mode.${mode}`)}</option>
                  {/each}
                </select>
              </label>
              {@render lightHint(race.lightsQualifying)}
              <label>
                <span>{t('profiles.lights_resume')}</span>
                <select bind:value={race.lightsResume}>
                  {#each startModeChoices('resume') as mode (mode)}
                    <option value={mode}>{t(`profiles.start_mode.${mode}`)}</option>
                  {/each}
                </select>
              </label>
              {@render lightHint(race.lightsResume)}
              <div class="with-help">
                <label class="check">
                  <input type="checkbox" bind:checked={race.lightsPower} />
                  <span>{t('profiles.lights_power')}</span>
                </label>
                <HelpTip
                  {t}
                  topic={t('profiles.lights_power')}
                  text={t('profiles.lights_power_hint')}
                />
              </div>
              <label>
                <span>{t('profiles.lights_false_start')}</span>
                <select bind:value={race.lightsFalseStart}>
                  <option value="abort">{t('profiles.lights_false_start.abort')}</option>
                  <option value="report">{t('profiles.lights_false_start.report')}</option>
                </select>
              </label>
              {#if race.lightsResume !== 'none'}
                <div class="labelled">
                  <span class="with-help">
                    <label for="race-lights-roll-out">{t('profiles.lights_roll_out')}</label>
                    <HelpTip
                      {t}
                      topic={t('profiles.lights_roll_out')}
                      text={t('profiles.lights_roll_out_hint')}
                    />
                  </span>
                  <input
                    id="race-lights-roll-out"
                    type="number"
                    min="0"
                    step="0.1"
                    value={race.lightsRollOutS ?? ''}
                    oninput={(e) => (race.lightsRollOutS = numberOf(e.currentTarget))}
                  />
                </div>
              {/if}
            {/if}
          </fieldset>
        {:else if raceTab === 'penalties'}
          <fieldset>
            <legend>
              {t('penalties.title')}<HelpTip {t} text={t('profiles.penalties_hint')} />
            </legend>
            <div class="pair">
              <label>
                <span>{t('profiles.penalty_stand')}</span>
                <input
                  type="number"
                  min="0"
                  step="0.1"
                  value={race.penaltyStandS ?? ''}
                  oninput={(e) => (race.penaltyStandS = numberOf(e.currentTarget))}
                />
              </label>
              <label>
                <span>{t('profiles.penalty_within')}</span>
                <input
                  type="number"
                  min="0"
                  step="1"
                  value={race.penaltyWithinLaps ?? ''}
                  oninput={(e) => (race.penaltyWithinLaps = numberOf(e.currentTarget))}
                />
              </label>
              <label>
                <span>{t('profiles.penalty_replacement')}</span>
                <input
                  type="number"
                  min="0"
                  step="0.1"
                  value={race.penaltyReplacementS ?? ''}
                  oninput={(e) => (race.penaltyReplacementS = numberOf(e.currentTarget))}
                />
              </label>
            </div>

            <h4>{t('penalties.catalog')}</h4>
            {#if race.penaltyCatalog.length > 0}
              <div class="table-frame whole-fields">
                <table class="rule-table">
                  <thead>
                    <tr>
                      <th scope="col">{t('profiles.penalty_name')}</th>
                      <th scope="col">{t('penalties.kind')}</th>
                      <th scope="col">{t('profiles.penalty_amount')}</th>
                      <th scope="col">
                        <span class="visually-hidden">{t('profiles.penalty_remove')}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each race.penaltyCatalog as named, index (index)}
                      {@const label = named.name || `${t('penalties.catalog')} ${index + 1}`}
                      <tr>
                        <td>
                          <input
                            type="text"
                            maxlength="60"
                            aria-label={`${t('penalties.catalog')} ${index + 1}: ${t('profiles.penalty_name')}`}
                            bind:value={named.name}
                          />
                        </td>
                        <td>
                          <select
                            bind:value={named.kind}
                            aria-label={`${label}: ${t('penalties.kind')}`}
                          >
                            {#each PENALTY_KINDS as kind (kind)}
                              <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                            {/each}
                          </select>
                        </td>
                        {@render amountCell(
                          named.kind,
                          named.amount,
                          (v) => (named.amount = v),
                          label,
                        )}
                        <td>
                          <div class="row-actions">
                            <DeleteButton
                              label={t('profiles.penalty_remove')}
                              onclick={() =>
                                (race.penaltyCatalog = race.penaltyCatalog.filter(
                                  (_, i) => i !== index,
                                ))}
                            />
                          </div>
                        </td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
            <div>
              <button
                type="button"
                onclick={() =>
                  (race.penaltyCatalog = [
                    ...race.penaltyCatalog,
                    { name: '', kind: 'time', amount: 5 },
                  ])}
              >
                <Plus />{t('profiles.penalty_add')}
              </button>
            </div>

            <h4>
              {t('profiles.penalty_automatic')}<HelpTip
                {t}
                text={t('profiles.penalty_automatic_hint')}
              />
            </h4>
            <div class="table-frame fit whole-fields">
              <table class="rule-table">
                <thead>
                  <tr>
                    <th scope="col">{t('profiles.penalty_occasion')}</th>
                    <th scope="col">{t('penalties.kind')}</th>
                    <th scope="col">{t('profiles.penalty_amount')}</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <th scope="row">{t('profiles.penalty_false_start')}</th>
                    <td>
                      <select
                        bind:value={race.penaltyFalseStart}
                        aria-label={`${t('profiles.penalty_false_start')}: ${t('penalties.kind')}`}
                      >
                        <option value="none">{t('profiles.penalty_none')}</option>
                        {#each PENALTY_KINDS as kind (kind)}
                          <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                        {/each}
                      </select>
                    </td>
                    {@render amountCell(
                      race.penaltyFalseStart,
                      race.penaltyFalseStartAmount,
                      (v) => (race.penaltyFalseStartAmount = v),
                      t('profiles.penalty_false_start'),
                    )}
                  </tr>
                  <tr>
                    <th scope="row">{t('profiles.penalty_chaos')}</th>
                    <td>
                      <select
                        bind:value={race.penaltyChaos}
                        aria-label={`${t('profiles.penalty_chaos')}: ${t('penalties.kind')}`}
                      >
                        <option value="none">{t('profiles.penalty_none')}</option>
                        {#each PENALTY_KINDS as kind (kind)}
                          <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                        {/each}
                      </select>
                    </td>
                    {@render amountCell(
                      race.penaltyChaos,
                      race.penaltyChaosAmount,
                      (v) => (race.penaltyChaosAmount = v),
                      t('profiles.penalty_chaos'),
                    )}
                  </tr>
                </tbody>
              </table>
            </div>
          </fieldset>
        {:else}
          <fieldset>
            <legend>{t('profiles.driver_changes')}</legend>
            <div class="with-help">
              <label class="check">
                <input type="checkbox" bind:checked={race.changePlanOn} />
                <span>{t('profiles.change_plan')}</span>
              </label>
              <HelpTip
                {t}
                topic={t('profiles.change_plan')}
                text={t('profiles.change_plan_hint')}
              />
            </div>
            {#if race.changePlanOn}
              <div class="pair">
                <label>
                  <span>{t('profiles.change_every')}</span>
                  <input
                    type="number"
                    min="0.1"
                    step="any"
                    value={race.changeEveryMin ?? ''}
                    oninput={(e) => (race.changeEveryMin = numberOf(e.currentTarget))}
                  />
                </label>
                <label>
                  <span>{t('profiles.change_warn')}</span>
                  <input
                    type="number"
                    min="0"
                    step="1"
                    value={race.changeWarnS ?? ''}
                    oninput={(e) => (race.changeWarnS = numberOf(e.currentTarget))}
                  />
                </label>
              </div>
            {/if}
            <div class="pair">
              <label>
                <span>{t('profiles.change_procedure')}</span>
                <select bind:value={race.changeProcedure}>
                  {#each ['on_track', 'pit', 'power_off'] as const as kind (kind)}
                    <option value={kind}>{t(`profiles.change_procedure.${kind}`)}</option>
                  {/each}
                </select>
              </label>
              {#if race.changeProcedure === 'power_off'}
                <label>
                  <span>{t('profiles.change_power_off_s')}</span>
                  <input
                    type="number"
                    min="0.1"
                    step="any"
                    value={race.changeOffS ?? ''}
                    oninput={(e) => (race.changeOffS = numberOf(e.currentTarget))}
                  />
                </label>
              {/if}
            </div>
            <div class="table-frame fit whole-fields">
              <table class="rule-table">
                <thead>
                  <tr>
                    <th scope="col">{t('profiles.rule')}</th>
                    <th scope="col">{t('profiles.rule_on')}</th>
                    <th scope="col">{t('profiles.rule_limit')}</th>
                    <th scope="col">{t('profiles.change_rule.then')}</th>
                    <th scope="col">{t('profiles.penalty_amount')}</th>
                  </tr>
                </thead>
                <tbody>
                  {@render changeRuleRow(
                    race.changeMinChanges,
                    t('profiles.change_rule.min_changes'),
                    1,
                    '1',
                  )}
                  {@render changeRuleRow(
                    race.changeMaxStint,
                    t('profiles.change_rule.max_stint'),
                    0.1,
                    'any',
                  )}
                  {@render changeRuleRow(
                    race.changeMinShare,
                    t('profiles.change_rule.min_share'),
                    1,
                    '1',
                  )}
                </tbody>
              </table>
            </div>
          </fieldset>
        {/if}
      </div>
    </Tabs>

    {#if raceTried && raceIssues.length > 0}
      <ul class="error" role="alert">
        {#each raceIssues as problem, index (index)}
          <li>{problemText(problem)}</li>
        {/each}
      </ul>
    {/if}
  </EditorPanel>
{/if}

<style>
  .swatches {
    display: flex;
    gap: 3px;
  }

  .swatch {
    width: 8px;
    height: 28px;
    border-radius: 4px;
    background: var(--lane-color);
    border: 1px solid var(--border);
  }

  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 12px;
  }

  .lane-table thead th {
    vertical-align: bottom;
  }

  .lane-table thead th small {
    display: block;
    color: var(--muted);
    font-size: var(--text-xs);
    font-weight: normal;
  }

  /* The lane stays in view when the table scrolls sideways. */
  .lane-table tr > th:first-child {
    position: sticky;
    left: 0;
    z-index: 1;
    background: var(--surface);
  }

  .lane-table tbody tr:hover > th:first-child {
    background: var(--row-hover);
  }

  .lane-table tbody th {
    color: inherit;
  }

  /* Holds the hidden heading inside the frame that scrolls. */
  .lane-table thead th {
    position: relative;
  }

  .lane-table td input[type='number'] {
    min-width: 7.5em;
  }

  .lane-table td.name {
    min-width: 11em;
  }

  .lane-table td.choice {
    min-width: 13em;
  }

  .lane-table td.pin {
    min-width: 14em;
  }

  .lane-table td.chaos-kind {
    min-width: 8em;
  }

  /* How a lane refuels and measures its top speed: as wide as the choice
     made, so it is never cut off, but no wider than that (the longest
     choice would make the table needlessly wide); browsers that cannot
     size a select to its choice keep the cell's width. */
  @supports (field-sizing: content) {
    .lane-table td.choice select {
      field-sizing: content;
      min-width: max-content;
    }
  }

  .lane-head {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .lane-swatch {
    width: 14px;
    height: 14px;
    border-radius: 4px;
    background: var(--lane-color);
    border: 1px solid var(--border);
  }

  .not-used {
    color: var(--muted);
  }

  /* Pin and level side by side, the pin's field with its chevron wider. */
  .pin-cell {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
    gap: 6px;
  }

  .stepper {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .stepper .count {
    min-width: 1.5em;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .rule-table th[scope='row'] {
    color: inherit;
    white-space: nowrap;
  }

  .form .rule-table input[type='number'] {
    width: 8em;
  }

  /* The table of fuel and tires: row labels, then a column each, whose
     headings switch them on; on narrow screens the columns stack, each
     with its own labels. */
  .supply {
    container-type: inline-size;
  }

  .supply-grid {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr) minmax(0, 1fr);
  }

  .supply-col {
    display: contents;
  }

  .supply-corner,
  .supply-head,
  .supply-label,
  .supply-cell {
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
  }

  .supply-corner,
  .supply-head {
    grid-row: 1;
  }

  .supply-corner,
  .supply-label {
    grid-column: 1;
  }

  .supply-head {
    font-weight: 600;
  }

  .supply-label {
    align-self: stretch;
    display: flex;
    align-items: center;
    color: var(--muted);
    font-size: var(--text-md);
    font-weight: 600;
    white-space: nowrap;
  }

  .supply-col.tires .supply-label {
    display: none;
  }

  .supply-cell {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .form .supply-cell label.check {
    flex: none;
  }

  .supply-cell .error {
    flex-basis: 100%;
  }

  .supply .last {
    border-bottom: none;
  }

  .group {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  /* A pit stop rule on one line, its fields after the words. */
  .pit-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
  }

  .form .pit-line label.check {
    flex: none;
  }

  .form .supply-cell input[type='number'],
  .form .pit-line input[type='number'] {
    width: 6em;
  }

  .form .supply-cell select,
  .form .pit-line select {
    width: auto;
    max-width: 100%;
  }

  .form .supply-cell input.reminders {
    width: 12em;
  }

  @container (max-width: 640px) {
    .supply-grid {
      display: flex;
      flex-direction: column;
    }

    .supply-col {
      display: flex;
      flex-direction: column;
    }

    .supply-col.tires {
      border-top: 1px solid var(--border);
    }

    .supply-corner,
    .supply .empty,
    .supply-label.off {
      display: none;
    }

    .supply-col.tires .supply-label {
      display: flex;
    }

    .supply-col .supply-label.empty,
    .supply-col .supply-label.off {
      display: none;
    }

    .supply-label,
    .supply-cell {
      border-bottom: none;
    }

    .supply-label {
      padding-bottom: 0;
    }
  }

  /* The fields of one setting under a table, e.g. the driving style. */
  fieldset.inset {
    background: var(--bg);
  }

  .amount-cell {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
</style>
