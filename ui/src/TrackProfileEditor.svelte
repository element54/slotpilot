<script lang="ts">
  // The track profile editor: its tabs (general, devices, lanes, buttons:
  // chaos buttons without a lane and start buttons, start lights) and the problems of the form. The page loads
  // and saves the profile.

  import ImageUpload from './ImageUpload.svelte';
  import { shownImage, type ImageChange } from './lib/imageChange';
  import HelpTip from './HelpTip.svelte';
  import DevicePinInput from './DevicePinInput.svelte';
  import type { Api, KnownPins } from './lib/api';
  import { pinHint } from './lib/wiring';
  import DevicesPanel from './DevicesPanel.svelte';
  import OccupancyPanel from './OccupancyPanel.svelte';
  import StartLightsList from './StartLightsList.svelte';
  import { isLightProblem } from './lib/startLightList';
  import { deviceTestUrl } from './lib/connectorTest';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import {
    addChaosButton,
    addStartButton,
    MAX_BOUNCE,
    blocking,
    removeChaosButton,
    removeStartButton,
    START_HOLD_MAX_S,
    START_HOLD_MIN_S,
    connectionFile,
    type DeviceForm,
    type TrackTab,
    type PinForm,
    type Problem,
    type SeenDevicePins,
    type TrackForm,
  } from './lib/profiles';
  import DeleteButton from './DeleteButton.svelte';
  import Tabs from './Tabs.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import type { EditorForm } from './lib/editorForm.svelte';
  import Plus from '@lucide/svelte/icons/plus';
  import type { DeviceStatuses } from './lib/devicesPanel';
  import { limitParams } from './lib/limits';
  import TrackLanesTab from './TrackLanesTab.svelte';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
    /** The editor's heading. */
    title: string;
    /** The form as filled, to ask before its changes are lost. */
    form: EditorForm;
    /** Saves the profile; true if it did. */
    onsave: () => Promise<boolean>;
    /** Goes back to the table. */
    onback: () => void;
    /** The track profile's form. */
    track: TrackForm;
    /** The tab shown, and the tabs the track has use for. */
    trackTab: TrackTab;
    trackTabList: TrackTab[];
    /** The pins each device of the track named when it was last
     * connected, by device id. */
    knownPins: Record<string, KnownPins>;
    /** The pins last seen of each device, with when. */
    seen: SeenDevicePins;
    /** The devices' connections as the service reports them, only for the
     * profile chosen for the session. */
    trackStatus: DeviceStatuses | undefined;
    /** The problems shown: warnings at once, errors once saving was tried. */
    shownTrackProblems: Problem[];
    /** The track's logo as saved, and what the form changes about it. */
    savedTrackLogo: string | null;
    trackLogo: ImageChange;
    /** Changes the form's logo. */
    changeTrackLogo: (next: ImageChange) => void;
    /** Whether the logo is being prepared, so the profile waits for it. */
    preparingLogo: boolean;
    /** Shows what went wrong, e.g. with the logo chosen. */
    onerror: (text: string | null) => void;
  }

  let {
    api,
    t,
    language,
    onloginchange,
    title,
    form,
    onsave,
    onback,
    track = $bindable(),
    trackTab = $bindable(),
    trackTabList,
    knownPins,
    seen,
    trackStatus,
    shownTrackProblems,
    savedTrackLogo,
    trackLogo,
    changeTrackLogo,
    preparingLogo = $bindable(),
    onerror,
  }: Props = $props();

  /** The problems listed below the form: those of start lights show at
   * their light instead while the start lights tab is open. */
  const listedTrackProblems = $derived(
    trackTab === 'lights'
      ? shownTrackProblems.filter((problem) => !isLightProblem(problem))
      : shownTrackProblems,
  );
  /** What the pin fields hold: with several devices "device · pin". */
  const pinHeading = $derived(
    t(track.devices.length > 1 ? 'profiles.occupancy.device_pin' : 'profiles.pin_number'),
  );

  /** Opens the connector test with the device's fields filled in, in a
   * new tab, so the form keeps what was changed and not saved yet. */
  function testDevice(device: DeviceForm) {
    const url = deviceTestUrl({
      device: device.id,
      name: device.name.trim() || device.id,
      connection: connectionFile(device),
      lanes: track.lanes.length,
    });
    window.open(url, '_blank', 'noopener');
  }

  /** A number input's value; `null` while empty or not a number. */
  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }

  function problemText(problem: Problem): string {
    return t(problem.key, problem.params);
  }
