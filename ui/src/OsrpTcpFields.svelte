<script lang="ts">
  // Naming an OSRP device on the network: by its uid or at a fixed
  // address, each typed in or picked from the devices found by mDNS
  // (combo boxes, the list fetched again every 2 s and when it opens).
  import HelpTip from './HelpTip.svelte';
  import ComboBox from './ComboBox.svelte';
  import type { Api, OsrpDevice } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { OSRP_TCP_PORT, sortDevices } from './lib/osrp';
  import { hostPort, tcpHostOptions, tcpUidOptions } from './lib/osrpChoice';
  import { poll } from './lib/poll';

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

  $effect(() => poll(load, POLL_MS));

  const id = $props.id();

  /** What the lists show while they have no entries. */
  const note = $derived(
    unavailable ? t('osrp.unavailable') : devices === null ? t('osrp.searching') : t('osrp.none'),
  );
</script>

<label>
  <span>{t('profiles.tcp_by')}</span>
  <select bind:value={tcpBy} {disabled}>
    <option value="uid">{t('profiles.tcp_by.uid')}</option>
    <option value="address">{t('profiles.tcp_by.address')}</option>
  </select>
</label>
{#if tcpBy === 'uid'}
  <div class="combo-labelled">
    <span class="with-help">
      <label for="{id}-uid">{t('profiles.uid')}</label>
      <HelpTip {t} topic={t('profiles.uid')} text={t('profiles.uid_hint')} />
    </span>
    <ComboBox
      bind:value={uid}
      id="{id}-uid"
      options={(query) => (devices === null ? null : tcpUidOptions(devices, query))}
      {note}
      filters
      listLabel={t('osrp.found')}
      buttonLabel={t('osrp.show')}
      {disabled}
      onopen={() => void load()}
    />
  </div>
{:else}
  <div class="combo-labelled">
    <label for="{id}-host">{t('profiles.host')}</label>
    <ComboBox
      bind:value={host}
      id="{id}-host"
      options={(query) => (devices === null ? null : tcpHostOptions(devices, query))}
      {note}
      filters
      listLabel={t('osrp.found')}
      buttonLabel={t('osrp.show')}
      placeholder={t('profiles.host_hint')}
      {disabled}
      onopen={() => void load()}
      onpick={(option) => (tcpPort = hostPort(devices ?? [], option.value))}
    />
  </div>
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
