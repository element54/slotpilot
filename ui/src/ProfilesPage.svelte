<script lang="ts">
  import { untrack } from 'svelte';
  import { formatWhen } from './lib/format';
  import { applyImageChange, keepImage, type ImageChange } from './lib/imageChange';
  import { logoPlan } from './lib/trackLogo';
  import { confirmDelete } from './lib/confirm';
  import ClashList from './ClashList.svelte';
  import DataTable from './DataTable.svelte';
  import FilePicker from './FilePicker.svelte';
  import { type Api, type KnownPins, failureText } from './lib/api';
  import { pinQueries, type PinsQuery } from './lib/wiring';
  import { deviceStatuses } from './lib/deviceStatus';
  import { devicesSummary } from './lib/devices';
  import type { DeviceStatus } from './lib/protocol';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import type { Editor } from './lib/menu';
  import { EditorFill, ListPage } from './lib/listPage.svelte';
  import type { Column } from './lib/table';
  import {
    allChoices,
    downloadText,
    importError,
    planProfileImport,
    type ClashChoice,
    type ProfileImport,
  } from './lib/transfer';
  import {
    blocking,
    newRaceForm,
    newTrackForm,
    raceFileFrom,
    raceFormFrom,
    raceProblems,
    trackFileFrom,
    trackFormFrom,
    trackProblems,
    trackTabs,
    type TrackTab,
    type RaceTab,
    type Profile,
    type RaceFile,
    type RaceForm,
    type SeenDevicePins,
    type TrackFile,
    type TrackForm,
  } from './lib/profiles';
  import IconButton from './IconButton.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import Notice from './Notice.svelte';
  import { PinReader } from './lib/readPins.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import Download from '@lucide/svelte/icons/download';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Upload from '@lucide/svelte/icons/upload';
  import TrackProfileEditor from './TrackProfileEditor.svelte';
  import RaceProfileEditor from './RaceProfileEditor.svelte';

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
  /** The queries `knownPins` answers, and how often the page was shown
   * again after another tab. */
  let pinsOf = '';
  let shownAgain = $state(0);
  // Asked anew whenever the form opens or its tab is shown again: a device
  // may have been connected meanwhile, e.g. in the connector test.
  $effect(() => {
    void shownAgain;
    if (!formOpen) return;
    const queries = JSON.parse(pinsKey) as Record<string, PinsQuery>;
    if (pinsOf !== pinsKey) knownPins = {};
    pinsOf = pinsKey;
    let current = true;
    for (const [device, query] of Object.entries(queries)) {
      api
        .knownPins(query)
        .then((known) => {
          if (!current) return;
          const { [device]: _, ...others } = knownPins;
          knownPins = known === null ? others : { ...others, [device]: known };
        })
        .catch(() => {
          // Without them the fields show numbers only.
        });
    }
    return () => {
      current = false;
    };
  });
  /** Reads the pins of a device on request; its answers go with the form
   * and with the connection they came over. */
  const pinReader = new PinReader(
    { readPins: (connection) => api.readPins(connection) },
    (key, params) => t(key, params),
    () => onloginchange(),
  );
  $effect(() => {
    if (formOpen && kind === 'tracks') pinReader.follow(track.devices);
    else pinReader.clear();
  });
  const shownPins = $derived(
    pinReader.over(track.devices, knownPins, JSON.parse(pinsKey) as Record<string, PinsQuery>),
  );
  /** The pins last seen of each device, with when, for the fields and the
   * problems. */
  const seen = $derived<SeenDevicePins>(
    Object.fromEntries(
      Object.entries(shownPins).map(([device, known]) => [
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
  /** The devices' connections as the service reports them, only for the
   * profile chosen for the session (others are not connected). */
  const trackStatus = $derived(
    editingTrack !== null && editingTrack === chosenTrack ? deviceStatuses(devices, t) : undefined,
  );

  let editingRace = $state<string | null>(null);
  let race = $state<RaceForm>(newRaceForm());
  let raceTried = $state(false);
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

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** The lists as the service has them, what went wrong and what an
   * import did. */
  const lists = new ListPage(async () => {
    [tracks, races] = await Promise.all([api.tracks(), api.races()]);
  }, failed);

  void lists.change();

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
  let choices = $state<Record<string, ClashChoice | undefined>>({});
  /** The files of the import that are no profile of this kind, said. */
  let refusal: string | null = null;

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
    refusal =
      refused.length > 0 ? t('profiles.import_not_profile', { files: refused.join(', ') }) : null;
    lists.error = refusal;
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
    lists.error = importError(lists.error, lists.notice, refusal);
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
</script>

<svelte:document
  onvisibilitychange={() => {
    if (document.visibilityState === 'visible') shownAgain += 1;
  }}
/>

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
  <TrackProfileEditor
    {api}
    {t}
    {language}
    {onloginchange}
    title={editingTrack === null ? t('profiles.new_track') : t('profiles.edit_track')}
    {form}
    onsave={saveTrack}
    onback={onclose}
    bind:track
    bind:trackTab
    {trackTabList}
    knownPins={shownPins}
    {pinReader}
    {seen}
    {trackStatus}
    {shownTrackProblems}
    {savedTrackLogo}
    {trackLogo}
    {changeTrackLogo}
    bind:preparingLogo
    onerror={(text) => (lists.error = text)}
  />
{:else}
  <RaceProfileEditor
    {api}
    {t}
    {language}
    {devices}
    title={editingRace === null ? t('profiles.new_race') : t('profiles.edit_race')}
    {form}
    onsave={saveRace}
    onback={onclose}
    bind:race
    bind:raceTab
    {raceTried}
    {raceIssues}
  />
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
</style>
