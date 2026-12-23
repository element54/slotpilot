<script lang="ts">
  // One OSRP device, opened from the list of the OSRP devices page, by its
  // link: one of the chosen track profile's (`profile:<device id>`, through
  // the race's connection) or another, through a session of its own. In
  // tabs: what it says about itself (renaming and restarting it), its
  // settings as it describes them (grouped, changed together in one form)
  // and its firmware. While its firmware is updated the page has no device
  // and shows how the update stands instead. Tabs show only for the capabilities the device
  // reports. Administrators only; nothing changes while a run is under way
  // or the start lights count down.
  import HelpTip from './HelpTip.svelte';
  import {
    type Api,
    type ControllerPage,
    type ControllerSetting,
    type FirmwareUpdate,
    failureText,
  } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import { controllerKindKey } from './lib/controller';
  import {
    changesOf,
    chosen,
    groupSettings,
    lockedBecause,
    refreshForm,
    stillCleared,
    toggled,
    valueProblem,
    type Locked,
  } from './lib/controllerPage';
  import type { MessageKey, Params } from './lib/i18n';
  import { choiceLabel, groupLabel, settingHelp, settingLabel } from './lib/oscSettings';
  import { isProfileId, linkOf } from './lib/osrpDevices';
  import { pageShows, underWay } from './lib/firmwareUpdate';
  import { poll } from './lib/poll';
  import { showsFirmware } from './lib/controllerPage';
  import ControllerFirmware from './ControllerFirmware.svelte';
  import FirmwareUpdateStatus from './FirmwareUpdateStatus.svelte';
  import OsrpDeviceName from './OsrpDeviceName.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import type { LeaveQuestion } from './lib/leaveGuard';
  import Tabs from './Tabs.svelte';
  import Check from '@lucide/svelte/icons/check';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Notice from './Notice.svelte';
  import { fail, ok, type Outcome } from './lib/notice';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The device: its link (`profile:<device id>` for one of the track
     * profile's; `profile` for its main device). */
    id: string;
    /** Back to the list. */
    onclose: () => void;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, id, onclose, onloginchange }: Props = $props();
  const fieldId = $props.id();

  /** How often the device is asked again. */
  const POLL_MS = 3_000;
  /** How often an update under way is asked about. */
  const UPDATE_POLL_MS = 500;

  let page = $state<ControllerPage | null>(null);
  let form = $state<Record<string, string>>({});
  let error = $state<string | null>(null);
  let message = $state<Outcome | null>(null);
  let saving = $state(false);
  /** Stored secrets to clear on saving. */
  let cleared = $state<string[]>([]);
  /** The device shown (its link); `null`: the track profile's main
   * device. The page shows another device with a new one of these. */
  // svelte-ignore state_referenced_locally
  const selected = linkOf(id);
  /** Whether the device shown is one of the track profile's. */
  // svelte-ignore state_referenced_locally
  const ofProfile = isProfileId(id);
  /** The service's last firmware update, of whichever device. */
  let update = $state<FirmwareUpdate | null>(null);
  /** Why the update cannot be asked about. */
  let followError = $state<string | null>(null);
  /** The image of an update is on its way to the service. */
  let uploading = $state(false);
  /** An update of this device was under way while the page showed it. */
  let followed = $state(false);
  /** What the device was last called. */
  let known = $state<string | null>(null);
  /** Whether an update of this device is under way. */
  const updating = $derived((update?.this_device ?? false) && underWay(update));

  const device = $derived(page?.device ?? null);
  const settings = $derived(device?.settings ?? []);
  /** Where the device is: its port or network address. */
  const where = $derived(device?.port ?? device?.address ?? null);
  const groups = $derived(groupSettings(settings));
  const hasSettings = $derived(
    device?.capabilities.some((cap) => cap.name === 'settings') ?? false,
  );
  const context = $derived({ mayChange: page?.may_change ?? false });
  const changes = $derived(changesOf(settings, form, cleared));
  const problems = $derived(
    settings.filter(
      (setting) =>
        changes[setting.key] !== undefined && valueProblem(setting, changes[setting.key]) !== null,
    ),
  );
  const pending = $derived(settings.some((setting) => setting.pending));

  type Tab = 'overview' | 'settings' | 'firmware';
  let tab = $state<Tab>('overview');

  const shows = $derived(
    pageShows({
      page,
      update,
      uploading,
      followed,
      failed: error !== null,
      firmwareTab: tab === 'firmware',
    }),
  );

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** The device's name being changed; `null` while it is only shown. Kept
   * here, so it stays while another tab is shown. */
  let nameDraft = $state<string | null>(null);

  /** Asks how the firmware update stands; back with its device once one of
   * this device has ended. */
  async function follow() {
    const before = updating;
    try {
      update = await api.firmwareUpdate(selected);
      followError = null;
    } catch (problem) {
      followError = failed(problem);
      return;
    }
    if (updating && !followed) {
      followed = true;
      // Where its result belongs.
      tab = 'firmware';
    }
    if (before && !updating) void ask();
  }

  async function ask() {
    // First, so that a device gone for an update is never called lost.
    if (!updating) await follow();
    try {
      const next = await api.controllerPage(selected);
      // The update began in between.
      if (next.device === null && next.state === 'updating' && !updating) await follow();
      form = refreshForm(next.device?.settings ?? [], form, settings);
      cleared = stillCleared(next.device?.settings ?? [], cleared);
      page = next;
      known = next.device?.name || next.device?.uid || known;
      error = null;
    } catch (problem) {
      error = failed(problem);
    }
  }

  $effect(() => poll(ask, POLL_MS));
  $effect(() => {
    if (updating) return poll(follow, UPDATE_POLL_MS, { immediately: false });
  });

  /** Hands the image to the service, which updates the device with it. */
  async function startUpdate(image: File, version: string | null) {
    uploading = true;
    try {
      await api.updateFirmware(image, version, selected);
      await follow();
    } finally {
      uploading = false;
    }
  }

  /** The settings changed and the name typed but not saved yet, to ask
   * before they are lost. */
  const editorForm = new EditorForm(() => [
    changes,
    nameDraft !== null && nameDraft.trim() !== (device?.name ?? '') ? nameDraft : null,
  ]);

  /** While an update waits for the device to keep the new firmware, leaving
   * only once confirmed, since the device should stay connected and
   * powered until then. */
  function updateQuestion(): LeaveQuestion | null {
    return updating || uploading
      ? {
          text: t('controller_page.firmware.leave_confirm'),
          confirm: t('action.ok'),
          cancel: t('action.cancel'),
          danger: false,
        }
      : null;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (Object.keys(changes).length === 0 || problems.length > 0) return;
    saving = true;
    message = null;
    try {
      const restart = await api.changeControllerSettings(changes, selected);
      message = ok(t(restart ? 'controller_page.saved_restart' : 'controller_page.saved'));
      // Read afresh; what was saved is no longer an edit.
      const next = await api.controllerPage(selected);
      form = refreshForm(next.device?.settings ?? [], {}, []);
      cleared = [];
      page = next;
    } catch (problem) {
      message = fail(failed(problem));
    } finally {
      saving = false;
    }
  }

  async function restart() {
    if (!(await confirmDialog(t, t('controller_page.restart_confirm')))) return;
    message = null;
    try {
      await api.restartController(selected);
      message = ok(t('controller_page.restarting'));
    } catch (problem) {
      message = fail(failed(problem));
    }
  }

  const yesNo = (value: boolean) => t(value ? 'controller_page.yes' : 'controller_page.no');

  const tabs = $derived(
    device === null
      ? []
      : (['overview', 'settings', 'firmware'] as const).filter(
          (each) =>
            each === 'overview' ||
            (each === 'settings' && hasSettings) ||
            (each === 'firmware' && showsFirmware(device)),
        ),
  );
  // A tab the device no longer offers: back to the overview.
  $effect(() => {
    if (tabs.length > 0 && !tabs.includes(tab)) tab = 'overview';
  });
  const title = $derived(
    device?.name ||
      device?.uid ||
      known ||
      page?.profile_name ||
      (ofProfile
        ? t('osrp_devices.badge.profile')
        : ((update?.this_device ? update.uid : null) ?? selected ?? '')),
  );

  /** What a locked setting says why; a run and the role say it elsewhere. */
  const lockedText: Partial<Record<Locked, MessageKey>> = {
    unknown: 'controller_page.locked.unknown',
  };

  function shown(setting: ControllerSetting): string {
    if (setting.type === 'secret') {
      return t(setting.empty ? 'controller_page.secret_empty' : 'controller_page.secret_set');
    }
    if (setting.type === 'bool') return yesNo(setting.value === '1');
    const value = setting.value ?? '';
    if (value === '') return '–';
    if (setting.type === 'enum' || setting.type === 'set') {
      return chosen(value)
        .map((choice) => choiceLabel(setting, choice, t))
        .join(', ');
    }
    return setting.unit ? `${value} ${setting.unit}` : value;
  }
