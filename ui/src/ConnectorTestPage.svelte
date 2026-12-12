<script lang="ts">
  // Testing a connector by hand: choose one and type in its settings,
  // connect, and follow what it reports (input changes, raw bytes if
  // wanted) in a table of its pins: an OSRP device's pins set up as
  // chosen, a legacy controller's as they are; switch outputs, press the
  // simulator's buttons. Administrators only, in setup only.
  import { tick } from 'svelte';
  import {
    type Api,
    type ConnectorLogEntry,
    type ConnectorTestSpec,
    type ConnectorTestStatus,
    failureText,
  } from './lib/api';
  import {
    appendLog,
    defaultPull,
    logLine,
    logText,
    pinChoices,
    pinRows,
    pinsChanged,
    type PinDraft,
    type PinRow,
  } from './lib/connectorTest';
  import { controllerKindKey } from './lib/controller';
  import { tcpTarget, tcpTargetValid, validUid } from './lib/osrp';
  import OsrpTcpFields from './OsrpTcpFields.svelte';
  import OsrpBleFields from './OsrpBleFields.svelte';
  import { formatRaceClock } from './lib/format';
  import type { PinName } from './lib/wiring';
  import type { MessageKey, Params } from './lib/i18n';
  import { poll } from './lib/poll';
  import Download from '@lucide/svelte/icons/download';
  import Eraser from '@lucide/svelte/icons/eraser';
  import Plug from '@lucide/svelte/icons/plug';
  import Unplug from '@lucide/svelte/icons/unplug';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  /** How often the status and the log are fetched. */
  const POLL_MS = 200;

  // The settings, as typed in.
  let kind = $state<ConnectorTestSpec['kind']>('legacy_arduino_due');
  // An OSRP device on the network.
  let tcpBy = $state<'address' | 'uid'>('uid');
  let host = $state('');
  let tcpPort = $state<number | null>(null);
  let uid = $state('');
  let port = $state('');
  /** `null`: the only box plugged in. */
  let boxNumber = $state<number | null>(null);
  let simLanes = $state(2);
  let raw = $state(false);

  let ports = $state<string[]>([]);
  let status = $state<ConnectorTestStatus | null>(null);
  let log = $state<ConnectorLogEntry[]>([]);
  let next = 0;
  let error = $state<string | null>(null);
  let follow = $state(true);
  let logBox = $state<HTMLElement | null>(null);

  const running = $derived(status?.state === 'connecting' || status?.state === 'connected');
  const connected = $derived(status?.state === 'connected');
  const settingsValid = $derived(
    kind === 'simulator'
      ? simLanes >= 1 && simLanes <= 8
      : kind === 'legacy_usb_box'
        ? boxNumber === null || (Number.isInteger(boxNumber) && boxNumber >= 1 && boxNumber <= 255)
        : kind === 'osrp_tcp'
          ? tcpTargetValid({ tcpBy, host, tcpPort, uid })
          : kind === 'osrp_ble'
            ? validUid(uid)
            : port.trim() !== '',
  );
  /** The names of the pins, kept after the test ends for the log. */
  let pins = $state<PinName[]>([]);
  $effect(() => {
    if (status && status.pins.length > 0) pins = status.pins;
  });
  const lines = $derived(log.map((entry) => logLine(entry, t, pins)));
  const rows = $derived(status ? pinRows(status) : []);
  /** Pins set up otherwise on the page, not yet sent. */
  let draft = $state<PinDraft>({});
  const changed = $derived(pinsChanged(rows, draft));
  const fixedPins = $derived(rows.length > 0 && rows[0].fixed);

  function failed(problem: unknown) {
    error = failureText(problem, t, onloginchange);
  }

  async function ask() {
    try {
      const fresh = await api.connectorTest(next);
      status = fresh;
      next = fresh.next;
      if (fresh.entries.length > 0) {
        log = appendLog(log, fresh.entries);
        if (follow) {
          await tick();
          logBox?.scrollTo({ top: logBox.scrollHeight });
        }
      }
    } catch (reason) {
      failed(reason);
    }
  }

  // Goes on in a hidden tab: the service ends a test no page asks about.
  $effect(() => poll(ask, POLL_MS, { immediately: false, whileHidden: true }));

  async function loadPorts() {
    try {
      ports = await api.serialPorts();
    } catch (reason) {
      failed(reason);
    }
  }

  void (async () => {
    await ask();
    // Settings of a test under way, so that they show what runs.
    if (status?.kind) {
      kind = status.kind;
      if (status.port !== null && status.kind !== 'osrp_tcp' && status.kind !== 'osrp_ble') {
        port = status.port;
      }
      if (status.box_number !== null) boxNumber = status.box_number;
      if (status.kind === 'simulator') simLanes = status.lanes;
      raw = status.raw;
    }
    await loadPorts();
  })();

  /** Runs a request, showing why it failed, and fetches the news. */
  async function act(request: () => Promise<void>) {
    try {
      await request();
      error = null;
    } catch (reason) {
      failed(reason);
    }
    await ask();
  }

  function connect() {
    const inputs = { raw };
    const spec: ConnectorTestSpec =
      kind === 'simulator'
        ? { kind, lanes: simLanes, raw }
        : kind === 'legacy_usb_box'
          ? { kind, ...(boxNumber === null ? {} : { box_number: boxNumber }), ...inputs }
          : kind === 'osrp_tcp'
            ? { kind, ...tcpTarget({ tcpBy, host, tcpPort, uid }), ...inputs }
            : kind === 'osrp_ble'
              ? { kind, uid: uid.trim().toUpperCase(), ...inputs }
              : { kind, port: port.trim(), ...inputs };
    log = [];
    draft = {};
    void act(() => api.startConnectorTest(spec));
  }

  function toggleRaw() {
    if (running) void act(() => api.connectorTestRaw(raw));
  }

  /** Toggles output `number`, leaving the others as they are. */
  function switchOutput(number: number) {
    const outputs = status?.io?.outputs;
    if (!outputs) return;
    const wanted = outputs.map((high, at) => (at === number - 1 ? !high : high));
    void act(() => api.connectorTestOutputs(wanted));
  }

  /** How `row` is to be set up: as changed on the page, else as it is. */
  function wanted(row: PinRow) {
    return draft[row.number] ?? { mode: row.mode, pull: row.pull };
  }

  function setMode(row: PinRow, mode: PinRow['mode']) {
    const pull = mode !== 'input' ? 'none' : row.mode === 'input' ? row.pull : defaultPull(row);
    draft = { ...draft, [row.number]: { mode, pull } };
  }

  function setPull(row: PinRow, pull: PinRow['pull']) {
    draft = { ...draft, [row.number]: { mode: wanted(row).mode, pull } };
  }

  function applyPins() {
    const choices = pinChoices(rows, draft);
    draft = {};
    void act(() => api.connectorTestPins(choices));
  }

  function download() {
    const blob = new Blob([logText(log, t, pins)], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
    link.href = url;
    link.download = `connector-test-${stamp}.txt`;
    link.click();
    URL.revokeObjectURL(url);
  }
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

<section class="panel wide">
  <h2>{t('connector_test.title')}</h2>
  <p class="muted">{t('connector_test.intro')}</p>

  <form
    class="settings"
    onsubmit={(event) => {
      event.preventDefault();
      connect();
    }}
  >
    <fieldset disabled={running}>
      <label>
        {t('connector_test.kind')}
        <select bind:value={kind}>
          <option value="legacy_arduino_due">{t(controllerKindKey('legacy_arduino_due'))}</option>
          <option value="legacy_usb_box">{t(controllerKindKey('legacy_usb_box'))}</option>
          <option value="osrp_serial">{t(controllerKindKey('osrp_serial'))}</option>
          <option value="osrp_tcp">{t(controllerKindKey('osrp_tcp'))}</option>
          <option value="osrp_ble">{t(controllerKindKey('osrp_ble'))}</option>
          <option value="simulator">{t(controllerKindKey('simulator'))}</option>
        </select>
      </label>
      {#if kind !== 'simulator'}
        {#if kind === 'legacy_usb_box'}
          <label>
            {t('profiles.box_number')}
            <input
              type="number"
              min="1"
              max="255"
              step="1"
              placeholder={t('profiles.box_number_auto')}
              value={boxNumber ?? ''}
              oninput={(e) =>
                (boxNumber = Number.isNaN(e.currentTarget.valueAsNumber)
                  ? null
                  : e.currentTarget.valueAsNumber)}
            />
          </label>
        {:else if kind === 'osrp_tcp'}
          <OsrpTcpFields {api} {t} bind:tcpBy bind:host bind:tcpPort bind:uid disabled={running} />
        {:else if kind === 'osrp_ble'}
          <OsrpBleFields {api} {t} bind:uid disabled={running} {onloginchange} />
        {:else}
          <label>
            {t('connector_test.port')}
            <input
              bind:value={port}
              list="connector-test-ports"
              spellcheck="false"
              placeholder={ports[0] ?? '/dev/ttyACM0, COM3'}
            />
            <datalist id="connector-test-ports">
              {#each ports as found (found)}
                <option value={found}></option>
              {/each}
            </datalist>
          </label>
        {/if}
      {:else}
        <label>
          {t('connector_test.lanes')}
          <input type="number" min="1" max="8" bind:value={simLanes} />
        </label>
      {/if}
    </fieldset>
    {#if (kind === 'legacy_arduino_due' || kind === 'osrp_serial') && !running}
      <p class="muted small">
        {ports.length > 0
          ? `${t('connector_test.ports_found')}: ${ports.join(', ')}`
          : t('connector_test.ports_none')}
      </p>
    {/if}
    <div class="actions">
      <label class="check">
        <input type="checkbox" bind:checked={raw} onchange={toggleRaw} />
        {t('connector_test.raw')}
      </label>
      {#if running}
        <button type="button" onclick={() => act(() => api.stopConnectorTest())}>
          <Unplug />{t('connector_test.disconnect')}
        </button>
      {:else}
        <button type="submit" class="primary" disabled={!settingsValid}>
          <Plug />{t('connector_test.connect')}
        </button>
      {/if}
    </div>
  </form>
</section>

{#if status && status.state !== 'idle'}
  <section class="panel wide">
    <dl>
      <dt>{t('connector_test.state')}</dt>
      <dd>
        <span
          class="state"
          class:on={connected}
          class:bad={status.state === 'failed' || status.state === 'lost'}
        >
          {t(`connector_test.state.${status.state}`)}
        </span>
        {#if status.kind}
          {t(controllerKindKey(status.kind))}{#if status.port}
            · <code>{status.port}</code>{/if}{#if status.box_number !== null}
            · {t('profiles.box_number')} {status.box_number}{/if}
        {/if}
      </dd>
      {#if status.io}
        <dt>{t('wiring.board')}</dt>
        <dd>
          {t('wiring.board_io', {
            inputs: rows.filter((row) => row.mode === 'input').length,
            outputs: rows.filter((row) => row.mode === 'output').length,
          })}
        </dd>
      {/if}
      <dt>{t('wiring.clock')}</dt>
      <dd class="mono">{status.clock_ms === null ? '–' : formatRaceClock(status.clock_ms)}</dd>
    </dl>

    {#if connected && status.kind === 'simulator'}
      <h3>{t('connector_test.sim')}</h3>
      <div class="sim">
        {#each Array.from({ length: status.lanes }, (_, lane) => lane) as lane (lane)}
          <div class="sim-lane">
            <strong>{t('lane.name', { number: lane + 1 })}</strong>
            <button onclick={() => act(() => api.connectorTestSim('pass', lane))}>
              {t('connector_test.sim.pass')}
            </button>
            <button onclick={() => act(() => api.connectorTestSim('leave', lane))}>
              {t('connector_test.sim.leave')}
            </button>
            <button onclick={() => act(() => api.connectorTestSim('chaos', lane))}>
              {t('connector_test.sim.chaos')}
            </button>
          </div>
        {/each}
      </div>
    {/if}

    {#if rows.length > 0}
      <h3>{t('connector_test.pins')}</h3>
      <p class="muted small">
        {fixedPins ? t('connector_test.pins_fixed') : t('connector_test.pins_hint')}
        {t('connector_test.outputs_hint')}
      </p>
      <div class="table-frame compact">
        <table>
          <thead>
            <tr>
              <th class="num">{t('connector_test.col.pin')}</th>
              <th>{t('connector_test.col.name')}</th>
              <th>{t('connector_test.col.mode')}</th>
              <th>{t('connector_test.col.pull')}</th>
              <th>{t('connector_test.col.level')}</th>
              <th>{t('connector_test.col.switch')}</th>
            </tr>
          </thead>
          <tbody>
            {#each rows as row (row.key)}
              {@const want = wanted(row)}
              <tr class:changed={want.mode !== row.mode || want.pull !== row.pull}>
                <td class="num mono">{row.number}</td>
                <td>{row.label ?? ''}</td>
                <td>
                  {#if row.fixed || row.modes.length < 2}
                    {t(`connector_test.mode.${row.mode}`)}
                  {:else}
                    <select
                      value={want.mode}
                      disabled={!connected}
                      aria-label={t('connector_test.col.mode')}
                      onchange={(e) => setMode(row, e.currentTarget.value as PinRow['mode'])}
                    >
                      {#each row.modes as mode (mode)}
                        <option value={mode}>{t(`connector_test.mode.${mode}`)}</option>
                      {/each}
                    </select>
                  {/if}
                </td>
                <td>
                  {#if !row.fixed && want.mode === 'input' && row.pulls.length > 1}
                    <select
                      value={want.pull}
                      disabled={!connected}
                      aria-label={t('connector_test.col.pull')}
                      onchange={(e) => setPull(row, e.currentTarget.value as PinRow['pull'])}
                    >
                      {#each row.pulls as pull (pull)}
                        <option value={pull}>{t(`connector_test.pull.${pull}`)}</option>
                      {/each}
                    </select>
                  {:else if !row.fixed && want.mode === 'input'}
                    {t('connector_test.pull.none')}
                  {:else}
                    –
                  {/if}
                </td>
                <td>
                  <span class="level" class:high={row.high === true}>
                    {row.high === null ? '–' : row.high ? 'H' : 'L'}
                  </span>
                </td>
                <td>
                  {#if row.mode === 'output' && connected}
                    <button
                      class:used={status.direct_outputs}
                      onclick={() => switchOutput(row.number)}
                    >
                      {t('connector_test.switch')}
                    </button>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <div class="actions">
        {#if !fixedPins}
          <button class="primary" disabled={!changed || !connected} onclick={applyPins}>
            {t('connector_test.pins_apply')}
          </button>
          <button disabled={!changed} onclick={() => (draft = {})}>
            {t('connector_test.pins_discard')}
          </button>
        {/if}
        {#if status.direct_outputs}
          <button onclick={() => act(() => api.connectorTestOutputs(null))}>
            {t('connector_test.outputs_release')}
          </button>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<section class="panel wide">
  <div class="log-head">
    <h3>{t('connector_test.log')}</h3>
    <label class="check">
      <input type="checkbox" bind:checked={follow} />
      {t('connector_test.follow')}
    </label>
    <button onclick={() => (log = [])} disabled={log.length === 0}>
      <Eraser />{t('connector_test.clear')}
    </button>
    <button onclick={download} disabled={log.length === 0}>
      <Download />{t('connector_test.download')}
    </button>
  </div>
  <div class="log" bind:this={logBox}>
    {#each lines as line, index (log[index].seq)}
      <div class="line {line.tone}">
        <span class="time">{line.time}</span>
        <span class="clock">{line.clock ?? ''}</span>
        <span class="text">{line.text}</span>
      </div>
    {:else}
      <p class="muted">{t('connector_test.log_empty')}</p>
    {/each}
  </div>
</section>

<style>
  .wide {
    max-width: none;
  }

  section + section {
    margin-top: 16px;
  }

  h3 {
    margin: 4px 0 0;
  }

  fieldset {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 12px;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .settings {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .actions .check {
    margin-right: auto;
  }

  .small {
    font-size: var(--text-sm);
  }

  .alert {
    color: var(--fuel-empty);
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
    margin: 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .mono,
  code {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  .state {
    padding: 2px 10px;
    border-radius: 999px;
    background: var(--bg);
    font-weight: 700;
  }

  .state.on {
    background: var(--running-bg);
    color: var(--running-fg);
  }

  .state.bad {
    background: var(--paused-bg);
    color: var(--paused-fg);
  }

  .sim {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .sim-lane {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .sim-lane strong {
    min-width: 80px;
  }

  .table-frame {
    max-height: 480px;
    overflow-y: auto;
  }

  tr.changed {
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }

  .level {
    display: inline-block;
    min-width: 2.5ch;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--bg);
    font-family: var(--font-mono);
    font-weight: 700;
    text-align: center;
  }

  .level.high {
    background: color-mix(in srgb, var(--accent) 22%, var(--bg));
  }

  button.used {
    border-color: var(--accent);
  }

  .log-head {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .log-head h3 {
    margin: 0 auto 0 0;
  }

  .log {
    height: 420px;
    overflow-y: auto;
    padding: 8px 12px;
    border-radius: 10px;
    background: var(--bg);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }

  .line {
    display: grid;
    grid-template-columns: 7ch 10ch 1fr;
    gap: 12px;
    white-space: pre-wrap;
    word-break: break-all;
  }

  .time,
  .clock {
    color: var(--muted);
    text-align: right;
  }

  .line.event {
    font-weight: 700;
  }

  .line.input {
    color: var(--accent);
  }

  .line.raw {
    color: var(--faint);
  }

  .line.alert {
    color: var(--fuel-empty);
  }
</style>
