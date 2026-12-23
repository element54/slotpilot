<script lang="ts">
  // The version among the facts of the service page, with the check for a
  // newer one (administrators): only on a click the service asks GitHub.
  // What it found stands below (UpdateResult.svelte). Renders the `dd`s of
  // the version in the page's `dl.facts`.
  import { failureText, type Api, type UpdateCheck } from './lib/api';
  import type { Language, Translate } from './lib/i18n';
  import UpdateResult from './UpdateResult.svelte';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';

  interface Props {
    api: Api;
    t: Translate;
    language: Language;
    /** The version running, as the page shows it. */
    label: string;
    /** The version running (SemVer). */
    version: string;
    /** The service does not answer now. */
    gone: boolean;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, label, version, gone, onloginchange }: Props = $props();

  let found = $state.raw<UpdateCheck | null>(null);
  let error = $state<string | null>(null);
  let checking = $state(false);

  /** What was found, unless another version runs since (after an update). */
  const shown = $derived(found?.current === version ? found : null);

  async function check() {
    if (checking) return;
    checking = true;
    error = null;
    found = null;
    try {
      found = await api.checkForUpdate();
    } catch (reason) {
      error = failureText(reason, t, onloginchange);
    } finally {
      checking = false;
    }
  }
</script>

<dd class="version">
  {label}
  <button type="button" onclick={check} disabled={checking || gone}>
    <RefreshCw />{t(checking ? 'update.checking' : 'update.check')}
  </button>
</dd>
<dd class="result" class:empty={!error && !shown}>
  <!-- Stays in the page, so that screen readers hear what comes into it. -->
  <div role="status">
    {#if error}
      <p class="error">{error}</p>
    {:else if shown}
      <UpdateResult found={shown} {t} {language} />
    {/if}
  </div>
</dd>

<style>
  .version {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 16px;
    /* On one line with its term. */
    align-self: baseline;
  }

  /* As wide as the panel, below the version. */
  .result {
    grid-column: 1 / -1;
    margin-bottom: 8px;
  }

  /* Takes no room: not even the gap between the rows. */
  .result.empty {
    margin: -6px 0 0;
  }

  .result > div {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .error {
    margin: 0;
  }
</style>
