<script lang="ts">
  // Naming a Carrera Digital Control Unit over Bluetooth LE (Carrera
  // AppConnect) by its address: typed in, picked in a combo box from the
  // Control Units a search found nearby, or left empty for the first one
  // found. The search runs only when asked (a few seconds) and never during
  // a run.
  import HelpTip from './HelpTip.svelte';
  import ComboBox from './ComboBox.svelte';
  import { type Api, type CarreraCuSearch, failureText } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { cuAddressOptions } from './lib/osrpChoice';
  import { poll } from './lib/poll';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    address: string;
    disabled?: boolean;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange?: () => void;
  }

  let {
    api,
    t,
    address = $bindable(),
    disabled = false,
    onloginchange = () => {},
  }: Props = $props();

  /** How often the search is asked about while it runs. */
  const POLL_MS = 1000;

  let search = $state<CarreraCuSearch | null>(null);
  let asked = $state(false);
  let error = $state<string | null>(null);
  const devices = $derived(search?.devices ?? []);
  const searching = $derived(search?.searching === true);
  const id = $props.id();

  /** What the list shows while it has no entries. */
  const note = $derived(
    error ??
      (searching
        ? t('ble.searching')
        : search?.error
          ? t('ble.failed', { reason: search.error })
          : asked
            ? t('ble.none')
            : t('ble.not_searched')),
  );

  async function load() {
    try {
      search = await api.carreraCuSearch();
    } catch (reason) {
      error = failureText(reason, t, onloginchange);
    }
  }

  // The last search, then news while one runs.
  $effect(() =>
    poll(() => {
      if (search === null || search.searching) return load();
    }, POLL_MS),
  );

  async function start() {
    error = null;
    asked = true;
    try {
      await api.startCarreraCuSearch();
      await load();
    } catch (reason) {
      error = failureText(reason, t, onloginchange);
    }
  }
</script>

<div class="combo-labelled">
  <span class="with-help">
    <label for="{id}-address">{t('profiles.carrera_cu.address')}</label>
    <HelpTip
      {t}
      topic={t('profiles.carrera_cu.address')}
      text={t('profiles.carrera_cu.address_hint')}
    />
  </span>
  <ComboBox
    bind:value={address}
    id="{id}-address"
    options={(query) => cuAddressOptions(devices, query)}
    {note}
    filters
    placeholder={t('profiles.carrera_cu.address_auto')}
    listLabel={t('ble.found')}
    buttonLabel={t('ble.show')}
    {disabled}
    action={{
      text: searching ? t('ble.searching') : t('ble.search'),
      disabled: disabled || searching,
      run: () => void start(),
    }}
  />
</div>
{#if error}
  <p class="error" role="alert">{error}</p>
{:else if searching}
  <p class="hint" role="status">{t('ble.searching')}</p>
{:else if search?.error}
  <p class="error" role="alert">{t('ble.failed', { reason: search.error })}</p>
{/if}
<p class="warning">{t('profiles.carrera_cu.ttl_warning')}</p>
