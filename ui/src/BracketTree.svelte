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
    /** Whether a display may be taller than its room where the screen
     * scrolls (upright, a phone on its side): a screen of its own, not a
     * field of a layout. */
    scrolls?: boolean;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  /** The most duels in one column, which a display fits in its height. */
  const rows = $derived(Math.max(1, ...columns.map((column) => column.duels.length)));

  /** A round of more duels than a display has room for at its usual size. */
  const dense = $derived(display && rows > 4);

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

<div
  class="bracket"
  class:display
  class:scrolls
  class:dense
  class:long={rows > 8}
  style:--rows={rows}
>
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

  /* The look of the heat plan's heats. Its two sides share the columns:
     the seed, the name with the width it needs, and the figures with what
     is left, at least the laps. */
  .duel {
    --seed: 2em;
    --between: 8px;
    container: duel / inline-size;
    display: grid;
    grid-template-columns: var(--seed) minmax(0, max-content) minmax(2.4em, 1fr);
    gap: 4px var(--between);
    align-items: baseline;
    padding: 8px 12px;
    border-radius: 12px;
    background: var(--surface);
    border: 2px solid var(--border);
  }

  .duel-next,
  .duel-driving {
    border-color: var(--accent);
  }

  .duel-title,
  .badge {
    grid-column: 1 / -1;
  }

  .duel-title {
    font-weight: 700;
  }

  .side {
    display: contents;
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

  .name:last-child {
    grid-column: 2 / -1;
  }

  /* One line high: the time, which has no room beside a long name, breaks
     into a second one out of sight. */
  .figures {
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    justify-content: flex-end;
    column-gap: 1ch;
    height: 1lh;
    overflow: hidden;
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
    justify-self: start;
    font-size: var(--text-sm);
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--running-bg);
    color: var(--running-fg);
  }

  /* A narrow duel, in its own font size: a name breaks instead of being cut
     off and has the figures on a line below it; a very narrow one leaves
     out the seed and the time. */
  @container duel (width < 16em) {
    .side {
      grid-column: 1 / -1;
      display: grid;
      grid-template-columns: var(--seed) minmax(0, 1fr);
      gap: 0 var(--between);
      align-items: baseline;
    }

    .name {
      white-space: normal;
      overflow-wrap: anywhere;
    }

    .figures {
      grid-column: 1 / -1;
      font-size: 0.85em;
    }
  }

  @container duel (width < 8em) {
    .side {
      grid-template-columns: minmax(0, 1fr);
    }

    .name:last-child {
      grid-column: 1;
    }

    .seed,
    .time {
      display: none;
    }
  }

  /* On paper every round shows, all side by side: a round wrapped below
     the others would be printed over them after a page break. The bracket
     goes to a new page as a whole if it fits on one. */
  @media print {
    .bracket {
      gap: 8px;
      overflow: visible;
      break-inside: avoid;
    }

    .round {
      flex: 1 1 0;
      min-width: 0;
    }

    .duel {
      break-inside: avoid;
    }

    /* Longer than a page: the rounds one below the other, each with its
       duels in rows. */
    .long {
      display: block;
      break-inside: auto;
    }

    .long .round {
      margin-bottom: 16px;
      break-inside: avoid;
    }

    .long .duels {
      display: grid;
      grid-template-columns: repeat(4, minmax(0, 1fr));
      align-items: start;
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
    /* Its height is given: nothing goes on a line of its own. */
    container-name: none;
    row-gap: calc(6 * var(--v));
    padding: calc(10 * var(--v)) calc(16 * var(--v));
    border-radius: calc(14 * var(--v));
    border-width: calc(3 * var(--v));
    font-size: calc(min(22, 260 / var(--rows)) * var(--v));
  }

  /* In the duel's font size: in the block --v follows the nearest
     container, which inside a duel is the duel. */
  .display .badge {
    font-size: calc(16em / 22);
    padding: 0.125em 0.625em;
  }

  .display .won .name {
    color: var(--gold);
  }

  /* A long round in a given height: as large as all its duels fit in, each
     3.7em with what lies between them, and 3em for the badges. */
  .dense {
    container-type: size;
  }

  .dense .duels {
    gap: 0;
  }

  .dense .duel {
    --seed: 1.3em;
    --between: 0.5em;
    row-gap: 0.1em;
    padding: 0.2em 0.6em;
    border-width: calc(2 * var(--v));
    font-size: min(19 * var(--v), (100cqh - 40 * var(--v)) / (3.7 * var(--rows) + 3));
    line-height: 1.25;
  }

  .dense .figures {
    font-size: 0.85em;
  }

  .dense .badge {
    padding-block: 0;
  }

  /* Upright the screen scrolls, so the height is free. */
  @media (orientation: portrait) {
    .scrolls {
      container-type: normal;
      flex: 1 0 auto;
      gap: calc(14 * var(--v));
    }

    .scrolls .duels {
      gap: calc(14 * var(--v));
    }

    .scrolls .duel {
      --seed: 1.3em;
      --between: 0.4em;
      container-name: duel;
      padding: calc(10 * var(--v));
      font-size: calc(min(22, 260 / var(--rows)) * var(--v));
    }
  }

  /* A phone on its side: no smaller than this, the rest is in reach. */
  @media (orientation: landscape) and (max-height: 500px) {
    .scrolls {
      overflow-y: auto;
    }

    .scrolls.dense .duel {
      font-size: max(8px, (100cqh - 40 * var(--v)) / (3.7 * var(--rows) + 3));
    }
  }
</style>
