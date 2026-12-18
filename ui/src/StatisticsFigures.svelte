<script lang="ts">
  // The key figures of a driver, car or team as tiles: races, wins,
  // podiums, disqualifications and laps, with how many of them a driver
  // drove in a team, and the best and mean reaction time at the start if
  // there are any.
  import type { StatisticsFigures } from './lib/api';
  import HelpTip from './HelpTip.svelte';
  import type { Translate } from './lib/i18n';
  import { reactionTiles } from './lib/statistics';

  let {
    figures,
    teams = false,
    t,
  }: {
    figures: StatisticsFigures;
    /** Say how many were in a team (for drivers). */
    teams?: boolean;
    t: Translate;
  } = $props();

  const counts = $derived([
    {
      id: 'races',
      value: figures.races,
      inTeam: figures.races_in_team,
      hint: t('statistics.races_hint'),
    },
    {
      id: 'wins',
      value: figures.wins,
      inTeam: figures.wins_in_team,
      hint: t('statistics.wins_hint'),
    },
    {
      id: 'podiums',
      value: figures.podiums,
      inTeam: figures.podiums_in_team,
      hint: t('statistics.wins_hint'),
    },
    { id: 'disqualified', value: figures.disqualified, inTeam: 0, hint: '' },
    { id: 'laps', value: figures.laps, inTeam: 0, hint: t('statistics.laps_hint') },
  ] as const);

  const tiles: {
    id: string;
    label: string;
    value: number | string;
    inTeam: number;
    hint: string;
  }[] = $derived([
    ...counts.map((tile) => ({ ...tile, label: t(`statistics.column.${tile.id}`) })),
    ...reactionTiles(figures).map((tile) => ({
      id: `reaction_${tile.id}`,
      label: t(`statistics.reaction.${tile.id}`),
      value: tile.value,
      inTeam: 0,
      hint: t('statistics.reaction.hint'),
    })),
  ]);
</script>

<dl class="figures">
  {#each tiles as tile (tile.id)}
    <div>
      <dt>
        {tile.label}{#if tile.hint}<HelpTip {t} topic={tile.label} text={tile.hint} />{/if}
      </dt>
      <dd class="mono">{tile.value}</dd>
      {#if teams && tile.inTeam > 0}
        <dd class="muted in-team">{t('statistics.in_team', { count: tile.inTeam })}</dd>
      {/if}
    </div>
  {/each}
</dl>

<style>
  .figures {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(130px, 1fr));
    gap: 12px;
    margin: 0;
  }

  .figures > div {
    padding: 12px 16px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
  }

  dt {
    color: var(--muted);
    font-size: var(--text-md);
    font-weight: 600;
  }

  dd {
    margin: 0;
    font-size: var(--text-3xl);
    font-weight: 700;
  }

  dd.in-team {
    font-size: var(--text-sm);
    font-weight: 400;
  }
</style>
