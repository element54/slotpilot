<script lang="ts">
  // The question before the plugins of a package are approved: the
  // package's name and version, each of its plugins with the race views
  // and blocks it brings and the rights it asks for, that approving covers
  // them all (those that are on run, each is switched on its tab), after a
  // replace that withdrew the approval what is new or asks for more, and the
  // warning that their code runs in the browsers of the displays and pages
  // that show them, with the login of whoever is signed in there, so only
  // plugins one trusts should be approved. Opened by `confirmApproval` in
  // lib/confirm.ts, on the app's dialog (Modal.svelte); the logic is in
  // lib/plugins.ts.
  import Modal from './Modal.svelte';
  import type { ApprovalWithdrawn, Plugin } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { approvalItems } from './lib/plugins';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

  let {
    t,
    language,
    name,
    version,
    plugins,
    withdrawn = null,
    onanswer,
  }: {
    t: (key: MessageKey, params?: Params) => string;
    language: string;
    /** The package's name. */
    name: string;
    /** The package's version, if it has one. */
    version: string | null;
    /** The plugins of the package. */
    plugins: Plugin[];
    /** What a replaced package asks for beyond the approval it lost. */
    withdrawn?: ApprovalWithdrawn | null;
    onanswer: (yes: boolean) => void;
  } = $props();

  const id = $props.id();
  const items = $derived(approvalItems(plugins, language, withdrawn));
  let cancel: HTMLButtonElement;
</script>

<Modal
  title={t('plugins.approve_title', { name })}
  describedby={`${id}-trust`}
  onclose={() => onanswer(false)}
  initialFocus={() => cancel}
>
  {#if version !== null}
    <p class="hint">{t('plugins.approve_version', { version })}</p>
  {/if}
  {#if withdrawn !== null}
    <p class="warning">{t('plugins.approve_withdrawn')}</p>
  {/if}
  <p>{t('plugins.approve_brings')}</p>
  {#each items as item, index (index)}
    <section class="plugin">
      <h3>
        {item.name}
        {#if item.change !== null}
          <span class="warning change">{t(`plugins.approve_${item.change}`)}</span>
        {/if}
      </h3>
      <dl class="brings">
        {#if item.views.length > 0}
          <dt>{t('plugins.approve_views')}</dt>
          <dd>{item.views.join(', ')}</dd>
        {/if}
        {#if item.blocks.length > 0}
          <dt>{t('plugins.approve_blocks')}</dt>
          <dd>{item.blocks.join(', ')}</dd>
        {/if}
        {#if item.role !== null}
          <dt>{t('plugins.rights')}</dt>
          <dd>{t(`plugins.role.${item.role}`)}</dd>
        {/if}
      </dl>
    </section>
  {/each}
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
  .plugin h3 {
    margin: 0 0 4px;
    font-size: 1rem;
  }

  .change {
    margin-left: 8px;
    font-size: var(--text-sm);
    font-weight: normal;
  }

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
