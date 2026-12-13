<script lang="ts">
  // The devices tab of the track profile editor: a table of the track's
  // devices (name, id, kind, connection, main device, what happens when it
  // fails, status, test and remove), the settings of one device below it
  // (its connection fields and what only a track profile sets), and adding
  // a device. The id is made from the name when a device is added and never
  // changes. Logic in lib/devices.ts and lib/devicesPanel.ts.
  import ControllerConnectionFields from './ControllerConnectionFields.svelte';
  import IconButton from './IconButton.svelte';
  import type { Api, KnownPins } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import { hasClock, removeDevice, setMainDevice } from './lib/devices';
  import {
    addProposedDevice,
    addableKinds,
    canAddDevice,
    canRemoveDevice,
    connectionSummary,
    kindsFor,
    shownDevice,
    type DeviceStatuses,
  } from './lib/devicesPanel';
  import type { ConnectionKind } from './lib/controllerConnection';
  import { formatWhen } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { LED_BAUDS, ledSize, pictureMs, wledBaud } from './lib/ledLight';
  import { isOsrp } from './lib/osrp';
  import {
    MAX_DEVICES,
    OSRP_WATCHDOG_MAX_S,
    OSRP_WATCHDOG_MIN_S,
    OSRP_WATCHDOG_S,
    type DeviceForm,
    type TrackForm,
  } from './lib/profiles';
  import Plug from '@lucide/svelte/icons/plug';
  import Plus from '@lucide/svelte/icons/plus';
  import Settings from '@lucide/svelte/icons/settings';
  import Trash from '@lucide/svelte/icons/trash';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The form; changed in place and replaced as a whole. */
    track: TrackForm;
    /** The pins each device named when it was last connected, by device
     * id; a device missing has none known. */
    known?: Readonly<Partial<Record<string, KnownPins>>>;
    /** Each device's connection as the service reports it, by device id;
     * without it the table has no status column. */
    status?: DeviceStatuses;
    /** Tests a device; without it the rows have no test button. */
    ontest?: (device: DeviceForm) => void;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange?: () => void;
  }

  let {
    api,
    t,
    language,
    track = $bindable(),
    known = {},
    status,
    ontest,
    onloginchange = () => {},
  }: Props = $props();

  const id = $props.id();

  /** Whether the service runs on a Raspberry Pi, whose own pins may then be
   * chosen; `null` until it has said so. */
  let onPi = $state<boolean | null>(null);
  void (async () => {
    try {
      onPi = (await api.serviceHost()).rpi_gpio;
    } catch {
      // Not known: the pins are not offered.
    }
  })();

  /** The device whose settings show below the table, as last chosen. */
  let chosen = $state<string | null>(null);
  const shownId = $derived(shownDevice(track, chosen));
  const shownIndex = $derived(track.devices.findIndex((device) => device.id === shownId));
  const shown = $derived<DeviceForm | undefined>(track.devices[shownIndex]);
  const shownKnown = $derived(shown ? known[shown.id] : undefined);

  /** How many LEDs the LED light shown has and how long a picture for
   * them takes to send; `null` for another kind or without a size. */
  const picture = $derived.by(() => {
    const size = shown?.kind === 'adalight' ? ledSize(shown.ledLight) : null;
    if (!shown || size === null) return null;
    const leds = size.rows * size.columns;
    const ms = pictureMs(leds, shown.baud).toLocaleString(language, { maximumFractionDigits: 1 });
    return { leds, ms };
  });

  const removable = $derived(canRemoveDevice(track));

  let addKind = $state<ConnectionKind>('osrp_serial');
  let addName = $state('');
  const addKinds = $derived(addableKinds(track, onPi === true));
  const kindToAdd = $derived(addKinds.includes(addKind) ? addKind : addKinds[0]);

  const kindName = (kind: ConnectionKind) => t(`profiles.controller.${kind}`);
  const nameOf = (device: DeviceForm) => device.name.trim() || device.id;

  function connectionText(device: DeviceForm): string {
    const summary = connectionSummary(device);
    if (summary === null) return t('profiles.devices.connection_none');
    return 'text' in summary ? summary.text : t(summary.key, summary.params);
  }

  async function remove(device: DeviceForm) {
    const question = t('profiles.devices.confirm_remove', { name: nameOf(device) });
    if (!(await confirmDialog(t, question, { confirm: t('action.delete'), danger: true }))) return;
    track = removeDevice(track, device.id);
  }

  function add() {
    const added = addProposedDevice(track, kindToAdd, addName);
    if (added.id === null) return;
    track = added.form;
    chosen = added.id;
    addName = '';
  }

  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }
