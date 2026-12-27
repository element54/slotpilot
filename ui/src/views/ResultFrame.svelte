<script lang="ts">
  // What the winner screen and the finish screen of a heat share: the
  // whole screen with the header and, at the bottom, race control's
  // buttons, and the look of the lists of drivers on it. Sizes follow the
  // 1600 × 900 drafts and scale with the screen (--v, one pixel of the
  // draft); on a screen taller than wide the parts stack. The vintage
  // design shows it in its own paper and brass colours.
  import type { Snippet } from 'svelte';
  import RaceLogo from './RaceLogo.svelte';

  interface Props {
    /** Beside the logo, large; `null`: nothing. */
    heading?: string | null;
    /** What was driven. */
    session: string;
    /** What the badge with the chequered flag says. */
    badge: string;
    /** The clock; `null`: none. */
    clock?: string | null;
    vintage?: boolean;
    /** Where the track's logo is served; `null`: none, or the display
     * hides it. */
    trackLogo?: string | null;
    /** Whether the display shows its logo (RaceLogo.svelte). */
    showLogo?: boolean;
    trackName: string;
    /** What stands at the bottom: race control's buttons. */
    footer?: Snippet;
    children: Snippet;
  }

  let {
    heading = null,
    session,
    badge,
    clock = null,
    vintage = false,
    trackLogo = null,
    showLogo = true,
    trackName,
    footer,
    children,
  }: Props = $props();

  /** The footer's height, which the rest makes room for. */
  let footerHeight = $state(0);
  $effect(() => {
    if (!footer) footerHeight = 0;
  });
</script>

