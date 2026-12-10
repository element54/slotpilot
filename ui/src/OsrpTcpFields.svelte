<script lang="ts">
  // Naming an OSRP device on the network: by its uid (picked from the
  // devices found by mDNS, or typed in) or at a fixed address.
  import { onDestroy } from 'svelte';
  import type { Api, OsrpDevice } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { OSRP_TCP_PORT, deviceAddress, deviceName, sortDevices } from './lib/osrp';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    tcpBy: 'address' | 'uid';
    host: string;
    tcpPort: number | null;
    uid: string;
    disabled?: boolean;
  }

  let {
    api,
    t,
    tcpBy = $bindable(),
    host = $bindable(),
    tcpPort = $bindable(),
    uid = $bindable(),
    disabled = false,
  }: Props = $props();

  /** How often the devices found are fetched again. */
  const POLL_MS = 2000;

  let devices = $state<OsrpDevice[] | null>(null);
  let unavailable = $state(false);

  async function load() {
    try {
      devices = sortDevices(await api.osrpDevices());
      unavailable = false;
    } catch {
      unavailable = true;
    }
  }

  void load();
  const timer = setInterval(() => void load(), POLL_MS);
  onDestroy(() => clearInterval(timer));

  function use(device: OsrpDevice) {
    tcpBy = 'uid';
    uid = device.uid;
  }
</script>

<label>
  <span>{t('profiles.tcp_by')}</span>
  <select bind:value={tcpBy} {disabled}>
    <option value="uid">{t('profiles.tcp_by.uid')}</option>
    <option value="address">{t('profiles.tcp_by.address')}</option>
  </select>
</label>
{#if tcpBy === 'uid'}
  <label>
    <span>{t('profiles.uid')}</span>
    <input bind:value={uid} spellcheck="false" autocomplete="off" {disabled} />
  </label>
  <p class="hint">{t('profiles.uid_hint')}</p>
{:else}
  <label>
    <span>{t('profiles.host')}</span>
    <input
      bind:value={host}
      placeholder={t('profiles.host_hint')}
      spellcheck="false"
      autocomplete="off"
      {disabled}
    />
  </label>
  <label class="narrow">
    <span>{t('profiles.tcp_port')}</span>
    <input
      type="number"
      min="1"
      max="65535"
      step="1"
      placeholder={String(OSRP_TCP_PORT)}
      value={tcpPort ?? ''}
      {disabled}
      oninput={(e) =>
        (tcpPort = Number.isNaN(e.currentTarget.valueAsNumber)
          ? null
          : e.currentTarget.valueAsNumber)}
    />
  </label>
{/if}
<div class="found">
  <p class="note">
    {t('osrp.found')}
    <button type="button" class="again" onclick={() => void load()}>
      <RefreshCw />{t('osrp.search_again')}
    </button>
  </p>
  {#if unavailable}
    <p class="note">{t('osrp.unavailable')}</p>
  {:else if devices === null}
    <p class="note">{t('osrp.searching')}</p>
  {:else if devices.length === 0}
    <p class="note">{t('osrp.none')}</p>
  {:else}
    <ul>
      {#each devices as device (device.uid)}
        <li class:chosen={tcpBy === 'uid' && device.uid === uid.trim().toUpperCase()}>
          <span>
            <strong>{deviceName(device)}</strong>
            <span class="note">
              {device.uid} · {deviceAddress(device)}{#if device.board}
                · {device.board}{/if}{#if device.firmware}
                · {device.firmware}{/if}
            </span>
          </span>
          <button type="button" {disabled} onclick={() => use(device)}>{t('osrp.use')}</button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .found ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .found li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.35rem 0.5rem;
    border-radius: 6px;
  }
  .found li.chosen {
    outline: 2px solid var(--accent);
  }
  .found li > span {
    display: flex;
    flex-direction: column;
  }
  .hint,
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 0.9em;
  }
  button.again {
    margin-left: 0.5rem;
  }
</style>
