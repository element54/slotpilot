<script lang="ts">
  // Naming an OSRP device over Bluetooth LE by its uid: typed in, or picked
  // from the devices a search found nearby. The search runs only when
  // asked (a few seconds) and never during a run.
  import { type Api, type BleDevice, type BleSearch, failureText } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { bleDeviceName, sortBleDevices } from './lib/osrp';
  import { poll } from './lib/poll';
  import BluetoothSearching from '@lucide/svelte/icons/bluetooth-searching';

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

  function use(device: BleDevice) {
    if (device.uid !== null) uid = device.uid;
  }
</script>

<label>
  <span>{t('profiles.uid')}</span>
  <input bind:value={uid} spellcheck="false" autocomplete="off" {disabled} />
</label>
<p class="hint">{t('ble.uid_hint')}</p>
<p class="hint">{t('ble.pairing_hint')}</p>
<div class="device-list">
  <p class="note">
    {t('ble.found')}
    <button type="button" class="again" disabled={disabled || searching} onclick={start}>
      <BluetoothSearching />{t('ble.search')}
    </button>
  </p>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if searching}
    <p class="note" role="status">{t('ble.searching')}</p>
  {:else if search?.error}
    <p class="error" role="alert">{t('ble.failed', { reason: search.error })}</p>
  {:else if devices.length === 0}
    <p class="note">{asked ? t('ble.none') : t('ble.not_searched')}</p>
  {/if}
  {#if devices.length > 0}
    <ul>
      {#each devices as device, index (device.uid ?? `?${index}`)}
        <li class:chosen={device.uid !== null && device.uid === uid.trim().toUpperCase()}>
          <span>
            <strong>{bleDeviceName(device)}</strong>
            <span class="note">
              {#if device.uid}{device.uid} ·{/if}
              {t(`ble.reached.${device.reached}`)}{#if device.board}
                · {device.board}{/if}{#if device.firmware}
                · {device.firmware}{/if}
            </span>
            {#if device.detail}
              <span class="note">{device.detail}</span>
            {/if}
          </span>
          <button
            type="button"
            disabled={disabled || device.uid === null}
            onclick={() => use(device)}
          >
            {t('osrp.use')}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <p class="note">{t('ble.search_hint')}</p>
</div>
