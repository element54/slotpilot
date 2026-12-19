<script lang="ts">
  // The start lights of the start mode: five-light start lights (five pods
  // whose reds come on one by one and go out for the start), a traffic light,
  // a drag tree, one lamp for a start by race control and a Le Mans start
  // ("Ready" while the drivers get ready). All show green for a moment after
  // the start and flash yellow during a pause. What is lit comes from
  // `lampsShown`; the page shows the panel only when it is not null. The
  // block `start-lights` shows it in its field (`fill`, sized to the nearest
  // container), also while dark if set so (`dark`).
  import type { MessageKey, Params } from './lib/i18n';
  import type { StartLights } from './lib/protocol';
  import { darkLamps, lampsShown, lightsLabel } from './lib/startLights';

  let {
    lights,
    t,
    size = 'compact',
    dark = false,
  }: {
    lights: StartLights;
    t: (key: MessageKey, params?: Params) => string;
    /** `large` for a big screen, `compact` beside other content, `fill`
     * as big as fits the nearest size container. */
    size?: 'large' | 'compact' | 'fill';
    /** The lamps of the start mode stay, unlit, while nothing is lit. */
    dark?: boolean;
  } = $props();

  const shown = $derived(lampsShown(lights) ?? (dark ? darkLamps(lights.mode) : null));
  const label = $derived.by(() => {
    const { key, params } = lightsLabel(lights);
    return t(key, params);
  });
</script>

{#if shown}
  <div class="lights {size} {shown.kind}" role="img" aria-label={label} title={t('lights.label')}>
    {#if shown.kind === 'f1'}
      {#each shown.pods as lamp, pod (pod)}
        <div class="pod">
          <span class="lamp {lamp}"></span>
          <span class="lamp {lamp}"></span>
        </div>
      {/each}
    {:else if shown.kind === 'traffic_light'}
      <div class="pod">
        <span class="lamp {shown.red}"></span>
        <span class="lamp {shown.yellow}"></span>
        <span class="lamp {shown.green}"></span>
      </div>
    {:else if shown.kind === 'drag_tree'}
      <div class="pod">
        {#each shown.ambers as lamp, amber (amber)}
          <span class="lamp {lamp}"></span>
        {/each}
        <span class="lamp {shown.green}"></span>
        <span class="lamp {shown.red}"></span>
      </div>
    {:else if shown.kind === 'single'}
      <div class="pod">
        <span class="lamp {shown.lamp}"></span>
      </div>
    {:else}
      <span class="ready">{t('lights.ready')}</span>
    {/if}
  </div>
{/if}

<style>
  .lights {
    --lamp: 22px;
    display: inline-flex;
    gap: calc(var(--lamp) * 0.4);
    padding: calc(var(--lamp) * 0.35);
    border-radius: calc(var(--lamp) * 0.4);
    background: var(--lamp-housing);
  }

  /* Compact: a drag tree's five lamps stay about as high as two pods. */
  .lights.drag_tree {
    --lamp: 14px;
  }

  /* Large: as big as fits the screen, by the lamps the light has (a light
     of n lamps is about 1.25 n + 0.85 lamps high). */
  .lights.large {
    --lamp: min(9vw, 15vh);
  }

  .lights.large.traffic_light {
    --lamp: min(18vw, 18vh);
  }

  .lights.large.drag_tree {
    --lamp: min(14vw, 12vh);
  }

  .lights.large.single {
    --lamp: min(30vw, 35vh);
  }

  .lights.large.ready {
    --lamp: min(11vw, 20vh);
  }

  /* Fill: as large, by the same measures, in the container around it. */
  .lights.fill {
    --lamp: min(10cqw, 28cqh);
  }

  .lights.fill.traffic_light {
    --lamp: min(45cqw, 20cqh);
  }

  .lights.fill.drag_tree {
    --lamp: min(45cqw, 13cqh);
  }

  .lights.fill.single {
    --lamp: min(45cqw, 45cqh);
  }

  .lights.fill.ready {
    --lamp: min(20cqw, 50cqh);
  }

  .pod {
    display: flex;
    flex-direction: column;
    gap: calc(var(--lamp) * 0.25);
    padding: calc(var(--lamp) * 0.2);
    border-radius: calc(var(--lamp) * 0.3);
    background: var(--lamp-housing);
    box-shadow: inset 0 0 0 1px var(--lamp-off);
  }

  .lamp {
    width: var(--lamp);
    height: var(--lamp);
    border-radius: 50%;
    background: var(--lamp-off);
  }

  .lamp.red {
    background: var(--lamp-red);
    box-shadow: 0 0 calc(var(--lamp) * 0.5) var(--lamp-red);
  }

  .lamp.green {
    background: var(--lamp-green);
    box-shadow: 0 0 calc(var(--lamp) * 0.5) var(--lamp-green);
  }

  .lamp.yellow,
  .lamp.pause {
    background: var(--lamp-yellow);
    box-shadow: 0 0 calc(var(--lamp) * 0.5) var(--lamp-yellow);
  }

  /* The yellow of a pause flashes; a countdown's stays steady. */
  .lamp.pause {
    animation: flash 1s steps(1) infinite;
  }

  .ready {
    padding: 0 calc(var(--lamp) * 0.3);
    font-size: var(--lamp);
    font-weight: 800;
    line-height: 1.2;
    text-transform: uppercase;
    color: var(--lamp-text);
  }

  @keyframes flash {
    50% {
      background: var(--lamp-off);
      box-shadow: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .lamp.pause {
      animation: none;
    }
  }
</style>
