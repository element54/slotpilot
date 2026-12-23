<script lang="ts">
  // How many of the lanes asked are ready for the next start, with the help
  // about the ready buttons; nothing while no lane is asked.
  import HelpTip from './HelpTip.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Ready } from './lib/protocol';

  let {
    ready,
    t,
  }: {
    ready: Ready | null | undefined;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();
</script>

{#if ready && ready.lanes.length > 0}
  <span class="with-help muted">
    {t('ready.title', { ready: ready.ready.length, lanes: ready.lanes.length })}
    <HelpTip
      {t}
      topic={t('ready.title_plain')}
      text={t(ready.required ? 'ready.hint_required' : 'ready.hint')}
    />
  </span>
{/if}
