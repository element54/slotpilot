<script lang="ts">
  // The mark of a driver who has reached the finish, the same in every race
  // view: a field with a chequered flag on both sides, the text and, where
  // the view does not show it large right there, the place. The flags fill
  // whatever width the view gives it. The view places it where it covers no
  // value and sets its text size (--finish-size); the field is 1.5 times as
  // high. The colours are the theme's, the vintage board sets its own
  // (--finish-bg, --finish-fg). In a knock-out race the same field, without
  // flags, marks the driver in danger of going out next, or out.
  import type { RaceMark } from '../lib/knockout';
  import type { ViewProps } from '../lib/views/props';

  let {
    position = null,
    mark = 'finished',
    t,
  }: Pick<ViewProps, 't'> & { position?: number | null; mark?: RaceMark } = $props();
</script>

<div
  class="finish-mark"
  class:danger={mark === 'danger'}
  class:out={mark === 'out'}
  role={mark === 'danger' ? 'status' : undefined}
>
  {#if mark === 'finished'}<span class="flag" aria-hidden="true"></span>{/if}
  <span class="text">
    {t(
      mark === 'danger' ? 'knockout.danger' : mark === 'out' ? 'knockout.out' : 'standing.finished',
    )}
  </span>
  {#if position !== null && mark !== 'danger'}<span class="place mono">P{position}</span>{/if}
  {#if mark === 'finished'}<span class="flag" aria-hidden="true"></span>{/if}
</div>

<style>
  .finish-mark {
    /* Two squares by two, in whole pixels where the browser can round: else
       fine seams show between them. */
    --tile: 1em;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 0.5em;
    width: 100%;
    height: calc(1.5 * var(--tile));
    overflow: hidden;
    font-size: var(--finish-size);
    font-weight: 800;
    line-height: 1;
    white-space: nowrap;
    background: var(--finish-bg, var(--fg));
    color: var(--finish-fg, var(--bg));
  }

  @supports (width: round(1em, 2px)) {
    .finish-mark {
      --tile: round(1em, 2px);
    }
  }

  .text {
    text-transform: uppercase;
  }

  .danger,
  .out {
    justify-content: center;
  }

  .danger {
    background: var(--knockout-danger-bg, var(--button-danger));
    color: var(--knockout-danger-fg, var(--button-danger-fg));
  }

  .out {
    background: var(--knockout-out-bg, var(--muted));
    color: var(--knockout-out-fg, var(--bg));
  }

  /* Three rows of squares. */
  .flag {
    flex: 1 1 0;
    min-width: 1em;
    height: 100%;
    background: repeating-conic-gradient(currentColor 0 25%, transparent 0 50%) 0 0 / var(--tile)
      var(--tile);
  }

  .flag:last-child {
    background-position-x: right;
  }
</style>
