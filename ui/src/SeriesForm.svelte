<script lang="ts">
  // A series in one form: its name and scoring, who drives in it regularly,
  // its plan and, for a new one, its dates. All race days follow the
  // drivers and the plan until they begin or have their own.
  import DatesFields from './DatesFields.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import EntrantsFields from './EntrantsFields.svelte';
  import HelpTip from './HelpTip.svelte';
  import PlanFields from './PlanFields.svelte';
  import SchemeFields from './SchemeFields.svelte';
  import type {
    Api,
    EveningTemplate,
    EveningTemplateSection,
    PointsSchemes,
    Series,
    SeriesInput,
    SeriesKind,
  } from './lib/api';
  import { EditorForm } from './lib/editorForm.svelte';
  import type { Translate } from './lib/i18n';
  import { limits } from './lib/limits';
  import type { Profile, RaceFile } from './lib/profiles';
  import type { EntrantInput } from './lib/protocol';
  import type { DateRow } from './lib/raceDay';
  import { RosterChoice } from './lib/rosterChoice.svelte';
  import { pointsFromText, pointsText, saveSeries } from './lib/series';

  let {
    series,
    api,
    schemes,
    templates,
    races,
    tracks,
    change,
    failed,
    onerror,
    onsaved,
    onback,
    t,
  }: {
    /** The one to change; `null`: a new one. */
    series: Series | null;
    api: Api;
    schemes: PointsSchemes;
    /** The stored plans. */
    templates: readonly EveningTemplate[];
    races: readonly Profile<RaceFile>[];
    tracks: readonly { id: string; name: string }[];
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    failed: (problem: unknown) => string;
    onerror: (text: string | null) => void;
    onsaved: (id: number) => void;
    onback: () => void;
    t: Translate;
  } = $props();

  const emptyInput = (): SeriesInput => ({
    name: '',
    kind: 'drivers',
    scheme: { points: [25, 18, 15, 12, 10, 8, 6, 4, 2, 1], linear: false },
    drop_results: 0,
    tie_break: 'places',
  });

  // The form is filled once, from the series as it opened.
  // svelte-ignore state_referenced_locally
  const start = series;
  let input = $state<SeriesInput>(
    start === null
      ? emptyInput()
      : {
          name: start.name,
          kind: start.kind,
          scheme: { ...start.scheme },
          drop_results: start.drop_results,
          tie_break: start.tie_break,
        },
  );
  let pointsTyped = $state(pointsText(start?.scheme.points ?? emptyInput().scheme.points ?? []));
  /** Who drives, apart for each kind, so that choosing the other kind and
   * back loses nobody. */
  let entrants = $state<Record<SeriesKind, EntrantInput[]>>({
    drivers: [],
    teams: [],
    ...(start ? { [start.kind]: start.entrants.map((each) => ({ ...each })) } : {}),
  });
  // svelte-ignore state_referenced_locally
  let plan = $state<EveningTemplateSection[]>(
    // With only one plan stored there is nothing to choose.
    (start?.plan ?? (templates.length === 1 ? templates[0].sections : [])).map((each) => ({
      ...each,
    })),
  );
  let dates = $state<DateRow[]>([]);
  const form = new EditorForm(() => [input, pointsTyped, entrants, plan, dates]);

  // svelte-ignore state_referenced_locally
  const choice = new RosterChoice(api, t, failed);
  void choice.load();

  const kind = $derived(input.kind ?? 'drivers');
  const typedPoints = $derived(pointsFromText(pointsTyped));
  const scoring = $derived(
    input.scheme.linear ? t('series.linear') : pointsText(typedPoints ?? []) || '–',
  );

  let savedId = 0;
  async function save(): Promise<boolean> {
    if (typedPoints === null) {
      onerror(t('series.points_invalid'));
      return false;
    }
    const body = { ...input, scheme: { ...input.scheme, points: typedPoints } };
    return change(async () => {
      const wanted = { input: body, entrants: entrants[kind], plan, dates };
      savedId = await saveSeries(api, start, wanted);
    });
  }
</script>

<EditorPanel
  {t}
  title={t(start === null ? 'series.new' : 'series.edit')}
  {form}
  onsave={save}
  onsaved={() => onsaved(savedId)}
  {onback}
>
  <div class="pair">
    <label>
      <span>{t('series.name')}</span>
      <input
        bind:value={input.name}
        required
        maxlength={limits.series_name_chars}
        autocomplete="off"
      />
    </label>
    <div class="labelled">
      <span class="with-help">
        <label for="series-kind">{t('series.kind')}</label>
        <HelpTip {t} topic={t('series.kind')} text={t('series.kind_hint')} />
      </span>
      <select id="series-kind" bind:value={input.kind}>
        <option value="drivers">{t('series.kind.drivers')}</option>
        <option value="teams">{t('series.kind.teams')}</option>
      </select>
    </div>
  </div>

  <details class="fold scoring">
    <summary>{t('series.scheme')}: <span class="muted">{scoring}</span></summary>
    <div class="fields-of">
      <SchemeFields bind:scheme={input.scheme} bind:pointsTyped {schemes} {api} {change} {t} />
      <div class="pair">
        <div class="labelled">
          <span class="with-help">
            <label for="series-drop">{t('series.drop_results')}</label>
            <HelpTip {t} topic={t('series.drop_results')} text={t('series.drop_hint')} />
          </span>
          <input
            id="series-drop"
            type="number"
            min="0"
            max={limits.series_drop_results}
            bind:value={input.drop_results}
          />
        </div>
        <label>
          <span>{t('series.tie_break')}</span>
          <select bind:value={input.tie_break}>
            <option value="places">{t('series.tie_break.places')}</option>
            <option value="last_round">{t('series.tie_break.last_round')}</option>
            <option value="shared">{t('series.tie_break.shared')}</option>
          </select>
        </label>
      </div>
    </div>
  </details>

  <fieldset>
    <legend>
      {t(kind === 'teams' ? 'series.regular_teams' : 'series.regular_drivers')}
      <HelpTip {t} text={t('series.regular_hint')} />
    </legend>
    {#key kind}
      <EntrantsFields
        bind:list={entrants[kind]}
        only={kind}
        {choice}
        empty={t('race_day.nobody_planned')}
        {t}
      />
    {/key}
  </fieldset>

  <fieldset>
    <legend>
      {t('race_day.plan')}
      <HelpTip {t} topic={t('race_day.plan')} text={t('series.plan_hint')} />
    </legend>
    <PlanFields bind:sections={plan} {races} {templates} {t} />
  </fieldset>

  {#if start === null}
    <fieldset>
      <legend>{t('race_days.title_days')}</legend>
      <DatesFields bind:rows={dates} {tracks} {t} />
    </fieldset>
  {/if}
</EditorPanel>

<style>
  .fields-of {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 12px;
  }
</style>
