<script lang="ts">
  // How a controller is reached: its kind, then the fields of that kind (a
  // serial port, an OSRP device on the network by uid or address, one over
  // Bluetooth LE by uid, a USB box's number, a Bepfe-Impulselektronik's
  // port, relays and start light; the simulator has none, the
  // Raspberry Pi's own pins only what to know about them). One
  // look wherever a controller is chosen: the track profile editor, the
  // connector test and the OSRP devices page. What each page adds of its
  // own (the simulator's options) goes after it.
  import HelpTip from './HelpTip.svelte';
  import type { Api } from './lib/api';
  import { controllerKindKey } from './lib/controller';
  import {
    BEPFE_LIGHTS,
    BEPFE_RELAYS,
    type BepfeLight,
    type BepfeRelays,
    type ConnectionKind,
    MAX_BOX_NUMBER,
    connectionKinds,
    hasPort,
    makerKey,
    untriedKey,
  } from './lib/controllerConnection';
  import type { MessageKey, Params } from './lib/i18n';
  import CarreraCuBleFields from './CarreraCuBleFields.svelte';
  import OsrpBleFields from './OsrpBleFields.svelte';
  import OsrpTcpFields from './OsrpTcpFields.svelte';
  import SerialPortInput from './SerialPortInput.svelte';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    kind: ConnectionKind;
    port: string;
    tcpBy: 'address' | 'uid';
    host: string;
    tcpPort: number | null;
    uid: string;
    /** `null`: the only box plugged in. */
    boxNumber: number | null;
    /** A Control Unit's Bluetooth address; empty: the first one found. */
    address?: string;
    /** How a Bepfe-Impulselektronik's relays are switched, and the start
     * light plugged into it (`null`: none). */
    bepfeRelays?: BepfeRelays;
    bepfeLight?: BepfeLight | null;
    /** The kinds offered, in this order; with one, no choice is shown. */
    kinds?: readonly ConnectionKind[];
    /** Asked before the kind chosen is taken; false keeps the kind it
     * had. Without it every choice is taken at once. */
    askKind?: (kind: ConnectionKind) => Promise<boolean>;
    /** The label of the choice of kind. */
    label: string;
    /** How a kind is named in the choice. */
    kindName?: (kind: ConnectionKind) => string;
    disabled?: boolean;
    /** Whether the service runs on a Raspberry Pi (`null`: not known), for
     * the hint that its pins cannot be connected elsewhere. */
    onPi?: boolean | null;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange?: () => void;
  }

  let {
    api,
    t,
    kind = $bindable(),
    port = $bindable(),
    tcpBy = $bindable(),
    host = $bindable(),
    tcpPort = $bindable(),
    uid = $bindable(),
    boxNumber = $bindable(),
    address = $bindable(''),
    bepfeRelays = $bindable('standard'),
    bepfeLight = $bindable(null),
    kinds = connectionKinds,
    askKind,
    label,
    kindName = (each) => t(controllerKindKey(each)),
    disabled = false,
    onPi = null,
    onloginchange = () => {},
  }: Props = $props();

  const id = $props.id();
  const untried = $derived(untriedKey(kind));
  const maker = $derived(makerKey(kind));

  async function chooseKind(select: HTMLSelectElement) {
    const next = select.value as ConnectionKind;
    if (askKind && !(await askKind(next))) {
      select.value = kind;
      return;
    }
    kind = next;
  }
</script>

{#if kinds.length > 1}
  <label>
    <span>{label}</span>
    <select value={kind} {disabled} onchange={(e) => void chooseKind(e.currentTarget)}>
      {#each kinds as each (each)}
        <option value={each}>{kindName(each)}</option>
      {/each}
    </select>
  </label>
{/if}
{#if kind === 'osrp_tcp'}
  <OsrpTcpFields {api} {t} bind:tcpBy bind:host bind:tcpPort bind:uid {disabled} />
{:else if kind === 'osrp_ble'}
  <OsrpBleFields {api} {t} bind:uid {disabled} {onloginchange} />
{:else if kind === 'carrera_cu_ble'}
  <CarreraCuBleFields {api} {t} bind:address {disabled} {onloginchange} />
{:else if hasPort(kind)}
  <SerialPortInput
    {api}
    {t}
    bind:value={port}
    label={t('profiles.port')}
    placeholder={t('profiles.port_hint')}
    {disabled}
  />
  {#if kind === 'carrera_cu_serial'}
    <p class="warning">{t('profiles.carrera_cu.ttl_warning')}</p>
  {:else if kind === 'bepfe'}
    <div class="labelled">
      <label for="{id}-relays">{t('profiles.bepfe.relays')}</label>
      <select id="{id}-relays" bind:value={bepfeRelays} {disabled}>
        {#each BEPFE_RELAYS as relays (relays)}
          <option value={relays}>{t(`profiles.bepfe.relays.${relays}`)}</option>
        {/each}
      </select>
    </div>
    <div class="labelled">
      <span class="with-help">
        <label for="{id}-light">{t('profiles.bepfe.light')}</label>
        <HelpTip {t} topic={t('profiles.bepfe.light')} text={t('profiles.bepfe.light_hint')} />
      </span>
      <select id="{id}-light" bind:value={bepfeLight} {disabled}>
        <option value={null}>{t('profiles.bepfe.light.none')}</option>
        {#each BEPFE_LIGHTS as light (light)}
          <option value={light}>{t(`profiles.bepfe.light.${light}`)}</option>
        {/each}
      </select>
    </div>
    <p class="hint">{t('profiles.bepfe.relays_hint')}</p>
  {/if}
{:else if kind === 'cockpitxp_usb_box'}
  <div class="labelled narrow">
    <span class="with-help">
      <label for="{id}-box">{t('profiles.box_number')}</label>
      <HelpTip {t} topic={t('profiles.box_number')} text={t('profiles.box_number_hint')} />
    </span>
    <input
      id="{id}-box"
      type="number"
      min="1"
      max={MAX_BOX_NUMBER}
      step="1"
      placeholder={t('profiles.box_number_auto')}
      value={boxNumber ?? ''}
      {disabled}
      oninput={(e) =>
        (boxNumber = Number.isNaN(e.currentTarget.valueAsNumber)
          ? null
          : e.currentTarget.valueAsNumber)}
    />
  </div>
{:else if kind === 'rpi_gpio'}
  {#if onPi === false}
    <p class="hint">{t('profiles.gpio_elsewhere')}</p>
  {/if}
  <p class="hint">
    {t('profiles.gpio_volts')}<HelpTip
      {t}
      topic={kindName('rpi_gpio')}
      text={t('profiles.gpio_hint')}
    />
  </p>
  <p class="hint">{t('profiles.gpio_power_hint')}</p>
{/if}
{#if untried}
  <p class="hint">{t(untried)}</p>
{/if}
{#if maker}
  <p class="hint">{t('profiles.independent', { maker: t(maker) })}</p>
{/if}
