<script lang="ts">
  // Testing the chosen track profile against its controller: the levels of
  // every input and output, what they mean for each lane, inputs that
  // change although the profile does not use them, and the lanes' relays
  // switched by hand in setup. Administrators only.
  import { onDestroy } from 'svelte';
  import { ApiError, apiErrorText, type Api, type TrackDiagnostics } from './lib/api';
  import { controllerKindKey, controllerNotice } from './lib/controller';
  import { formatRaceClock } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import type { TrackFile } from './lib/profiles';
  import {
    changedInputs,
    featureList,
    ioLabels,
    pinCells,
    pinText,
    laneStates,
    lightStates,
    refuelStates,
    timingStates,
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

  let diagnostics = $state<TrackDiagnostics | null>(null);
  let track = $state<TrackFile | null>(null);
  let trackRead = { id: '', at: 0 };
  let error = $state<string | null>(null);
  /** Inputs the profile does not use that changed while the page is open. */
  let strays = $state<number[]>([]);
  let lastInputs: boolean[] | null = null;

  function failed(reason: unknown) {
    if (reason instanceof ApiError && reason.code === 'unauthorized') onloginchange();
    error = apiErrorText(reason, t);
  }

  async function poll() {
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
    const inputs = next.io?.inputs ?? null;
    if (inputs === null || track === null) {
      lastInputs = inputs;
      return;
    }
    const used = labels?.inputs;
    const fresh = changedInputs(lastInputs, inputs).filter(
      (number) => !used?.has(number) && !strays.includes(number),
    );
    if (fresh.length > 0) strays = [...strays, ...fresh].sort((a, b) => a - b);
    lastInputs = inputs;
  }

  let busy = false;
  const timer = setInterval(() => {
    if (busy) return;
    busy = true;
    void poll().finally(() => (busy = false));
  }, POLL_MS);
  onDestroy(() => clearInterval(timer));
  void poll();

  const labels = $derived(track ? ioLabels(track) : null);
  /** The pins the controller names; empty if it names none. */
  const pins = $derived(diagnostics?.info?.pins ?? []);
  const inputCells = $derived(pinCells(diagnostics?.io?.inputs ?? [], pins, 'input'));
  const outputCells = $derived(pinCells(diagnostics?.io?.outputs ?? [], pins, 'output'));
  const states = $derived(track && diagnostics?.io ? laneStates(track, diagnostics.io) : null);
  /** The inputs of each lane's refuel point, with their state if known. */
  const refuelling = $derived(
    track ? refuelStates(track, diagnostics?.io ?? { inputs: [], outputs: [] }) : null,
  );
  /** The inputs of each lane's timing points and speed trap. */
  const timing = $derived(
    track ? timingStates(track, diagnostics?.io ?? { inputs: [], outputs: [] }) : null,
  );
  const notice = $derived(diagnostics ? controllerNotice(diagnostics.controller, t) : null);

  const laneName = (lane: number) =>
    track?.lanes[lane]?.name || t('lane.name', { number: lane + 1 });

  /** The lamps of the start lights with their state, if the track has any. */
  const lights = $derived(
    track ? lightStates(track, diagnostics?.io ?? { inputs: [], outputs: [] }) : [],
  );

  const lightName = (kind: LightKind, light: number | null) =>
    t(`wiring.${kind}`, { number: light ?? 1 });

  function useText(use: PinUse): string {
    if ('light' in use) return lightName(use.kind, use.light);
    const lane = use.lane === null ? t('wiring.no_lane') : laneName(use.lane);
    if (use.kind === 'timing_point')
      return t('wiring.use.timing_point', { lane, point: use.point });
    return t(`wiring.use.${use.kind}`, { lane });
  }

  async function switchPower(lane: number, on: boolean) {
    try {
      diagnostics = await api.testLanePower(lane, on);
      error = null;
    } catch (reason) {
      failed(reason);
    }
  }

  async function clearLatency() {
    try {
      await api.clearLatency();
      error = null;
      await poll();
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

{#if diagnostics}
  <section class="panel overview">
    <h2>{t('wiring.title', { name: diagnostics.track.name })}</h2>
    <dl>
      <dt>{t('wiring.controller')}</dt>
      <dd>
        {t(controllerKindKey(diagnostics.controller.kind))}{#if diagnostics.controller.port}
          · <code>
            {diagnostics.controller.port}
          </code>{/if}{#if diagnostics.controller.box_number !== null}
          · {t('profiles.box_number')} {diagnostics.controller.box_number}{/if}
      </dd>
      <dt>{t('wiring.state')}</dt>
      <dd>
        {#if notice}
          <span class:alert={notice.alert}>{notice.text}</span>
          {#if notice.detail}<br /><code>{notice.detail}</code>{/if}
        {:else}
          {t('wiring.connected')}
        {/if}
      </dd>
      {#if diagnostics.io}
        <dt>{t('wiring.board')}</dt>
        <dd>
          {t('wiring.board_io', {
            inputs: inputCells.length,
            outputs: outputCells.length,
          })}
        </dd>
      {/if}
      {#if diagnostics.info}
        {#if diagnostics.info.firmware !== null}
          <dt>{t('wiring.firmware')}</dt>
          <dd>{diagnostics.info.firmware}</dd>
        {/if}
        <dt>{t('wiring.features')}</dt>
        <dd>
          {featureList(diagnostics.info.features)
            .map((feature) => t(`wiring.feature.${feature}`))
            .join(', ') || t('wiring.features_none')}
        </dd>
      {/if}
      <dt>{t('wiring.clock')}</dt>
      <dd class="mono">
        {diagnostics.clock_ms === null ? '–' : formatRaceClock(diagnostics.clock_ms)}
      </dd>
    </dl>
    {#if !diagnostics.io}
      <p class="muted">
        {t(diagnostics.controller.kind === 'simulator' ? 'wiring.no_io_simulator' : 'wiring.no_io')}
      </p>
    {/if}
  </section>

  {#if track}
    <section class="lanes">
      {#each track.lanes as lane, index (index)}
        {@const state = states?.[index] ?? null}
        <div class="panel lane" style:--lane-color={lane.color}>
          <h3>{laneName(index)}</h3>
          <dl>
            <dt>{t('wiring.sensor')}</dt>
            <dd>
              {#if lane.sensor}
                <span class="pin">
                  {t('wiring.input', { number: pinText(pins, lane.sensor.input) })}
                </span>
                <span class="state" class:active={state?.sensor}>
                  {yesNo(state?.sensor ?? null, 'wiring.occupied', 'wiring.free')}
                </span>
              {:else}
                <span class="muted">{t('wiring.not_wired')}</span>
              {/if}
            </dd>
            <dt>{t('wiring.chaos')}</dt>
            <dd>
              {#if lane.chaos_button}
                <span class="pin">
                  {t('wiring.input', { number: pinText(pins, lane.chaos_button.input) })}
                </span>
                <span class="state" class:active={state?.chaos}>
                  {yesNo(state?.chaos ?? null, 'wiring.pressed', 'wiring.released')}
                </span>
              {:else}
                <span class="muted">{t('wiring.not_wired')}</span>
              {/if}
            </dd>
            <dt>{t('wiring.refuel')}</dt>
            <dd>{t(`profiles.refuel.${lane.refuel?.kind ?? 'start_finish'}`)}</dd>
            {#each refuelling?.[index] ?? [] as pin (pin.kind)}
              <dt>{t(`wiring.input.${pin.kind}`)}</dt>
              <dd>
                <span class="pin">{t('wiring.input', { number: pinText(pins, pin.input) })}</span>
                <span class="state" class:active={pin.active}>
                  {yesNo(pin.active, 'wiring.occupied', 'wiring.free')}
                </span>
              </dd>
            {/each}
            {#each timing?.[index] ?? [] as pin (`${pin.kind}${pin.point}`)}
              <dt>{t(`wiring.input.${pin.kind}`, { point: pin.point ?? 1 })}</dt>
              <dd>
                <span class="pin">{t('wiring.input', { number: pinText(pins, pin.input) })}</span>
                <span class="state" class:active={pin.active}>
                  {yesNo(pin.active, 'wiring.occupied', 'wiring.free')}
                </span>
              </dd>
            {/each}
            <dt>{t('wiring.power')}</dt>
            <dd>
              {#if lane.power}
                <span class="pin">
                  {t('wiring.output', { number: pinText(pins, lane.power.output) })}
                </span>
                <span class="state" class:on={state?.power}>
                  {yesNo(state?.power ?? null, 'wiring.on', 'wiring.off')}
                </span>
                {#if diagnostics.can_switch}
                  <button onclick={() => switchPower(index, !diagnostics!.power[index])}>
                    {t(diagnostics.power[index] ? 'wiring.switch_off' : 'wiring.switch_on')}
                  </button>
                {/if}
              {:else}
                <span class="muted">{t('wiring.not_wired')}</span>
              {/if}
            </dd>
          </dl>
        </div>
      {/each}
    </section>
    {#if track.lanes.some((lane) => lane.power) && !diagnostics.can_switch}
      <p class="muted">{t('wiring.switch_hint')}</p>
    {/if}
    {#if lights.length > 0}
      <section class="panel">
        <h3>{t('wiring.lights')}</h3>
        <dl>
          {#each lights as lamp (lamp.output)}
            <dt>{lightName(lamp.kind, lamp.light)}</dt>
            <dd>
              <span class="pin">{t('wiring.output', { number: pinText(pins, lamp.output) })}</span>
              {yesNo(lamp.on, 'wiring.on', 'wiring.off')}
            </dd>
          {/each}
        </dl>
      </section>
    {/if}
  {/if}

  {#if diagnostics.io && labels}
    <section class="panel io">
      <h3>{t('wiring.inputs')}</h3>
      <div class="pins">
        {#each inputCells as cell (cell.number)}
          {@const uses = labels.inputs.get(cell.number) ?? []}
          <div
            class="pin-cell"
            class:high={cell.high}
            class:used={uses.length > 0}
            class:stray={strays.includes(cell.number)}
            title={uses.map(useText).join(', ')}
          >
            <span class="number">{cell.number}</span>
            {#if cell.label !== null}<span class="label">{cell.label}</span>{/if}
            <span class="level">{cell.high ? 'H' : 'L'}</span>
          </div>
        {/each}
      </div>
      <p class="legend muted">{t('wiring.legend')}</p>
      {#if strays.length > 0}
        <p class="alert">
          {t('wiring.strays', {
            inputs: strays.map((number) => pinText(pins, number)).join(', '),
          })}
          <button onclick={() => (strays = [])}><Eraser />{t('wiring.strays_clear')}</button>
        </p>
      {/if}
    </section>

    {#if outputCells.length > 0}
      <section class="panel io">
        <h3>{t('wiring.outputs')}</h3>
        <div class="pins">
          {#each outputCells as cell (cell.number)}
            {@const uses = labels.outputs.get(cell.number) ?? []}
            <div
              class="pin-cell"
              class:high={cell.high}
              class:used={uses.length > 0}
              title={uses.map(useText).join(', ')}
            >
              <span class="number">{cell.number}</span>
              {#if cell.label !== null}<span class="label">{cell.label}</span>{/if}
              <span class="level">{cell.high ? 'H' : 'L'}</span>
            </div>
          {/each}
        </div>
      </section>
    {/if}
  {/if}

  <section class="panel latency">
    <h3>{t('wiring.latency')}</h3>
    <p class="muted">{t('wiring.latency_hint')}</p>
    {#if diagnostics.latency.length === 0}
      <p class="muted">{t('wiring.latency_none')}</p>
    {:else}
      <table>
        <thead>
          <tr>
            <th>{t('wiring.latency_display')}</th>
            <th class="value">{t('wiring.latency_count')}</th>
            <th class="value">{t('wiring.latency_median')}</th>
            <th class="value">{t('wiring.latency_max')}</th>
            <th class="value">{t('wiring.latency_over')}</th>
            <th class="value">{t('wiring.latency_last')}</th>
          </tr>
        </thead>
        <tbody>
          {#each diagnostics.latency as display (display.display)}
            <tr>
              <td>{display.display}</td>
              <td class="value">{display.count}</td>
              <td class="value">{t('wiring.latency_ms', { ms: display.median_ms })}</td>
              <td class="value" class:alert={display.max_ms > 200}>
                {t('wiring.latency_ms', { ms: display.max_ms })}
              </td>
              <td class="value" class:alert={display.over_limit > 0}>{display.over_limit}</td>
              <td class="value">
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
      <button onclick={clearLatency}><Eraser />{t('wiring.latency_clear')}</button>
    {/if}
  </section>
{/if}

<style>
  .latency table {
    width: 100%;
    border-collapse: collapse;
    margin-bottom: 12px;
  }

  .latency th {
    text-align: left;
    color: var(--muted);
    font-size: 14px;
    font-weight: 600;
    padding: 4px 10px;
  }

  .latency td {
    padding: 6px 10px;
    border-top: 1px solid var(--border);
  }

  .latency .value {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .latency .alert {
    font-weight: 600;
  }

  .overview,
  .io {
    max-width: none;
  }

  /* The narrower boxes stay at the left, under the wide ones. */
  .panel {
    margin-inline: 0;
  }

  section + section,
  section + p {
    margin-top: 16px;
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

  .muted {
    color: var(--muted);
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

  .state {
    padding: 2px 10px;
    border-radius: 999px;
    background: var(--bg);
    font-weight: 700;
  }

  .state.active {
    background: var(--paused-bg);
    color: var(--paused-fg);
  }

  .state.on {
    background: var(--running-bg);
    color: var(--running-fg);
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
    font-size: 11px;
    color: var(--muted);
  }

  .label {
    font-size: 10px;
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
    font-size: 13px;
  }
</style>
