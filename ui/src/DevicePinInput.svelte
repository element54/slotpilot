<script lang="ts">
  // A pin of one of the track's devices in the track profile editor, as
  // "device · pin" (e.g. `Due · D8`, `ESP32 Kurve · DI2`): typed in (the
  // device's name, then a pin's number or name; a pin alone stays on the
  // field's device) or picked from the list of every device's pins. The
  // form keeps the device and the number (`NaN` for text that names no
  // pin, which the profile's problems report). With a single device it
  // is the plain pin field (PinInput.svelte), as before there were more.
  import { untrack } from 'svelte';
  import ComboBox from './ComboBox.svelte';
  import PinInput from './PinInput.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import {
    devicePinFieldText,
    devicePinFromText,
    devicePinOptions,
    devicePinText,
    matchingDevicePins,
    pinOptions,
  } from './lib/pinChoice';
  import { hasLevels, type DeviceForm, type SeenDevicePins } from './lib/profiles';

  type Pin = { device: string; number: number | null };

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The pin in the form: its device's id and number (`null`: none,
     * `NaN`: names none). */
    pin: Pin;
    /** Called with the device and number the text typed or picked stands
     * for. */
    onpin: (pin: Pin) => void;
    /** The track's devices, in the form's order. */
    devices: DeviceForm[];
    /** The pins last seen of each device, by id. */
    seen: SeenDevicePins;
    /** Whether the field is for an input or an output. */
    use: 'input' | 'output';
    /** What the field is for, e.g. `Lane 1, Sensor`. */
    label: string;
    /** Whether only devices whose inputs tell how long they are active are
     * offered, as a button and a refuel sensor need. */
    levels?: boolean;
  }

  let { t, pin, onpin, devices, seen, use, label, levels = false }: Props = $props();

  const id = $props.id();
  const form = $derived({ devices });
  const single = $derived(devices.length === 1 ? devices[0] : null);
  const options = $derived(devicePinOptions(form, seen, use, levels));
  const textOf = (wanted: Pin) => devicePinFieldText(form, options, wanted);
  const read = (value: string): Pin =>
    devicePinFromText(value, form, options, pin.device) ?? { device: pin.device, number: null };
  const same = (a: Pin, b: Pin) => a.device === b.device && Object.is(a.number, b.number);

  let text = $state(untrack(() => textOf(pin)));
  /** The text last shown for a pin, not typed. */
  let shown = untrack(() => text);

  function show(wanted: Pin) {
    shown = textOf(wanted);
    text = shown;
  }

  // A pin set from elsewhere (another profile loaded, a device renamed)
  // replaces the text, as does the name of a pin once it is known, unless
  // the text was typed. With a single device PinInput keeps its own.
  $effect.pre(() => {
    const wanted = { device: pin.device, number: pin.number };
    void options;
    if (single) return;
    untrack(() => {
      if (text === shown || !same(read(text), wanted)) show(wanted);
    });
  });

  // A name typed before the device's pins were known resolves once they are.
  $effect.pre(() => {
    void options;
    if (single) return;
    untrack(() => {
      if (pin.number === null || !Number.isNaN(pin.number)) return;
      const resolved = read(text);
      if (!same(resolved, pin)) onpin(resolved);
    });
  });

  function typed(value: string) {
    text = value;
    onpin(read(value));
  }

  /** On leaving the field, what was typed shows as the list shows it. */
  function settle() {
    const resolved = read(text);
    if (resolved.number !== null && !Number.isNaN(resolved.number)) show(resolved);
  }
</script>

{#if single}
  <PinInput
    {t}
    number={pin.number}
    onnumber={(number) => onpin({ device: single.id, number })}
    options={levels && !hasLevels(single.kind)
      ? null
      : pinOptions(single.kind, seen[single.id]?.pins ?? [], use)}
    {label}
  />
{:else}
  <ComboBox
    bind:value={() => text, typed}
    {id}
    options={(query) =>
      matchingDevicePins(options, query).map((option) => ({
        value: devicePinText(option.deviceName, option),
        text: option.text,
      }))}
    hasList={options.length > 0}
    filters
    listLabel={label}
    buttonLabel={t('profiles.pin_show')}
    ariaLabel={`${label}: ${t('profiles.occupancy.device_pin')}`}
    placeholder={t('profiles.pin_none')}
    onchange={settle}
  />
{/if}
