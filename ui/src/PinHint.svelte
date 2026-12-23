<script lang="ts">
  // What the track profile editor says below a pin field: the device's
  // name for the pin, that the device has no such pin, or, for a name
  // typed while the pins of the OSRP device are unknown, what to do.
  import type { MessageKey, Params } from './lib/i18n';
  import type { DeviceForm } from './lib/profiles';
  import { isOsrp } from './lib/osrp';
  import { pinHint, type PinName } from './lib/wiring';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The pin's device (`undefined`: the track has none such). */
    device: DeviceForm | undefined;
    /** The pins last seen of the device; empty while unknown. */
    pins: PinName[];
    /** The pin in the form (`null`: none, `NaN`: names none). */
    number: number | null;
    use: 'input' | 'output';
  }

  let { t, device, pins, number, use }: Props = $props();

  const hint = $derived(pinHint(pins, number, use));
  const unknown = $derived(
    device !== undefined && isOsrp(device.kind) && pins.length === 0 && Number.isNaN(number),
  );
</script>

{#if unknown}
  <small class="pin-hint missing">{t('profiles.pin_names_unknown')}</small>
{:else if hint !== null}
  <small class="pin-hint" class:missing={'missing' in hint}>
    {'label' in hint ? hint.label : t('profiles.pin_missing')}
  </small>
{/if}
