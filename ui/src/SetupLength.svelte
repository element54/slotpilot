<script lang="ts">
  // The length of the chosen kind in race control's setup, below the
  // race profile: the profile's laps or minutes, which race control may
  // change for the next runs; the profile itself stays as it is.
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClientMessage, SetupLength } from './lib/protocol';
  import { resultLength } from './lib/results';
  import { lengthField, resetLength, setLength } from './lib/setupLength';

  let {
    setup,
    send,
    t,
  }: {
    setup: SetupLength;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const field = $derived(lengthField(setup));
  /** What is typed, sent once the field is left or Enter pressed; every
   * status brings the length again, but only a change of it replaces
   * what is typed. */
  let typed = $state<number | null>(null);
  const shown = $derived(JSON.stringify(setup));
  $effect(() => {
    typed = lengthField(JSON.parse(shown) as SetupLength)?.value ?? null;
  });

  const message = $derived(field ? setLength(field, typed) : null);

  function changed() {
    if (message !== null) send(message);
  }
</script>

{#if field}
  <!-- One item of setup's row, so the note and the button stay with it. -->
  <div class="setup-length">
    <label>
      <span>
        {t(field.label)}
        {#if field.changed}
          <span class="hint">
            {t('setup.length_changed', { length: resultLength(setup.profile, t) })}
          </span>
        {/if}
      </span>
      <input
        class="length-field"
        type="number"
        min={field.laps ? 1 : 0}
        step={field.laps ? 1 : 'any'}
        bind:value={typed}
        onchange={changed}
        aria-invalid={message === null}
      />
    </label>
    {#if field.changed}
      <button type="button" onclick={() => send(resetLength(field))}>
        <RotateCcw />{t('setup.length_reset')}
      </button>
    {/if}
  </div>
{/if}

<style>
  .setup-length {
    display: flex;
    align-items: end;
    gap: 8px;
  }

  .length-field {
    width: 7em;
    font-size: var(--text-xl);
  }

  .hint {
    font-weight: normal;
  }
</style>
