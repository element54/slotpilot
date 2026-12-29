<script lang="ts">
  // The OSRP devices: a list of every one (the chosen track profile's, each
  // with the name the profile gives it, those found on USB, the network and
  // in the last Bluetooth LE search, those entered by hand and kept in this
  // browser), each opened on a page of its own (`/osrp-devices/<id>/manage`,
  // `OsrpDeviceDetail.svelte`). The list is made when the page opens and
  // when asked, connecting to no device: USB serial ports by their USB
  // descriptors (an OSRP device there is known only once opened), the
  // network by its announcements, Bluetooth by the last search's scan
  // responses; whether a host holds a device is known only for the track
  // profile's devices and the one managed. A Bluetooth search runs only
  // when asked. Administrators only.
  import HelpTip from './HelpTip.svelte';
  import {
    type Api,
    type BleDevice,
    type ControllerPage,
    type FoundDevice,
    failureText,
  } from './lib/api';
  import { type ConnectionKind, deviceLink, osrpKinds } from './lib/controllerConnection';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Editor } from './lib/menu';
  import {
    type DeviceRow,
    REMEMBERED_KEY,
    deviceRows,
    forget,
    parseRemembered,
    remember,
    rowName,
  } from './lib/osrpDevices';
  import { usbDetail } from './lib/serialPorts';
  import { confirmDelete } from './lib/confirm';
  import { poll } from './lib/poll';
  import type { Column } from './lib/table';
  import BleUnidentified from './BleUnidentified.svelte';
  import ControllerConnectionFields from './ControllerConnectionFields.svelte';
  import DataTable from './DataTable.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import IconButton from './IconButton.svelte';
  import OsrpDeviceDetail from './OsrpDeviceDetail.svelte';
  import BluetoothSearching from '@lucide/svelte/icons/bluetooth-searching';
  import Plug from '@lucide/svelte/icons/plug';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Settings from '@lucide/svelte/icons/settings';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    editor: Editor | null;
    onopen: (editor: Editor) => void;
    onclose: () => void;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, editor, onopen, onclose, onloginchange }: Props = $props();

  /** How often a Bluetooth search is asked about while it runs. */
  const BLE_POLL_MS = 1_000;

  let profile = $state<ControllerPage | null>(null);
  let found = $state<FoundDevice[] | null>(null);
  let nearby = $state<BleDevice[]>([]);
  let remembered = $state(parseRemembered(localStorage.getItem(REMEMBERED_KEY)));
  let loading = $state(false);
  let searching = $state(false);
  /** The search was started, so `checkSearch` asks until it ends. */
  let started = $state(false);
  let error = $state<string | null>(null);

  const rows = $derived(deviceRows(found ?? [], remembered));
  /** Whether the track profile has an OSRP device. */
  const hasProfileDevice = $derived(rows.some((row) => row.profile));
  const shown = $derived(editor?.kind === 'manage' ? editor.id : null);

  // A device entered by hand.
  let manual = $state(false);
  let kind = $state<ConnectionKind>('osrp_serial');
  let port = $state('');
  let tcpBy = $state<'address' | 'uid'>('address');
  let host = $state('');
  let tcpPort = $state<number | null>(null);
  let uid = $state('');
  let boxNumber = $state<number | null>(null);
  const manualLink = $derived(
    deviceLink({
      ...{ kind, port, tcpBy, host, tcpPort, uid, boxNumber },
      ...{ address: '', bepfeRelays: 'standard', bepfeLight: null },
    }),
  );

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  async function load() {
    loading = true;
    error = null;
    try {
      let search;
      [profile, found, search] = await Promise.all([
        api.controllerPage(null, true),
        api.foundControllers(),
        api.bleSearch(),
      ]);
      nearby = search.devices;
    } catch (problem) {
      error = failed(problem);
    } finally {
      loading = false;
    }
  }

  // The list, made afresh whenever it shows again.
  $effect(() => {
    if (shown === null) void load();
  });

  async function searchBluetooth() {
    error = null;
    searching = true;
    try {
      await api.startBleSearch();
      started = true;
    } catch (problem) {
      error = failed(problem);
      searching = false;
    }
  }

  /** Asks whether the search started here still runs; once it ends, the
   * list is made afresh with what it found. */
  async function checkSearch() {
    try {
      if ((await api.bleSearch()).searching) return;
      started = false;
      await load();
    } catch (problem) {
      started = false;
      error = failed(problem);
    }
    searching = false;
  }

  // Waits for the search with `poll`: it stops when the page is left and
  // rests while the tab is hidden.
  $effect(() => {
    if (started) return poll(checkSearch, BLE_POLL_MS);
  });

  function keep(links: string[]) {
    remembered = links;
    localStorage.setItem(REMEMBERED_KEY, JSON.stringify(links));
  }

  /** Forgets a device entered by hand, once confirmed. */
  async function forgetRow(row: DeviceRow) {
    if (!(await confirmDelete(t, rowName(row), t('osrp_devices.forget_consequence')))) return;
    keep(forget(remembered, row.id));
  }

  function open(id: string) {
    onopen({ kind: 'manage', id });
  }

  function openManual(event: SubmitEvent) {
    event.preventDefault();
    if (manualLink === null) return;
    keep(remember(remembered, manualLink));
    manual = false;
    open(manualLink);
  }

  const usbText = (row: DeviceRow) =>
    row.usb === null
      ? null
      : usbDetail(row.usb, (number) => t('serial_ports.serial_number', { number }));

  const transportText = (row: DeviceRow) =>
    row.transport === null ? '' : t(`osrp_devices.transport.${row.transport}`);

  const columns = $derived<Column<DeviceRow>[]>([
    { id: 'device', label: t('osrp_devices.col.device'), text: rowName },
    { id: 'board', label: t('osrp_devices.col.board'), text: (row) => row.board ?? '' },
    { id: 'firmware', label: t('osrp_devices.col.firmware'), text: (row) => row.firmware ?? '' },
    {
      id: 'connection',
      label: t('osrp_devices.col.connection'),
      text: (row) => `${transportText(row)} ${row.where ?? ''}`,
    },
    { id: 'actions', label: '' },
  ]);
