<script lang="ts">
  // Setup's choice of the series and round the results saved go to: open
  // series only; without a round, the next round without a race. The
  // service keeps the choice with the setup choices and moves it on to
  // the next round once the chosen one has its race.

  import HelpTip from './HelpTip.svelte';
  import { failureText, type Api, type Series, type SeriesChoice } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { roundLabel } from './lib/series';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The choice as the snapshot has it. */
    choice: SeriesChoice | null;
    /** Why the choice failed; `null` once one worked. */
    onfailed: (text: string | null) => void;
    onloginchange: () => void;
  }

  let { api, t, choice, onfailed, onloginchange }: Props = $props();
  const id = $props.id();

  let list = $state<Series[]>([]);
  // Loaded again whenever the choice changes, so rounds made by a result
  // saved show.
  $effect(() => {
    void choice?.series;
    void choice?.round;
    api.seriesList().then(
      (found) => (list = found.filter((series) => !series.closed)),
      () => (list = []),
    );
  });

  const chosen = $derived(list.find((series) => series.id === choice?.series) ?? null);

  async function choose(next: SeriesChoice | null) {
    try {
      await api.chooseSeries(next);
      onfailed(null);
    } catch (problem) {
      onfailed(failureText(problem, t, onloginchange));
    }
  }
</script>

{#if list.length > 0 || choice}
  <!-- Each over the whole width: the names are too long for half a box. -->
  <div class="labelled full">
    <span class="with-help">
      <label for="{id}-series">{t('series.setup')}</label>
      <HelpTip {t} topic={t('series.setup')} text={t('series.setup_hint')} />
    </span>
    <select
      id="{id}-series"
      value={choice ? String(choice.series) : ''}
      onchange={(event) => {
        const value = event.currentTarget.value;
        void choose(value === '' ? null : { series: Number(value), round: null });
      }}
    >
      <option value="">{t('series.setup_none')}</option>
      {#each list as series (series.id)}
        <option value={String(series.id)}>{series.name}</option>
      {/each}
    </select>
  </div>
  {#if chosen && choice}
    <label class="full">
      <span>{t('series.setup_round')}</span>
      <select
        value={choice.round === null ? '' : String(choice.round)}
        onchange={(event) => {
          const value = event.currentTarget.value;
          void choose({ series: choice.series, round: value === '' ? null : Number(value) });
        }}
      >
        <option value="">{t('series.next_open_round')}</option>
        {#each chosen.rounds as round, index (round.id)}
          {#if round.race === null || round.id === choice.round}
            <option value={String(round.id)}>{roundLabel(round, index, t)}</option>
          {/if}
        {/each}
      </select>
    </label>
  {/if}
{/if}
