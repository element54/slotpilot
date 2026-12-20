<script lang="ts">
  // Backup and restore of everything in one ZIP: database, profiles,
  // driver photos and voices, in tabs: automatic backups with their
  // settings, backing up by hand, and restoring from an upload or one of
  // the service's own backup files. Administrators only; a restore only in
  // setup.
  import FilePicker from './FilePicker.svelte';
  import HelpTip from './HelpTip.svelte';
  import { formatSize, formatWhen } from './lib/format';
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
  import { limitParams } from './lib/limits';
  import { backupState, downloadUrl } from './lib/transfer';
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
  import { pageUrl } from './lib/menu';
  import IconButton from './IconButton.svelte';
  import Tabs from './Tabs.svelte';
  import Download from '@lucide/svelte/icons/download';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import HardDriveDownload from '@lucide/svelte/icons/hard-drive-download';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Upload from '@lucide/svelte/icons/upload';
  import SettingsForm from './SettingsForm.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import { fail, type Outcome } from './lib/notice';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** Whether the service waits in setup, so a restore is possible. */
    inSetup: boolean;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
    /** Told the tab shown, for the page's "?" link (lib/help.ts). */
    ontabshown?: (tab: BackupTab) => void;
  }

  let { api, t, language, inSetup, onloginchange, ontabshown }: Props = $props();

  /** The tab shown; automatic backups when the page opens. */
  let tab = $state<BackupTab>(BACKUP_TABS[0]);
  $effect(() => ontabshown?.(tab));
  let file = $state<File | null>(null);
  let confirmed = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let restored = $state<Restored | null>(null);
  /** The restored data does not know this browser's login. */
  let loggedOut = $state(false);

  /** Automatic backups as the service last told. */
  let auto = $state<AutoBackupOverview | null>(null);
  /** The settings as edited; the service's once loaded. */
  let settings = $state<AutoBackupSettings>({
    schedule: 'off',
    weekday: 'monday',
    time: '03:00',
    after_race: false,
    voices: false,
    target: '',
    keep: 10,
  });
  const settingsForm = new EditorForm(() => settings);
  /** The settings' outcome (SettingsForm), also that of backing up now. */
  let autoMessage = $state<Outcome | null>(null);
  let backingUp = $state(false);

  const restoreState = $derived(backupState({ file: file !== null, confirmed, inSetup, busy }));

  const failed = (reason: unknown) => failureText(reason, t, onloginchange);

  /** Shows `overview`, and its settings in the fields if `fill`. */
  function show(overview: AutoBackupOverview, fill: boolean) {
    auto = overview;
    if (fill) settings = { ...overview.settings, target: overview.settings.target ?? '' };
  }

  async function load() {
    show(await api.autoBackups(), true);
  }

  async function save(): Promise<Outcome | void> {
    const problem = settingsProblem(settings);
    if (problem !== null) return fail(t(`backup.problem.${problem}`, limitParams));
    const target = settings.target?.trim() ?? '';
    show(await api.setAutoBackups({ ...settings, target: target === '' ? null : target }), true);
  }

  async function backUpNow() {
    backingUp = true;
    autoMessage = null;
    try {
      // The fields keep what is being edited.
      show(await api.runAutoBackup(), false);
    } catch (reason) {
      autoMessage = fail(failed(reason));
    } finally {
      backingUp = false;
    }
  }

  function chosen(picked: File) {
    file = picked;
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
        <p class="hint">{t('backup.auto_hint')}</p>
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
        <SettingsForm
          {t}
          title={t('backup.auto_settings')}
          sub
          {load}
          onsave={save}
          {failed}
          form={settingsForm}
          bind:notice={autoMessage}
        >
          <label>
            <span>{t('backup.schedule')}</span>
            <select bind:value={settings.schedule}>
              <option value="off">{t('backup.schedule.off')}</option>
              <option value="daily">{t('backup.schedule.daily')}</option>
              <option value="weekly">{t('backup.schedule.weekly')}</option>
            </select>
          </label>
          {#if settings.schedule === 'weekly'}
            <label>
              <span>{t('backup.weekday')}</span>
              <select bind:value={settings.weekday}>
                {#each WEEKDAYS as day (day)}
                  <option value={day}>{weekdayName(day, language)}</option>
                {/each}
              </select>
            </label>
          {/if}
          {#if settings.schedule !== 'off'}
            <label>
              <span>{t('backup.time')}</span>
              <input type="time" bind:value={settings.time} required />
            </label>
          {/if}
          <label class="check">
            <input type="checkbox" bind:checked={settings.after_race} />
            <span>{t('backup.after_race')}</span>
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={settings.voices} />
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
              bind:value={settings.target}
              autocomplete="off"
              spellcheck="false"
            />
          </div>
          <label>
            <span>{t('backup.keep')}</span>
            <input
              type="number"
              bind:value={settings.keep}
              min="1"
              max={MAX_KEEP}
              step="1"
              required
            />
          </label>
        </SettingsForm>
      {:else if tab === 'download'}
        <p class="hint">{t('backup.download_hint')}</p>
        <div>
          <a class="button primary" href={BACKUP_URL} download>
            <Download />{t('backup.download')}
          </a>
        </div>
      {:else}
        <p class="hint">{t('backup.restore_hint')}</p>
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
          <div>
            <FilePicker
              label={t('backup.choose')}
              icon={FolderOpen}
              accept="application/zip,.zip"
              disabled={busy}
              chosen={file?.name ?? null}
              onpick={(files) => chosen(files[0])}
            />
          </div>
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
                      <td>
                        <code>{backup.name}</code>
                        {#if backup.named_later}
                          <p class="warning">{t('backup.file_named_later')}</p>
                        {/if}
                      </td>
                      <td>{t(`backup.file_kind.${backup.kind}`)}</td>
                      <td>{formatWhen(backup.modified_at, language)}</td>
                      <td class="num">{formatSize(backup.size_bytes, language)}</td>
                      <td>
                        <div class="row-actions nowrap">
                          <IconButton
                            icon={Download}
                            label={t('backup.file_download')}
                            onclick={() => downloadUrl(backupFileUrl(backup.name), backup.name)}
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

  /* The settings' frame (SettingsForm.svelte) inside the tab, not a
     panel on a panel. */
  .tab-body > :global(.panel.settings) {
    margin-inline: 0;
    padding: 12px 0 0;
  }

  .detail {
    display: block;
    overflow-wrap: anywhere;
  }
</style>
