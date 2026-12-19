<script lang="ts">
  // The question before a plugin is switched on: its name and version,
  // the race views and blocks it brings, and the warning that its code runs
  // in the browsers of the displays and pages that show them, with the
  // login of whoever is signed in there, so only a plugin one trusts should
  // be switched on. Opened by `confirmPlugin` in lib/confirm.ts, on the
  // app's dialog (Modal.svelte); the logic is in lib/plugins.ts.
  import Modal from './Modal.svelte';
  import type { Plugin } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { brought } from './lib/plugins';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

  let {
    t,
    language,
    plugin,
    onanswer,
  }: {
    t: (key: MessageKey, params?: Params) => string;
    language: string;
    plugin: Plugin;
    onanswer: (yes: boolean) => void;
  } = $props();

  const id = $props.id();
  const parts = $derived(brought(plugin, language));
  let cancel: HTMLButtonElement;
</script>

<Modal
  title={t('plugins.approve_title', { name: plugin.name })}
  describedby={`${id}-trust`}
  onclose={() => onanswer(false)}
  initialFocus={() => cancel}
>
  {#if plugin.version !== null}
    <p class="hint">{t('plugins.approve_version', { version: plugin.version })}</p>
  {/if}
  <p>{t('plugins.approve_brings')}</p>
  <dl class="brings">
    {#if parts.views.length > 0}
      <dt>{t('plugins.approve_views')}</dt>
      <dd>{parts.views.join(', ')}</dd>
    {/if}
    {#if parts.blocks.length > 0}
      <dt>{t('plugins.approve_blocks')}</dt>
      <dd>{parts.blocks.join(', ')}</dd>
    {/if}
  </dl>
  <p class="warning trust" id={`${id}-trust`}>
    <TriangleAlert />{t('plugins.approve_trust')}
  </p>
  <div class="buttons">
    <button type="button" bind:this={cancel} onclick={() => onanswer(false)}>
      {t('action.cancel')}
    </button>
    <button type="button" class="primary" onclick={() => onanswer(true)}>
      {t('plugins.approve')}
    </button>
  </div>
</Modal>

<style>
  .brings {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    margin: 0 0 12px;
  }

  .brings dt {
    font-weight: 600;
  }

  .brings dd {
    margin: 0;
  }

  .trust {
    display: flex;
    gap: 8px;
    align-items: flex-start;
  }

  .trust :global(svg) {
    flex: none;
  }
</style>
