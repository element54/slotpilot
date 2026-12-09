<script lang="ts">
  // Backup and restore of everything in one ZIP: database, profiles,
  // driver photos and voices. Administrators only; a restore only in setup.
  import { ApiError, apiErrorText, BACKUP_URL, type Api, type Restored } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { backupState } from './lib/transfer';
  import { pageUrl } from './lib/menu';
  import Download from '@lucide/svelte/icons/download';
  import Upload from '@lucide/svelte/icons/upload';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Whether the service waits in setup, so a restore is possible. */
    inSetup: boolean;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, inSetup, onloginchange }: Props = $props();

  let file = $state<File | null>(null);
  let confirmed = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let restored = $state<Restored | null>(null);
  /** The restored data does not know this browser's login. */
  let loggedOut = $state(false);

  const restoreState = $derived(backupState({ file: file !== null, confirmed, inSetup, busy }));

  function chosen(input: HTMLInputElement) {
    file = input.files?.[0] ?? null;
    confirmed = false;
    restored = null;
    error = null;
  }

  async function restore(event: SubmitEvent) {
    event.preventDefault();
    if (file === null || restoreState !== 'ready') return;
    if (!window.confirm(t('backup.confirm_dialog', { name: file.name }))) return;
    busy = true;
    error = null;
    try {
      restored = await api.restoreBackup(file);
      file = null;
      confirmed = false;
      loggedOut = (await api.me().catch(() => null))?.state !== 'logged_in';
      // Still logged in: reconnect, so this browser sees the restored data.
      if (!loggedOut) onloginchange();
    } catch (reason) {
      if (reason instanceof ApiError && reason.code === 'unauthorized') onloginchange();
      error = apiErrorText(reason, t);
    } finally {
      busy = false;
    }
  }
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

<section class="backup">
  <div class="panel">
    <h2>{t('backup.download_title')}</h2>
    <p class="muted">{t('backup.download_hint')}</p>
    <div>
      <a class="button primary" href={BACKUP_URL} download>
        <Download />{t('backup.download')}
      </a>
    </div>
  </div>

  <div class="panel">
    <h2>{t('backup.restore_title')}</h2>
    <p class="muted">{t('backup.restore_hint')}</p>
    {#if restored}
      <p class="success" role="status">
        {t('backup.restored', {
          created_at: new Date(restored.created_at).toLocaleString(),
          version: restored.app_version,
          path: restored.safety_backup,
        })}
      </p>
      {#if loggedOut}
        <p role="status">{t('backup.relogin')}</p>
        <div><a class="button primary" href={pageUrl('login')}>{t('backup.login')}</a></div>
      {/if}
    {/if}
    <form class="form" onsubmit={restore}>
      <label>
        <span>{t('backup.file')}</span>
        <input
          type="file"
          accept="application/zip,.zip"
          disabled={busy}
          onchange={(event) => chosen(event.currentTarget)}
        />
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={confirmed} disabled={busy || file === null} />
        <span>{t('backup.confirm')}</span>
      </label>
      {#if restoreState === 'not_in_setup'}
        <p class="muted">{t('backup.not_in_setup')}</p>
      {/if}
      <div>
        <button class="primary" type="submit" disabled={restoreState !== 'ready'}>
          <Upload />{busy ? t('backup.restoring') : t('backup.restore')}
        </button>
      </div>
    </form>
  </div>
</section>

<style>
  .backup {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(360px, 1fr));
    gap: 24px;
    align-items: start;
  }

  h2,
  p {
    margin-top: 0;
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .form label {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .form .check {
    flex-direction: row;
    align-items: center;
  }

  .muted {
    color: var(--muted);
  }
</style>
