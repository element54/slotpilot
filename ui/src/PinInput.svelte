<script lang="ts">
  // A controller pin in the track profile editor: a number or a pin name
  // typed in, or a pin picked from the list (number and name, e.g.
  // `4 · DI1`). The form keeps only the number (`NaN` for text that
  // names no pin, which the profile's problems report).
  import { untrack } from 'svelte';
  import ComboBox from './ComboBox.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { matchingPins, pinFromText, pinOptionText, type PinOption } from './lib/pinChoice';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The pin's number in the form (`null`: none, `NaN`: names none). */
    number: number | null;
    /** Called with the number the text typed or picked stands for. */
    onnumber: (number: number | null) => void;
    /** The pins offered (`null`: no list, only typing). */
    options: PinOption[] | null;
    /** What the field is for, e.g. `Lane 1, Sensor`. */
    label: string;
  }

  let { t, number, onnumber, options, label }: Props = $props();

  const id = $props.id();
  const textOf = (pin: number | null) => (pin === null || Number.isNaN(pin) ? '' : String(pin));
  const same = (a: number | null, b: number | null) => Object.is(a, b);

  let text = $state(untrack(() => textOf(number)));

  // A number set from elsewhere (another profile loaded) replaces the text.
  $effect.pre(() => {
    const wanted = number;
    untrack(() => {
      if (!same(pinFromText(text, options), wanted)) text = textOf(wanted);
    });
  });

  // A name typed before the device's pins were known resolves once they are.
  $effect.pre(() => {
    const offered = options;
    untrack(() => {
      if (number === null || !Number.isNaN(number)) return;
      const resolved = pinFromText(text, offered);
      if (!same(resolved, number)) onnumber(resolved);
    });
  });

  function typed(value: string) {
    text = value;
    onnumber(pinFromText(value, options));
  }

  /** On leaving the field, a name typed shows as its number. */
  function settle() {
    const pin = pinFromText(text, options);
    if (pin !== null && !Number.isNaN(pin)) text = String(pin);
  }
</script>

<ComboBox
  bind:value={() => text, typed}
  {id}
  options={(query) =>
    options === null
      ? null
      : matchingPins(options, query).map((option) => ({
          value: String(option.number),
          text: pinOptionText(option),
        }))}
  hasList={options !== null}
  filters
  listLabel={label}
  buttonLabel={t('profiles.pin_show')}
  ariaLabel={`${label}: ${t('profiles.pin_number')}`}
  placeholder={t('profiles.pin_none')}
  onchange={settle}
/>