</script>

{#if followError !== null || shows.error}
  <p class="error" role="alert">{followError ?? error}</p>
{/if}

{#snippet settingTip(setting: ControllerSetting)}
  {@const help = settingHelp(setting, t)}
  {#if help}<HelpTip {t} topic={settingLabel(setting, t)} text={help} />{/if}
{/snippet}

<EditorPanel {t} {title} form={editorForm} guard={updateQuestion} onback={onclose}>
  <p class="hint">
    {#if ofProfile}
      {page?.profile_name
        ? t('osrp_devices.profile_hint_named', { name: page.profile_name })
        : t('osrp_devices.profile_hint')}
    {:else}
      {t('controller_page.found.chosen')}
    {/if}
  </p>
  {#if shows.update}
    <FirmwareUpdateStatus {t} {update} {uploading} />
  {/if}
  {#if shows.content === 'loading'}
    <p class="muted" role="status">{t('state.loading')}</p>
  {:else if shows.content === 'reconnecting'}
    <p class="muted" role="status">{t('controller_page.reconnecting')}</p>
  {:else if shows.content === 'old_firmware'}
    <p class="error" role="alert">{t('api_error.old_firmware')}</p>
  {:else if shows.content === 'not_connected' && page !== null}
    <p class="muted">
      {t('controller_page.not_connected', { kind: t(controllerKindKey(page.kind)) })}
    </p>
  {:else if shows.content === 'no_osrp' && page !== null}
    <p class="muted">
      {t('controller_page.no_osrp', { kind: t(controllerKindKey(page.kind)) })}
    </p>
  {:else if shows.content === 'device' && page !== null && device !== null}
    {#if !page.may_change}
      <p class="hint">{t('controller_page.during_run')}</p>
    {/if}
    {#if device.foreign_cfg}
      <p class="warning" role="status">
        {t('controller_page.foreign_cfg', { cfg: device.cfg ?? '' })}
      </p>
    {:else if device.found_cfg !== null}
      <p class="warning" role="status">
        {t('controller_page.found_cfg', { cfg: device.found_cfg })}
      </p>
    {/if}
    <Tabs
      tabs={tabs.map((each) => ({ id: each, label: t(`osrp_devices.tab.${each}`) }))}
      bind:selected={tab}
      label={t('osrp_devices.tabs')}
      id="osrp-device"
    >
      <div class="tab-body">
        {#if tab === 'overview'}
          <dl class="facts">
            <dt>{t('controller_page.uid')}</dt>
            <dd class="mono">{device.uid}</dd>
            <OsrpDeviceName
              {api}
              {t}
              {device}
              link={selected}
              mayChange={page.may_change}
              bind:draft={nameDraft}
              onnamed={async () => {
                page = await api.controllerPage(selected);
              }}
              {onloginchange}
            />
            <dt>{t('controller_page.board')}</dt>
            <dd>{device.board}</dd>
            <dt>{t('controller_page.firmware')}</dt>
            <dd>
              {device.firmware}{#if device.trial}{' · '}{t('controller_page.trial')}{/if}
            </dd>
            <dt>{t('controller_page.proto')}</dt>
            <dd>OSRP {device.proto}</dd>
            <dt>{t('controller_page.connection')}</dt>
            <dd>
              {t(controllerKindKey(page.kind))}{#if where}{' · '}<code>{where}</code>{/if}
            </dd>
            <dt>{t('controller_page.cfg')}</dt>
            <dd class="mono">{device.cfg ?? t('controller_page.cfg_none')}</dd>
            <dt>{t('controller_page.capabilities')}</dt>
            <dd>
              {device.capabilities.map((cap) => [cap.name, ...cap.fields].join(' ')).join(', ') ||
                '–'}
            </dd>
          </dl>
          {#if hasSettings}
            <h3 class="subhead">
              {t('controller_page.restart')}<HelpTip {t} text={t('controller_page.restart_hint')} />
            </h3>
            <div class="buttons">
              <button
                type="button"
                disabled={!page.may_change || device.foreign_cfg || updating}
                onclick={restart}
              >
                <RotateCcw />{t('controller_page.restart')}
              </button>
            </div>
            <Notice notice={message} />
          {/if}
        {:else if tab === 'settings'}
          <form class="form" onsubmit={save}>
            {#if device.settings_error}
              <p class="error" role="alert">{device.settings_error}</p>
            {:else if settings.length === 0}
              <p class="muted">{t('controller_page.no_settings')}</p>
            {/if}
            {#if pending}
              <p class="hint">{t('controller_page.pending')}</p>
            {/if}
            {#each groups as group (group.group)}
              <fieldset class:plain={group.group === null}>
                {#if group.group !== null}<legend>{groupLabel(group.group, t)}</legend>{/if}
                {#each group.settings as setting (setting.key)}
                  {@const locked = lockedBecause(setting, context)}
                  {@const problem =
                    changes[setting.key] === undefined
                      ? null
                      : valueProblem(setting, changes[setting.key])}
                  <div class="setting">
                    {#if locked !== null}
                      <span class="name">
                        {settingLabel(setting, t)}{@render settingTip(setting)}
                      </span>
                      <span class="value">{shown(setting)}</span>
                      {@const why = lockedText[locked]}
                      {#if why}<p class="hint">{t(why)}</p>{/if}
                    {:else if setting.type === 'bool'}
                      <div class="with-help">
                        <label class="check">
                          <input
                            type="checkbox"
                            checked={form[setting.key] === '1'}
                            onchange={(e) =>
                              (form[setting.key] = e.currentTarget.checked ? '1' : '0')}
                          />
                          {settingLabel(setting, t)}
                        </label>
                        {@render settingTip(setting)}
                      </div>
                    {:else if setting.type === 'set'}
                      <fieldset class="plain">
                        <legend>{settingLabel(setting, t)}{@render settingTip(setting)}</legend>
                        {#each setting.values as choice (choice)}
                          <label class="check">
                            <input
                              type="checkbox"
                              checked={chosen(form[setting.key] ?? '').includes(choice)}
                              onchange={(e) =>
                                (form[setting.key] = toggled(
                                  setting,
                                  form[setting.key] ?? '',
                                  choice,
                                  e.currentTarget.checked,
                                ))}
                            />
                            {choiceLabel(setting, choice, t)}
                          </label>
                        {/each}
                      </fieldset>
                    {:else}
                      {@const inputId = `${fieldId}-${setting.key}`}
                      <div class="labelled">
                        <span class="with-help">
                          <label for={inputId}>
                            {settingLabel(setting, t)}{#if setting.unit}&nbsp;({setting.unit}){/if}
                          </label>
                          {@render settingTip(setting)}
                        </span>
                        {#if setting.type === 'enum'}
                          <select id={inputId} bind:value={form[setting.key]}>
                            {#each setting.values as choice (choice)}
                              <option value={choice}>{choiceLabel(setting, choice, t)}</option>
                            {/each}
                          </select>
                        {:else if setting.type === 'int'}
                          <input
                            id={inputId}
                            type="number"
                            min={setting.min}
                            max={setting.max}
                            step={setting.step}
                            bind:value={
                              () => form[setting.key] ?? '',
                              (value) => (form[setting.key] = `${value}`)
                            }
                          />
                        {:else if setting.type === 'secret'}
                          <input
                            id={inputId}
                            type="password"
                            autocomplete="new-password"
                            disabled={cleared.includes(setting.key)}
                            placeholder={t(
                              setting.empty
                                ? 'controller_page.secret_empty'
                                : 'controller_page.secret_keep',
                            )}
                            bind:value={form[setting.key]}
                          />
                        {:else}
                          <input id={inputId} type="text" bind:value={form[setting.key]} />
                        {/if}
                      </div>
                    {/if}
                    {#if locked === null && setting.type === 'secret' && setting.empty === false}
                      <label class="check">
                        <input
                          type="checkbox"
                          checked={cleared.includes(setting.key)}
                          onchange={(e) =>
                            (cleared = e.currentTarget.checked
                              ? [...cleared, setting.key]
                              : cleared.filter((key) => key !== setting.key))}
                        />
                        {t('controller_page.secret_clear')}
                      </label>
                    {/if}
                    {#if problem}
                      <p class="error" role="alert">{t(`controller_page.problem.${problem}`)}</p>
                    {/if}
                    {#if setting.restart}<p class="hint">
                        {t('controller_page.needs_restart')}
                      </p>{/if}
                  </div>
                {/each}
              </fieldset>
            {/each}
            <Notice notice={message} />
            {#if settings.some((setting) => lockedBecause(setting, context) === null)}
              <div class="buttons">
                <button
                  class="primary"
                  type="submit"
                  disabled={saving || Object.keys(changes).length === 0 || problems.length > 0}
                >
                  <Check />{t('action.save')}
                </button>
                <HelpTip {t} text={t('controller_page.settings_hint')} />
              </div>
            {/if}
          </form>
        {/if}
        <!-- Kept while another tab is shown, with the image chosen. -->
        {#if showsFirmware(device)}
          <div class="tab-part" hidden={tab !== 'firmware'}>
            <ControllerFirmware
              {api}
              {t}
              {device}
              running={uploading || underWay(update)}
              chosen={selected}
              mayChange={page.may_change}
              onupdate={startUpdate}
              {onloginchange}
            />
          </div>
        {/if}
      </div>
    </Tabs>
  {/if}
</EditorPanel>

<style>
  .tab-part {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .tab-part[hidden] {
    display: none;
  }

  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 12px;
  }

  .setting {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .setting .name {
    color: var(--muted);
    font-weight: 600;
  }
</style>
