<script lang="ts">
  // Race control sets up a mini race in place of choosing a race profile:
  // laps or minutes, fuel and start lights.
  import { untrack } from 'svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { miniForm, miniRace, type MiniForm } from './lib/mini';
  import type { ClientMessage, MiniRace } from './lib/protocol';

  let {
    mini,
    send,
    t,
  }: {
    mini: MiniRace;
    send: (message: ClientMessage) => void;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  let form = $state<MiniForm>(untrack(() => miniForm(mini)));
  // Every snapshot brings new settings; only a change resets the form, so
  // a number being typed is not overwritten.
  const shown = $derived(JSON.stringify(mini));
  $effect(() => {
    form = miniForm(JSON.parse(shown) as MiniRace);
  });

  const valid = $derived(miniRace(form) !== null);

  function changed() {
    const next = miniRace(form);
    if (next !== null) send({ type: 'set_mini', mini: next });
  }
</script>

<label>
  <span>{t('profiles.mode')}</span>
  <select bind:value={form.mode} onchange={changed}>
    <option value="laps">{t('profiles.mode.laps')}</option>
    <option value="time">{t('profiles.mode.time')}</option>
  </select>
</label>
{#if form.mode === 'laps'}
  <label>
    <span>{t('profiles.laps')}</span>
    <input
      type="number"
      min="1"
      step="1"
      bind:value={form.laps}
      oninput={changed}
      aria-invalid={!valid}
    />
  </label>
{:else}
  <label>
    <span>{t('profiles.duration_min')}</span>
    <input
      type="number"
      min="0.5"
      step="0.5"
      bind:value={form.minutes}
      oninput={changed}
      aria-invalid={!valid}
    />
  </label>
{/if}
<label class="check">
  <input type="checkbox" bind:checked={form.fuel} onchange={changed} />
  <span>{t('mini.fuel')}</span>
</label>
{#if form.fuel}
  <label>
    <span>{t('profiles.fuel_consumption')}</span>
    <input
      type="number"
      min="0.5"
      max="100"
      step="0.5"
      bind:value={form.fuelPerLap}
      oninput={changed}
      aria-invalid={!valid}
    />
  </label>
{/if}
<label class="check">
  <input type="checkbox" bind:checked={form.startLights} onchange={changed} />
  <span>{t('lights.label')}</span>
</label>

<style>
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--muted);
    font-size: var(--text-base);
    font-weight: 600;
  }

  label.check {
    flex-direction: row;
    align-items: center;
    min-height: 2.4em;
  }

  select {
    min-width: 160px;
    font-size: var(--text-xl);
  }

  input[type='number'] {
    width: 7em;
    font-size: var(--text-xl);
  }

  input[aria-invalid='true'] {
    border-color: var(--button-danger);
  }
</style>
