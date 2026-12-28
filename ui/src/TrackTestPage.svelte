<script lang="ts">
  // Testing the chosen track profile against its devices: one section per
  // device (what it is, how it is connected, its pins with what each is
  // for and its level, the levels of every input and output, inputs that
  // change although the profile does not use them), what the levels mean
  // for each lane and start light, and the lanes' relays switched by hand
  // in setup, each on a relay whose device is connected (a relay lanes
  // share switches all of them, and says so), and the lamps of
  // LED start lights, lit one at a time. The levels of
  // every connected device show. Administrators only.
  import { controlUnitText } from './lib/controlUnit';
  import { isCarreraCu } from './lib/controllerConnection';
  import {
    type Api,
    type DeviceDiagnostics,
    type Lamp,
    type TrackDiagnostics,
    failureText,
  } from './lib/api';
  import { controllerKindKey, controllerNotice } from './lib/controller';
  import StatusDot from './StatusDot.svelte';
  import {
    clockText,
    configNotice,
    deviceLevel,
    deviceStateText,
    powerBypassNotices,
  } from './lib/deviceStatus';
  import { formatRaceClock } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneNumber } from './lib/lanes';
  import { occupancy, purposeTexts, type OccupiedPin } from './lib/occupancy';
  import { pinOptionText } from './lib/pinChoice';
  import type { PinDirection } from './lib/pinNames';
  import { trackFormFrom, trackLights, type SeenDevicePins, type TrackFile } from './lib/profiles';
  import { poll } from './lib/poll';
  import { lampText, testLamps } from './lib/startLightList';
  import {
    changedInputs,
    featureList,
    ioLabels,
    pinCells,
    pinText,
    lampUseText,
    laneStates,
    lightStates,
    refuelStates,
    relaySharers,
    laneChaosButtons,
    laneReadyButtons,
    laneReadyStates,
    startButtonStates,
    timingStates,
    type LevelsByDevice,
    type LightKind,
    type PinUse,
  } from './lib/wiring';
  import Eraser from '@lucide/svelte/icons/eraser';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  /** How often the levels are fetched. */
  const POLL_MS = 200;
  /** How often the track profile is read again, in case it was edited. */
  const PROFILE_MS = 5_000;
  const NO_IO = { inputs: [], outputs: [] };

  let diagnostics = $state<TrackDiagnostics | null>(null);
  let track = $state<TrackFile | null>(null);
  let trackRead = { id: '', at: 0 };
  let error = $state<string | null>(null);
  /** Inputs the profile does not use that changed while the page is open,
   * by device id. */
  let strays = $state<Record<string, number[]>>({});
  let lastInputs: Record<string, boolean[] | null> = {};

  function failed(problem: unknown) {
    error = failureText(problem, t, onloginchange);
  }

  async function ask() {
    try {
      const next = await api.trackDiagnostics();
      error = null;
      diagnostics = next;
      const now = Date.now();
      if (next.track.id !== trackRead.id || now - trackRead.at > PROFILE_MS) {
        trackRead = { id: next.track.id, at: now };
        track = (await api.track(next.track.id)).profile;
      }
      noteStrays(next);
    } catch (reason) {
      failed(reason);
    }
  }

  function noteStrays(next: TrackDiagnostics) {
    for (const entry of next.devices) {
      const id = entry.device.id;
      const inputs = entry.io?.inputs ?? null;
      const before = lastInputs[id] ?? null;
      lastInputs[id] = inputs;
      if (inputs === null || track === null) continue;
      const used = ioLabels(track, id).inputs;
      const known = strays[id] ?? [];
      const fresh = changedInputs(before, inputs).filter(
        (number) => !used.has(number) && !known.includes(number),
      );
      if (fresh.length > 0)
        strays = { ...strays, [id]: [...known, ...fresh].sort((a, b) => a - b) };
    }
  }

  $effect(() => poll(ask, POLL_MS));

  const devices = $derived(diagnostics?.devices ?? []);
  /** Which device sections were opened or closed, by device id; the main
   * device's is open at first. */
  let opened = $state<Record<string, boolean>>({});
  /** Whether pins are shown with their device's name. */
  const several = $derived(devices.length > 1);
  /** The pins each connected device names, by id, for the pins' names. */
  const seen = $derived<SeenDevicePins>(
    Object.fromEntries(
      devices.flatMap((entry) =>
        entry.info ? [[entry.device.id, { pins: entry.info.pins, seen: '' }]] : [],
      ),
    ),
  );
  /** What each device's wired pins are for, by device id. */
  const used = $derived(
    new Map<string, OccupiedPin[]>(
      track
        ? occupancy(trackFormFrom(track), seen).map((entry) => [entry.device.id, entry.pins])
        : [],
    ),
  );
  /** The levels of every device that reports them, by id. */
  const levels = $derived<LevelsByDevice>(
    Object.fromEntries(devices.flatMap((entry) => (entry.io ? [[entry.device.id, entry.io]] : []))),
  );
  const states = $derived(track ? laneStates(track, levels) : null);
  /** Whether a ready button of each lane is pressed. */
  const readyStates = $derived(track ? laneReadyStates(track, levels) : null);
  /** The inputs of each lane's refuel point, with their state if known. */
  const refuelling = $derived(track ? refuelStates(track, levels) : null);
  /** The inputs of each lane's timing points and speed trap. */
  const timing = $derived(track ? timingStates(track, levels) : null);
  /** The start buttons, each with whether it is pressed, if known. */
  const startButtons = $derived(track ? startButtonStates(track, levels) : []);
  /** Whether a relay on `device` can be switched now: in setup (the
   * service says), with its own device connected. */
  const switchable = (device: string) =>
    diagnostics !== null &&
    diagnostics.can_switch &&
    devices.some((entry) => entry.device.id === device && entry.device.state === 'connected');

  const laneName = (lane: number) => track?.lanes[lane]?.name || laneNumber(t, lane + 1);
  const deviceName = (entry: DeviceDiagnostics) => entry.device.name.trim() || entry.device.id;

  /** Input or output `number` of the device `device`, by its name where the
   * device names it, with the device's name when the track has several. */
  function pinOf(device: string, use: PinDirection, number: number): string {
    const entry = devices.find((each) => each.device.id === device);
    const text = pinText(entry?.info?.pins ?? [], number, use);
    return several && entry ? `${deviceName(entry)} · ${text}` : text;
  }

  /** The lamps of the start lights on each device, with their state where
   * the device reports its outputs. */
  const lights = $derived(
    track
      ? devices.flatMap((entry) =>
          lightStates(track!, entry.device.id, entry.io ?? NO_IO).map((lamp) => ({
            ...lamp,
            device: entry.device.id,
          })),
        )
      : [],
  );

  /** The LED start lights with their numbers among all start lights and
   * their types, whose lamps they have. */
  const ledLights = $derived(
    track
      ? trackLights(trackFormFrom(track)).flatMap(({ device, number, light, own }) => {
          const entry = devices.find((each) => each.device.id === device.id);
          return light === null && own === null && entry
            ? [{ entry, number, type: device.ledLight.type }]
            : [];
        })
      : [],
  );

  async function lightLamp(device: string, lamp: Lamp | null) {
    try {
      diagnostics = await api.testStartLight(device, lamp);
      error = null;
    } catch (reason) {
      failed(reason);
    }
  }

  function lampName(lamp: { kind: LightKind; light: number; lamp: number | null }) {
    const text = lampUseText(lamp);
    return t(text.key, text.params);
  }

  function useText(use: PinUse): string {
    if ('light' in use) return lampName(use);
    if (use.kind === 'start') return t('wiring.use.start', { button: use.button });
    const lane = use.lane === null ? t('wiring.no_lane') : laneName(use.lane);
    if (use.kind === 'timing_point')
      return t('wiring.use.timing_point', { lane, point: use.point });
    return t(`wiring.use.${use.kind}`, { lane });
  }

  /** Where a device is: its port, address or uid, or its box number. */
  function placeOf(entry: DeviceDiagnostics): string | null {
    const device = entry.device;
    if (device.box_number !== null) return `${t('profiles.box_number')} ${device.box_number}`;
    return device.port ?? device.address ?? device.uid;
  }

  /** The level of a device's pin as reported, `H` or `L`; `–` unknown. */
  function levelOf(entry: DeviceDiagnostics, use: 'input' | 'output', number: number): string {
    const levels = use === 'input' ? entry.io?.inputs : entry.io?.outputs;
    const high = levels?.[number - 1];
    return high === undefined ? '–' : high ? 'H' : 'L';
  }

  async function switchPower(lane: number, on: boolean) {
    try {
      diagnostics = await api.testLanePower(lane, on);
      error = null;
    } catch (reason) {
      failed(reason);
    }
  }

  async function switchLatency(on: boolean) {
    try {
      await api.switchLatency(on);
      error = null;
      await ask();
    } catch (reason) {
      failed(reason);
    }
  }

  async function clearLatency() {
    try {
      await api.clearLatency();
      error = null;
      await ask();
    } catch (reason) {
      failed(reason);
    }
  }

  const yesNo = (value: boolean | null, yes: MessageKey, no: MessageKey) =>
    value === null ? '–' : t(value ? yes : no);
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

