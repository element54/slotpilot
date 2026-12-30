<script lang="ts">
  // The field beside the start button on the race page: what this browser
  // shows once a start it gave is accepted (lib/afterStart.ts). The field
  // shows only while there is a start to give; the component stays, as it
  // waits for the service's answer. Without any preset it says where one is
  // saved.
  import { onDestroy } from 'svelte';
  import {
    AFTER_START_KEY,
    STAY,
    StartWatch,
    afterStartUrl,
    presetChoice,
    shownAfterStart,
  } from './lib/afterStart';
  import type { Connection } from './lib/connection.svelte';
  import type { Translate } from './lib/i18n';
  import { menuPresets } from './lib/menuPresets.svelte';
  import { offeredCommands } from './lib/raceControl';
  import { pageUrl } from './lib/menu';

  let {
    connection,
    t,
  }: {
    connection: Connection;
    t: Translate;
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
  <div class="after-start">
    <label>
      {t('after_start.label')}
      <select value={shown} onchange={(event) => choose(event.currentTarget.value)}>
        <option value={STAY}>{t('after_start.stay')}</option>
        {#each menuPresets.all as preset (preset.slug)}
          <option value={presetChoice(preset.slug)}>{preset.name}</option>
        {/each}
      </select>
    </label>
    {#if menuPresets.loaded && menuPresets.all.length === 0}
      <p>
        {t('after_start.no_presets')}
        <a href={pageUrl('view_chooser')}>{t('nav.view_chooser')}</a>
      </p>
    {/if}
  </div>
{/if}

<style>
  .after-start {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    color: var(--muted);
    font-size: var(--text-md);
  }

  label {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
  }

  /* A long name of a preset is cut short in the field, whole in the list. */
  select {
    max-width: 240px;
  }

  /* Beside the field, so that the bar gets no higher. */
  p {
    margin: 0;
    font-size: var(--text-sm);
    line-height: 1.3;
  }

  p a {
    display: block;
  }

  /* So that the bar stays one row in setup on a tablet. */
  @media (max-width: 900px) {
    select {
      max-width: 190px;
    }
  }

  /* On a phone and in a low window no higher than the button beside it, and
     as wide as its label or what room there is. */
  @media (max-width: 640px), (max-height: 640px) {
    .after-start {
      flex: 1 1 auto;
      font-size: var(--text-sm);
      line-height: 1.2;
    }

    label {
      flex: 1 1 auto;
      gap: 0;
    }

    select {
      width: 0;
      min-width: 100%;
      max-width: none;
      min-height: 32px;
      padding: 3px 8px;
    }
  }
</style>
