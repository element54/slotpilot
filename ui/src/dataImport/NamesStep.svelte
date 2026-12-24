<script lang="ts">
  // The fourth step of a data import: what becomes of each name of the
  // source, which knows no difference between drivers and teams, and of
  // its tracks; and whether to take its records and race series.
  import DataTable from '../DataTable.svelte';
  import HelpTip from '../HelpTip.svelte';
  import PickBox from '../PickBox.svelte';
  import type { Driver, NameTarget, SourceName, SourceTrack, Team, TrackTarget } from '../lib/api';
  import {
    countsForRecords,
    lapTimeMs,
    namesToJoin,
    namesToMap,
    nameSource,
    nameTarget,
    seriesPossible,
    trackTarget,
    tracksToMap,
  } from '../lib/dataImport';
  import { trackFacts } from '../lib/dataImportTexts';
  import type { ImportWizard } from '../lib/dataImportWizard.svelte';
  import { formatNumber, localDecimal } from '../lib/format';
  import type { Language, Translate } from '../lib/i18n';
  import type { Column } from '../lib/table';

  let {
    t,
    language,
    wizard,
    drivers,
    teams,
    tracks,
  }: {
    t: Translate;
    language: Language;
    wizard: ImportWizard;
    /** What is in SlotPilot already, to map to. */
    drivers: readonly Driver[];
    teams: readonly Team[];
    tracks: readonly { id: string; name: string }[];
  } = $props();

  const id = $props.id();
  const draft = $derived(wizard.draft);
  const names = $derived(wizard.content?.names ?? []);
  let onlyGuessed = $state(false);
  // Whether a name is known does not change while it is mapped, so no row
  // goes away under the mouse.
  const rows = $derived(
    namesToMap(draft, names, wizard.preview?.names ?? []).filter(
      (name) => !onlyGuessed || !name.known,
    ),
  );

  const years = (name: SourceName) =>
    [...new Set([name.first_day?.slice(0, 4), name.last_day?.slice(0, 4)])]
      .filter((year) => year !== undefined)
      .join('–');

  const columns = $derived<Column<SourceName>[]>([
    { id: 'name', label: t('data_import.names.name'), sort: (name) => name.name },
    { id: 'becomes', label: t('data_import.names.becomes') },
    { id: 'basis', label: t('data_import.names.basis') },
    {
      id: 'starts',
      label: t('data_import.names.starts'),
      sort: (name) => name.starts,
      numeric: true,
    },
    { id: 'laps', label: t('data_import.names.laps'), sort: (name) => name.laps, numeric: true },
    { id: 'years', label: t('data_import.names.years'), sort: (name) => name.last_day ?? '' },
  ]);

  const here = $derived([
    ...drivers.map((driver) => ({
      value: `driver ${driver.id}`,
      text: driver.name,
      group: t('data_import.names.as.driver'),
    })),
    ...teams.map((team) => ({
      value: `team ${team.id}`,
      text: team.name,
      group: t('data_import.names.as.team'),
    })),
  ]);

  const offered = ['driver', 'team', 'same_as', 'existing', 'leave_out'] as const;
  type Offered = (typeof offered)[number];
  const kindOf = (target: NameTarget): Offered =>
    target.as === 'existing_driver' || target.as === 'existing_team' ? 'existing' : target.as;
  /** Whom a target names, as a value of the field to pick from. */
  const whom = (target: NameTarget): string => {
    if (target.as === 'same_as') return target.name;
    if (target.as === 'existing_driver' && target.driver !== 0) return `driver ${target.driver}`;
    return target.as === 'existing_team' ? `team ${target.team}` : '';
  };

  const setName = (name: SourceName, target: NameTarget) =>
    wizard.choose({ names: { ...draft.names, [name.key]: target } });

  function setKind(name: SourceName, kind: Offered) {
    if (kind === 'same_as') setName(name, { as: 'same_as', name: '' });
    else if (kind === 'existing') setName(name, { as: 'existing_driver', driver: 0 });
    else setName(name, { as: kind });
  }

  function setExisting(name: SourceName, value: string) {
    const [kind, number] = value.split(' ');
    const of = Number(number);
    setName(
      name,
      kind === 'team' ? { as: 'existing_team', team: of } : { as: 'existing_driver', driver: of },
    );
  }

  const trackValue = (target: TrackTarget) =>
    target.as === 'existing' ? `existing ${target.track}` : target.as;

  function setTrack(track: SourceTrack, value: string) {
    const target: TrackTarget = value.startsWith('existing ')
      ? { as: 'existing', track: value.slice('existing '.length) }
      : { as: value === 'new' ? 'new' : 'name_only' };
    wizard.choose({ tracks: { ...draft.tracks, [track.key]: target } });
  }

  function setRecords(track: SourceTrack, on: boolean) {
    const records = { ...draft.records };
    if (on) {
      const least = track.min_lap_ms ? String(track.min_lap_ms / 1000) : '';
      records[track.key] = localDecimal(least, language);
    } else {
      delete records[track.key];
    }
    wizard.choose({ records });
  }

  const mapped = $derived(tracksToMap(wizard.content?.tracks ?? []));
  const makesTracks = $derived(draft.kinds.includes('tracks'));
  const canSeries = $derived(wizard.format !== null && seriesPossible(draft, wizard.format));
