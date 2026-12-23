<script lang="ts">
  // The length of the chosen kind in race control's setup, below the
  // race profile: the profile's laps or minutes, which race control may
  // change for the next runs; the profile itself stays as it is.
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import { untrack } from 'svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import type { ClientMessage, SetupLength } from './lib/protocol';
  import { resultLength } from './lib/results';
  import { lengthField, resetLength, setLength } from './lib/setupLength';

  let {
    setup,
    send,
    t,
    refusals,
  }: {
    setup: SetupLength;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
    /** How many commands the service refused so far
     * (`Connection.refusals`); the notice above the page says why. */
    refusals: number;
  } = $props();

  const id = $props.id();

  const field = $derived(lengthField(setup));
  /** What is typed, sent once the field is left or Enter pressed; every
   * status brings the length again, but only a change of it replaces
   * what is typed. */
  let typed = $state<number | null>(null);
  /** Whether a length was sent and neither a new length nor a refusal
   * came since: a refusal then puts back the length in effect. */
  let sent = false;
  const shown = $derived(JSON.stringify(setup));
  $effect(() => {
    typed = lengthField(JSON.parse(shown) as SetupLength)?.value ?? null;
    sent = false;
  });
  $effect(() => {
    void refusals;
    untrack(() => {
      if (sent) typed = field?.value ?? null;
      sent = false;
    });
  });

  const message = $derived(field ? setLength(field, typed) : null);

  function changed() {
    if (message === null) return;
    send(message);
    sent = true;
  }
</script>

{#if field}
  <div class="full">
    <div class="with-button">
      <label>
        <span>{t(field.label)}</span>
        <input
          type="number"
          min={field.laps ? 1 : 0}
          step={field.laps ? 1 : 'any'}
          bind:value={typed}
          onchange={changed}
          oninput={() => (sent = false)}
          aria-invalid={message === null}
          aria-describedby={field.changed ? `${id}-changed` : undefined}
        />
      </label>
      {#if field.changed}
        <button type="button" onclick={() => send(resetLength(field))}>
          <RotateCcw />{t('setup.length_reset')}
        </button>
      {/if}
    </div>
    {#if field.changed}
      <p class="hint" id={`${id}-changed`}>
        {t('setup.length_changed', { length: resultLength(setup.profile, t) })}
      </p>
    {/if}
  </div>
{/if}

<style>
  .hint {
    margin-top: 6px;
  }
</style>
