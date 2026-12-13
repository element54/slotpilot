<script lang="ts">
  // A serial port: typed in freely, or chosen from the ports the service
  // finds on its machine (USB ports first), listed afresh each time the
  // list opens. One look for every place a port is entered.
  import type { Api } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import ComboBox from './ComboBox.svelte';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    value: string;
    /** The label shown above the field. */
    label: string;
    placeholder?: string;
    disabled?: boolean;
  }

  let { api, t, value = $bindable(), label, placeholder, disabled = false }: Props = $props();

  const id = $props.id();
  let ports = $state<string[] | null>(null);
  let failed = $state(false);

  async function load() {
    failed = false;
    try {
      ports = await api.serialPorts();
    } catch {
      ports = [];
      failed = true;
    }
  }

  const note = $derived(
    ports === null
      ? t('state.loading')
      : failed
        ? t('serial_ports.failed')
        : t('connector_test.ports_none'),
  );
</script>

<div class="serial-port">
  <label for="{id}-input">{label}</label>
  <ComboBox
    bind:value
    id="{id}-input"
    options={() => ports?.map((port) => ({ value: port, text: port })) ?? null}
    {note}
    listLabel={label}
    buttonLabel={t('serial_ports.show')}
    {placeholder}
    {disabled}
    onopen={() => void load()}
  />
</div>

<style>
  .serial-port {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>