</script>

<section>
  <h3>{t('data_import.names.title')}</h3>
  <p class="hint">{t('data_import.names.hint')} {t('data_import.names.unnamed')}</p>
  {#snippet filter()}
    <label class="check">
      <input type="checkbox" bind:checked={onlyGuessed} />
      <span>{t('data_import.names.only_guessed')}</span>
    </label>
  {/snippet}
  <DataTable
    {rows}
    {columns}
    key={(name) => name.key}
    {t}
    {filter}
    label={t('data_import.names.title')}
    empty={t('data_import.names.none')}
    loading={wizard.preview === null && wizard.previewing}
    initialSort={{ column: 'starts', direction: 'desc' }}
  >
    {#snippet cell(name, column)}
      {#if column.id === 'name'}
        <strong>{name.name}</strong>
        {#if name.full_name && name.full_name !== name.name}
          <span class="cell-detail">{name.full_name}</span>
        {/if}
      {:else if column.id === 'becomes'}
        {@const target = nameTarget(draft, name)}
        <div class="becomes">
          <select
            aria-label={t('data_import.names.becomes_of', { name: name.name })}
            value={kindOf(target)}
            onchange={(event) => setKind(name, event.currentTarget.value as Offered)}
          >
            {#each offered as kind (kind)}
              {#if (kind !== 'existing' || here.length > 0 || kindOf(target) === kind) && (kind !== 'same_as' || kindOf(target) === kind || namesToJoin(draft, names, name).length > 0)}
                <option value={kind}>{t(`data_import.names.as.${kind}`)}</option>
              {/if}
            {/each}
          </select>
          {#if target.as === 'same_as'}
            <PickBox
              {t}
              value={whom(target)}
              entries={namesToJoin(draft, names, name)
                .map((other) => ({ value: other.key, text: other.name }))
                .sort((a, b) => a.text.localeCompare(b.text, language))}
              label={t('data_import.names.pick_name')}
              placeholder={t('data_import.names.pick_name')}
              onchange={(key) => setName(name, { as: 'same_as', name: key })}
            />
          {:else if kindOf(target) === 'existing'}
            <PickBox
              {t}
              value={whom(target)}
              entries={here}
              label={t('data_import.names.pick_existing')}
              placeholder={t('data_import.names.pick_existing')}
              onchange={(value) => setExisting(name, value)}
            />
          {/if}
        </div>
      {:else if column.id === 'basis'}
        {@const source = nameSource(draft, name)}
        <span class="tag {source}">{t(`data_import.source_of.${source}`)}</span>
        {#if source === 'guessed' && name.hints.length > 0}
          <span class="cell-detail">
            {name.hints.map((hint) => t(`data_import.hint.${hint}`)).join(', ')}
          </span>
        {/if}
      {:else if column.id === 'years'}
        <span class="years">{years(name)}</span>
      {:else}
        {formatNumber(column.id === 'starts' ? name.starts : name.laps, language)}
      {/if}
    {/snippet}
  </DataTable>
</section>

{#if mapped.length > 0}
  <section>
    <h3>{t('data_import.tracks.title')}</h3>
    {#if makesTracks}
      <p class="hint">{t('data_import.tracks.new_hint')}</p>
    {:else}
      <p class="hint">{t('data_import.tracks.no_kind')}</p>
    {/if}
    {#each mapped as track, index (track.key)}
      {@const target = trackTarget(draft, track)}
      {@const counts = countsForRecords(draft, track)}
      <fieldset>
        <legend>{track.name}</legend>
        <p class="muted">{trackFacts(t, language, track)}</p>
        <label class="target">
          <span>{t('data_import.tracks.becomes')}</span>
          <select
            aria-label={t('data_import.tracks.becomes_of', { name: track.name })}
            value={trackValue(target)}
            onchange={(event) => setTrack(track, event.currentTarget.value)}
          >
            <option value="new" disabled={!track.clear || !makesTracks}>
              {t('data_import.tracks.as.new')}
            </option>
            <option value="name_only">{t('data_import.tracks.as.name_only')}</option>
            {#if tracks.length > 0}
              <optgroup label={t('data_import.tracks.existing')}>
                {#each tracks as own (own.id)}
                  <option value="existing {own.id}">{own.name}</option>
                {/each}
              </optgroup>
            {/if}
          </select>
        </label>
        {#if !track.clear}
          <p class="hint">{t('data_import.tracks.not_clear')}</p>
        {/if}
        <div class="with-help">
          <label class="check">
            <input
              type="checkbox"
              role="switch"
              checked={counts}
              disabled={target.as === 'name_only'}
              onchange={(event) => setRecords(track, event.currentTarget.checked)}
            />
            <span>{t('data_import.tracks.records')}</span>
          </label>
          <HelpTip
            {t}
            topic={t('data_import.tracks.records')}
            text={`${t('data_import.tracks.records_help')}\n${t('data_import.tracks.records_need')}`}
          />
        </div>
        {#if counts}
          {@const wrong = lapTimeMs(draft.records[track.key]) === null}
          <label class="target">
            <span>{t('data_import.tracks.credible')}</span>
            <input
              id="{id}-lap-{index}"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              value={draft.records[track.key]}
              aria-invalid={wrong || undefined}
              oninput={(event) =>
                wizard.choose({
                  records: { ...draft.records, [track.key]: event.currentTarget.value },
                })}
            />
          </label>
        {/if}
      </fieldset>
    {/each}
  </section>
{/if}

{#if wizard.format?.delivers.includes('series')}
  <section>
    <h3>{t('data_import.series.title')}</h3>
    <div class="with-help">
      <label class="check">
        <input
          type="checkbox"
          role="switch"
          checked={canSeries && draft.kinds.includes('series')}
          disabled={!canSeries}
          onchange={(event) =>
            wizard.choose({
              kinds: event.currentTarget.checked
                ? [...draft.kinds, 'series']
                : draft.kinds.filter((kind) => kind !== 'series'),
            })}
        />
        <span>{t('data_import.series.take')}</span>
      </label>
      <HelpTip {t} topic={t('data_import.series.take')} text={t('data_import.series.help')} />
    </div>
    {#if !canSeries}
      <p class="hint">{t('data_import.series.need')}</p>
    {/if}
  </section>
{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  h3 {
    margin: 4px 0 0;
  }

  .becomes {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 190px;
  }

  @media (max-width: 600px) {
    .becomes {
      width: 150px;
      min-width: 0;
    }

    .becomes > :global(*) {
      min-width: 0;
      max-width: 100%;
    }
  }

  .target {
    max-width: 380px;
  }

  .years {
    white-space: nowrap;
  }

  /* A guess stands out, so it is looked at. */
  .tag.guessed {
    border-color: var(--fuel-low);
    color: var(--fg);
  }

  .tag.chosen {
    border-color: var(--accent);
    color: var(--fg);
  }
</style>
