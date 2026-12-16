<script lang="ts">
  // Settings of logins: how long a new login lasts, and race control open
  // to everyone without a login. Administrators only.
  import { MAX_SESSION_LIFETIME_H, MIN_SESSION_LIFETIME_H, type Api, failureText } from './lib/api';
  import { EditorForm } from './lib/editorForm.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import SettingsForm from './SettingsForm.svelte';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  /** How long a new login lasts, in hours; `null` until read. */
  let lifetimeH = $state<number | null>(null);
  /** Race control open to everyone without a login. */
  let open = $state(false);
  const form = new EditorForm(() => ({ lifetimeH, open }));

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  async function load() {
    const settings = await api.settings();
    lifetimeH = settings.session_lifetime_h;
    open = settings.open_race_control;
  }

  async function save() {
    if (lifetimeH === null) return null;
    const saved = await api.setSettings({
      session_lifetime_h: lifetimeH,
      open_race_control: open,
    });
    lifetimeH = saved.session_lifetime_h;
    open = saved.open_race_control;
  }
</script>

<SettingsForm
  {t}
  title={t('settings.login_title')}
  {load}
  onsave={save}
  {failed}
  {form}
  saveDisabled={lifetimeH === null}
>
  <label>
    <span>{t('settings.session_lifetime')}</span>
    <input
      type="number"
      bind:value={lifetimeH}
      min={MIN_SESSION_LIFETIME_H}
      max={MAX_SESSION_LIFETIME_H}
      step="1"
      required
    />
  </label>
  <p class="hint">{t('settings.session_lifetime_hint')}</p>
  <label class="check">
    <input type="checkbox" bind:checked={open} />
    {t('settings.open_race_control')}
  </label>
  <p class="warning">{t('settings.open_race_control_hint')}</p>
</SettingsForm>
