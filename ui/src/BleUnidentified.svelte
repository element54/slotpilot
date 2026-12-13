<script lang="ts">
  // The devices a Bluetooth LE search found without a uid: listed by name
  // in a hint, since they cannot be told apart and are not connected to
  // to find out (OsrpBleFields, the OSRP devices page).
  import type { BleDevice } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { bleDeviceName } from './lib/osrp';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The devices found; only those without a uid are shown. */
    devices: readonly BleDevice[];
  }

  let { t, devices }: Props = $props();

  const withoutUid = $derived(devices.filter((device) => device.uid === null));
</script>

{#if withoutUid.length > 0}
  <p class="hint">
    {t('ble.without_uid')}
    {#each withoutUid as device, index (index)}
      <br />{bleDeviceName(device)} · {t(`ble.reached.${device.reached}`)}
    {/each}
  </p>
{/if}
