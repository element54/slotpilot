<script lang="ts">
  // In the form of a driver, a car or a team that another installation knows
  // too, by the package of a series: that it is so, and the way out of a
  // wrong match. Without a connection it shows nothing.
  import Unlink from '@lucide/svelte/icons/unlink';
  import type { Translate } from './lib/i18n';

  let {
    t,
    of,
    onrelease,
  }: {
    t: Translate;
    /** The one in the form; none for a new one. */
    of: { id: number; connected: boolean } | undefined;
    onrelease: (id: number) => Promise<unknown>;
  } = $props();

  let releasing = $state(false);

  async function release(id: number) {
    releasing = true;
    await onrelease(id);
    releasing = false;
  }
</script>

{#if of?.connected}
  <div class="connection">
    <p class="hint">{t('series_package.connected')}</p>
    <button type="button" disabled={releasing} onclick={() => void release(of.id)}>
      <Unlink />{t('series_package.release')}
    </button>
  </div>
{/if}

<style>
  .connection {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
  }

  p {
    flex: 1 1 20em;
    margin: 0;
  }
</style>
