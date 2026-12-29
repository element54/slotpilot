<script lang="ts">
  // The field beside the start button on the race page: what this browser
  // shows once a start it gave is accepted (lib/afterStart.ts). The field
  // shows only while there is a start to give; the component stays, as it
  // waits for the service's answer.
  import { onDestroy } from 'svelte';
  import {
    AFTER_START_KEY,
    STAY,
    StartWatch,
    afterStartUrl,
    presetChoice,
    shownAfterStart,
    viewChoice,
  } from './lib/afterStart';
  import type { Connection } from './lib/connection.svelte';
  import { labelText, type Language, type Translate } from './lib/i18n';
  import { menuPresets } from './lib/menuPresets.svelte';
  import { offeredCommands } from './lib/raceControl';
  import { viewEntries } from './lib/views/directory';

  let {
    connection,
    t,
    language,
  }: {
    connection: Connection;
    t: Translate;
    language: Language;
  } = $props();

  let stored = $state(localStorage.getItem(AFTER_START_KEY));
  const shown = $derived(shownAfterStart(stored, menuPresets.all));
  const offered = $derived(
    connection.snapshot !== null && offeredCommands(connection.snapshot).includes('start'),
  );

  function choose(choice: string) {
    stored = choice;
    localStorage.setItem(AFTER_START_KEY, choice);
  }

  const watch = new StartWatch(() => {
    const url = afterStartUrl(stored, menuPresets.all);
    if (url !== null) window.location.assign(url);
  });
  $effect(() => watch.follow(connection));
  onDestroy(() => watch.forget());

  /** A start was sent from this page. */
  export function startGiven() {
    watch.given(connection);
  }
</script>

{#if offered}
  <label class="after-start">
    {t('after_start.label')}
    <select value={shown} onchange={(event) => choose(event.currentTarget.value)}>
      <option value={STAY}>{t('after_start.stay')}</option>
      <optgroup label={t('after_start.views')}>
        {#each viewEntries() as entry (entry.id)}
          <option value={viewChoice(entry.id)}>{labelText(entry.names.title, t, language)}</option>
        {/each}
      </optgroup>
      {#if menuPresets.all.length > 0}
        <optgroup label={t('view.presets')}>
          {#each menuPresets.all as preset (preset.slug)}
            <option value={presetChoice(preset.slug)}>{preset.name}</option>
          {/each}
        </optgroup>
      {/if}
    </select>
  </label>
{/if}

<style>
  .after-start {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    color: var(--muted);
    font-size: var(--text-md);
  }

  /* A long name of a preset is cut short in the field, whole in the list. */
  .after-start select {
    max-width: 240px;
  }

  /* So that the bar stays one row in setup on a tablet. */
  @media (max-width: 900px) {
    .after-start select {
      max-width: 190px;
    }
  }

  /* On a phone and in a low window no higher than the button beside it, and
     as wide as its label or what room there is. */
  @media (max-width: 640px), (max-height: 640px) {
    .after-start {
      flex: 1 1 auto;
      gap: 0;
      font-size: var(--text-sm);
      line-height: 1.2;
    }

    .after-start select {
      width: 0;
      min-width: 100%;
      max-width: none;
      min-height: 32px;
      padding: 3px 8px;
    }
  }
</style>
