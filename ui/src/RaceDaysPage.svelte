<script lang="ts">
  // Series and race days on one page, in three tabs with paths of their
  // own: the dates (every race day, the one under way first), the series,
  // and the stored plans. Everyone reads; race control and administrators
  // plan, change and drive.
  import Import from '@lucide/svelte/icons/import';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import CertificatePrint from './CertificatePrint.svelte';
  import DayForm from './DayForm.svelte';
  import DayTable from './DayTable.svelte';
  import DayView from './DayView.svelte';
  import EveningStart from './EveningStart.svelte';
  import Notice from './Notice.svelte';
  import PlanForm from './PlanForm.svelte';
  import PlansTab from './PlansTab.svelte';
  import SeriesPackageImport from './seriesPackage/Import.svelte';
  import SeriesForm from './SeriesForm.svelte';
  import SeriesTable from './SeriesTable.svelte';
  import SeriesView from './SeriesView.svelte';
  import Tabs from './Tabs.svelte';
  import {
    failureText,
    type Api,
    type CertificateTexts,
    type Evening,
    type EveningDetail,
    type EveningTemplate,
    type PointsSchemes,
    type PrintSettings,
    type Role,
    type Series,
    type SeriesDetail,
  } from './lib/api';
  import { seriesCertificatesOf, seriesPodiumIndices, seriesTexts } from './lib/certificates';
  import { confirmDelete, confirmDeleteOr } from './lib/confirm';
  import {
    eveningCertificatesOf,
    eveningPodiumIndices,
    eveningTexts,
    openEvening,
    sectionTitle,
  } from './lib/evening';
  import type { Language, Translate } from './lib/i18n';
  import { EditorFill, ListPage } from './lib/listPage.svelte';
  import { raceDayTabs, type Editor, type RaceDayTab } from './lib/menu';
  import { can } from './lib/permissions';
  import { dayTrackLogo, loadPrintSettings, printTrackLogo } from './lib/printLogo';
  import type { Profile, RaceFile } from './lib/profiles';
  import type { Snapshot, Status } from './lib/protocol';
  import { dayGroups, dayTitle, mayCancel, UNPLANNED, type DayActs } from './lib/raceDay';
  import { seriesGroups } from './lib/series';
  import { ANY_SERIES } from './lib/seriesPackage';

  interface Props {
    api: Api;
    t: Translate;
    language: Language;
    role: Role | null;
    /** The tab shown, as the address names it. */
    tab: RaceDayTab;
    /** Shows another tab, as a new address. */
    ontab: (tab: RaceDayTab) => void;
    /** What the tab shows instead of its tables. */
    editor: Editor | null;
    /** Opens something of a tab (by default of the one shown). */
    onopen: (editor: Editor, tab?: RaceDayTab) => void;
    onclose: () => void;
    snapshot: Snapshot | null;
    status: Status | null;
    /** Whether the service waits in setup, so a package can be taken over;
     * `null` while it is not known yet. */
    inSetup: boolean | null;
    /** On to the race page, where a race day is driven. */
    onrace: () => void;
    onloginchange: () => void;
  }

  let {
    api,
    t,
    language,
    role,
    tab,
    ontab,
    editor,
    onopen,
    onclose,
    snapshot,
    status,
    inSetup,
    onrace,
    onloginchange,
  }: Props = $props();

  const mayEdit = $derived(can(role, 'manage_evenings') && can(role, 'manage_series'));

  let days = $state<Evening[]>([]);
  let series = $state<Series[]>([]);
  let templates = $state<EveningTemplate[]>([]);
  let schemes = $state<PointsSchemes>({ builtin: [], saved: [] });
  let races = $state<Profile<RaceFile>[]>([]);

  /** The day or the series read last, and the series of that day, for its
   * table. */
  let dayRead = $state.raw<EveningDetail | null>(null);
  let seriesRead = $state.raw<SeriesDetail | null>(null);
  let daySeries = $state.raw<SeriesDetail | null>(null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  const shownId = $derived(
    editor !== null && (editor.kind === 'view' || editor.kind === 'certificates')
      ? Number(editor.id)
      : null,
  );
  /** The day or the series shown (`view`, `certificates`), once read: only
   * the one the address names, never the one before. Between its page and
   * its certificates it stays. */
  const dayDetail = $derived(
    tab === 'dates' && shownId !== null && dayRead?.evening.id === shownId ? dayRead : null,
  );
  const seriesDetail = $derived(
    tab === 'series' && shownId !== null && seriesRead?.series.id === shownId ? seriesRead : null,
  );

  async function reload() {
    [days, series, templates, schemes, races] = await Promise.all([
      api.evenings(),
      api.seriesList(),
      api.eveningTemplates(),
      api.pointsSchemes(),
      // Only race control reads the profiles; the names are in the status.
      mayEdit ? api.races() : [],
    ]);
    // One not in the lists is unknown: its view closes (EditorFill).
    const id = shownId;
    if (id === null) return;
    if (tab === 'dates' && days.some((day) => day.id === id)) {
      const detail = await api.evening(id);
      const round = detail.evening.day.round;
      const its = round === null ? null : await api.series(round.series);
      // An answer that comes late does not take the place of another day's.
      if (tab !== 'dates' || shownId !== id) return;
      daySeries = its;
      dayRead = detail;
    } else if (tab === 'series' && series.some((one) => one.id === id)) {
      const detail = await api.series(id);
      if (tab === 'series' && shownId === id) seriesRead = detail;
    }
  }

  /** Everything as the service has it, and what went wrong. */
  const lists = new ListPage(reload, failed);

  // Everything anew whenever another part of the page shows; what the page
  // said stays (something unknown closes with an error). What was read of a
  // day or a series goes once the address names another or none, so that it
  // is not shown out of date later.
  let readFor = '';
  $effect(() => {
    void editor?.kind;
    const item = `${tab} ${shownId}`;
    if (item !== readFor) {
      readFor = item;
      dayRead = null;
      seriesRead = null;
    }
    void lists.refresh();
  });

  // And as the day under way goes on.
  const live = $derived(snapshot?.evening ?? null);
  const progress = $derived(
    live === null
      ? ''
      : [live.id, live.status, ...live.sections.map((section) => section.status)].join(),
  );
  let seen: string | null = null;
  $effect(() => {
    if (seen !== null && seen !== progress) void lists.refresh();
    seen = progress;
  });

  /** Where the logos of printouts are served (the chosen track profile's
   * too), read again whenever something else shows; `null` while not
   * known. */
  let printSettings = $state<PrintSettings | null>(null);
  $effect(() => {
    if (shownId === null) return;
    void loadPrintSettings(api).then((settings) => (printSettings = settings));
  });

  const tracks = $derived(status?.profiles.tracks ?? []);
  const trackName = (id: string) => tracks.find((track) => track.id === id)?.name ?? id;
  const raceName = (id: string) =>
    status?.profiles.races.find((race) => race.id === id)?.name ?? id;

  // ---- what the address names ----

  const editors = new EditorFill({
    unknown: () => {
      lists.error = t('table.not_found');
      onclose();
    },
  });
  $effect(() => {
    editors.follow(editor, lists.loaded, (shown) => {
      if (shown.kind === 'new') return true;
      if (shown.kind === 'start' && shown.id === UNPLANNED) return true;
      if (shown.kind === 'import' && shown.id === ANY_SERIES) return true;
      const list: readonly { id: number }[] =
        tab === 'dates' ? days : tab === 'series' ? series : templates;
      return list.some((each) => String(each.id) === shown.id);
    });
  });
  const named = $derived(
    editor !== null && editor.kind !== 'new' && editors.ready ? Number(editor.id) : null,
  );
  const formOpen = $derived(
    mayEdit && editors.ready && (editor?.kind === 'new' || editor?.kind === 'edit'),
  );
  /** Whether the package of a series is being taken over. */
  const taking = $derived(mayEdit && editors.ready && editor?.kind === 'import');
  /** Shows the series taken over: the page this came from, or its own. */
  async function openImported(id: number) {
    // One not in the lists yet would be unknown.
    await lists.refresh();
    if (id === named) onclose();
    else onopen({ kind: 'view', id: String(id) }, 'series');
  }
  /** The day about to begin; `null`: one nobody planned. */
  const starting = $derived.by(() => {
    if (editor?.kind !== 'start' || !mayEdit || !lists.loaded) return undefined;
    return editor.id === UNPLANNED ? null : days.find((day) => day.id === named);
  });

  // ---- race days ----

  const groups = $derived(dayGroups(days));
  /** While one is under way, no other begins or opens. */
  const busy = $derived(
    openEvening(snapshot) !== null || days.some((day) => day.status === 'under_way'),
  );
  const at = (row: { id: number }) => String(row.id);

  async function reopen(day: Pick<Evening, 'id'>, section: number | null = null) {
    if (await lists.change(() => api.reopenEvening(day.id, section))) onrace();
  }

  const cancel = (day: Evening) =>
    lists.change(() => api.cancelEvening(day.id, day.status !== 'cancelled'));

  async function removeDay(day: Evening) {
    const title = dayTitle(day, t);
    const round = day.day.round;
    const consequence =
      round !== null
        ? t('race_day.delete_from_series', { series: round.series_name })
        : t(day.started_at === null ? 'race_day.delete_planned' : 'evening.delete_consequence');
    // One of a series that only does not take place is better cancelled.
    const answer =
      round !== null && day.status === 'planned' && mayCancel(day)
        ? await confirmDeleteOr(t, title, consequence, t('race_day.cancel_instead'))
        : await confirmDelete(t, title, consequence);
    if (answer === 'other') {
      void cancel(day);
    } else if (answer) {
      const shown = tab === 'dates' && editor !== null;
      if ((await lists.change(() => api.deleteEvening(day.id))) && shown) onclose();
    }
  }

  const acts: DayActs = {
    drive: (day) =>
      day.status === 'under_way' ? onrace() : onopen({ kind: 'start', id: at(day) }, 'dates'),
    reopen: (day) => void reopen(day),
    view: (day) => onopen({ kind: 'view', id: at(day) }, 'dates'),
    edit: (day) => onopen({ kind: 'edit', id: at(day) }, 'dates'),
    cancel: (day) => void cancel(day),
    remove: (day) => void removeDay(day),
  };

  // ---- series and plans ----

  const seriesLists = $derived(seriesGroups(series));

  async function removeSeries(one: Series) {
    if (!(await confirmDelete(t, one.name, t('series.delete_consequence')))) return;
    if (await lists.change(() => api.deleteSeries(one.id))) onclose();
  }

  async function removePlan(template: EveningTemplate) {
    const consequence = t('evening.template_delete_consequence');
    if (!(await confirmDelete(t, template.name, consequence))) return;
    void lists.change(() => api.deleteEveningTemplate(template.id));
  }

  // ---- certificates ----

  /** What is printed: the day's or the series'. */
  const printed = $derived.by(() => {
    const day = dayDetail;
    if (day !== null) {
      const { sections, final_race: last } = day.overview;
      return {
        id: day.evening.id,
        title: dayTitle(day.evening, t),
        certificates: eveningCertificatesOf(day, language),
        podium: () => eveningPodiumIndices(day),
        subtitle: last === null ? '' : sectionTitle(sections[last], last, t),
        texts: () => eveningTexts(day, language, t),
      };
    }
    const one = seriesDetail;
    if (one === null) return null;
    return {
      id: one.series.id,
      title: one.series.name,
      certificates: seriesCertificatesOf(one, language),
      podium: () => seriesPodiumIndices(one),
      subtitle: t('series.standings'),
      texts: () => seriesTexts(one, language, t),
    };
  });
  let certificateTexts = $state<CertificateTexts>({
    event: '',
    location: '',
    date: '',
    signature: '',
  });
  $effect(() => {
    if (printed !== null) certificateTexts = printed.texts();
  });
</script>

<Notice notice={lists.message} overEditor={formOpen} />

{#if editor === null}
  <section class="list-page">
    <h2>{t('race_days.title')}</h2>
    <Tabs
      id="race-days"
      label={t('race_days.title')}
      tabs={raceDayTabs.map((id) => ({ id, label: t(`race_days.tab.${id}`) }))}
      bind:selected={() => tab, ontab}
    >
      <div class="tab-body">
        {#if tab === 'dates'}
          <DayTable
            days={groups.ahead}
            {acts}
            {mayEdit}
            {busy}
            {trackName}
            label={t('race_days.tab.dates')}
            empty={t('evening.none')}
            loading={!lists.loaded}
            toolbar={mayEdit ? newDay : undefined}
            {t}
            {language}
          />
          {#if groups.over.length > 0}
            <h3>{t('race_days.over')}</h3>
            <DayTable
              days={groups.over}
              {acts}
              {mayEdit}
              {busy}
              {trackName}
              label={t('race_days.over')}
              empty=""
              {t}
              {language}
            />
          {/if}
        {:else if tab === 'series'}
          <SeriesTable
            rows={seriesLists.open}
            {mayEdit}
            label={t('race_days.tab.series')}
            empty={t('series.none')}
            loading={!lists.loaded}
            withNew
            {onopen}
            onremove={removeSeries}
            {t}
          />
          {#if seriesLists.closed.length > 0}
            <h3>{t('series.closed_list')}</h3>
            <SeriesTable
              rows={seriesLists.closed}
              {mayEdit}
              label={t('series.closed_list')}
              empty=""
              {onopen}
              onremove={removeSeries}
              {t}
            />
          {/if}
        {:else}
          <PlansTab
            {templates}
            {raceName}
            {mayEdit}
            loading={!lists.loaded}
            {onopen}
            onremove={removePlan}
            {t}
          />
        {/if}
      </div>
    </Tabs>
  </section>
{:else if formOpen}
  {#key `${tab} ${named}`}
    {#if tab === 'dates'}
      <DayForm
        day={days.find((day) => day.id === named) ?? null}
        {api}
        {series}
        {templates}
        {races}
        {tracks}
        change={(work) => lists.change(work)}
        {failed}
        onback={onclose}
        {t}
      />
    {:else if tab === 'series'}
      <SeriesForm
        series={series.find((one) => one.id === named) ?? null}
        {api}
        {schemes}
        {templates}
        {races}
        {tracks}
        change={(work) => lists.change(work)}
        {failed}
        onerror={(text) => (lists.error = text)}
        onsaved={(id) => onopen({ kind: 'view', id: String(id) })}
        onback={onclose}
        {t}
      />
    {:else}
      <PlanForm
        template={templates.find((each) => each.id === named) ?? null}
        {api}
        {races}
        change={(work) => lists.change(work)}
        onerror={(text) => (lists.error = text)}
        onback={onclose}
        {t}
      />
    {/if}
  {/key}
{:else if starting !== undefined}
  {#key starting?.id}
    <EveningStart
      {api}
      {t}
      {language}
      day={starting}
      {snapshot}
      {status}
      onbegun={onrace}
      onback={onclose}
      {onloginchange}
    />
  {/key}
{:else if taking}
  <SeriesPackageImport
    {api}
    {t}
    {language}
    from={series.find((one) => one.id === named) ?? null}
    {inSetup}
    onseries={openImported}
    onback={onclose}
    {onloginchange}
  />
{:else if editor.kind === 'certificates' && printed !== null}
  <CertificatePrint
    {api}
    {t}
    {language}
    {role}
    title={printed.title}
    certificates={printed.certificates}
    podium={printed.podium}
    key={printed.id}
    bind:texts={certificateTexts}
    subtitle={printed.subtitle}
    trackLogo={dayDetail === null
      ? printTrackLogo(printSettings)
      : dayTrackLogo(printSettings, dayDetail)}
    onkeep={() => {}}
    onreset={() => printed && (certificateTexts = printed.texts())}
    resetDisabled={false}
    hint={t('certificates.not_saved')}
    onback={() => onopen({ kind: 'view', id: String(shownId) })}
    onfailed={(problem) => (lists.error = failed(problem))}
  />
{:else if dayDetail !== null}
  <DayView
    detail={dayDetail}
    series={daySeries}
    {live}
    {acts}
    {api}
    {mayEdit}
    {busy}
    {trackName}
    {raceName}
    {printSettings}
    onrepeat={(section) => dayDetail && void reopen(dayDetail.evening, section)}
    oncertificates={() => onopen({ kind: 'certificates', id: String(shownId) })}
    onseries={(id) => onopen({ kind: 'view', id: String(id) }, 'series')}
    onback={onclose}
    {t}
    {language}
  />
{:else if seriesDetail !== null}
  <SeriesView
    detail={seriesDetail}
    {days}
    {acts}
    {api}
    {mayEdit}
    {busy}
    {tracks}
    {raceName}
    {printSettings}
    change={(work) => lists.change(work)}
    {failed}
    onerror={(text) => (lists.error = text)}
    onedit={() => onopen({ kind: 'edit', id: String(shownId) })}
    oncertificates={() => onopen({ kind: 'certificates', id: String(shownId) })}
    onremove={() => seriesDetail && void removeSeries(seriesDetail.series)}
    onimport={() => onopen({ kind: 'import', id: String(shownId) })}
    onback={onclose}
    {t}
    {language}
  />
{/if}

{#snippet newDay()}
  <button
    disabled={busy}
    title={busy ? t('race_day.busy') : undefined}
    onclick={() => onopen({ kind: 'start', id: UNPLANNED })}
  >
    <Play />{t('race_day.drive_unplanned')}
  </button>
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Plus />{t('race_day.new')}
  </button>
  <button onclick={() => onopen({ kind: 'import', id: ANY_SERIES }, 'series')}>
    <Import />{t('series_package.import')}
  </button>
{/snippet}

<style>
  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .tab-body > h3 {
    margin-block: 8px 0;
  }
</style>