</script>

{#snippet devicePin(form: PinForm, label: string, use: 'input' | 'output')}
  <!-- The pin as "device · pin"; with one device the plain pin field. -->
  <DevicePinInput
    {t}
    pin={form}
    onpin={(pin) => {
      form.device = pin.device;
      form.number = pin.number;
    }}
    devices={track.devices}
    {seen}
    {use}
    {label}
  />
{/snippet}

{#snippet pinCells(form: PinForm, label: string, level: MessageKey)}
  <!-- The same fields as `pinCell`, as two cells of a table row. -->
  {@const use = level === 'profiles.level.on' ? 'output' : 'input'}
  {@const hint = pinHint(seen[form.device]?.pins ?? [], form.number, use)}
  <td>
    {@render devicePin(form, label, use)}
    {#if hint !== null}
      <small class="pin-hint" class:missing={'missing' in hint}>
        {'label' in hint ? hint.label : t('profiles.pin_missing')}
      </small>
    {/if}
  </td>
  <td>
    <select bind:value={form.level} aria-label={`${label}: ${t(level)}`}>
      <option value="low">{t('profiles.level.low')}</option>
      <option value="high">{t('profiles.level.high')}</option>
    </select>
  </td>
{/snippet}

<EditorPanel {t} {title} {form} {onsave} {onback} saveDisabled={preparingLogo} wide novalidate>
  <p class="hint">{t('profiles.applies_later')}</p>
  <Tabs
    tabs={trackTabList.map((id) => ({ id, label: t(`profiles.tab.${id}`) }))}
    bind:selected={trackTab}
    label={t('profiles.tabs')}
    id="track"
  >
    <div class="tab-body">
      {#if trackTab === 'general'}
        <label>
          <span>{t('profiles.name')}</span>
          <input bind:value={track.name} autocomplete="off" />
        </label>
        <label>
          <span>{t('profiles.grid')}</span>
          <select bind:value={track.grid}>
            <option value="past_line">{t('profiles.grid.past_line')}</option>
            <option value="before_line">{t('profiles.grid.before_line')}</option>
          </select>
        </label>
        <fieldset>
          <legend>{t('profiles.bounce')}<HelpTip {t} text={t('profiles.bounce_hint')} /></legend>
          <div class="pair">
            <label>
              <span>{t('profiles.bounce_rejections')}</span>
              <input
                type="number"
                min="0"
                max={MAX_BOUNCE}
                step="1"
                value={track.bounceRejections ?? ''}
                oninput={(e) => (track.bounceRejections = numberOf(e.currentTarget))}
              />
            </label>
            <label>
              <span>{t('profiles.bounce_laps')}</span>
              <input
                type="number"
                min="1"
                max={MAX_BOUNCE}
                step="1"
                value={track.bounceLaps ?? ''}
                oninput={(e) => (track.bounceLaps = numberOf(e.currentTarget))}
              />
            </label>
          </div>
        </fieldset>
        <fieldset class="plain">
          <legend>{t('profiles.logo')}<HelpTip {t} text={t('profiles.logo_hint')} /></legend>
          <ImageUpload
            {t}
            image={shownImage(savedTrackLogo, trackLogo)}
            fallback={t('profiles.logo_none')}
            chooseLabel={t('profiles.logo_choose')}
            removeLabel={t('profiles.logo_remove')}
            onbusy={(busy) => (preparingLogo = busy)}
            {onerror}
            onpick={(image) =>
              changeTrackLogo({ kind: 'new', image, url: URL.createObjectURL(image) })}
            onremove={() => changeTrackLogo({ kind: 'remove' })}
          />
        </fieldset>
      {:else if trackTab === 'devices'}
        <DevicesPanel
          {api}
          {t}
          {language}
          bind:track
          known={knownPins}
          status={trackStatus}
          ontest={testDevice}
          {onloginchange}
        />
        <section class="occupancy">
          <h3 class="subhead">
            {t('profiles.occupancy.title')}<HelpTip {t} text={t('profiles.occupancy.hint')} />
          </h3>
          <OccupancyPanel {t} {track} {seen} />
        </section>
      {:else if trackTab === 'lanes'}
        <TrackLanesTab {t} bind:track {seen} {pinHeading} {devicePin} />
      {:else if trackTab === 'buttons'}
        <h3 class="subhead">{t('profiles.chaos_buttons_title')}</h3>
        {#if track.chaosButtons.length > 0}
          <div class="table-frame whole-fields">
            <table class="pin-table">
              <thead>
                <tr>
                  <th scope="col">{t('profiles.chaos_button_heading')}</th>
                  <th scope="col">{pinHeading}</th>
                  <th scope="col">{t('profiles.level.active')}</th>
                  <th scope="col">
                    {t('profiles.chaos_kind')}<HelpTip
                      {t}
                      topic={t('profiles.chaos_kind')}
                      text={t('profiles.chaos_kind_hint')}
                    />
                  </th>
                  <th scope="col">
                    <span class="visually-hidden">{t('profiles.remove_chaos_button')}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {#each track.chaosButtons as button, index (index)}
                  {@const label = t('profiles.chaos_button', { number: index + 1 })}
                  <tr>
                    <th scope="row">{label}</th>
                    {@render pinCells(button, label, 'profiles.level.active')}
                    <td>
                      <select
                        value={button.switch ? 'switch' : 'button'}
                        onchange={(e) => (button.switch = e.currentTarget.value === 'switch')}
                        aria-label={`${label}: ${t('profiles.chaos_kind')}`}
                      >
                        <option value="button">{t('profiles.chaos_kind.button')}</option>
                        <option value="switch">{t('profiles.chaos_kind.switch')}</option>
                      </select>
                    </td>
                    <td>
                      <div class="row-actions">
                        <DeleteButton
                          label={t('profiles.remove_chaos_button')}
                          onclick={() => (track = removeChaosButton(track, index))}
                        />
                      </div>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
        <div class="with-help">
          <button type="button" onclick={() => (track = addChaosButton(track))}>
            <Plus />{t('profiles.add_chaos_button')}
          </button>
          <HelpTip
            {t}
            topic={t('profiles.add_chaos_button')}
            text={t('profiles.chaos_buttons_hint')}
          />
        </div>
        <h3 class="subhead">
          {t('profiles.start_buttons_title')}<HelpTip
            {t}
            topic={t('profiles.start_buttons_title')}
            text={t('profiles.start_buttons_hint')}
          />
        </h3>
        {#if track.startButtons.length > 0}
          <div class="table-frame whole-fields">
            <table class="pin-table">
              <thead>
                <tr>
                  <th scope="col">{t('profiles.start_button_heading')}</th>
                  <th scope="col">{pinHeading}</th>
                  <th scope="col">{t('profiles.level.active')}</th>
                  <th scope="col">
                    <span class="visually-hidden">{t('profiles.remove_start_button')}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {#each track.startButtons as button, index (index)}
                  {@const label = t('profiles.start_button', { number: index + 1 })}
                  <tr>
                    <th scope="row">{label}</th>
                    {@render pinCells(button, label, 'profiles.level.active')}
                    <td>
                      <div class="row-actions">
                        <DeleteButton
                          label={t('profiles.remove_start_button')}
                          onclick={() => (track = removeStartButton(track, index))}
                        />
                      </div>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
        <div>
          <button type="button" onclick={() => (track = addStartButton(track))}>
            <Plus />{t('profiles.add_start_button')}
          </button>
        </div>
        <label>
          <span>
            {t('profiles.start_hold')}<HelpTip
              {t}
              text={t('profiles.start_hold_hint', limitParams)}
            />
          </span>
          <input
            type="number"
            min={START_HOLD_MIN_S}
            max={START_HOLD_MAX_S}
            step="0.1"
            value={track.startHoldS ?? ''}
            oninput={(e) => (track.startHoldS = numberOf(e.currentTarget))}
          />
        </label>
      {:else}
        <StartLightsList
          {t}
          form={track}
          onchange={(form) => (track = form)}
          {seen}
          problems={shownTrackProblems.filter(isLightProblem)}
        />
      {/if}
    </div>
  </Tabs>
  {#if blocking(listedTrackProblems).length > 0}
    <ul class="error" role="alert">
      {#each blocking(listedTrackProblems) as problem, index (index)}
        <li>{problemText(problem)}</li>
      {/each}
    </ul>
  {/if}
  {#if listedTrackProblems.some((problem) => problem.warning)}
    <ul class="warning">
      {#each listedTrackProblems.filter((problem) => problem.warning) as problem, index (index)}
        <li>{problemText(problem)}</li>
      {/each}
    </ul>
  {/if}
</EditorPanel>

<style>
  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 12px;
  }
</style>
