<script lang="ts">
  // Naming an OSRP device over Bluetooth LE by its uid: typed in, or picked
  // in a combo box from the devices a search found nearby, started from
  // the list's first entry. The search runs only when asked (a few
  // seconds) and never during a run.
  import HelpTip from './HelpTip.svelte';
  import BleUnidentified from './BleUnidentified.svelte';
  import ComboBox from './ComboBox.svelte';
  import { type Api, type BleSearch, failureText } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { sortBleDevices } from './lib/osrp';
  import { bleUidOptions } from './lib/osrpChoice';
  import { poll } from './lib/poll';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    uid: string;
    disabled?: boolean;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange?: () => void;
  }

  let { api, t, uid = $bindable(), disabled = false, onloginchange = () => {} }: Props = $props();

  /** How often the search is asked about while it runs. */
  const POLL_MS = 1000;

  let search = $state<BleSearch | null>(null);
  let asked = $state(false);
  let error = $state<string | null>(null);
  const devices = $derived(sortBleDevices(search?.devices ?? []));
  const searching = $derived(search?.searching === true);
  const id = $props.id();

  /** What the list shows while it has no entries. */
  const note = $derived(
    error ??
      (searching
        ? t('ble.searching')
        : search?.error
          ? t('ble.failed', { reason: search.error })
          : asked
            ? t('ble.none')
            : t('ble.not_searched')),
  );

  async function load() {
    try {
      search = await api.bleSearch();
    } catch (reason) {
      error = failureText(reason, t, onloginchange);
    }
  }

  // The last search, then news while one runs.
  $effect(() =>
    poll(() => {
      if (search === null || search.searching) return load();
    }, POLL_MS),
  );

  async function start() {
    error = null;
    asked = true;
    try {
      await api.startBleSearch();
      await load();
    } catch (reason) {
      error = failureText(reason, t, onloginchange);
    }
  }
</script>

<div class="combo-labelled">
  <span class="with-help">
    <label for="{id}-uid">{t('profiles.uid')}</label>
    <HelpTip
      {t}
      topic={t('profiles.uid')}
      text={`${t('ble.uid_hint')}\n\n${t('ble.search_hint')}`}
    />
  </span>
  <ComboBox
    bind:value={uid}
    id="{id}-uid"
    options={(query) => bleUidOptions(devices, query, (how) => t(`ble.reached.${how}`))}
    {note}
    filters
    listLabel={t('ble.found')}
    buttonLabel={t('ble.show')}
    {disabled}
    action={{
      text: searching ? t('ble.searching') : t('ble.search'),
      disabled: disabled || searching,
      run: () => void start(),
    }}
  />
</div>
{#if error}
  <p class="error" role="alert">{error}</p>
{:else if searching}
  <p class="hint" role="status">{t('ble.searching')}</p>
{:else if search?.error}
  <p class="error" role="alert">{t('ble.failed', { reason: search.error })}</p>
{/if}
<BleUnidentified {t} {devices} />
<p class="hint">{t('ble.pairing_hint')}</p>
