<script lang="ts">
  // Taking a result of another installation into a series: the file, who
  // each of its drivers is here, and the race day it counts for.
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';
  import FilePicker from './FilePicker.svelte';
  import HelpTip from './HelpTip.svelte';
  import type { Api, ImportPreview, Series } from './lib/api';
  import { shownName, withPickNames } from './lib/driverNames';
  import { formatWhen } from './lib/format';
  import { filterDrivers } from './lib/guests';
  import type { Language, Translate } from './lib/i18n';
  import { withName } from './lib/results';
  import { roundLabel } from './lib/series';

  let {
    series,
    api,
    change,
    failed,
    onerror,
    t,
    language,
  }: {
    series: Series;
    api: Api;
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    failed: (problem: unknown) => string;
    onerror: (text: string | null) => void;
    t: Translate;
    language: Language;
  } = $props();

  let importFile = $state<unknown>(null);
  let preview = $state<ImportPreview | null>(null);
  /** Who each driver of the file is here: a driver's id, or `''` for a new
   * driver; `UNDECIDED` where several may be meant until one is chosen. */
  const UNDECIDED = 'undecided';
  let importDrivers = $state<Record<number, string>>({});
  let importRound = $state('');
  let localDrivers = $state<{ id: number; name: string; guest: boolean }[]>([]);
  /** Them as the lists show them: the regular ones, then the guests. */
  const localGroups = $derived(
    (
      [
        [t('roster.drivers'), filterDrivers(localDrivers, 'regular')],
        [t('guest.group'), filterDrivers(localDrivers, 'guests')],
      ] as const
    ).filter(([, drivers]) => drivers.length > 0),
  );

  async function pickImport(file: File) {
    onerror(null);
    try {
      const parsed: unknown = JSON.parse(await file.text());
      const [found, drivers] = await Promise.all([
        api.previewSeriesImport(series.id, parsed),
        api.drivers(),
      ]);
      importFile = parsed;
      preview = found;
      localDrivers = withPickNames(drivers);
      importDrivers = Object.fromEntries(
        found.drivers.map((driver) => [
          driver.key,
          driver.driver !== null
            ? String(driver.driver)
            : driver.same_name.length > 0
              ? UNDECIDED
              : '',
        ]),
      );
      importRound = '';
    } catch (problem) {
      onerror(
        problem instanceof SyntaxError ? t('api_error.invalid_result_file') : failed(problem),
      );
    }
  }

  const importUndecided = $derived(Object.values(importDrivers).includes(UNDECIDED));

  function cancelImport() {
    importFile = null;
    preview = null;
  }

  async function runImport() {
    if (preview === null || importUndecided) return;
    const file = importFile;
    const drivers = preview.drivers.map((driver) => ({
      key: driver.key,
      driver: importDrivers[driver.key] === '' ? null : Number(importDrivers[driver.key]),
    }));
    const round = importRound === '' ? null : Number(importRound);
    if (await change(() => api.importIntoSeries(series.id, file, drivers, round))) cancelImport();
  }
</script>

<section class="panel wide form no-print">
  <h3>{t('series.import')}<HelpTip {t} text={t('series.import_hint')} /></h3>
  {#if preview === null}
    <div>
      <FilePicker
        label={t('series.import_choose')}
        icon={Upload}
        accept=".json,application/json"
        onpick={(files) => void pickImport(files[0])}
      />
    </div>
  {:else}
    <p>
      {withName(
        preview.name,
        preview.slot === 'race' ? t('series.race_result') : t('series.qualifying_result'),
        t,
      )} ·
      {preview.track.name} ·
      {formatWhen(preview.started_at, language)}
    </p>
    <div class="table-frame">
      <table>
        <thead>
          <tr>
            <th>{t('series.import_in_file')}</th>
            <th>{t('series.import_here')}</th>
          </tr>
        </thead>
        <tbody>
          {#each preview.drivers as driver (driver.key)}
            <tr>
              <td>{shownName(driver)}</td>
              <td>
                <select bind:value={importDrivers[driver.key]} aria-label={t('series.import_here')}>
                  {#if driver.driver === null && driver.same_name.length > 0}
                    <option value={UNDECIDED} disabled>{t('clash.choose')}</option>
                  {/if}
                  <option value="">{t('series.import_new_driver')}</option>
                  {#each localGroups as [heading, drivers] (heading)}
                    <optgroup label={heading}>
                      {#each drivers as local (local.id)}
                        <option value={String(local.id)}>{local.name}</option>
                      {/each}
                    </optgroup>
                  {/each}
                </select>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <label>
      <span>{t('series.import_round')}</span>
      <select bind:value={importRound}>
        <option value="">{t('series.next_open_round')}</option>
        {#each series.rounds as round, index (round.id)}
          <option value={String(round.id)}>{roundLabel(round, index, t)}</option>
        {/each}
      </select>
    </label>
    {#if importUndecided}
      <p class="warning" role="status">{t('series.import_undecided')}</p>
    {/if}
    <div class="buttons">
      <button class="primary" disabled={importUndecided} onclick={runImport}>
        <Upload />{t('series.import_run')}
      </button>
      <button onclick={cancelImport}><X />{t('action.cancel')}</button>
    </div>
  {/if}
</section>
