<script lang="ts">
  // The OSRP devices found besides the track profile's (USB, network, the
  // last Bluetooth LE search), each asked with INFO only; one of them can be
  // chosen to be managed on the page, e.g. to set up a spare. The list is
  // made when the page opens and when asked; a Bluetooth search runs only
  // when asked.
  import { type Api, type FoundDevice, failureText } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { foundDeviceName, sortFoundDevices } from './lib/controllerPage';
  import BluetoothSearching from '@lucide/svelte/icons/bluetooth-searching';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Settings from '@lucide/svelte/icons/settings';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The device found shown now (its link), `null` for none. */
    selected: string | null;
    /** Chooses a device found to show. */
    onchoose: (link: string) => void;
    onloginchange: () => void;
  }

  let { api, t, selected, onchoose, onloginchange }: Props = $props();

  /** How often a Bluetooth search is asked about while it runs. */
  const BLE_POLL_MS = 1_000;

  let devices = $state<FoundDevice[] | null>(null);
  let loading = $state(false);
  let searching = $state(false);
  let error = $state<string | null>(null);

  const shown = $derived(sortFoundDevices(devices ?? []));

  async function load() {
    loading = true;
    error = null;
    try {
      devices = await api.foundControllers();
    } catch (problem) {
      error = failureText(problem, t, onloginchange);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  async function searchBluetooth() {
    error = null;
    searching = true;
    try {
      await api.startBleSearch();
      while ((await api.bleSearch()).searching) {
        await new Promise((done) => setTimeout(done, BLE_POLL_MS));
      }
      await load();
    } catch (problem) {
      error = failureText(problem, t, onloginchange);
    } finally {
      searching = false;
    }
  }

  const yesNo = (value: boolean | null) =>
    value === null ? '–' : t(value ? 'controller_page.yes' : 'controller_page.no');
</script>

<section class="panel wide">
  <h2>{t('controller_page.found.title')}</h2>
  <p class="hint">{t('controller_page.found.hint')}</p>
  <div class="buttons">
    <button type="button" disabled={loading} onclick={load}>
      <RefreshCw />{t('controller_page.found.search')}
    </button>
    <button type="button" disabled={searching} onclick={searchBluetooth}>
      <BluetoothSearching />{t('controller_page.found.ble')}
    </button>
  </div>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if devices === null || loading || searching}
    <p class="muted" role="status">{t('state.loading')}</p>
  {/if}
  {#if devices !== null && shown.length === 0}
    <p class="muted">{t('controller_page.found.none')}</p>
  {:else if shown.length > 0}
    <div class="table-frame">
      <table>
        <thead>
          <tr>
            <th>{t('controller_page.found.device')}</th>
            <th>{t('controller_page.board')}</th>
            <th>{t('controller_page.firmware')}</th>
            <th>{t('controller_page.connection')}</th>
            <th>{t('controller_page.held')}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each shown as device (device.link)}
            <tr>
              <td>
                {foundDeviceName(device)}
                {#if device.error}<br /><span class="muted">{device.error}</span>{/if}
              </td>
              <td>{device.board ?? '–'}</td>
              <td>{device.firmware ?? '–'}</td>
              <td><code>{device.address ?? device.link}</code></td>
              <td>{yesNo(device.held)}</td>
              <td>
                {#if device.profile}
                  <span class="muted">{t('controller_page.found.profile')}</span>
                {:else if device.link === selected}
                  <span class="muted">{t('controller_page.found.shown')}</span>
                {:else}
                  <button type="button" onclick={() => onchoose(device.link)}>
                    <Settings />{t('controller_page.found.manage')}
                  </button>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  section {
    margin-top: 16px;
  }

  code {
    font-family: var(--font-mono);
    overflow-wrap: anywhere;
  }
</style>
