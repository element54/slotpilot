<script lang="ts">
  // The start lights tab of the track profile editor: every start light of
  // the track, gathered from its devices, each with its lamps (outputs of
  // the light's device and the level that lights them) or, for an LED light,
  // its LEDs (LedLightFields.svelte), whether yellow
  // flashes and a button to remove it; below them adding one to a device
  // chosen. An LED light is a device of its own with this one light.
  import HelpTip from './HelpTip.svelte';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash';
  import LedLightFields from './LedLightFields.svelte';
  import PinInput from './PinInput.svelte';
  import { deviceName } from './lib/devices';
  import type { MessageKey, Params } from './lib/i18n';
  import { pinOptions } from './lib/pinChoice';
  import {
    MAX_START_LIGHTS,
    addStartLight,
    removeStartLight,
    trackLights,
    type DeviceForm,
    type Problem,
    type SeenDevicePins,
    type TrackForm,
  } from './lib/profiles';
  import {
    LAMP_SLOTS,
    canAddStartLight,
    lampDevices,
    lampOf,
    lightProblems,
    proposedLightDevice,
    setLamp,
    setYellowBlinks,
    updateLedLight,
    type LampSlot,
  } from './lib/startLightList';
  import { pinHint } from './lib/wiring';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The track profile's form; changes come back through `onchange`. */
    form: TrackForm;
    /** Called with the form changed. */
    onchange: (form: TrackForm) => void;
    /** The pins last seen of the devices, by device id, for the lists and
     * hints of the output fields. */
    seen?: SeenDevicePins;
    /** The problems the page shows now (e.g. once saving was tried); the
     * list shows those of start lights, each at its light. */
    problems?: readonly Problem[];
  }

  let { t, form, onchange, seen = {}, problems = [] }: Props = $props();

  const lights = $derived(trackLights(form));
  const devices = $derived(lampDevices(form));
  const canAdd = $derived(canAddStartLight(form));
  const overall = $derived(lightProblems(problems, null));

  /** The device a new light goes to; the proposed one until another is
   * chosen, and again when the chosen one is gone. */
  let chosen = $state<string | null>(null);
  const target = $derived(
    chosen !== null && devices.some((device) => device.id === chosen)
      ? chosen
      : proposedLightDevice(form),
  );

  function lampLabel(slot: LampSlot): string {
    return slot.color === 'red'
      ? t('profiles.light_red', { number: slot.index + 1 })
      : t(slot.color === 'green' ? 'profiles.light_green' : 'profiles.light_yellow');
  }

  function add() {
    if (target !== null) onchange(addStartLight(form, target));
  }
</script>

{#snippet problemList(list: Problem[])}
  {@const errors = list.filter((problem) => !problem.warning)}
  {@const warnings = list.filter((problem) => problem.warning)}
  {#if errors.length > 0}
    <ul class="error" role="alert">
      {#each errors as problem, index (index)}
        <li>{t(problem.key, problem.params)}</li>
      {/each}
    </ul>
  {/if}
  {#if warnings.length > 0}
    <ul class="warning">
      {#each warnings as problem, index (index)}
        <li>{t(problem.key, problem.params)}</li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet lampRow(device: DeviceForm, index: number, number: number, slot: LampSlot)}
  {@const lamp = lampOf(device.startLights[index], slot)}
  {@const label = `${t('profiles.lights.title', { number, device: deviceName(form, device.id) })}, ${lampLabel(slot)}`}
  {@const pins = seen[device.id]?.pins ?? []}
  {@const hint = pinHint(pins, lamp.number, 'output')}
  <tr>
    <th scope="row">{lampLabel(slot)}</th>
    <td>
      <PinInput
        {t}
        number={lamp.number}
        onnumber={(output) => onchange(setLamp(form, device.id, index, slot, { number: output }))}
        options={pinOptions(device.kind, pins, 'output')}
        {label}
      />
      {#if hint !== null}
        <small class="pin-hint" class:missing={'missing' in hint}>
          {'label' in hint ? hint.label : t('profiles.pin_missing')}
        </small>
      {/if}
    </td>
    <td>
      <select
        value={lamp.level}
        onchange={(e) =>
          onchange(
            setLamp(form, device.id, index, slot, {
              level: e.currentTarget.value === 'high' ? 'high' : 'low',
            }),
          )}
        aria-label={`${label}: ${t('profiles.level.on')}`}
      >
        <option value="low">{t('profiles.level.low')}</option>
        <option value="high">{t('profiles.level.high')}</option>
      </select>
    </td>
  </tr>
{/snippet}

<div class="start-lights">
  {@render problemList(overall)}
  {#if lights.length === 0}
    <p class="muted">{t('profiles.lights.none')}</p>
  {/if}
  {#each lights as { device, index, number, light } (`${device.id}/${index}`)}
    {@const title = t('profiles.lights.title', { number, device: deviceName(form, device.id) })}
    <fieldset>
      <legend>{title}</legend>
      <p class="muted kind">
        {t(light === null ? 'profiles.lights.kind.leds' : 'profiles.lights.kind.outputs')}
      </p>
      {#if light === null}
        <LedLightFields
          {t}
          light={device.ledLight}
          onchange={(change) => onchange(updateLedLight(form, device.id, change))}
          label={title}
        />
      {:else}
        <div class="table-frame fit whole-choices">
          <table class="pin-table">
            <caption class="visually-hidden">{t('profiles.lights.lamps', { number })}</caption>
            <thead>
              <tr>
                <th scope="col">{t('profiles.lamp')}</th>
                <th scope="col">{t('profiles.pin_number')}</th>
                <th scope="col">{t('profiles.level.on')}</th>
              </tr>
            </thead>
            <tbody>
              {#each LAMP_SLOTS as slot, slotIndex (slotIndex)}
                {@render lampRow(device, index, number, slot)}
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
      <label class="check">
        <input
          type="checkbox"
          checked={light === null ? device.ledLight.yellowBlinks : light.yellowBlinks}
          onchange={(e) =>
            onchange(setYellowBlinks(form, device.id, index, e.currentTarget.checked))}
        />
        <span>{t('profiles.light_yellow_blinks')}</span>
      </label>
      {@render problemList(lightProblems(problems, number))}
      {#if light === null}
        <p class="hint">{t('profiles.leds.device_hint')}</p>
      {:else}
        <div>
          <button type="button" onclick={() => onchange(removeStartLight(form, device.id, index))}>
            <Trash />{t('profiles.lights.remove')}
          </button>
        </div>
      {/if}
    </fieldset>
  {/each}
  {#if devices.length === 0}
    <p class="hint">{t('profiles.lights.no_device')}</p>
  {:else}
    <div class="buttons add">
      {#if devices.length > 1}
        <select
          value={target}
          onchange={(e) => (chosen = e.currentTarget.value)}
          aria-label={t('profiles.lights.device')}
          title={t('profiles.lights.device')}
          disabled={!canAdd}
        >
          {#each devices as device (device.id)}
            <option value={device.id}>{device.name}</option>
          {/each}
        </select>
      {/if}
      <button type="button" onclick={add} disabled={!canAdd}>
        <Plus />{t('profiles.lights.add')}
      </button>
      <HelpTip {t} topic={t('profiles.lights.add')} text={t('profiles.lights.hint')} />
    </div>
    {#if !canAdd}
      <p class="hint">{t('profiles.lights.full', { max: MAX_START_LIGHTS })}</p>
    {/if}
  {/if}
</div>

<style>
  .start-lights {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .kind {
    margin: 0;
    font-size: var(--text-xs);
  }

  .add {
    align-items: center;
  }
</style>
