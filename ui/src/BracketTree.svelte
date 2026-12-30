<script lang="ts">
  // A tournament bracket: a column per round, from the first to the final,
  // the match for third place under the final. Each duel shows its two
  // sides with their seed and the laps and time of both runs added up, the
  // winner marked, and where it stands (next, under way, won without a
  // race). Race control and the results page show it in the app's look;
  // the race views (`display`) in theirs, scaled with the screen (--v).
  import type { BracketColumn, BracketDuel } from './lib/bracket';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';

  let {
    columns,
    display = false,
    scrolls = false,
    t,
  }: {
    columns: BracketColumn[];
    display?: boolean;
    /** Whether a display may be taller than its room on a phone, which
     * then scrolls: a screen of its own, not a field of a layout. */
    scrolls?: boolean;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  /** The most duels in one column, which a display fits in its height. */
  const rows = $derived(Math.max(1, ...columns.map((column) => column.duels.length)));

  /** What the badge of a duel says, if anything. */
  function badge(duel: BracketDuel): string | null {
    const run = duel.run === null ? '' : ` · ${t('bracket.run', { run: duel.run })}`;
    switch (duel.status) {
      case 'next':
        return t('meeting.status.next') + run;
      case 'driving':
        return t('meeting.status.driving') + run;
      case 'walkover':
        return t('bracket.walkover');
      default:
        return null;
    }
  }
</script>

<div class="bracket" class:display class:scrolls style:--rows={rows}>
  {#each columns as column, round (round)}
    <section class="round">
      <h3>{t(column.title.key, column.title.params)}</h3>
      <div class="duels">
        {#each column.duels as duel (duel.index)}
          {@const text = badge(duel)}
          <article class="duel duel-{duel.status}">
            {#if duel.thirdPlace}<div class="duel-title">{t('bracket.third_place')}</div>{/if}
            {#each duel.sides as side, index (index)}
              {#if side.kind === 'entrant'}
                <div
                  class="side"
                  class:won={side.won}
                  class:lost={duel.status === 'driven' && !side.won}
                >
                  <span class="seed mono" title={t('bracket.seed', { seed: side.seed })}>
                    {side.seed}
                  </span>
                  <span class="name">
                    {side.name}
                    {#if side.disqualified}
                      <span class="muted">({t('penalty.badge.disqualified')})</span>
                    {/if}
                  </span>
                  {#if side.laps !== null}
                    <span class="mono figures">
                      {side.laps}
                      <span class="time">· {formatLapTime(side.timeMs)}</span>
                    </span>
                  {/if}
                </div>
              {:else}
                <div class="side empty">
                  <span class="seed"></span>
                  <span class="name">
                    {t(side.kind === 'bye' ? 'bracket.bye' : 'bracket.open')}
                  </span>
                </div>
              {/if}
            {/each}
            {#if text !== null}<span class="badge">{text}</span>{/if}
          </article>
        {/each}
      </div>
    </section>
  {/each}
</div>

<style>
  .bracket {
    display: flex;
    gap: 16px;
    overflow-x: auto;
  }

  .round {
    flex: 1 0 200px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .round h3 {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .duels {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: space-around;
    gap: 10px;
  }

  /* The look of the heat plan's heats. */
  .duel {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 12px;
    border-radius: 12px;
    background: var(--surface);
    border: 2px solid var(--border);
  }

  .duel-next,
  .duel-driving {
    border-color: var(--accent);
  }

  .duel-title {
    font-weight: 700;
  }

  .side {
    display: grid;
    grid-template-columns: 2em minmax(0, 1fr) auto;
    gap: 8px;
    align-items: baseline;
  }

  .seed {
    color: var(--muted);
    text-align: right;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .won .name {
    font-weight: 800;
  }

  .lost,
  .empty {
    color: var(--muted);
  }

  .badge {
    align-self: flex-start;
    font-size: var(--text-sm);
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--running-bg);
    color: var(--running-fg);
  }

  /* On paper every round shows, wrapped if need be. */
  @media print {
    .bracket {
      flex-wrap: wrap;
      overflow: visible;
    }

    .duel {
      break-inside: avoid;
    }
  }

  /* On a display: sizes of the 1600 × 900 draft. */
  .display {
    gap: calc(28 * var(--v));
    overflow: hidden;
    flex: 1;
    min-height: 0;
  }

  .display .round {
    flex: 1 1 0;
    min-width: 0;
    gap: calc(12 * var(--v));
  }

  .display h3 {
    font-size: calc(18 * var(--v));
  }

  .display .duels {
    gap: calc(14 * var(--v));
  }

  .display .duel {
    gap: calc(6 * var(--v));
    padding: calc(10 * var(--v)) calc(16 * var(--v));
    border-radius: calc(14 * var(--v));
    border-width: calc(3 * var(--v));
    font-size: calc(min(22, 260 / var(--rows)) * var(--v));
  }

  .display .badge {
    font-size: calc(16 * var(--v));
    padding: calc(2 * var(--v)) calc(10 * var(--v));
  }

  .display .won .name {
    color: var(--gold);
  }

  /* On an upright phone, where the screen around it scrolls: who drives
     goes first. A name breaks instead of being cut off, a narrow duel has
     the figures on a line below it, and a very narrow one (from four
     rounds on) leaves out the seed and the time. The widths are in the
     duel's own font size. */
  @media (orientation: portrait) and (max-width: 640px) {
    .scrolls {
      flex: 1 0 auto;
      gap: calc(14 * var(--v));
    }

    .scrolls .duel {
      container-type: inline-size;
      padding-inline: calc(10 * var(--v));
    }

    .scrolls .side {
      grid-template-columns: 1.3em minmax(0, 1fr) auto;
      gap: 0 0.4em;
    }

    .scrolls .name {
      white-space: normal;
      overflow-wrap: anywhere;
    }

    @container (width < 20em) {
      .scrolls .figures {
        grid-column: 1 / -1;
        justify-self: end;
        font-size: 0.85em;
        white-space: nowrap;
      }
    }

    @container (width < 8em) {
      .scrolls .side {
        grid-template-columns: minmax(0, 1fr);
      }

      .scrolls .seed,
      .scrolls .time {
        display: none;
      }
    }
  }

  /* On a phone on its side the duels of a long round are in reach. */
  @media (orientation: landscape) and (max-height: 500px) {
    .scrolls {
      overflow-y: auto;
    }
  }
</style>
