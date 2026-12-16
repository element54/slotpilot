<script lang="ts">
  // Backup and restore of everything in one ZIP: database, profiles,
  // driver photos and voices, in tabs: automatic backups with their
  // settings, backing up by hand, and restoring from an upload or one of
  // the service's own backup files. Administrators only; a restore only in
  // setup.
  import HelpTip from './HelpTip.svelte';
  import { formatWhen } from './lib/format';
  import { confirmDialog } from './lib/confirm';
  import {
    BACKUP_URL,
    type Api,
    type AutoBackupOverview,
    type AutoBackupSettings,
    type Restored,
    failureText,
  } from './lib/api';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { backupState } from './lib/transfer';
  import {
    BACKUP_TABS,
    MAX_KEEP,
    WEEKDAYS,
    type BackupTab,
    backupFileUrl,
    failureKey,
    settingsProblem,
    weekdayName,
  } from './lib/backup';
  import { formatSize } from './lib/speechSettings';
  import { pageUrl } from './lib/menu';
  import IconButton from './IconButton.svelte';
  import Tabs from './Tabs.svelte';
  import Check from '@lucide/svelte/icons/check';
  import Download from '@lucide/svelte/icons/download';
  import HardDriveDownload from '@lucide/svelte/icons/hard-drive-download';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Upload from '@lucide/svelte/icons/upload';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** Whether the service waits in setup, so a restore is possible. */
    inSetup: boolean;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, inSetup, onloginchange }: Props = $props();

  /** The tab shown; automatic backups when the page opens. */
  let tab = $state<BackupTab>(BACKUP_TABS[0]);
  let file = $state<File | null>(null);
  let confirmed = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let restored = $state<Restored | null>(null);
  /** The restored data does not know this browser's login. */
  let loggedOut = $state(false);

  /** Automatic backups as the service last told. */
  let auto = $state<AutoBackupOverview | null>(null);
  /** The settings as edited. */
  let form = $state<AutoBackupSettings | null>(null);
  let autoMessage = $state<{ text: string; ok: boolean } | null>(null);
  let saveTried = $state(false);
  let backingUp = $state(false);

  const restoreState = $derived(backupState({ file: file !== null, confirmed, inSetup, busy }));
  const problem = $derived(form ? settingsProblem(form) : null);

  const failed = (reason: unknown) => failureText(reason, t, onloginchange);

  function show(overview: AutoBackupOverview) {
    auto = overview;
    form = { ...overview.settings, target: overview.settings.target ?? '' };
  }

  async function load() {
    try {
      show(await api.autoBackups());
    } catch (reason) {
      autoMessage = { text: failed(reason), ok: false };
    }
  }
  void load();

  async function save(event: SubmitEvent) {
    event.preventDefault();
    saveTried = true;
    if (form === null || problem !== null) return;
    const target = form.target?.trim() ?? '';
    autoMessage = null;
    try {
      show(await api.setAutoBackups({ ...form, target: target === '' ? null : target }));
      autoMessage = { text: t('settings.saved'), ok: true };
      saveTried = false;
    } catch (reason) {
      autoMessage = { text: failed(reason), ok: false };
    }
  }

  async function backUpNow() {
    backingUp = true;
    autoMessage = null;
    try {
      show(await api.runAutoBackup());
    } catch (reason) {
      autoMessage = { text: failed(reason), ok: false };
    } finally {
      backingUp = false;
    }
  }

  function chosen(input: HTMLInputElement) {
    file = input.files?.[0] ?? null;
    confirmed = false;
    restored = null;
    error = null;
  }

  /** Restores with `work` after asking about `name`. */
  async function restoreWith(name: string, work: () => Promise<Restored>): Promise<boolean> {
    const question = t('backup.confirm_dialog', { name });
    if (!(await confirmDialog(t, question, { danger: true }))) return false;
    busy = true;
    error = null;
    restored = null;
    try {
      restored = await work();
      loggedOut = (await api.me().catch(() => null))?.state !== 'logged_in';
      // Still logged in: reconnect, so this browser sees the restored data.
      if (!loggedOut) {
        onloginchange();
        void load();
      }
      return true;
    } catch (reason) {
      error = failed(reason);
      return false;
    } finally {
      busy = false;
    }
  }

  async function restore(event: SubmitEvent) {
    event.preventDefault();
    const chosenFile = file;
    if (chosenFile === null || restoreState !== 'ready') return;
    if (await restoreWith(chosenFile.name, () => api.restoreBackup(chosenFile))) {
      file = null;
      confirmed = false;
    }
  }

  function download(name: string) {
    const link = document.createElement('a');
    link.href = backupFileUrl(name);
    link.download = name;
    link.click();
  }
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

