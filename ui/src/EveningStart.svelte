<script lang="ts">
  // The attendance page of a race day ("Drive"): who is there, on which
  // track and by which plan, filled in as planned, with what does not fit
  // said before it begins. Beginning sets all of it up and goes to the race
  // page. What is changed here is of this day only. Also for a day nobody
  // planned: with who is in setup and the first stored plan.
  import Play from '@lucide/svelte/icons/play';
  import { untrack } from 'svelte';
  import EditorPanel from './EditorPanel.svelte';
  import EntrantsFields from './EntrantsFields.svelte';
  import HelpTip from './HelpTip.svelte';
  import PlanFields from './PlanFields.svelte';
  import {
    ApiError,
    failureText,
    type Api,
    type Evening,
    type EveningTemplate,
    type EveningTemplateSection,
  } from './lib/api';
  import { crewOf, presentOf } from './lib/entrantList';
  import { EditorForm } from './lib/editorForm.svelte';
  import { openEvening } from './lib/evening';
  import { formatDate } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { entrantInputs } from './lib/meeting';
  import type { Profile, RaceFile } from './lib/profiles';
  import type { EntrantInput, Snapshot, Status } from './lib/protocol';
  import {
    beginDay,
    canBegin,
    dayProblems,
    dayTitle,
    eveningName,
    nameOfPlan,
    placeOfRefusal,
    type DayPlace,
  } from './lib/raceDay';
  import { limits } from './lib/limits';
  import { RosterChoice } from './lib/rosterChoice.svelte';
  import { localDay } from './lib/statistics';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** `null`: one nobody planned. */
    day: Evening | null;
    snapshot: Snapshot | null;
    status: Status | null;
    /** The day began: on to the race page. */
    onbegun: () => void;
    onback: () => void;
    onloginchange: () => void;
  }

  let { api, t, language, day, snapshot, status, onbegun, onback, onloginchange }: Props = $props();

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);
  // svelte-ignore state_referenced_locally
  const choice = new RosterChoice(api, t, failed);

  /** What a day nobody planned is called; empty: as its plan. */
  let name = $state('');
  let list = $state<EntrantInput[]>([]);
  let absent = $state<number[]>([]);
  let track = $state('');
  let plan = $state<EveningTemplateSection[]>([]);
  let planned = $state<number[]>([]);
  const form = new EditorForm(() => [name, list, absent, track, plan]);

  let races = $state<Profile<RaceFile>[]>([]);
  let tracks = $state<{ id: string; name: string; lanes: number }[]>([]);
  let templates = $state<EveningTemplate[]>([]);
  let loaded = $state(false);
  let loadError = $state<string | null>(null);
  /** What the service refused, and where it belongs. */
  let refusal = $state<{ place: DayPlace | null; text: string } | null>(null);

  /** Fills the form as the day is planned: whoever and whatever is not
   * planned is as chosen in setup now, as the service would take it. */
  async function load() {
    try {
      const [profiles, found, plans] = await Promise.all([
        api.races(),
        api.tracks(),
        api.eveningTemplates(),
        choice.load(),
      ]);
      races = profiles;
      tracks = found.map(({ id, profile }) => ({
        id,
        name: profile.name,
        lanes: profile.lanes.length,
      }));
      templates = plans;
      const { entrants = [], own_entrants = false } = day?.day ?? {};
      const nobodyPlanned = entrants.length === 0 && !own_entrants;
      list = nobodyPlanned ? entrantInputs(status?.field ?? []) : entrants.map((e) => ({ ...e }));
      planned = list.map((entrant) => entrant.driver);
      track = day?.day.track ?? snapshot?.track.id ?? tracks[0]?.id ?? '';
      const sections = day === null ? (plans[0]?.sections ?? []) : day.day.plan;
      plan = sections.map((section) => ({ ...section }));
      loaded = true;
      void form.filled();
    } catch (problem) {
      loadError = failed(problem);
    }
  }
  /** Once what setup has now is known. */
  let begun = false;
  $effect(() => {
    if (begun || snapshot === null || status === null) return;
    begun = true;
    untrack(() => void load());
  });

  const present = $derived(presentOf(list, absent));
  const problems = $derived(
    dayProblems(
      {
        entrants: present,
        plan,
        races,
        track,
        tracks,
        series: day?.day.round?.kind ?? null,
      },
      t,
    ),
  );
  const unsettled = $derived([
    ...new Set(problems.filter((each) => each.blocks).map((each) => each.place)),
  ]);

  const other = $derived(openEvening(snapshot));
  /** Why no day can begin now, whatever is chosen here. */
  const held = $derived(
    day !== null && day.status !== 'planned'
      ? t('race_day.not_planned')
      : other !== null
        ? t('race_day.other_open', { name: eveningName(other, t) })
        : snapshot !== null && (snapshot.state !== 'setup' || status?.recovery)
          ? t('race_day.under_way')
          : null,
  );

  const heading = $derived(
    day === null
      ? t('race_day.begin')
      : [t('race_day.begin'), dayTitle(day, t)].join(': ') +
          (day.day.date === null ? '' : ` · ${formatDate(day.day.date, language, 'weekday')}`),
  );

  const plansName = $derived(nameOfPlan(plan, templates, t));

  async function begin(): Promise<boolean> {
    refusal = null;
    try {
      const fresh = { name: name.trim() || plansName, date: localDay(new Date().toISOString()) };
      await beginDay(api, day, { track, entrants: present, plan }, fresh);
      return true;
    } catch (problem) {
      const place = problem instanceof ApiError ? placeOfRefusal(problem.code) : null;
      refusal = { place, text: failed(problem) };
      return false;
    }
  }

  // What was refused is not so any more once something is changed.
  $effect(() => {
    void JSON.stringify([list, absent, track, plan]);
    refusal = null;
  });
