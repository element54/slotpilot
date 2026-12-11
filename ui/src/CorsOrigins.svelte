<script lang="ts">
  // The web addresses whose pages may call every endpoint with an API
  // token (cross-origin requests), for administrators: a list, adding one
  // and removing one, each saved at once.
  import { type Api, failureText } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import IconButton from './IconButton.svelte';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  let origins = $state<string[]>([]);
  let loaded = $state(false);
  let error = $state<string | null>(null);
  let address = $state('');

  /** Runs `work`, which answers the list as saved, and shows it. */
  async function run(work: () => Promise<string[]>): Promise<boolean> {
    error = null;
    try {
      origins = await work();
      loaded = true;
      return true;
    } catch (problem) {
      error = failureText(problem, t, onloginchange);
      return false;
    }
  }

  void run(() => api.corsOrigins());

  async function add(event: SubmitEvent) {
    event.preventDefault();
    if (address.trim() === '') return;
    if (await run(() => api.setCorsOrigins([...origins, address]))) address = '';
  }

  function remove(origin: string) {
    void run(() => api.setCorsOrigins(origins.filter((other) => other !== origin)));
  }
</script>

<section class="panel cors">
  <h3>{t('cors.title')}</h3>
  <p class="hint">{t('cors.hint')}</p>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if !loaded && error === null}
    <p class="muted" role="status">{t('state.loading')}</p>
  {:else if origins.length === 0}
    <p class="muted">{t('cors.none')}</p>
  {:else}
    <div class="table-frame compact fit">
      <table>
        <thead>
          <tr>
            <th>{t('cors.address')}</th>
            <th><span class="visually-hidden">{t('cors.remove')}</span></th>
          </tr>
        </thead>
        <tbody>
          {#each origins as origin (origin)}
            <tr>
              <td><code>{origin}</code></td>
              <td>
                <div class="row-actions">
                  <IconButton
                    icon={Trash}
                    label={t('cors.remove')}
                    onclick={() => remove(origin)}
                  />
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  <form class="add" onsubmit={add}>
    <label>
      <span class="visually-hidden">{t('cors.address')}</span>
      <input
        type="text"
        bind:value={address}
        placeholder={t('cors.placeholder')}
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <button type="submit" disabled={address.trim() === ''}><Plus />{t('cors.add')}</button>
  </form>
</section>

<style>
  .cors {
    max-width: 720px;
    margin-top: 16px;
  }

  .cors h3 {
    margin: 0;
  }

  .add {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }

  .add label {
    flex: 1;
  }

  .add input {
    width: 100%;
    font-family: var(--font-mono);
  }

  code {
    font-family: var(--font-mono);
  }
</style>