<div class="screen" class:vintage style:--footer="{footerHeight}px">
  <header class="view-head">
    <div class="title" class:headed={heading !== null}>
      {#if showLogo}
        <RaceLogo track={trackLogo} name={trackName} height="calc(56 * var(--v))" />
      {/if}
      {#if heading !== null}<h1>{heading}</h1>{/if}
      <div class="session">{session}</div>
    </div>
    <div class="title">
      <div class="state-badge">
        <span class="flag" aria-hidden="true"></span>{badge}
      </div>
      {#if clock !== null}<div class="clock mono">{clock}</div>{/if}
    </div>
  </header>

  {@render children()}

  {#if footer}
    <div class="footer" bind:offsetHeight={footerHeight}>{@render footer()}</div>
  {/if}
</div>

<style>
  /* The look of what is on the screen, by plain class names: `:where`, so
     that each component's own rules go first. */

  .screen {
    /* What the notice and the bar of a replay or the notice of a lost
       connection take of the window (ViewPage.svelte), as for the views. */
    --over: calc(var(--room-above, 0px) + var(--room-below, 0px));
    /* One pixel of the 1600 × 900 draft, in the room these and the footer
       leave. */
    --v: min(100vw / 1600, (100vh - var(--footer) - var(--over)) / 900);
    --gold: var(--highlight);
    /* The big place digits: no tile, and no --digit-fg here, so that each
       digit takes its own lane's colour where it is shown (--lane-color is
       set per entry, further down). */
    --digit-bg: transparent;
    --card-border: transparent;
    position: fixed;
    inset: 0;
    z-index: 4;
    box-sizing: border-box;
    padding: calc(32 * var(--v)) calc(40 * var(--v));
    padding-top: max(calc(32 * var(--v)), var(--room-above, 0px));
    padding-bottom: max(calc(32 * var(--v)), var(--room-below, 0px));
    display: flex;
    flex-direction: column;
    gap: calc(24 * var(--v));
    overflow: hidden;
    font-family: var(--font-view);
    background: var(--page-bg);
    color: var(--fg);
  }

  /* The vintage board's paper, ink and brass. The page's background too:
     the one worked out at the root follows the root's --bg, not this one,
     and the vintage board shows no background image. */
  .screen.vintage {
    --bg: var(--vintage-bg);
    --page-bg: var(--vintage-bg);
    --surface: var(--vintage-panel);
    --fg: var(--vintage-ink);
    --muted: var(--vintage-muted);
    --gold: var(--vintage-brass);
    --accent: var(--vintage-brass);
    --digit-bg: var(--vintage-digit);
    --digit-fg: var(--vintage-digit-fg);
    --card-border: var(--vintage-brass);
  }

  .footer {
    flex: none;
    margin-top: auto;
  }

  h1 {
    margin: 0;
    font-family: var(--font-headings);
    font-size: calc(40 * var(--v));
    font-weight: 800;
    white-space: nowrap;
  }

  /* A small chequered flag. */
  .flag {
    width: calc(18 * var(--v));
    height: calc(18 * var(--v));
    background: repeating-conic-gradient(var(--fg) 0 25%, transparent 0 50%) 0 0 /
      calc(12 * var(--v)) calc(12 * var(--v));
  }

  :where(.screen) :global(.label) {
    font-size: calc(18 * var(--v));
    color: var(--muted);
    font-weight: 600;
    text-transform: uppercase;
    white-space: nowrap;
  }

  :where(.screen) :global(.crown) {
    display: flex;
    align-items: center;
    gap: calc(10 * var(--v));
    color: var(--gold);
    font-weight: 800;
    font-size: calc(22 * var(--v));
    letter-spacing: 0.14em;
    text-transform: uppercase;
    white-space: nowrap;
  }

  :where(.screen) :global(.crown svg) {
    width: calc(30 * var(--v));
    height: calc(30 * var(--v));
  }

  :where(.screen) :global(.fastest) {
    color: var(--fastest);
  }

  :where(.screen) :global(.gold) {
    color: var(--gold);
  }

  :where(.screen) :global(.record) {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: calc(12 * var(--v));
    padding: calc(12 * var(--v)) calc(18 * var(--v));
    border-radius: calc(12 * var(--v));
    border: calc(2 * var(--v)) solid var(--gold);
    color: var(--gold);
    font-size: calc(20 * var(--v));
    font-weight: 600;
  }

  :where(.screen) :global(.record svg) {
    width: calc(24 * var(--v));
    height: calc(24 * var(--v));
    flex: none;
  }

  :where(.screen) :global(.split) {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: calc(32 * var(--v));
  }

  :where(.screen) :global(.list) {
    flex: 0 0 calc(560 * var(--v));
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(12 * var(--v) * var(--k));
  }

  :where(.screen) :global(.list h2) {
    margin: 0;
    font-family: var(--font-headings);
    font-size: calc(28 * var(--v));
    font-weight: 800;
  }

  :where(.screen) :global(.row) {
    display: grid;
    grid-template-columns:
      calc(40 * var(--v)) calc(44 * var(--v)) minmax(0, 1fr) calc(60 * var(--v))
      calc(120 * var(--v));
    gap: calc(12 * var(--v));
    align-items: center;
    padding: calc(10 * var(--v) * var(--k)) calc(18 * var(--v));
    line-height: 1.15;
    border-radius: calc(10 * var(--v));
    background: var(--surface);
    border: calc(2 * var(--v)) solid var(--card-border);
    font-size: calc(22 * var(--v) * var(--k));
  }

  /* A list whose lines share their columns (--columns), each as wide as its
     longest value: nothing sticks out of a line. The first and the last
     column count the lines' padding (--pad) too, as --edge. */
  :where(.screen) :global(.columns) {
    --edge: var(--pad);
    display: grid;
    align-content: start;
    grid-template-columns: var(--columns);
  }

  :where(.screen) :global(.columns > *) {
    grid-column: 1 / -1;
  }

  /* Without subgrid each line has the columns for itself, inside its
     padding and not aligned with the others. */
  :where(.screen) :global(.columns > .row) {
    grid-template-columns: var(--columns);
  }

  @supports not (grid-template-columns: subgrid) {
    :where(.screen) :global(.columns) {
      --edge: 0;
    }
  }

  @supports (grid-template-columns: subgrid) {
    :where(.screen) :global(.columns > .row) {
      grid-template-columns: subgrid;
    }
  }

  /* Two numbers side by side do not read as one. */
  :where(.screen) :global(.columns .right) {
    padding-left: calc(8 * var(--v));
  }

  /* Its numbers, shrunk where they need more room than the names can
     spare (lib/views/resultColumns). */
  :where(.screen) :global(.number) {
    font-size: calc(1em * var(--share, 1));
    white-space: nowrap;
  }

  :where(.screen) :global(.row.first) {
    border-color: var(--lane-color);
  }

  :where(.screen) :global(.row.head) {
    background: none;
    border-color: transparent;
    padding-block: 0;
    font-size: calc(14 * var(--v));
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
  }

  :where(.screen) :global(.right) {
    text-align: right;
    white-space: nowrap;
  }

  :where(.screen) :global(.pos) {
    font-size: 1.35em;
    font-weight: 800;
  }

  :where(.screen) :global(.chip) {
    display: inline-grid;
    place-items: center;
    width: 1.6em;
    height: 1.6em;
    border-radius: calc(8 * var(--v));
    background: var(--lane-color);
    color: var(--on-lane);
    font-weight: 800;
    font-size: 0.9em;
  }

  /* The drivers of the lanes a display chose. */
  :where(.screen) :global(.own) {
    --own: color-mix(in srgb, var(--accent) 22%, var(--surface));
  }

  :where(.screen) :global(.row.own) {
    background: var(--own);
  }

  /* Taller than wide (a phone): the parts stack. */
  @media (orientation: portrait) {
    .screen {
      --v: min(100vw / 800, (100vh - var(--over)) / 1500);
      overflow-y: auto;
    }

    /* In reach though the list is longer than the screen. */
    .footer {
      position: sticky;
      bottom: 0;
      padding: 8px 0;
      background: var(--bg);
    }

    header,
    .headed {
      flex-wrap: wrap;
    }

    :where(.screen) :global(.split) {
      flex-direction: column;
      flex: none;
    }

    :where(.screen) :global(.list) {
      flex: none;
    }

    :where(.screen) :global(.row) {
      font-size: calc(26 * var(--v));
    }
  }
</style>