</script>

{#snippet said(place: DayPlace)}
  {@const here = problems.filter((each) => each.place === place)}
  {@const blocking = here.filter((each) => each.blocks).map((each) => each.text)}
  {@const warnings = here.filter((each) => !each.blocks).map((each) => each.text)}
  {@const refused = refusal?.place === place ? [refusal.text] : []}
  {#if blocking.length + refused.length > 0}
    <ul class="error" role="alert">
      {#each [...blocking, ...refused] as text (text)}<li>{text}</li>{/each}
    </ul>
  {/if}
  {#if warnings.length > 0}
    <ul class="warning" role="status">
      {#each warnings as text (text)}<li>{text}</li>{/each}
    </ul>
  {/if}
{/snippet}

<EditorPanel
  {t}
  title={heading}
  {form}
  onsave={begin}
  onsaved={onbegun}
  saveLabel={t('race_day.begin')}
  saveIcon={Play}
  saveDisabled={!loaded || held !== null || !canBegin(problems)}
  novalidate
  {onback}
>
  {#if held}<p class="warning" role="status">{held}</p>{/if}
  {#if loadError}
    <p class="error" role="alert">{loadError}</p>
  {:else if !loaded}
    <p class="muted" role="status">{t('state.loading')}</p>
  {:else}
    {#if day === null}
      <label class="name">
        <span>{t('evening.name')}</span>
        <input
          bind:value={name}
          placeholder={plansName}
          maxlength={limits.evening_name_chars}
          autocomplete="off"
        />
      </label>
    {/if}
    <fieldset>
      <legend>
        {t('race_day.who')}
        <span class="muted">
          {t('race_day.count', {
            there: present.flatMap(crewOf).length,
            all: list.flatMap(crewOf).length,
          })}
        </span>
        <HelpTip {t} topic={t('race_day.who')} text={t('race_day.who_hint')} />
      </legend>
      <EntrantsFields
        bind:list
        bind:absent
        {planned}
        only={day?.day.round?.kind ?? null}
        {choice}
        empty={t('race_day.nobody_planned')}
        {t}
      />
      {@render said('drivers')}
    </fieldset>

    <fieldset>
      <legend>{t('race_day.track')}</legend>
      <select
        class="track"
        bind:value={track}
        aria-label={t('race_day.track')}
        aria-invalid={problems.some((each) => each.place === 'track')}
      >
        {#if !tracks.some((each) => each.id === track)}
          <option value={track} disabled>{track || t('race_day.pick_track')}</option>
        {/if}
        {#each tracks as each (each.id)}
          <option value={each.id}>{each.name}</option>
        {/each}
      </select>
      {#if day?.day.foreign_track}
        <p class="hint">
          {t('race_day.planned_elsewhere', { track: day.day.foreign_track.name })}
        </p>
      {/if}
      {@render said('track')}
    </fieldset>

    <fieldset>
      <legend>
        {t('race_day.plan')}
        <HelpTip {t} topic={t('race_day.plan')} text={t('race_day.plan_hint')} />
      </legend>
      <PlanFields bind:sections={plan} {races} {templates} {t} />
      {@render said('plan')}
    </fieldset>

    {#if refusal !== null && refusal.place === null}
      <p class="error" role="alert">{refusal.text}</p>
    {/if}
    {#if unsettled.length > 0}
      <p class="hint" role="status">
        {t('race_day.not_yet', {
          places: unsettled.map((place) => t(`race_day.place.${place}`)).join(', '),
        })}
      </p>
    {/if}
  {/if}
</EditorPanel>

<style>
  .track,
  .name {
    max-width: 30em;
  }
</style>
