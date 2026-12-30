<script lang="ts">
  // A single race day: planned anew, or changed. In a series it has the
  // drivers and the plan of the series unless it has its own; once it
  // began, both stay as they are.
  import EditorPanel from './EditorPanel.svelte';
  import EntrantsFields from './EntrantsFields.svelte';
  import PlanFields from './PlanFields.svelte';
  import type { Api, Evening, EveningTemplate, EveningTemplateSection, Series } from './lib/api';
  import { EditorForm } from './lib/editorForm.svelte';
  import type { Translate } from './lib/i18n';
  import { limits } from './lib/limits';
  import type { Profile, RaceFile } from './lib/profiles';
  import type { EntrantInput } from './lib/protocol';
  import { foreignChoice, saveDay, trackChoice, trackInput } from './lib/raceDay';
  import { RosterChoice } from './lib/rosterChoice.svelte';
  import { localDay } from './lib/statistics';

  let {
    day,
    api,
    series,
    templates,
    races,
    tracks,
    change,
    failed,
    onback,
    t,
  }: {
    /** The one to change; `null`: a new one. */
    day: Evening | null;
    api: Api;
    /** Every series; a day goes only into an open one. */
    series: readonly Series[];
    templates: readonly EveningTemplate[];
    races: readonly Profile<RaceFile>[];
    tracks: readonly { id: string; name: string }[];
    change: (work: () => Promise<unknown>) => Promise<boolean>;
    failed: (problem: unknown) => string;
    onback: () => void;
    t: Translate;
  } = $props();

  // The form is filled once, from the day as it opened.
  // svelte-ignore state_referenced_locally
  const start = day;
  /** The track of another installation it is on: to keep or replace. */
  const foreign = start?.day.foreign_track ?? null;
  const begun = start !== null && start.started_at !== null;
  let name = $state(start?.name ?? '');
  let date = $state(start === null ? localDay(new Date().toISOString()) : (start.day.date ?? ''));
  let track = $state(start === null ? '' : trackChoice(start));
  let inSeries = $state(start?.day.round ? String(start.day.round.series) : '');
  let ownEntrants = $state(start?.day.own_entrants ?? false);
  let ownPlan = $state(start?.day.own_plan ?? false);
  let entrants = $state<EntrantInput[]>((start?.day.entrants ?? []).map((each) => ({ ...each })));
  // svelte-ignore state_referenced_locally
  let plan = $state<EveningTemplateSection[]>(
    (start?.day.plan ?? (templates.length === 1 ? templates[0].sections : [])).map((each) => ({
      ...each,
    })),
  );
  const form = new EditorForm(() => [
    name,
    date,
    track,
    inSeries,
    ownEntrants,
    ownPlan,
    entrants,
    plan,
  ]);

  // svelte-ignore state_referenced_locally
  const choice = new RosterChoice(api, t, failed);
  if (!begun) void choice.load();

  const open = $derived(series.filter((each) => !each.closed || String(each.id) === inSeries));
  const chosen = $derived(series.find((each) => String(each.id) === inSeries) ?? null);

  /** The series' own, to change for this day. */
  function takeEntrants() {
    if (ownEntrants && chosen) entrants = chosen.entrants.map((each) => ({ ...each }));
  }
  function takePlan() {
    if (ownPlan && chosen) plan = chosen.plan.map((each) => ({ ...each }));
  }

  function save(): Promise<boolean> {
    const own = {
      entrants: chosen && !ownEntrants ? null : entrants,
      plan: chosen && !ownPlan ? null : plan,
    };
    const input = {
      name: name.trim(),
      date: date || null,
      ...trackInput(track),
      ...(begun ? {} : own),
    };
    return change(() => saveDay(api, start, chosen?.id ?? null, input));
  }
</script>

<EditorPanel
  {t}
  title={t(start === null ? 'race_day.new' : 'race_day.edit')}
  {form}
  onsave={save}
  {onback}
>
  <div class="pair">
    <label>
      <span>{chosen ? t('race_day.own_name') : t('evening.name')}</span>
      <input
        bind:value={name}
        required={chosen === null}
        placeholder={chosen && start?.day.round?.series === chosen.id
          ? t('series.round_number', { number: start.day.round.number })
          : undefined}
        maxlength={limits.evening_name_chars}
        autocomplete="off"
      />
    </label>
    <label>
      <span>{t('race_day.date')}</span>
      <input type="date" bind:value={date} />
    </label>
  </div>
  <div class="pair">
    <label>
      <span>{t('race_day.track')}</span>
      <select bind:value={track}>
        <option value="">{t('race_day.any_track')}</option>
        {#each tracks as each (each.id)}
          <option value={each.id}>{each.name}</option>
        {/each}
        {#if foreign !== null}
          <option value={foreignChoice(foreign.uuid)}>
            {t('race_day.foreign_track', { name: foreign.name })}
          </option>
        {/if}
        {#if track !== '' && (foreign === null || track !== foreignChoice(foreign.uuid)) && !tracks.some((each) => each.id === track)}
          <option value={track}>{track}</option>
        {/if}
      </select>
    </label>
    <label>
      <span>{t('series.assigned')}</span>
      <select bind:value={inSeries}>
        <option value="">{t('race_day.no_series')}</option>
        {#each open as each (each.id)}
          <option value={String(each.id)}>{each.name}</option>
        {/each}
      </select>
    </label>
  </div>

  {#if begun}
    <p class="hint">{t('race_day.begun_hint')}</p>
  {:else}
    <fieldset>
      <legend>{t('race_day.place.drivers')}</legend>
      {#if chosen}
        <label class="check">
          <input type="checkbox" bind:checked={ownEntrants} onchange={takeEntrants} />
          {t('race_day.own_entrants')}
        </label>
      {/if}
      {#if !chosen || ownEntrants}
        <EntrantsFields
          bind:list={entrants}
          only={chosen?.kind ?? null}
          {choice}
          empty={t('race_day.nobody_planned')}
          {t}
        />
      {/if}
    </fieldset>
    <fieldset>
      <legend>{t('race_day.plan')}</legend>
      {#if chosen}
        <label class="check">
          <input type="checkbox" bind:checked={ownPlan} onchange={takePlan} />
          {t('race_day.own_plan')}
        </label>
      {/if}
      {#if !chosen || ownPlan}
        <PlanFields bind:sections={plan} {races} {templates} {t} />
      {/if}
    </fieldset>
  {/if}
</EditorPanel>