</script>

{#if shown !== null}
  {#key shown}
    <OsrpDeviceDetail {api} {t} id={shown} {onclose} {onloginchange} />
  {/key}
{:else}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if manual}
    <form class="panel wide form" onsubmit={openManual}>
      <h2>{t('osrp_devices.manual_title')}<HelpTip {t} text={t('osrp_devices.manual_hint')} /></h2>
      <ControllerConnectionFields
        {api}
        {t}
        bind:kind
        bind:port
        bind:tcpBy
        bind:host
        bind:tcpPort
        bind:uid
        bind:boxNumber
        kinds={osrpKinds}
        label={t('osrp_devices.manual_kind')}
        {onloginchange}
      />
      <div class="buttons">
        <button type="submit" class="primary" disabled={manualLink === null}>
          <Plug />{t('osrp_devices.open')}
        </button>
        <button type="button" onclick={() => (manual = false)}>{t('action.cancel')}</button>
      </div>
    </form>
  {/if}

  <section class="panel wide">
    <h2>{t('osrp_devices.title')}<HelpTip {t} text={t('osrp_devices.intro')} /></h2>
    {#if profile && found !== null && !hasProfileDevice && !profile.kind.startsWith('osrp_')}
      <p class="muted">
        {t('osrp_devices.profile_none', { kind: t(`profiles.controller.${profile.kind}`) })}
      </p>
    {/if}
    <DataTable
      {rows}
      {columns}
      key={(row) => row.id}
      {t}
      label={t('osrp_devices.title')}
      empty={t('osrp_devices.none')}
      rowOpen={(row) => open(row.id)}
      loading={(found === null && error === null) || loading || searching}
      search={false}
    >
      {#snippet toolbar()}
        <button type="button" disabled={loading} onclick={load}>
          <RefreshCw />{t('controller_page.found.search')}
        </button>
        <button type="button" disabled={searching} onclick={searchBluetooth}>
          <BluetoothSearching />{t('controller_page.found.ble')}
        </button>
        <button type="button" disabled={manual} onclick={() => (manual = true)}>
          <Plug />{t('osrp_devices.manual')}
        </button>
      {/snippet}
      {#snippet cell(row, column)}
        {#if column.id === 'device'}
          <strong>{rowName(row)}</strong>
          {#if row.uid && row.name}<span class="muted mono"> {row.uid}</span>{/if}
          {#if row.profile}
            <br /><span class="muted">
              {row.profileName === null
                ? t('osrp_devices.badge.profile')
                : t('osrp_devices.badge.profile_named', { name: row.profileName })}
            </span>
          {/if}
          {#if row.manual}
            <br /><span class="muted">{t('osrp_devices.badge.manual')}</span>
          {/if}
          {#if row.updating}
            <br /><span class="muted">{t('osrp_devices.badge.updating')}</span>
          {/if}
          {#if row.unopened}
            <br /><span class="muted">{t('osrp_devices.badge.unopened')}</span>
          {/if}
        {:else if column.id === 'board'}
          {row.board ?? '–'}
        {:else if column.id === 'firmware'}
          {row.firmware ?? '–'}
        {:else if column.id === 'connection'}
          {transportText(row)}{#if row.where}{' · '}<code>{row.where}</code>{/if}
          {#if usbText(row)}<br /><span class="muted">{usbText(row)}</span>{/if}
        {:else}
          <span class="row-actions">
            <IconButton
              icon={Settings}
              label={t('osrp_devices.open')}
              onclick={() => open(row.id)}
            />
            {#if row.manual}
              <DeleteButton label={t('osrp_devices.forget')} onclick={() => void forgetRow(row)} />
            {/if}
          </span>
        {/if}
      {/snippet}
    </DataTable>
    <p class="hint radios">{t('osrp_devices.radios_hint')}</p>
    <BleUnidentified {t} devices={nearby} />
  </section>
{/if}

<style>
  form + section {
    margin-top: 16px;
  }

  .radios {
    margin-top: 12px;
  }

  code,
  .mono {
    overflow-wrap: anywhere;
  }

  .row-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }
</style>
