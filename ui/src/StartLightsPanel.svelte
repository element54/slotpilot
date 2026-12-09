<script lang="ts">
  // The start lights as in Formula 1: five pods whose red lamps come on one
  // by one and go out for the start; then all show green for a moment, and
  // they flash yellow during a pause.
  import type { MessageKey, Params } from './lib/i18n';
  import type { StartLights } from './lib/protocol';

  let {
    lights,
    t,
    size = 'compact',
  }: {
    lights: StartLights;
    t: (key: MessageKey, params?: Params) => string;
    /** `large` for a big screen, `compact` beside other content. */
    size?: 'large' | 'compact';
  } = $props();

  const PODS = 5;

  const label = $derived(
    lights.red > 0
      ? t('lights.countdown', { red: lights.red })
      : lights.green
        ? t('lights.go')
        : t('lights.paused'),
  );

  function lamp(pod: number): string {
    if (pod < lights.red) return 'red';
    if (lights.green) return 'green';
    if (lights.yellow) return 'yellow';
    return 'off';
  }
</script>

<div class="lights {size}" role="img" aria-label={label} title={t('lights.label')}>
  {#each { length: PODS } as _, pod (pod)}
    <div class="pod">
      <span class="lamp {lamp(pod)}"></span>
      <span class="lamp {lamp(pod)}"></span>
    </div>
  {/each}
</div>

<style>
  .lights {
    --lamp: 22px;
    display: inline-flex;
    gap: calc(var(--lamp) * 0.4);
    padding: calc(var(--lamp) * 0.35);
    border-radius: calc(var(--lamp) * 0.4);
    background: var(--lamp-housing);
  }

  .lights.large {
    --lamp: min(9vw, 15vh);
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

  .lamp.yellow {
    background: var(--lamp-yellow);
    box-shadow: 0 0 calc(var(--lamp) * 0.5) var(--lamp-yellow);
    animation: flash 1s steps(1) infinite;
  }

  @keyframes flash {
    50% {
      background: var(--lamp-off);
      box-shadow: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .lamp.yellow {
      animation: none;
    }
  }
</style>
