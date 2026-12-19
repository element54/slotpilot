<script lang="ts">
  // The block `time-of-day`: the time on the display's clock as large as
  // its field allows, in the display's language, and the date above it if
  // wished (lib/blocks/timeOfDay.ts), in a card as the race clock's block.
  // It reads the clock again when the time shown changes.
  import type { FormValues } from '../../lib/form/described';
  import type { Language } from '../../lib/i18n';
  import { nextChange, timeOfDay } from '../../lib/blocks/timeOfDay';
  import BlockBox from './BlockBox.svelte';

  let {
    options,
    language,
  }: {
    options: Readonly<FormValues>;
    /** The display's language. */
    language: Language;
  } = $props();

  let now = $state(new Date());
  $effect(() => {
    const timer = setTimeout(() => (now = new Date()), nextChange(now, options));
    return () => clearTimeout(timer);
  });

  const shown = $derived(timeOfDay(now, language, options));
</script>

<BlockBox>
  {#if shown.date !== null}<div class="caption">{shown.date}</div>{/if}
  <div class="time mono" style:--chars={shown.time.length}>{shown.time}</div>
</BlockBox>

<style>
  .time {
    /* As the race clock's, smaller for a longer time (seconds, AM/PM). */
    font-size: min(52cqh, 18cqw, calc(150cqw / var(--chars)));
    font-weight: 700;
    line-height: 1.1;
    white-space: nowrap;
  }
</style>
