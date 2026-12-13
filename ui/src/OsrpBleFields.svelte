<script lang="ts">
  // Naming an OSRP device over Bluetooth LE by its uid: typed in, or picked
  // in a combo box from the devices a search found nearby, started from
  // the list's first entry. The search runs only when asked (a few
  // seconds) and never during a run.
  import ComboBox from './ComboBox.svelte';
  import { type Api, type BleSearch, failureText } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { bleDeviceName, sortBleDevices } from './lib/osrp';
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
  /** Devices found that gave no uid, so cannot be picked. */
  const withoutUid = $derived(devices.filter((device) => device.uid === null));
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
  <label for="{id}-uid">{t('profiles.uid')}</label>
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
{#if withoutUid.length > 0}
  <p class="hint">
    {t('ble.without_uid')}
    {#each withoutUid as device, index (index)}
      <br />{bleDeviceName(device)} · {t(`ble.reached.${device.reached}`)}{#if device.detail}
        · {device.detail}{/if}
    {/each}
  </p>
{/if}
<p class="hint">{t('ble.uid_hint')}</p>
<p class="hint">{t('ble.pairing_hint')}</p>
<p class="hint">{t('ble.search_hint')}</p>
