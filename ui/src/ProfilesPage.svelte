<script lang="ts">
  import { formatWhen } from './lib/format';
  import { changeThenReload } from './lib/change';
  import { confirmDialog } from './lib/confirm';
  import ClashList from './ClashList.svelte';
  import DataTable from './DataTable.svelte';
  import ScaleInput from './ScaleInput.svelte';
  import PinInput from './PinInput.svelte';
  import { pinOptions } from './lib/pinChoice';
  import { type Api, type KnownPins, failureText } from './lib/api';
  import { pinHint, pinsQuery } from './lib/wiring';
  import ControllerConnectionFields from './ControllerConnectionFields.svelte';
  import { isOsrp } from './lib/osrp';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { sameEditor, type Editor } from './lib/menu';
  import type { Column } from './lib/table';
  import {
    allChoices,
    downloadText,
    planProfileImport,
    type ClashChoice,
    type ProfileImport,
  } from './lib/transfer';
  import {
    OSRP_WATCHDOG_MAX_S,
    OSRP_WATCHDOG_MIN_S,
    OSRP_WATCHDOG_S,
    MAX_LANES,
    REFUEL_KINDS,
    MAX_TIMING_POINTS,
    SPEED_TRAP_KINDS,
    addChaosButton,
    addStartLight,
    addTimingPoint,
    laneRows,
    RACE_TABS,
    removeTimingPoint,
    addLane,
    blocking,
    newRaceForm,
    newTrackForm,
    raceFileFrom,
    raceFormFrom,
    raceProblems,
    removeChaosButton,
    removeLane,
    removeStartLight,
    trackFileFrom,
    trackFormFrom,
    trackProblems,
    trackTabs,
    type LaneForm,
    type TrackTab,
    type RaceTab,
    type ChangeRuleForm,
    type LampForm,
    type PinForm,
    type Problem,
    type Profile,
    type RaceFile,
    type RaceForm,
    type TrackFile,
    type TrackForm,
  } from './lib/profiles';
  import IconButton from './IconButton.svelte';
  import Tabs from './Tabs.svelte';
  import Minus from '@lucide/svelte/icons/minus';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Check from '@lucide/svelte/icons/check';
  import Copy from '@lucide/svelte/icons/copy';
  import Download from '@lucide/svelte/icons/download';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash';
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';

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
  }

  let { api, t, language, kind, editor, onopen, onclose, onloginchange }: Props = $props();

  let tracks = $state<Profile<TrackFile>[]>([]);
  let races = $state<Profile<RaceFile>[]>([]);
  let error = $state<string | null>(null);

  /** The track profile being edited (`null`: a new one) and the form. */
  let editingTrack = $state<string | null>(null);
  let track = $state<TrackForm>(newTrackForm());
  let trackTab = $state<TrackTab>('general');
  let raceTab = $state<RaceTab>('general');
  // Stopgap until the devices tab: the form edits the main device (the
  // first if none is marked) as "the controller".
  const mainIndex = $derived(
    Math.max(
      0,
      track.devices.findIndex((device) => device.main),
    ),
  );
  const main = $derived(track.devices[mainIndex]);
  const trackTabList = $derived(trackTabs(main.kind));
  // A tab the chosen controller does not have (chaos buttons, start
  // lights with the simulator) gives way to the first.
  $effect(() => {
    if (!trackTabList.includes(trackTab)) trackTab = 'general';
  });
  /** Whether saving was tried, so the form shows its problems. */
  let trackTried = $state(false);

  /** The pins the track's device named when it was last connected, so
   * the fields can show their names; `null` while unknown. */
  let knownPins = $state<KnownPins | null>(null);
  const pinsKey = $derived.by(() => {
    if (kind !== 'tracks') return null;
    const query = pinsQuery(main, editingTrack);
    return query === null ? null : JSON.stringify(query);
  });
  $effect(() => {
    const key = pinsKey;
    knownPins = null;
    if (key === null) return;
    let current = true;
    api
      .knownPins(JSON.parse(key) as { track: string } | { device: string })
      .then((known) => {
        if (current) knownPins = known;
      })
      .catch(() => {
        // Without them the fields show numbers only.
      });
    return () => {
      current = false;
    };
  });
  const devicePins = $derived(knownPins?.pins ?? []);
  /** What is wrong with the track form: errors keep it from being saved,
   * warnings (pins the device lacked when last seen) do not. */
  const trackIssues = $derived(
    trackProblems(
      track,
      knownPins === null
        ? {}
        : {
            [main.id]: {
              pins: knownPins.pins,
              seen: formatWhen(knownPins.seen_at_s * 1000, language),
            },
          },
    ),
  );
  const trackErrors = $derived(blocking(trackIssues));
  const trackWarnings = $derived(trackIssues.filter((problem) => problem.warning));
  /** How many inputs and outputs the legacy controller had when last seen. */
  const knownCounts = $derived({
    inputs: devicePins.filter((pin) => pin.input).length,
    outputs: devicePins.filter((pin) => pin.output).length,
  });
  /** The pins the fields offer in their lists, by direction. */
  const pinChoices = $derived({
    input: pinOptions(main.kind, devicePins, 'input'),
    output: pinOptions(main.kind, devicePins, 'output'),
  });

  let editingRace = $state<string | null>(null);
  let race = $state<RaceForm>(newRaceForm());
  let raceTried = $state(false);
  const raceIssues = $derived(raceProblems(race));

  /** Whether the lists came from the service, so a form can be filled. */
  let loaded = $state(false);
  /** The form the fields were last filled for; another one fills them anew. */
  let filled: Editor | null = null;
  /** Whether the fields are filled for the form the address names. */
  let ready = $state(false);
  /** Whether the form shows instead of the table. */
  const formOpen = $derived(editor !== null && ready);

  $effect(() => {
    const shown = editor;
    if (shown === null) {
      filled = null;
      ready = false;
      return;
    }
    if (!loaded || sameEditor(filled, shown)) return;
    filled = shown;
    if (shown.kind === 'new') {
      if (kind === 'tracks') fillTrack(null);
      else fillRace(null);
    } else {
      const copy = shown.kind === 'copy';
      const found =
        kind === 'tracks'
          ? tracks.find((row) => row.id === shown.id)
          : races.find((row) => row.id === shown.id);
      if (found === undefined || shown.kind === 'password') {
        error = t('table.not_found');
        onclose();
        return;
      }
      if (kind === 'tracks') fillTrack(found as Profile<TrackFile>, copy);
      else fillRace(found as Profile<RaceFile>, copy);
    }
    ready = true;
  });

  const fileName = (row: Profile<TrackFile> | Profile<RaceFile>) => `${row.id}.json`;

  const trackColumns = $derived<Column<Profile<TrackFile>>[]>([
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
      id: 'controller',
      label: t('profiles.controller'),
      sort: (row) => controllerName(row.profile),
    },
    { id: 'actions', label: '' },
  ]);

  const raceColumns = $derived<Column<Profile<RaceFile>>[]>([
    { id: 'name', label: t('profiles.name'), sort: (row) => row.profile.name },
    { id: 'file', label: t('profiles.file'), sort: fileName },
    { id: 'summary', label: t('profiles.summary'), text: (row) => raceSummary(row.profile) },
    { id: 'actions', label: '' },
  ]);

  function controllerName(file: TrackFile): string {
    // Stopgap until the devices tab: the kind of the main device.
    const main = file.devices.find((device) => device.main) ?? file.devices[0];
    return t(`profiles.controller.${main?.connection.kind ?? 'simulator'}`);
  }

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** Runs a change, then shows the lists as the service has them. */
  async function change(work: () => Promise<unknown>): Promise<boolean> {
    error = null;
    const outcome = await changeThenReload(
      work,
      async () => {
        [tracks, races] = await Promise.all([api.tracks(), api.races()]);
        loaded = true;
      },
      failed,
    );
    error = outcome.error;
    return outcome.ok;
  }

  void change(async () => {});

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
    track = existing === null ? newTrackForm() : trackFormFrom(existing.profile);
    if (existing !== null && copy) {
      track.name = t('profiles.copy_name', { name: existing.profile.name });
    }
    trackTried = false;
    trackTab = 'general';
  }

  async function saveTrack(event: SubmitEvent) {
    event.preventDefault();
    trackTried = true;
    if (trackErrors.length > 0) return;
    const file = trackFileFrom(track);
    const id = editingTrack;
    const saved = await change(() =>
      id === null ? api.createTrack(file) : api.updateTrack(id, file),
    );
    if (saved) onclose();
  }

  async function deleteTrack(existing: Profile<TrackFile>) {
    const question = t('profiles.confirm_delete', { name: existing.profile.name });
    if (!(await confirmDialog(t, question, { confirm: t('action.delete'), danger: true }))) return;
    void change(() => api.deleteTrack(existing.id));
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

  async function saveRace(event: SubmitEvent) {
    event.preventDefault();
    raceTried = true;
    if (raceIssues.length > 0) return;
    const file = raceFileFrom(race);
    const id = editingRace;
    const saved = await change(() =>
      id === null ? api.createRace(file) : api.updateRace(id, file),
    );
    if (saved) onclose();
  }

  async function deleteRace(existing: Profile<RaceFile>) {
    const question = t('profiles.confirm_delete', { name: existing.profile.name });
    if (!(await confirmDialog(t, question, { confirm: t('action.delete'), danger: true }))) return;
    void change(() => api.deleteRace(existing.id));
  }

  /** Offers a profile as its file, `<id>.json`. */
  function download(existing: Profile<TrackFile> | Profile<RaceFile>) {
    downloadText(`${existing.id}.json`, `${JSON.stringify(existing.profile, null, 2)}\n`);
  }

  /** Profile files read for an import, some clashing with existing ones. */
  let pending = $state<{ plan: ProfileImport; profile: unknown }[] | null>(null);
  let choices = $state<Record<string, ClashChoice>>({});
  let notice = $state<string | null>(null);

  async function chooseImport(input: HTMLInputElement) {
    const files = [...(input.files ?? [])];
    input.value = '';
    if (files.length === 0) return;
    error = null;
    notice = null;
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
      error = t('profiles.import_not_profile', { files: refused.join(', ') });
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
    await change(async () => {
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
    notice = t('profiles.imported', { count: imported });
  }

  function raceSummary(file: RaceFile): string {
    return file.mode.kind === 'laps'
      ? t('mode.laps', { count: file.mode.laps })
      : t('mode.time', { minutes: Math.round((file.mode.duration_s / 60) * 100) / 100 });
  }

  const PENALTY_KINDS = ['time', 'laps', 'stop_and_go', 'disqualified'] as const;
</script>

<!-- One input or output of a lane: its number (empty: not wired) and the
     level at which it is active or on. -->
{#snippet pinCell(form: PinForm, label: string, level: MessageKey)}
  <!-- A pin of a lane in one cell: number and level side by side. -->
  {@const use = level === 'profiles.level.on' ? 'output' : 'input'}
  {@const hint = pinHint(devicePins, form.number, use)}
  <div class="pin-cell">
    <PinInput
      {t}
      number={form.number}
      onnumber={(number) => (form.number = number)}
      options={pinChoices[use]}
      {label}
    />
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

{#snippet pinHead(label: string, level: MessageKey)}
  <th scope="row">
    {label}
    <small>{t('profiles.pin_number')} · {t(level)}</small>
  </th>
{/snippet}

{#snippet notUsed()}
  <td class="not-used">–</td>
{/snippet}

{#snippet pinRow(label: string, level: MessageKey, pinOf: (lane: LaneForm) => PinForm | undefined)}
  <tr>
    {@render pinHead(label, level)}
    {#each track.lanes as lane, index (index)}
      {@const form = pinOf(lane)}
      {#if form}
        <td>
          {@render pinCell(form, `${t('profiles.lane', { number: index + 1 })}, ${label}`, level)}
        </td>
      {:else}
        {@render notUsed()}
      {/if}
    {/each}
  </tr>
{/snippet}

{#snippet laneTable()}
  <!-- One column per lane, one row per setting; rows only some lanes
       need show as soon as one does. -->
  {@const rows = laneRows(track.lanes)}
  {@const wired = main.kind !== 'simulator'}
  <div class="table-frame">
    <table class="lane-table">
      <thead>
        <tr>
          <td></td>
          {#each track.lanes as lane, index (index)}
            <th scope="col">
              <span class="lane-head">
                <span class="lane-swatch" style:--lane-color={lane.color}></span>
                {t('profiles.lane', { number: index + 1 })}
                <IconButton
                  icon={Trash}
                  label={t('profiles.remove_lane')}
                  disabled={track.lanes.length <= 1}
                  onclick={() => (track = removeLane(track, index))}
                />
              </span>
            </th>
          {/each}
        </tr>
      </thead>
      <tbody>
        <tr>
          <th scope="row">{t('profiles.lane_name')}</th>
          {#each track.lanes as lane, index (index)}
            <td>
              <input
                bind:value={lane.name}
                aria-label={`${t('profiles.lane', { number: index + 1 })}: ${t('profiles.lane_name')}`}
                placeholder={t('profiles.lane_name_hint', { number: index + 1 })}
                autocomplete="off"
              />
            </td>
          {/each}
        </tr>
        <tr>
          <th scope="row">{t('profiles.lane_color')}</th>
          {#each track.lanes as lane, index (index)}
            <td>
              <input
                type="color"
                bind:value={lane.color}
                aria-label={`${t('profiles.lane', { number: index + 1 })}: ${t('profiles.lane_color')}`}
              />
            </td>
          {/each}
        </tr>
        <tr>
          <th scope="row">{t('profiles.min_lap_s')}</th>
          {#each track.lanes as lane, index (index)}
            <td>
              <input
                type="number"
                min="0.001"
                step="any"
                aria-label={`${t('profiles.lane', { number: index + 1 })}: ${t('profiles.min_lap_s')}`}
                value={lane.minLapS ?? ''}
                oninput={(e) => (lane.minLapS = numberOf(e.currentTarget))}
              />
            </td>
          {/each}
        </tr>
        <tr>
          <th scope="row">{t('profiles.length_cm')}</th>
          {#each track.lanes as lane, index (index)}
            <td>
              <input
                type="number"
                min="1"
                step="1"
                aria-label={`${t('profiles.lane', { number: index + 1 })}: ${t('profiles.length_cm')}`}
                value={lane.lengthCm ?? ''}
                placeholder={t('profiles.length_cm_hint')}
                oninput={(e) => (lane.lengthCm = numberOf(e.currentTarget))}
              />
            </td>
          {/each}
        </tr>
        <tr>
          <th scope="row">{t('profiles.refuel')}</th>
          {#each track.lanes as lane, index (index)}
            <td>
              <select
                bind:value={lane.refuel}
                aria-label={`${t('profiles.lane', { number: index + 1 })}: ${t('profiles.refuel')}`}
              >
                {#each REFUEL_KINDS as kind (kind)}
                  <option value={kind}>{t(`profiles.refuel.${kind}`)}</option>
                {/each}
              </select>
            </td>
          {/each}
        </tr>
        <tr>
          <th scope="row">{t('profiles.timing_points_row')}</th>
          {#each track.lanes as lane, index (index)}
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
          {/each}
        </tr>
        <tr>
          <th scope="row">{t('profiles.speed_trap')}</th>
          {#each track.lanes as lane, index (index)}
            <td>
              <select
                bind:value={lane.trap}
                aria-label={`${t('profiles.lane', { number: index + 1 })}: ${t('profiles.speed_trap')}`}
              >
                {#each SPEED_TRAP_KINDS as kind (kind)}
                  <option value={kind}>{t(`profiles.speed_trap.${kind}`)}</option>
                {/each}
              </select>
            </td>
          {/each}
        </tr>
        {#if rows.trapSensors}
          <tr>
            <th scope="row">{t('profiles.trap_distance_cm')}</th>
            {#each track.lanes as lane, index (index)}
              {#if lane.trap === 'sensors'}
                <td>
                  <input
                    type="number"
                    min="1"
                    step="1"
                    aria-label={`${t('profiles.lane', { number: index + 1 })}: ${t('profiles.trap_distance_cm')}`}
                    value={lane.trapDistanceCm ?? ''}
                    oninput={(e) => (lane.trapDistanceCm = numberOf(e.currentTarget))}
                  />
                </td>
              {:else}
                {@render notUsed()}
              {/if}
            {/each}
          </tr>
        {/if}
        {#if rows.trapSector}
          <tr>
            <th scope="row">{t('profiles.trap_sector')}</th>
            {#each track.lanes as lane, index (index)}
              {#if lane.trap === 'sector'}
                <td>
                  <input
                    type="number"
                    min="1"
                    max={lane.timingPoints.length + 1}
                    step="1"
                    aria-label={`${t('profiles.lane', { number: index + 1 })}: ${t('profiles.trap_sector')}`}
                    value={lane.trapSector ?? ''}
                    oninput={(e) => (lane.trapSector = numberOf(e.currentTarget))}
                  />
                </td>
              {:else}
                {@render notUsed()}
              {/if}
            {/each}
          </tr>
          <tr>
            <th scope="row">{t('profiles.trap_length_cm')}</th>
            {#each track.lanes as lane, index (index)}
              {#if lane.trap === 'sector'}
                <td>
                  <input
                    type="number"
                    min="1"
                    step="1"
                    aria-label={`${t('profiles.lane', { number: index + 1 })}: ${t('profiles.trap_length_cm')}`}
                    value={lane.trapLengthCm ?? ''}
                    oninput={(e) => (lane.trapLengthCm = numberOf(e.currentTarget))}
                  />
                </td>
              {:else}
                {@render notUsed()}
              {/if}
            {/each}
          </tr>
        {/if}
        {#if wired}
          <tr class="group">
            <th scope="rowgroup" colspan={track.lanes.length + 1}>{t('profiles.wiring')}</th>
          </tr>
          {@render pinRow(t('profiles.sensor'), 'profiles.level.active', (lane) => lane.sensor)}
          {@render pinRow(t('profiles.power'), 'profiles.level.on', (lane) => lane.power)}
          <tr>
            {@render pinHead(t('profiles.chaos'), 'profiles.level.active')}
            {#each track.lanes as lane, index (index)}
              {@const label = `${t('profiles.lane', { number: index + 1 })}, ${t('profiles.chaos')}`}
              <td>
                {@render pinCell(lane.chaos, label, 'profiles.level.active')}
                <select
                  class="chaos-kind"
                  value={lane.chaos.switch ? 'switch' : 'button'}
                  onchange={(e) => (lane.chaos.switch = e.currentTarget.value === 'switch')}
                  aria-label={`${label}: ${t('profiles.chaos_kind')}`}
                  title={t('profiles.chaos_kind_hint')}
                >
                  <option value="button">{t('profiles.chaos_kind.button')}</option>
                  <option value="switch">{t('profiles.chaos_kind.switch')}</option>
                </select>
              </td>
            {/each}
          </tr>
          {#if rows.refuelSensor}
            {@render pinRow(t('profiles.refuel_sensor'), 'profiles.level.active', (lane) =>
              lane.refuel === 'sensor' ? lane.refuelSensor : undefined,
            )}
          {/if}
          {#if rows.refuelZone}
            {@render pinRow(t('profiles.refuel_entry'), 'profiles.level.active', (lane) =>
              lane.refuel === 'zone' ? lane.refuelEntry : undefined,
            )}
            {@render pinRow(t('profiles.refuel_exit'), 'profiles.level.active', (lane) =>
              lane.refuel === 'zone' ? lane.refuelExit : undefined,
            )}
          {/if}
          {#each { length: rows.timingPoints }, p (p)}
            {@render pinRow(
              t('profiles.timing_point', { number: p + 1 }),
              'profiles.level.active',
              (lane) => lane.timingPoints[p],
            )}
          {/each}
          {#if rows.trapSensors}
            {@render pinRow(t('profiles.trap_entry'), 'profiles.level.active', (lane) =>
              lane.trap === 'sensors' ? lane.trapEntry : undefined,
            )}
            {@render pinRow(t('profiles.trap_exit'), 'profiles.level.active', (lane) =>
              lane.trap === 'sensors' ? lane.trapExit : undefined,
            )}
          {/if}
        {/if}
      </tbody>
    </table>
  </div>
  {#if rows.timingPoints > 0 || rows.trapSensors || rows.trapSector}
    <p class="hint">{t('profiles.timing_hint')}</p>
  {/if}
  <div>
    <button
      type="button"
      disabled={track.lanes.length >= MAX_LANES}
      onclick={() => (track = addLane(track))}
    >
      <Plus />{t('profiles.add_lane')}
    </button>
  </div>
{/snippet}

{#snippet amountCell(
  kind: string,
  value: number | null,
  set: (value: number | null) => void,
  label: string,
)}
  <!-- How much of a time or lap penalty; other kinds have no amount. -->
  {#if kind === 'time' || kind === 'laps'}
    <td>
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
    </td>
  {:else}
    {@render notUsed()}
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

{#snippet pinCells(form: LampForm, label: string, level: MessageKey)}
  <!-- The same fields as `pin`, as two cells of a table row. -->
  {@const use = level === 'profiles.level.on' ? 'output' : 'input'}
  {@const hint = pinHint(devicePins, form.number, use)}
  <td>
    <PinInput
      {t}
      number={form.number}
      onnumber={(number) => (form.number = number)}
      options={pinChoices[use]}
      {label}
    />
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

{#snippet lampRow(form: LampForm, label: string)}
  <tr>
    <th scope="row">{label}</th>
    {@render pinCells(form, label, 'profiles.level.on')}
  </tr>
{/snippet}

{#if error}
  <p class="error" role="alert" class:over-editor={formOpen}>{error}</p>
{/if}
{#if notice}
  <p class="success" role="status" class:over-editor={formOpen}>{notice}</p>
{/if}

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
  <label class="button">
    <Upload />{t('profiles.import')}
    <input
      type="file"
      accept="application/json,.json"
      multiple
      hidden
      onchange={(event) => chooseImport(event.currentTarget)}
    />
  </label>
{/snippet}

{#snippet rowActions(existing: Profile<TrackFile> | Profile<RaceFile>, remove: () => void)}
  <div class="row-actions">
    <IconButton icon={Download} label={t('profiles.download')} onclick={() => download(existing)} />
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
    <IconButton icon={Trash} label={t('profiles.delete')} onclick={remove} />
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
        loading={!loaded && error === null}
        toolbar={tools}
        initialSort={{ column: 'name', direction: 'asc' }}
      >
        {#snippet cell(existing, column)}
          {#if column.id === 'lanes_colors'}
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
          {:else if column.id === 'controller'}
            {controllerName(existing.profile)}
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
        loading={!loaded && error === null}
        toolbar={tools}
        initialSort={{ column: 'name', direction: 'asc' }}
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
  <form class="panel editor form full" onsubmit={saveTrack} novalidate>
    <div class="editor-head">
      <button type="button" onclick={onclose}><ArrowLeft />{t('table.back')}</button>
      <h2>{editingTrack === null ? t('profiles.new_track') : t('profiles.edit_track')}</h2>
    </div>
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
        {:else if trackTab === 'controller'}
          <ControllerConnectionFields
            {api}
            {t}
            bind:kind={track.devices[mainIndex].kind}
            bind:port={track.devices[mainIndex].port}
            bind:tcpBy={track.devices[mainIndex].tcpBy}
            bind:host={track.devices[mainIndex].host}
            bind:tcpPort={track.devices[mainIndex].tcpPort}
            bind:uid={track.devices[mainIndex].uid}
            bind:boxNumber={track.devices[mainIndex].boxNumber}
            label={t('profiles.controller')}
            kindName={(kind) => t(`profiles.controller.${kind}`)}
            {onloginchange}
          />
          {#if main.kind === 'simulator'}
            <label class="check">
              <input type="checkbox" bind:checked={track.devices[mainIndex].simHalts} />
              <span>{t('profiles.sim_halts')}</span>
            </label>
            <p class="hint">{t('profiles.sim_halts_hint')}</p>
            <label class="check">
              <input type="checkbox" bind:checked={track.devices[mainIndex].simOwnLights} />
              <span>{t('profiles.sim_own_lights')}</span>
            </label>
            <p class="hint">{t('profiles.sim_own_lights_hint')}</p>
          {/if}
          {#if isOsrp(main.kind)}
            <label class="narrow">
              <span>{t('profiles.watchdog')}</span>
              <input
                type="number"
                min={OSRP_WATCHDOG_MIN_S}
                max={OSRP_WATCHDOG_MAX_S}
                step="0.1"
                placeholder={String(OSRP_WATCHDOG_S)}
                value={main.watchdogS ?? ''}
                oninput={(e) => (track.devices[mainIndex].watchdogS = numberOf(e.currentTarget))}
              />
            </label>
            <p class="hint">{t('profiles.watchdog_hint')}</p>
            {#if knownPins}
              <p class="hint">
                {t('profiles.pins_known', {
                  device: knownPins.device_id,
                  date: formatWhen(knownPins.seen_at_s * 1000, language),
                })}
              </p>
            {:else}
              <p class="hint">{t('profiles.pins_unknown')}</p>
            {/if}
          {/if}
          {#if main.kind === 'legacy_arduino_due' || main.kind === 'legacy_usb_box'}
            {#if knownPins}
              <p class="hint">
                {t('profiles.legacy_pins_known', {
                  ...knownCounts,
                  date: formatWhen(knownPins.seen_at_s * 1000, language),
                })}
              </p>
            {:else}
              <p class="hint">{t('profiles.legacy_pins_unknown')}</p>
            {/if}
          {/if}
        {:else if trackTab === 'lanes'}
          {@render laneTable()}
        {:else if trackTab === 'chaos'}
          <p class="hint">{t('profiles.chaos_buttons_hint')}</p>
          {#if track.chaosButtons.length > 0}
            <div class="table-frame">
              <table class="pin-table">
                <thead>
                  <tr>
                    <th scope="col">{t('profiles.chaos_button_heading')}</th>
                    <th scope="col">{t('profiles.pin_number')}</th>
                    <th scope="col">{t('profiles.level.active')}</th>
                    <th scope="col">{t('profiles.chaos_kind')}</th>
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
                          title={t('profiles.chaos_kind_hint')}
                        >
                          <option value="button">{t('profiles.chaos_kind.button')}</option>
                          <option value="switch">{t('profiles.chaos_kind.switch')}</option>
                        </select>
                      </td>
                      <td>
                        <div class="row-actions">
                          <IconButton
                            icon={Trash}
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
          <div>
            <button type="button" onclick={() => (track = addChaosButton(track))}>
              <Plus />{t('profiles.add_chaos_button')}
            </button>
          </div>
        {:else}
          <p class="hint">{t('profiles.track_lights_hint')}</p>
          <!-- Stopgap until the list of start lights: those of the main device. -->
          {#each track.devices[mainIndex].startLights as light, lightIndex (lightIndex)}
            <div class="table-frame">
              <table class="pin-table">
                <thead>
                  <tr>
                    <th scope="col">{t('profiles.lamp')}</th>
                    <th scope="col">{t('profiles.pin_number')}</th>
                    <th scope="col">{t('profiles.level.on')}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each light.red as red, index (index)}
                    {@render lampRow(red, t('profiles.light_red', { number: index + 1 }))}
                  {/each}
                  {@render lampRow(light.green, t('profiles.light_green'))}
                  {@render lampRow(light.yellow, t('profiles.light_yellow'))}
                </tbody>
              </table>
            </div>
            <label class="check">
              <input type="checkbox" bind:checked={light.yellowBlinks} />
              <span>{t('profiles.light_yellow_blinks')}</span>
            </label>
            <div>
              <button
                type="button"
                onclick={() => (track = removeStartLight(track, main.id, lightIndex))}
              >
                <Trash />{t('profiles.lights.remove')}
              </button>
            </div>
          {/each}
          <div>
            <button type="button" onclick={() => (track = addStartLight(track, main.id))}>
              <Plus />{t('profiles.lights.add')}
            </button>
          </div>
        {/if}
      </div>
    </Tabs>
    {#if trackTried && trackErrors.length > 0}
      <ul class="error" role="alert">
        {#each trackErrors as problem, index (index)}
          <li>{problemText(problem)}</li>
        {/each}
      </ul>
    {/if}
    {#if trackWarnings.length > 0}
      <ul class="warning">
        {#each trackWarnings as problem, index (index)}
          <li>{problemText(problem)}</li>
        {/each}
      </ul>
    {/if}
    <div class="buttons">
      <button class="primary" type="submit"><Check />{t('action.save')}</button>
      <button type="button" onclick={onclose}><X />{t('action.cancel')}</button>
    </div>
  </form>
{:else}
  <form class="panel editor form full" onsubmit={saveRace} novalidate>
    <div class="editor-head">
      <button type="button" onclick={onclose}><ArrowLeft />{t('table.back')}</button>
      <h2>{editingRace === null ? t('profiles.new_race') : t('profiles.edit_race')}</h2>
    </div>
    <p class="hint">{t('profiles.applies_later')}</p>
    <Tabs
      tabs={RACE_TABS.map((id) => ({ id, label: t(`profiles.race_tab.${id}`) }))}
      bind:selected={raceTab}
      label={t('profiles.race_tabs')}
      id="race"
    >
      <div class="tab-body">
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
        {:else if raceTab === 'race'}
          <fieldset>
            <legend>{t('kind.race')}</legend>
            <div class="pair">
              <label>
                <span>{t('profiles.mode')}</span>
                <select bind:value={race.mode}>
                  <option value="laps">{t('profiles.mode.laps')}</option>
                  <option value="time">{t('profiles.mode.time')}</option>
                </select>
              </label>
              {#if race.mode === 'laps'}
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
            <label>
              <span>{t('profiles.finish')}</span>
              <select bind:value={race.finish}>
                <option value="each_driver">{t('profiles.finish.each_driver')}</option>
                <option value="after_leader">{t('profiles.finish.after_leader')}</option>
              </select>
            </label>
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
                <select bind:value={race.raceClock}>
                  <option value="runs">{t('profiles.race_clock.runs')}</option>
                  <option value="stops">{t('profiles.race_clock.stops')}</option>
                </select>
              </label>
            </div>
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
            <label>
              <span>{t('profiles.meeting_format')}</span>
              <select bind:value={race.meeting}>
                <option value="none">{t('profiles.meeting.none')}</option>
                <option value="rotation">{t('profiles.meeting.rotation')}</option>
                <option value="heats_and_final">{t('profiles.meeting.heats_and_final')}</option>
              </select>
            </label>
            {#if race.meeting === 'rotation'}
              <label>
                <span>{t('profiles.meeting_rotation')}</span>
                <select bind:value={race.meetingRotation}>
                  <option value="sequential">{t('profiles.rotation.sequential')}</option>
                  <option value="alternating">{t('profiles.rotation.alternating')}</option>
                </select>
              </label>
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
            {/if}
          </fieldset>
        {:else if raceTab === 'fuel'}
          <fieldset>
            <legend>{t('profiles.fuel')}</legend>
            <label class="check">
              <input type="checkbox" bind:checked={race.fuel} />
              <span>{t('profiles.fuel_on')}</span>
            </label>
            {#if race.fuel}
              <p class="hint">{t('profiles.fuel_hint')}</p>
              <div class="pair">
                <label>
                  <span>{t('profiles.fuel_consumption')}</span>
                  <input
                    type="number"
                    min="0"
                    max="100"
                    step="any"
                    value={race.fuelConsumption ?? ''}
                    oninput={(e) => (race.fuelConsumption = numberOf(e.currentTarget))}
                  />
                </label>
                <label>
                  <span>{t('profiles.fuel_low')}</span>
                  <input
                    type="number"
                    min="0"
                    max="100"
                    step="any"
                    value={race.fuelLow ?? ''}
                    oninput={(e) => (race.fuelLow = numberOf(e.currentTarget))}
                  />
                </label>
              </div>
              <div class="pair">
                <label>
                  <span>{t('profiles.fuel_refuel')}</span>
                  <select bind:value={race.fuelRefuel}>
                    <option value="rate">{t('profiles.fuel_refuel.rate')}</option>
                    <option value="amount">{t('profiles.fuel_refuel.amount')}</option>
                    <option value="full">{t('profiles.fuel_refuel.full')}</option>
                  </select>
                </label>
                {#if race.fuelRefuel === 'rate'}
                  <label>
                    <span>{t('profiles.fuel_rate')}</span>
                    <input
                      type="number"
                      min="0"
                      step="any"
                      value={race.fuelRate ?? ''}
                      oninput={(e) => (race.fuelRate = numberOf(e.currentTarget))}
                    />
                  </label>
                {:else if race.fuelRefuel === 'amount'}
                  <label>
                    <span>{t('profiles.fuel_amount')}</span>
                    <input
                      type="number"
                      min="0"
                      max="100"
                      step="any"
                      value={race.fuelAmount ?? ''}
                      oninput={(e) => (race.fuelAmount = numberOf(e.currentTarget))}
                    />
                  </label>
                {/if}
              </div>
              <div class="pair">
                <label>
                  <span>{t('profiles.fuel_delay')}</span>
                  <input
                    type="number"
                    min="0"
                    step="0.1"
                    value={race.fuelDelayS ?? ''}
                    oninput={(e) => (race.fuelDelayS = numberOf(e.currentTarget))}
                  />
                </label>
                <label>
                  <span>{t('profiles.fuel_empty')}</span>
                  <select bind:value={race.fuelEmpty}>
                    <option value="laps_do_not_count">
                      {t('profiles.fuel_empty.laps_do_not_count')}
                    </option>
                    <option value="penalty">{t('profiles.fuel_empty.penalty')}</option>
                  </select>
                </label>
              </div>
              {#if race.fuelEmpty === 'penalty'}
                <div class="pair">
                  <label>
                    <span>{t('profiles.fuel_penalty')}</span>
                    <input
                      type="number"
                      min="0"
                      step="any"
                      value={race.fuelPenaltyS ?? ''}
                      oninput={(e) => (race.fuelPenaltyS = numberOf(e.currentTarget))}
                    />
                  </label>
                </div>
              {/if}
            {/if}
          </fieldset>
          <fieldset>
            <legend>{t('profiles.pit_stops')}</legend>
            <p class="hint">{t('profiles.pit_stops_hint')}</p>
            <label>
              <span>{t('profiles.pit_min_stand')}</span>
              <input
                type="number"
                min="0.001"
                step="any"
                value={race.pitMinStandS ?? ''}
                oninput={(e) => (race.pitMinStandS = numberOf(e.currentTarget))}
              />
            </label>
            <div class="table-frame fit">
              <table class="rule-table">
                <thead>
                  <tr>
                    <th scope="col">{t('profiles.rule')}</th>
                    <th scope="col">{t('profiles.rule_on')}</th>
                    <th scope="col">{t('profiles.pit_count')}</th>
                    <th scope="col">{t('profiles.consequence')}</th>
                    <th scope="col">{t('profiles.penalty_amount')}</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <th scope="row">{t('profiles.pit_max_on')}</th>
                    <td>
                      <input
                        type="checkbox"
                        bind:checked={race.pitMaxOn}
                        aria-label={`${t('profiles.pit_max_on')}: ${t('profiles.rule_on')}`}
                      />
                    </td>
                    {#if race.pitMaxOn}
                      <td>
                        <input
                          type="number"
                          min="1"
                          step="1"
                          aria-label={`${t('profiles.pit_max_on')}: ${t('profiles.pit_max')}`}
                          value={race.pitMax ?? ''}
                          oninput={(e) => (race.pitMax = numberOf(e.currentTarget))}
                        />
                      </td>
                      <td>
                        <select
                          bind:value={race.pitMaxThen}
                          aria-label={`${t('profiles.pit_max_on')}: ${t('profiles.pit_max_then')}`}
                        >
                          <option value="no_refuel">{t('profiles.pit_no_refuel')}</option>
                          {#each PENALTY_KINDS as kind (kind)}
                            <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                          {/each}
                        </select>
                      </td>
                      {@render amountCell(
                        race.pitMaxThen,
                        race.pitMaxAmount,
                        (v) => (race.pitMaxAmount = v),
                        t('profiles.pit_max_on'),
                      )}
                    {:else}
                      {@render notUsed()}
                      {@render notUsed()}
                      {@render notUsed()}
                    {/if}
                  </tr>
                  <tr>
                    <th scope="row">
                      {t('profiles.pit_min_on')}
                      <small>{t('profiles.pit_min_penalty')}</small>
                    </th>
                    <td>
                      <input
                        type="checkbox"
                        bind:checked={race.pitMinOn}
                        aria-label={`${t('profiles.pit_min_on')}: ${t('profiles.rule_on')}`}
                      />
                    </td>
                    {#if race.pitMinOn}
                      <td>
                        <input
                          type="number"
                          min="1"
                          step="1"
                          aria-label={`${t('profiles.pit_min_on')}: ${t('profiles.pit_min')}`}
                          value={race.pitMin ?? ''}
                          oninput={(e) => (race.pitMin = numberOf(e.currentTarget))}
                        />
                      </td>
                      <td>
                        <select
                          bind:value={race.pitMinPenalty}
                          aria-label={`${t('profiles.pit_min_on')}: ${t('profiles.pit_min_penalty')}`}
                        >
                          {#each PENALTY_KINDS as kind (kind)}
                            <option value={kind}>{t(`penalties.kind.${kind}`)}</option>
                          {/each}
                        </select>
                      </td>
                      {@render amountCell(
                        race.pitMinPenalty,
                        race.pitMinAmount,
                        (v) => (race.pitMinAmount = v),
                        t('profiles.pit_min_on'),
                      )}
                    {:else}
                      {@render notUsed()}
                      {@render notUsed()}
                      {@render notUsed()}
                    {/if}
                  </tr>
                </tbody>
              </table>
            </div>
          </fieldset>
        {:else if raceTab === 'lights'}
          <fieldset>
            <legend>{t('profiles.lights')}</legend>
            <label class="check">
              <input type="checkbox" bind:checked={race.startLights} />
              <span>{t('profiles.lights_on')}</span>
            </label>
            {#if race.startLights}
              <p class="hint">{t('profiles.lights_hint')}</p>
              <label class="check">
                <input type="checkbox" bind:checked={race.lightsRace} />
                <span>{t('profiles.lights_race')}</span>
              </label>
              <label class="check">
                <input type="checkbox" bind:checked={race.lightsQualifying} />
                <span>{t('profiles.lights_qualifying')}</span>
              </label>
              <label class="check">
                <input type="checkbox" bind:checked={race.lightsResume} />
                <span>{t('profiles.lights_resume')}</span>
              </label>
              <label>
                <span>{t('profiles.lights_false_start')}</span>
                <select bind:value={race.lightsFalseStart}>
                  <option value="abort">{t('profiles.lights_false_start.abort')}</option>
                  <option value="report">{t('profiles.lights_false_start.report')}</option>
                </select>
              </label>
            {/if}
          </fieldset>
        {:else if raceTab === 'penalties'}
          <fieldset>
            <legend>{t('penalties.title')}</legend>
            <p class="hint">{t('profiles.penalties_hint')}</p>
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
              <div class="table-frame">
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
                            <IconButton
                              icon={Trash}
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

            <h4>{t('profiles.penalty_automatic')}</h4>
            <p class="hint">{t('profiles.penalty_automatic_hint')}</p>
            <div class="table-frame fit">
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
            <label class="check">
              <input type="checkbox" bind:checked={race.changePlanOn} />
              <span>{t('profiles.change_plan')}</span>
            </label>
            <p class="hint">{t('profiles.change_plan_hint')}</p>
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
            <div class="table-frame fit">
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
    <div class="buttons">
      <button class="primary" type="submit"><Check />{t('action.save')}</button>
      <button type="button" onclick={onclose}><X />{t('action.cancel')}</button>
    </div>
  </form>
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

  .lane-table th[scope='row'] {
    color: inherit;
    white-space: nowrap;
  }

  .lane-table th[scope='row'] small {
    display: block;
    color: var(--muted);
    font-size: var(--text-xs);
    font-weight: normal;
  }

  .lane-table td {
    min-width: 14em;
  }

  .lane-table tr.group th {
    padding-top: 16px;
    color: var(--fg);
    font-size: var(--text-base);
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

  .chaos-kind {
    margin-top: 6px;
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

  .rule-table th[scope='row'] small {
    display: block;
    color: var(--muted);
    font-size: var(--text-xs);
    font-weight: normal;
  }

  .form .rule-table input[type='number'] {
    width: 8em;
  }

  .amount-cell {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .pin-hint {
    color: var(--muted);
    font-size: var(--text-xs);
  }

  .pin-hint.missing {
    color: var(--fuel-empty);
  }

  /* Profile forms use the whole width of the page. */
  .panel.editor.full,
  p.over-editor {
    max-width: none;
  }

  .pin-table tbody th {
    color: inherit;
  }

  .pin-table td small {
    display: block;
  }

  .pin-table :global(.combo) {
    width: 130px;
  }
</style>
