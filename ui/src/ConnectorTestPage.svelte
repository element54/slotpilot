<script lang="ts">
  // Testing a connector by hand: choose one and type in its settings,
  // connect, and follow what it reports (input changes, raw bytes if
  // wanted) in a table of its pins: an OSRP device's pins set up as
  // chosen, the Raspberry Pi's own likewise, a Cockpit-XP controller's as they
  // are; switch outputs, press the
  // simulator's buttons. Administrators only, in setup only.
  import { tick, untrack } from 'svelte';
  import {
    type Api,
    type ConnectorLogEntry,
    type ConnectorTestStatus,
    failureText,
  } from './lib/api';
  import {
    appendLog,
    startedAnew,
    defaultPull,
    logLine,
    logText,
    pinChoices,
    pinRows,
    pinsChanged,
    namesDevice,
    testSpec,
    testedFields,
    type DeviceTest,
    type PinDraft,
    type PinRow,
  } from './lib/connectorTest';
  import { controllerKindKey } from './lib/controller';
  import {
    type BepfeLight,
    type BepfeRelays,
    type ConnectionForm,
    connectionValid,
    offeredKinds,
    testKinds,
    type ConnectionKind,
  } from './lib/controllerConnection';
  import ControllerConnectionFields from './ControllerConnectionFields.svelte';
  import IconButton from './IconButton.svelte';
  import { formatRaceClock } from './lib/format';
  import { downloadText } from './lib/transfer';
  import type { PinName } from './lib/wiring';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneNumber } from './lib/lanes';
  import { SIMULATOR_LANES, connectionFormFrom } from './lib/profiles';
  import { inTurn, poll } from './lib/poll';
  import Download from '@lucide/svelte/icons/download';
  import Eraser from '@lucide/svelte/icons/eraser';
  import Plug from '@lucide/svelte/icons/plug';
  import Power from '@lucide/svelte/icons/power';
  import Unplug from '@lucide/svelte/icons/unplug';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
    /** A device of a track profile to test, its fields filled in from it
     * (the track profile editor opens the page so); they may still be
     * changed freely. */
    test?: DeviceTest | null;
  }

  let { api, t, onloginchange, test = null }: Props = $props();

  /** How often the status and the log are fetched. */
  const POLL_MS = 200;

  /** A device handed over to be tested, its fields filled in once. */
  const handed = untrack(() => test);
  const given = handed === null ? null : connectionFormFrom(handed.connection);

  // The settings, as typed in.
  let kind = $state<ConnectionKind>(given?.kind ?? 'cockpitxp_arduino_due');
  // An OSRP device on the network.
  let tcpBy = $state<'address' | 'uid'>(given?.tcpBy ?? 'uid');
  let host = $state(given?.host ?? '');
  let tcpPort = $state<number | null>(given?.tcpPort ?? null);
  let uid = $state(given?.uid ?? '');
  let port = $state(given?.port ?? '');
  /** `null`: the only box plugged in. */
  let boxNumber = $state<number | null>(given?.boxNumber ?? null);
  /** A Control Unit over Bluetooth LE; empty: the first one found. */
  let address = $state(given?.address ?? '');
  /** A Bepfe-Impulselektronik's relays and start light. */
  let bepfeRelays = $state<BepfeRelays>(given?.bepfeRelays ?? 'standard');
  let bepfeLight = $state<BepfeLight | null>(given?.bepfeLight ?? null);
  let simLanes = $state(handed === null ? 2 : Math.min(handed.lanes, SIMULATOR_LANES));
  let raw = $state(false);

  const fields = $derived<ConnectionForm>({
    kind,
    port,
    tcpBy,
    host,
    tcpPort,
    uid,
    boxNumber,
    address,
    bepfeRelays,
    bepfeLight,
  });
  /** Whether the fields still name the device handed over. */
  const ofDevice = $derived(namesDevice(fields, handed));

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

  let status = $state<ConnectorTestStatus | null>(null);
  let log = $state<ConnectorLogEntry[]>([]);
  let next = 0;
  let error = $state<string | null>(null);
  let follow = $state(true);
  let logBox = $state<HTMLElement | null>(null);

  const running = $derived(status?.state === 'connecting' || status?.state === 'connected');
  const connected = $derived(status?.state === 'connected');
  /** The kinds offered: the simulator last, as it needs no hardware. */
  const kinds = $derived([
    ...testKinds.filter(
      (each) => each !== 'simulator' && offeredKinds(onPi === true, kind).includes(each),
    ),
    'simulator' as const,
  ]);
  const settingsValid = $derived(
    kind === 'simulator' ? simLanes >= 1 && simLanes <= SIMULATOR_LANES : connectionValid(fields),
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

  /** Counts the logs cleared on the page: an answer asked for before the
   * last was cleared brings entries of the test before. */
  let cleared = 0;

  function clearLog() {
    log = [];
    cleared += 1;
  }

  /** Fetches the news, one request at a time, each from where the last
   * answer left off. */
  const ask = inTurn(async () => {
    const asked = next;
    const clearedBefore = cleared;
    try {
      const fresh = await api.connectorTest(asked);
      status = fresh;
      next = fresh.next;
      const anew = startedAnew(asked, fresh.next);
      if (clearedBefore !== cleared && !anew) return;
      const before = log;
      log = appendLog(log, fresh.entries, anew);
      if (log !== before && follow) {
        await tick();
        logBox?.scrollTo({ top: logBox.scrollHeight });
      }
    } catch (reason) {
      failed(reason);
    }
  });

  // Goes on in a hidden tab: the service ends a test no page asks about.
  $effect(() => poll(ask, POLL_MS, { immediately: false, whileHidden: true }));

  void (async () => {
    await ask();
    // Settings of a test under way, so that they show what runs, unless a
    // device was handed over to be tested.
    const tested = status && handed === null ? testedFields(status) : null;
    if (status && tested) {
      ({ kind, port, tcpBy, host, tcpPort, uid, boxNumber, address } = tested);
      ({ bepfeRelays, bepfeLight } = tested);
      if (kind === 'simulator') simLanes = status.lanes;
      raw = status.raw;
    }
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
    const spec = testSpec(fields, simLanes, raw, handed);
    clearLog();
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
    const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
    downloadText(`connector-test-${stamp}.txt`, logText(log, t, pins), 'text/plain;charset=utf-8');
  }
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

<section class="panel wide">
  <h2>{t('connector_test.title')}</h2>
  <p class="muted">{t('connector_test.intro')}</p>
  {#if handed}
    <p class="hint">
      {t(ofDevice ? 'connector_test.of_device' : 'connector_test.of_device_changed', {
        name: handed.name,
      })}
    </p>
  {/if}

  <form
    class="settings"
    onsubmit={(event) => {
      event.preventDefault();
      connect();
    }}
  >
    <fieldset class="field-grid" disabled={running}>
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
        bind:address
        bind:bepfeRelays
        bind:bepfeLight
        {kinds}
        label={t('connector_test.kind')}
        disabled={running}
        {onPi}
        {onloginchange}
      />
      {#if kind === 'simulator'}
        <label>
          <span>{t('connector_test.lanes')}</span>
          <input type="number" min="1" max={SIMULATOR_LANES} bind:value={simLanes} />
        </label>
      {/if}
    </fieldset>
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
    <dl class="facts flow">
      <dt>{t('connector_test.state')}</dt>
      <dd>
        <span
          class="state-badge"
          class:running={connected}
          class:paused={status.state === 'failed' || status.state === 'lost'}
        >
          {t(`connector_test.state.${status.state}`)}
        </span>
        {#if status.device}
          {t('connector_test.device', { device: status.device })} ·
        {/if}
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
      <h3 class="subhead">{t('connector_test.sim')}</h3>
      <div class="sim">
        {#each Array.from({ length: status.lanes }, (_, lane) => lane) as lane (lane)}
          <div class="sim-lane">
            <strong>{laneNumber(t, lane + 1)}</strong>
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
      <h3 class="subhead">{t('connector_test.pins')}</h3>
      <p class="muted small">
        {#if status.kind === 'bepfe'}
          {t('connector_test.pins_bepfe')}
        {:else}
          {fixedPins ? t('connector_test.pins_fixed') : t('connector_test.pins_hint')}
        {/if}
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
                <td class:used={status.direct_outputs}>
                  {#if row.mode === 'output' && connected}
                    <IconButton
                      icon={Power}
                      label={t('connector_test.switch')}
                      onclick={() => switchOutput(row.number)}
                    />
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
  <div class="editor-head">
    <h3>{t('connector_test.log')}</h3>
    <label class="check">
      <input type="checkbox" bind:checked={follow} />
      {t('connector_test.follow')}
    </label>
    <button onclick={clearLog} disabled={log.length === 0}>
      <Eraser />{t('connector_test.clear')}
    </button>
    <button onclick={download} disabled={log.length === 0}>
      <Download />{t('connector_test.download')}
    </button>
  </div>
  <div class="log-box" bind:this={logBox}>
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
  section + section {
    margin-top: 16px;
  }

  /* Columns wide enough for the longest choice of a select. */
  fieldset {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 365px), 1fr));
    gap: 12px;
    margin: 0;
    padding: 0;
    border: 0;
  }

  /* What to know about a kind of controller, below its fields. */
  fieldset :global(> p) {
    grid-column: 1 / -1;
    margin: 0;
  }

  /* On a phone the text of a select is smaller, to fit in its one column. */
  @media (max-width: 640px) {
    .settings fieldset :global(select) {
      padding-inline: 8px;
      font-size: var(--text-sm);
    }
  }

  @media (max-width: 350px) {
    .settings fieldset :global(select) {
      padding-inline: 4px;
      font-size: var(--text-xs);
    }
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

  .used :global(button) {
    border-color: var(--accent);
  }

  .editor-head h3 {
    margin: 0 auto 0 0;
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
