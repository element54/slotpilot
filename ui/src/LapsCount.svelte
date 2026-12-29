<script lang="ts">
  // The laps of a driver, once the metre lap is entered with it: "123,047",
  // which screen readers get in words ("123 laps and 47 marks"). The marks
  // are as large as the laps unless the place sets `--metre-lap-size`.
  import type { Translate } from './lib/i18n';
  import { metreLapPart, spokenMetreLap } from './lib/metreLaps';

  interface Props {
    laps: number;
    metreLap: number | null | undefined;
    /** To how many digits the marks are filled up (`metreLapDigits`). */
    digits: number;
    t: Translate;
  }

  let { laps, metreLap, digits, t }: Props = $props();
</script>

{#if metreLap == null}{laps}{:else}<span
    class="laps-count"
    role="img"
    aria-label={spokenMetreLap(laps, metreLap, t)}
  >
    {laps}<span class="marks">{metreLapPart(metreLap, digits)}</span>
  </span>{/if}

<style>
  .laps-count {
    white-space: nowrap;
  }

  .marks {
    font-size: var(--metre-lap-size, 1em);
  }
</style>