<section class="panel wide backup">
  <h2>{t('backup.title')}</h2>
  <Tabs
    tabs={BACKUP_TABS.map((id) => ({ id, label: t(`backup.tab.${id}`) }))}
    bind:selected={tab}
    label={t('backup.tabs')}
    id="backup"
  >
    <div class="tab-body">
      {#if tab === 'auto'}
        <p class="muted">{t('backup.auto_hint')}</p>
        {#if auto}
          <p>{t('backup.folder', { folder: auto.folder })}</p>
          {#if !auto.folder_available && auto.settings.target !== null}
            <p class="error">{t('backup.folder_missing')}</p>
          {/if}
          <p>
            {auto.last_success
              ? t('backup.last_success', {
                  when: formatWhen(auto.last_success.at * 1000, language),
                })
              : t('backup.never')}
          </p>
          {#if auto.last_failure}
            <p class:error={auto.notice === 'failed'}>
              {t('backup.last_failure', {
                when: formatWhen(auto.last_failure.at * 1000, language),
              })}
              {t(failureKey(auto.last_failure.kind))}
              {#if auto.last_failure.kind === 'write_failed' && auto.last_failure.detail}<small
                  class="detail"
                >
                  {auto.last_failure.detail}
                </small>{/if}
            </p>
          {/if}
          <div>
            <button type="button" disabled={backingUp || busy} onclick={backUpNow}>
              <HardDriveDownload />{backingUp ? t('backup.running') : t('backup.run_now')}
            </button>
          </div>
        {/if}
        {#if form}
          <form class="form" onsubmit={save}>
            <label>
              <span>{t('backup.schedule')}</span>
              <select bind:value={form.schedule}>
                <option value="off">{t('backup.schedule.off')}</option>
                <option value="daily">{t('backup.schedule.daily')}</option>
                <option value="weekly">{t('backup.schedule.weekly')}</option>
              </select>
            </label>
            {#if form.schedule === 'weekly'}
              <label>
                <span>{t('backup.weekday')}</span>
                <select bind:value={form.weekday}>
                  {#each WEEKDAYS as day (day)}
                    <option value={day}>{weekdayName(day, language)}</option>
                  {/each}
                </select>
              </label>
            {/if}
            {#if form.schedule !== 'off'}
              <label>
                <span>{t('backup.time')}</span>
                <input type="time" bind:value={form.time} required />
              </label>
            {/if}
            <label class="check">
              <input type="checkbox" bind:checked={form.after_race} />
              <span>{t('backup.after_race')}</span>
            </label>
            <label class="check">
              <input type="checkbox" bind:checked={form.voices} />
              <span>{t('backup.voices')}</span>
            </label>
            <div class="labelled">
              <span class="with-help">
                <label for="backup-target">{t('backup.target')}</label>
                <HelpTip {t} topic={t('backup.target')} text={t('backup.target_hint')} />
              </span>
              <input
                id="backup-target"
                type="text"
                bind:value={form.target}
                autocomplete="off"
                spellcheck="false"
              />
            </div>
            <label>
              <span>{t('backup.keep')}</span>
              <input
                type="number"
                bind:value={form.keep}
                min="1"
                max={MAX_KEEP}
                step="1"
                required
              />
            </label>
            {#if saveTried && problem}
              <p class="error" role="alert">{t(`backup.problem.${problem}`)}</p>
            {/if}
            {#if autoMessage}
              <p
                class={autoMessage.ok ? 'success' : 'error'}
                role={autoMessage.ok ? 'status' : 'alert'}
              >
                {autoMessage.text}
              </p>
            {/if}
            <div>
              <button type="submit"><Check />{t('action.save')}</button>
            </div>
          </form>
        {:else if autoMessage}
          <p class="error" role="alert">{autoMessage.text}</p>
        {/if}
      {:else if tab === 'download'}
        <p class="muted">{t('backup.download_hint')}</p>
        <div>
          <a class="button primary" href={BACKUP_URL} download>
            <Download />{t('backup.download')}
          </a>
        </div>
      {:else}
        <p class="muted">{t('backup.restore_hint')}</p>
        {#if restored}
          <p class="success" role="status">
            {t('backup.restored', {
              created_at: formatWhen(restored.created_at, language),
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

        {#if auto}
          <h3>{t('backup.files_title')}</h3>
          {#if auto.files.length === 0}
            <p class="muted">{t('backup.files_none')}</p>
          {:else}
            <div class="table-frame compact">
              <table>
                <thead>
                  <tr>
                    <th>{t('backup.file_name')}</th>
                    <th>{t('backup.file_kind')}</th>
                    <th>{t('backup.file_when')}</th>
                    <th class="num">{t('backup.file_size')}</th>
                    <th><span class="visually-hidden">{t('backup.file_download')}</span></th>
                  </tr>
                </thead>
                <tbody>
                  {#each auto.files as backup (backup.name)}
                    <tr>
                      <td><code>{backup.name}</code></td>
                      <td>{t(`backup.file_kind.${backup.kind}`)}</td>
                      <td>{formatWhen(backup.modified_at, language)}</td>
                      <td class="num">{formatSize(backup.size_bytes, language)}</td>
                      <td>
                        <div class="row-actions nowrap">
                          <IconButton
                            icon={Download}
                            label={t('backup.file_download')}
                            onclick={() => download(backup.name)}
                          />
                          <IconButton
                            icon={RotateCcw}
                            label={t('backup.file_restore')}
                            disabled={!inSetup || busy}
                            onclick={() =>
                              restoreWith(backup.name, () => api.restoreBackupFile(backup.name))}
                          />
                        </div>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
            {#if !inSetup}
              <p class="muted">{t('backup.not_in_setup')}</p>
            {/if}
          {/if}
        {/if}
      {/if}
    </div>
  </Tabs>
</section>

<style>
  .backup {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  h2,
  h3,
  p {
    margin: 0;
  }

  h3 {
    margin-top: 12px;
  }

  .detail {
    display: block;
    overflow-wrap: anywhere;
  }
</style>
