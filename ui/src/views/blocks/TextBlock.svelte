<script lang="ts">
  // The block `text`: the club's own words in the display's language
  // (lib/blocks/text.ts), in one of four sizes in design pixels, so that it
  // has a height of its own in a row of `fit_rows`, standing in the middle
  // of its field, on the page or in a box in the surface colour as the TV's
  // foot is. Placeholders in braces are filled in live from the race
  // (lib/blocks/textPlaceholders.ts): anew with each snapshot, with
  // the race clock as it runs on between them (`runningClock`), with the
  // display's clock when the time or date shown changes (`nextChange`, as
  // the block `time-of-day`), and with the name of the run, read from the
  // service whenever the state of the race changes, where the text names
  // the event. A text without placeholders shows as written.
  import type { FormValues } from '../../lib/form/described';
  import type { Language, Translate } from '../../lib/i18n';
  import type { Snapshot } from '../../lib/protocol';
  import { runningClock } from '../../lib/views/runningClock.svelte';
  import type { ViewReplay, ViewSource } from '../../lib/views/viewApi';
  import { TEXT_PIXELS, textShown } from '../../lib/blocks/text';
  import {
    filledViewText,
    runNameWanted,
    showsRaceClock,
    textTicks,
  } from '../../lib/blocks/textPlaceholders';
  import { nextChange } from '../../lib/blocks/timeOfDay';

  let {
    options,
    language,
    snapshot,
    replay = null,
    t,
    source = 'live',
    preview = false,
    load = () => Promise.resolve(null),
  }: {
    options: Readonly<FormValues>;
    /** The display's language. */
    language: Language;
    snapshot: Snapshot;
    /** How the replay shown plays, for the race clock. */
    replay?: ViewReplay | null;
    t: Translate;
    source?: ViewSource;
    preview?: boolean;
    /** Reads the name race control gave the run under way. */
    load?: () => Promise<string | null>;
  } = $props();

  const shown = $derived(textShown(options, language));

  // The display's clock, read again when what the text shows of it changes.
  const ticks = $derived(textTicks(shown.text));
  let now = $state(new Date());
  $effect(() => {
    if (ticks === null) return;
    const timer = setTimeout(
      () => (now = new Date()),
      nextChange(now, { seconds: ticks === 'second' }),
    );
    return () => clearTimeout(timer);
  });

  // The race clock between the snapshots, where the text shows it.
  const withClock = $derived(showsRaceClock(shown.text));
  const running = runningClock(
    () => (withClock ? snapshot : null),
    () => replay,
  );

  // The name of the run, read anew when the state of the race changes.
  const wanted = $derived(runNameWanted(shown.text, source, preview));
  const raceState = $derived(snapshot.state);
  let runName = $state<string | null>(null);
  $effect(() => {
    if (!wanted) return;
    void raceState;
    let current = true;
    load().then((name) => {
      if (current) runName = name;
    });
    return () => {
      current = false;
    };
  });

  const text = $derived(
    shown.text.includes('{') || shown.text.includes('}')
      ? filledViewText(shown.text, {
          snapshot,
          elapsedMs: withClock ? running.elapsedMs : undefined,
          t,
          language,
          now,
          runName: wanted ? runName : null,
        })
      : shown.text,
  );
</script>

<div
  class="text-block"
  class:box={shown.box}
  class:title={shown.size === 'title' || shown.size === 'large'}
  style:--text-size={TEXT_PIXELS[shown.size]}
  style:text-align={shown.align}
>
  {#if text !== ''}<p>{text}</p>{/if}
</div>

<style>
  .text-block {
    flex: 1;
    min-width: 0;
    min-height: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    justify-content: center;
    overflow: hidden;
    color: var(--fg);
    font-size: calc(var(--text-size) * var(--v));
    line-height: 1.2;
  }

  .title {
    font-weight: 700;
  }

  .box {
    padding: calc(14 * var(--v)) calc(24 * var(--v));
    border-radius: calc(12 * var(--v));
    background: var(--surface);
  }

  p {
    margin: 0;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
</style>