{#snippet pinGrid(entry: DeviceDiagnostics, use: 'input' | 'output', levels: boolean[])}
  {@const cells = pinCells(levels, entry.info?.pins ?? [], use)}
  {@const labels = track ? ioLabels(track, entry.device.id) : null}
  {@const stray = use === 'input' ? (strays[entry.device.id] ?? []) : []}
  <div class="pins">
    {#each cells as cell (cell.number)}
      {@const uses = (use === 'input' ? labels?.inputs : labels?.outputs)?.get(cell.number) ?? []}
      <div
        class="pin-cell"
        class:high={cell.high}
        class:used={uses.length > 0}
        class:stray={stray.includes(cell.number)}
        title={uses.map(useText).join(', ')}
      >
        <span class="number">{cell.number}</span>
        {#if cell.label !== null}<span class="label">{cell.label}</span>{/if}
        <span class="level">{cell.high ? 'H' : 'L'}</span>
      </div>
    {/each}
  </div>
{/snippet}

{#snippet deviceSection(entry: DeviceDiagnostics)}
  {@const device = entry.device}
  {@const notice = controllerNotice(device, t)}
  {@const place = placeOf(entry)}
  {@const pins = used.get(device.id) ?? []}
  {@const stray = strays[device.id] ?? []}
  <details
    class="panel device fold"
    open={opened[device.id] ?? device.main}
    ontoggle={(event) => (opened[device.id] = event.currentTarget.open)}
  >
    <summary>
      <StatusDot level={deviceLevel(device)} label={deviceStateText(device, t)} />
      <strong>{deviceName(entry)}</strong>
      <span class="muted">
        {[
          t(controllerKindKey(device.kind)),
          device.main ? t('profiles.devices.main') : null,
          clockText(device, t),
        ]
          .filter((part) => part !== null)
          .join(' · ')}
      </span>
    </summary>
    <dl class="facts flow">
      <dt>{t('wiring.device_kind')}</dt>
      <dd>
        {t(controllerKindKey(device.kind))}{#if place}
          · <code>{place}</code>{/if}
      </dd>
      <dt>{t('wiring.state')}</dt>
      <dd>
        {#if notice}
          <span class:alert={notice.alert}>{notice.text}</span>
          {#if notice.detail}<br /><code>{notice.detail}</code>{/if}
        {:else if device.state === 'connected'}
          {t('wiring.connected')}
        {:else}
          {deviceStateText(device, t)}
        {/if}
        {#each powerBypassNotices([device], t) as bypassed (bypassed)}
          <br /><span class="warning">{bypassed}</span>
        {/each}
        {#if configNotice(device, t)}<br /><span class="warning">
            {configNotice(device, t)}
          </span>{/if}
      </dd>
      {#if entry.io}
        <dt>{t('wiring.board')}</dt>
        <dd>
          {t('wiring.board_io', {
            inputs: pinCells(entry.io.inputs, entry.info?.pins ?? [], 'input').length,
            outputs: pinCells(entry.io.outputs, entry.info?.pins ?? [], 'output').length,
          })}
        </dd>
      {/if}
      {#if entry.info}
        {#if entry.info.firmware !== null}
          <dt>{t('wiring.firmware')}</dt>
          <dd>{entry.info.firmware}</dd>
        {/if}
        {#if device.control_unit}
          <dt>{t('control_unit.state')}</dt>
          <dd>{controlUnitText(device.control_unit, t)}</dd>
        {/if}
        <dt>{t('wiring.features')}</dt>
        <dd>
          {featureList(entry.info.features)
            .map((feature) => t(`wiring.feature.${feature}`))
            .join(', ') || t('wiring.features_none')}
        </dd>
      {/if}
      {#if device.main || entry.clock_ms !== null}
        <dt>{t('wiring.clock')}</dt>
        <dd class="mono">
          {entry.clock_ms === null ? '–' : formatRaceClock(entry.clock_ms)}
        </dd>
      {/if}
    </dl>
    {#if !entry.io && device.kind !== 'adalight' && !isCarreraCu(device.kind)}
      <p class="muted">
        {t(device.kind === 'simulator' ? 'wiring.no_io_simulator' : 'wiring.no_io')}
      </p>
    {/if}

    {#if pins.length > 0}
      <h3 class="subhead">{t('profiles.occupancy.title')}</h3>
      <div class="table-frame compact fit">
        <table>
          <thead>
            <tr>
              <th scope="col">{t('profiles.occupancy.pin')}</th>
              <th scope="col">{t('profiles.occupancy.use')}</th>
              <th scope="col">{t('profiles.occupancy.purposes')}</th>
              <th scope="col">{t('wiring.level')}</th>
            </tr>
          </thead>
          <tbody>
            {#each pins as pin (`${pin.use}:${pin.number}`)}
              <tr class:warning={pin.twice}>
                <td class="mono">{pinOptionText(pin)}</td>
                <td>{t(`profiles.occupancy.${pin.use}`)}</td>
                <td>
                  {purposeTexts(pin)
                    .map((text) => t(text.key, text.params))
                    .join(', ')}
                </td>
                <td class="mono">{levelOf(entry, pin.use, pin.number)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else if track && device.kind !== 'adalight'}
      <p class="muted">{t('profiles.occupancy.unused', { device: deviceName(entry) })}</p>
    {/if}

    {#if entry.io}
      <h3 class="subhead">{t('wiring.inputs')}</h3>
      {@render pinGrid(entry, 'input', entry.io.inputs)}
      <p class="legend muted">{t('wiring.legend')}</p>
      {#if stray.length > 0}
        <p class="error" role="alert">
          {t('wiring.strays', {
            inputs: stray.map((number) => pinOf(device.id, 'input', number)).join(', '),
          })}
          <button onclick={() => (strays = { ...strays, [device.id]: [] })}>
            <Eraser />{t('wiring.strays_clear')}
          </button>
        </p>
      {/if}
      {#if entry.io.outputs.length > 0}
        <h3 class="subhead">{t('wiring.outputs')}</h3>
        {@render pinGrid(entry, 'output', entry.io.outputs)}
      {/if}
    {/if}
  </details>
{/snippet}

{#if diagnostics}
  <h2>{t('wiring.title', { name: diagnostics.track.name })}</h2>
  <section class="devices">
    {#each devices as entry (entry.device.id)}
      {@render deviceSection(entry)}
    {/each}
  </section>

  {#if track}
    <section class="lanes">
      {#each track.lanes as lane, index (index)}
        {@const state = states?.[index] ?? null}
        {@const chaos = laneChaosButtons(track, index)}
        {@const ready = laneReadyButtons(track, index)}
        <div class="panel lane" style:--lane-color={lane.color}>
          <h3>{laneName(index)}</h3>
          <dl class="facts flow">
            <dt>{t('wiring.sensor')}</dt>
            <dd>
              {#if lane.sensor}
                <span class="pin">
                  {t('wiring.input', {
                    number: pinOf(lane.sensor.device, 'input', lane.sensor.input),
                  })}
                </span>
                <span class="state-badge" class:paused={state?.sensor}>
                  {yesNo(state?.sensor ?? null, 'wiring.occupied', 'wiring.free')}
                </span>
              {:else}
                <span class="muted">{t('wiring.not_wired')}</span>
              {/if}
            </dd>
            <dt>{t('wiring.chaos')}</dt>
            <dd>
              {#if chaos.length > 0}
                {#each chaos as button (`${button.device}:${button.input}`)}
                  <span class="pin">
                    {t('wiring.input', { number: pinOf(button.device, 'input', button.input) })}
                  </span>
                {/each}
                <span class="state-badge" class:paused={state?.chaos}>
                  {yesNo(state?.chaos ?? null, 'wiring.pressed', 'wiring.released')}
                </span>
              {:else}
                <span class="muted">{t('wiring.not_wired')}</span>
              {/if}
            </dd>
            {#if ready.length > 0}
              <dt>{t('wiring.ready')}</dt>
              <dd>
                {#each ready as button (`${button.device}:${button.input}`)}
                  <span class="pin">
                    {t('wiring.input', { number: pinOf(button.device, 'input', button.input) })}
                  </span>
                {/each}
                <span class="state-badge" class:running={readyStates?.[index]}>
                  {yesNo(readyStates?.[index] ?? null, 'wiring.pressed', 'wiring.released')}
                </span>
              </dd>
            {/if}
            <dt>{t('wiring.refuel')}</dt>
            <dd>{t(`profiles.refuel.${lane.refuel?.kind ?? 'start_finish'}`)}</dd>
            {#each refuelling?.[index] ?? [] as pin (pin.kind)}
              <dt>{t(`wiring.input.${pin.kind}`)}</dt>
              <dd>
                <span class="pin">
                  {t('wiring.input', { number: pinOf(pin.device, 'input', pin.input) })}
                </span>
                <span class="state-badge" class:paused={pin.active}>
                  {yesNo(pin.active, 'wiring.occupied', 'wiring.free')}
                </span>
              </dd>
            {/each}
            {#each timing?.[index] ?? [] as pin (`${pin.kind}${pin.point}`)}
              <dt>{t(`wiring.input.${pin.kind}`, { point: pin.point ?? 1 })}</dt>
              <dd>
                <span class="pin">
                  {t('wiring.input', { number: pinOf(pin.device, 'input', pin.input) })}
                </span>
                <span class="state-badge" class:paused={pin.active}>
                  {yesNo(pin.active, 'wiring.occupied', 'wiring.free')}
                </span>
              </dd>
            {/each}
            <dt>{t('wiring.power')}</dt>
            <dd>
              {#if lane.power}
                <span class="pin">
                  {t('wiring.output', {
                    number: pinOf(lane.power.device, 'output', lane.power.output),
                  })}
                </span>
                <span class="state-badge" class:running={state?.power}>
                  {yesNo(state?.power ?? null, 'wiring.on', 'wiring.off')}
                </span>
                {#if switchable(lane.power.device)}
                  <button onclick={() => switchPower(index, !diagnostics!.power[index])}>
                    {t(diagnostics.power[index] ? 'wiring.switch_off' : 'wiring.switch_on')}
                  </button>
                {/if}
                {@const sharers = relaySharers(track, index)}
                {#if sharers.length > 0}
                  <span class="muted">
                    {t('wiring.power_shared', {
                      lanes: sharers.map(laneName).join(', '),
                      count: sharers.length,
                    })}
                  </span>
                {/if}
              {:else}
                <span class="muted">{t('wiring.not_wired')}</span>
              {/if}
            </dd>
          </dl>
        </div>
      {/each}
    </section>
    {#if track.lanes.some((lane) => lane.power && !switchable(lane.power.device))}
      <p class="hint">{t('wiring.switch_hint')}</p>
    {/if}
    {#if startButtons.length > 0}
      <section class="panel">
        <h3>{t('wiring.start_buttons')}</h3>
        <dl class="facts flow">
          {#each startButtons as button (button.button)}
            <dt>{t('wiring.use.start', { button: button.button })}</dt>
            <dd>
              <span class="pin">
                {t('wiring.input', { number: pinOf(button.device, 'input', button.input) })}
              </span>
              <span class="state-badge" class:paused={button.pressed}>
                {yesNo(button.pressed, 'wiring.pressed', 'wiring.released')}
              </span>
            </dd>
          {/each}
        </dl>
      </section>
    {/if}
    {#if lights.length > 0}
      <section class="panel">
        <h3>{t('wiring.lights')}</h3>
        <dl class="facts flow">
          {#each lights as lamp (`${lamp.device}:${lamp.output}`)}
            <dt>{lampName(lamp)}</dt>
            <dd>
              <span class="pin">
                {t('wiring.output', { number: pinOf(lamp.device, 'output', lamp.output) })}
              </span>
              {yesNo(lamp.on, 'wiring.on', 'wiring.off')}
            </dd>
          {/each}
        </dl>
      </section>
    {/if}
  {/if}

  {#each ledLights as { entry, number, type } (entry.device.id)}
    {@const enabled = diagnostics.can_test_lamps && entry.device.state === 'connected'}
    <section class="panel">
      <h3>{t('profiles.lights.title', { number, device: deviceName(entry) })}</h3>
      <p class="hint">{t('wiring.lamp_test_hint')}</p>
      <div class="buttons">
        {#each testLamps(type) as { slot, lamp } (lamp)}
          {@const name = lampText(slot, type)}
          <button
            class:primary={entry.test_lamp === lamp}
            aria-pressed={entry.test_lamp === lamp}
            disabled={!enabled}
            onclick={() => lightLamp(entry.device.id, lamp)}
          >
            {t(name.key, name.params)}
          </button>
        {/each}
        <button disabled={!enabled} onclick={() => lightLamp(entry.device.id, null)}>
          {t('wiring.lamp_test_off')}
        </button>
      </div>
    </section>
  {/each}

  <section class="panel latency">
    <h3>{t('wiring.latency')}</h3>
    <p class="hint">{t('wiring.latency_hint')}</p>
    <label class="check">
      <input
        type="checkbox"
        checked={diagnostics.latency_on}
        onchange={(event) => switchLatency(event.currentTarget.checked)}
      />
      {t('wiring.latency_on')}
    </label>
    {#if diagnostics.latency.length === 0}
      <p class="muted">
        {t(diagnostics.latency_on ? 'wiring.latency_none' : 'wiring.latency_off')}
      </p>
    {:else}
      <div class="table-frame">
        <table>
          <thead>
            <tr>
              <th>{t('wiring.latency_display')}</th>
              <th class="num">{t('wiring.latency_count')}</th>
              <th class="num">{t('wiring.latency_median')}</th>
              <th class="num">{t('wiring.latency_max')}</th>
              <th class="num">{t('wiring.latency_over')}</th>
              <th class="num">{t('wiring.latency_last')}</th>
            </tr>
          </thead>
          <tbody>
            {#each diagnostics.latency as display (display.display)}
              <tr>
                <td>{display.display}</td>
                <td class="num">{display.count}</td>
                <td class="num">{t('wiring.latency_ms', { ms: display.median_ms })}</td>
                <td class="num" class:alert={display.max_ms > 200}>
                  {t('wiring.latency_ms', { ms: display.max_ms })}
                </td>
                <td class="num" class:alert={display.over_limit > 0}>{display.over_limit}</td>
                <td class="num">
                  {t('wiring.latency_parts', {
                    controller: display.last.controller_ms,
                    service: display.last.service_ms,
                    round_trip: display.last.round_trip_ms,
                  })}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <button onclick={clearLatency}><Eraser />{t('wiring.latency_clear')}</button>
    {/if}
  </section>
{/if}

<style>
  .latency .alert {
    font-weight: 600;
  }

  .device {
    max-width: none;
  }

  .devices {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  /* The parts of a device's section apart from each other. */
  .device > :not(summary) + :not(summary) {
    margin-top: 12px;
  }

  /* The narrower boxes stay at the left, under the wide ones. */
  .panel {
    margin-inline: 0;
  }

  section + section,
  section + p {
    margin-top: 16px;
  }

  .alert {
    color: var(--fuel-empty);
  }

  .lanes {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 16px;
  }

  .lane {
    max-width: none;
    box-shadow: inset 0 5px 0 var(--lane-color);
  }

  .lane h3 {
    margin: 4px 0 0;
  }

  .pin {
    font-family: var(--font-mono);
    color: var(--muted);
  }

  .pins {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(52px, 1fr));
    gap: 6px;
  }

  .pin-cell {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 4px 0;
    border-radius: 8px;
    border: 2px solid transparent;
    background: var(--bg);
    font-family: var(--font-mono);
  }

  .pin-cell.high {
    background: color-mix(in srgb, var(--accent) 22%, var(--bg));
  }

  .pin-cell.used {
    border-color: var(--accent);
  }

  .pin-cell.stray {
    border-color: var(--fuel-empty);
  }

  .number {
    font-size: var(--text-2xs);
    color: var(--muted);
  }

  .label {
    font-size: var(--text-2xs);
    color: var(--muted);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .level {
    font-weight: 700;
  }

  .legend {
    font-size: var(--text-sm);
  }
</style>