</script>

<p class="hint">{t('profiles.devices.hint')}</p>
<div class="table-frame">
  <table>
    <thead>
      <tr>
        <th scope="col">{t('profiles.devices.name')}</th>
        <th scope="col" title={t('profiles.devices.id_hint')}>{t('profiles.devices.id')}</th>
        <th scope="col">{t('profiles.devices.kind')}</th>
        <th scope="col">{t('profiles.devices.connection')}</th>
        <th scope="col">{t('profiles.devices.main')}</th>
        <th scope="col">{t('profiles.devices.on_failure')}</th>
        {#if status !== undefined}
          <th scope="col">{t('profiles.devices.status')}</th>
        {/if}
        <th scope="col"><span class="visually-hidden">{t('profiles.devices.actions')}</span></th>
      </tr>
    </thead>
    <tbody>
      {#each track.devices as device (device.id)}
        {@const name = nameOf(device)}
        {@const reported = status?.[device.id]}
        <tr class:shown={device.id === shownId}>
          <td>
            <input
              bind:value={device.name}
              aria-label={`${device.id}: ${t('profiles.devices.name')}`}
              autocomplete="off"
            />
          </td>
          <td><code title={t('profiles.devices.id_hint')}>{device.id}</code></td>
          <td>{kindName(device.kind)}</td>
          <td><span class="mono">{connectionText(device)}</span></td>
          <td>
            <input
              type="radio"
              name={`${id}-main`}
              checked={device.main}
              disabled={!hasClock(device.kind)}
              title={hasClock(device.kind) ? undefined : t('profiles.devices.main_no_clock')}
              aria-label={`${name}: ${t('profiles.devices.main')}`}
              onchange={() => (track = setMainDevice(track, device.id))}
            />
          </td>
          <td>
            <select
              value={device.main ? 'pause' : device.onFailure}
              disabled={device.main}
              title={device.main ? t('profiles.devices.on_failure_main') : undefined}
              aria-label={`${name}: ${t('profiles.devices.on_failure')}`}
              onchange={(e) => (device.onFailure = e.currentTarget.value as 'pause' | 'warn')}
            >
              <option value="pause">{t('profiles.devices.on_failure.pause')}</option>
              <option value="warn">{t('profiles.devices.on_failure.warn')}</option>
            </select>
          </td>
          {#if status !== undefined}
            <td>
              {#if reported}
                <span
                  class="status-dot"
                  data-level={reported.level}
                  role="img"
                  title={reported.label}
                  aria-label={reported.label}
                ></span>
              {/if}
            </td>
          {/if}
          <td>
            <div class="row-actions nowrap">
              <IconButton
                icon={Settings}
                label={t('profiles.devices.show_settings', { name })}
                onclick={() => (chosen = device.id)}
              />
              {#if ontest && device.kind !== 'adalight'}
                <IconButton
                  icon={Plug}
                  label={t('profiles.devices.test', { name })}
                  onclick={() => ontest(device)}
                />
              {/if}
              <IconButton
                icon={Trash}
                label={removable
                  ? t('profiles.devices.remove', { name })
                  : t('profiles.devices.remove_last')}
                disabled={!removable}
                onclick={() => remove(device)}
              />
            </div>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>
<p class="hint">{t('profiles.devices.on_failure_main')}</p>

{#if shown}
  <fieldset>
    <legend>{t('profiles.devices.settings_of', { name: nameOf(shown) })}</legend>
    <ControllerConnectionFields
      {api}
      {t}
      bind:kind={track.devices[shownIndex].kind}
      bind:port={track.devices[shownIndex].port}
      bind:tcpBy={track.devices[shownIndex].tcpBy}
      bind:host={track.devices[shownIndex].host}
      bind:tcpPort={track.devices[shownIndex].tcpPort}
      bind:uid={track.devices[shownIndex].uid}
      bind:boxNumber={track.devices[shownIndex].boxNumber}
      kinds={kindsFor(track, shown.id, onPi === true)}
      label={t('profiles.devices.kind')}
      {kindName}
      {onPi}
      {onloginchange}
    />
    {#if shown.kind === 'simulator'}
      <label class="check">
        <input type="checkbox" bind:checked={track.devices[shownIndex].simHalts} />
        <span>{t('profiles.sim_halts')}</span>
      </label>
      <p class="hint">{t('profiles.sim_halts_hint')}</p>
      <label class="check">
        <input type="checkbox" bind:checked={track.devices[shownIndex].simOwnLights} />
        <span>{t('profiles.sim_own_lights')}</span>
      </label>
      <p class="hint">{t('profiles.sim_own_lights_hint')}</p>
    {/if}
    {#if shown.kind === 'adalight'}
      <label class="narrow">
        <span>{t('profiles.leds.baud')}</span>
        <select bind:value={track.devices[shownIndex].baud}>
          {#each LED_BAUDS as baud (baud)}
            <option value={baud} disabled={shown.switchWled && !wledBaud(baud)}>{baud}</option>
          {/each}
        </select>
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={track.devices[shownIndex].switchWled} />
        <span>{t('profiles.leds.switch_wled')}</span>
      </label>
      <p class="hint">
        {t(shown.switchWled ? 'profiles.leds.switch_wled_hint' : 'profiles.leds.baud_hint')}
      </p>
      {#if picture !== null}
        <p class="hint">{t('profiles.leds.delay', picture)}</p>
      {/if}
      <p class="hint">{t('profiles.leds.setup_hint')}</p>
    {/if}
    {#if isOsrp(shown.kind)}
      <label class="narrow">
        <span>{t('profiles.watchdog')}</span>
        <input
          type="number"
          min={OSRP_WATCHDOG_MIN_S}
          max={OSRP_WATCHDOG_MAX_S}
          step="0.1"
          placeholder={String(OSRP_WATCHDOG_S)}
          value={shown.watchdogS ?? ''}
          oninput={(e) => (track.devices[shownIndex].watchdogS = numberOf(e.currentTarget))}
        />
      </label>
      <p class="hint">{t('profiles.watchdog_hint')}</p>
      {#if shownKnown}
        <p class="hint">
          {t('profiles.pins_known', {
            device: shownKnown.device_id,
            date: formatWhen(shownKnown.seen_at_s * 1000, language),
          })}
        </p>
      {:else}
        <p class="hint">{t('profiles.pins_unknown')}</p>
      {/if}
    {/if}
    {#if shown.kind === 'legacy_arduino_due' || shown.kind === 'legacy_usb_box'}
      {#if shownKnown}
        <p class="hint">
          {t('profiles.legacy_pins_known', {
            inputs: shownKnown.pins.filter((pin) => pin.input).length,
            outputs: shownKnown.pins.filter((pin) => pin.output).length,
            date: formatWhen(shownKnown.seen_at_s * 1000, language),
          })}
        </p>
      {:else}
        <p class="hint">{t('profiles.legacy_pins_unknown')}</p>
      {/if}
    {/if}
  </fieldset>
{/if}

<fieldset>
  <legend>{t('profiles.devices.add')}</legend>
  {#if canAddDevice(track)}
    <div class="pair">
      <label>
        <span>{t('profiles.devices.add_kind')}</span>
        <select
          value={kindToAdd}
          onchange={(e) => (addKind = e.currentTarget.value as ConnectionKind)}
        >
          {#each addKinds as kind (kind)}
            <option value={kind}>{kindName(kind)}</option>
          {/each}
        </select>
      </label>
      <label>
        <span>{t('profiles.devices.add_name')}</span>
        <input
          bind:value={addName}
          autocomplete="off"
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              add();
            }
          }}
        />
      </label>
    </div>
    <div>
      <button type="button" disabled={addName.trim() === ''} onclick={add}>
        <Plus />{t('profiles.devices.add')}
      </button>
    </div>
  {:else}
    <p class="hint">{t('profiles.devices.limit', { max: MAX_DEVICES })}</p>
  {/if}
</fieldset>

<style>
  /* The device whose settings show below the table. */
  tr.shown > td {
    background: var(--row-hover);
  }
</style>
