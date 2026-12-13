<script lang="ts">
  // A scale typed in as `32` or `1:32`, or picked from the list: the
  // common scales and those of the cars already entered, shown as `1:32`.
  // The form keeps only the denominator (`null`: none, `NaN`: text that
  // is no number, which the caller's validation rejects).
  import { untrack } from 'svelte';
  import ComboBox from './ComboBox.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { formatScale, offeredScales, scaleFromText } from './lib/scale';

  type WithScale = { scale: number | null };

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    value: number | null;
    id: string;
    placeholder?: string;
    /** The cars whose scales the list offers, where the page has them. */
    cars?: readonly WithScale[];
    /** Otherwise: loads the cars the first time the list opens. */
    loadCars?: () => Promise<readonly WithScale[]>;
  }

  let { t, value = $bindable(), id, placeholder = '', cars, loadCars }: Props = $props();

  const textOf = (scale: number | null) =>
    scale === null || Number.isNaN(scale) ? '' : formatScale(scale);

  let text = $state(untrack(() => textOf(value)));
  let loaded = $state<readonly WithScale[] | null>(null);
  let loading = false;

  // A value set from elsewhere (another car or profile opened) replaces the text.
  $effect.pre(() => {
    const wanted = value;
    untrack(() => {
      if (!Object.is(scaleFromText(text), wanted)) text = textOf(wanted);
    });
  });

  const scales = $derived(offeredScales((cars ?? loaded ?? []).map((car) => car.scale)));

  function typed(typedText: string) {
    text = typedText;
    value = scaleFromText(typedText);
  }

  /** On leaving the field, a number shows as `1:n`. */
  function settle() {
    const scale = scaleFromText(text);
    if (scale !== null && !Number.isNaN(scale)) text = formatScale(scale);
  }

  async function opened() {
    if (cars || !loadCars || loaded || loading) return;
    loading = true;
    try {
      loaded = await loadCars();
    } catch {
      // The common scales are offered all the same.
    } finally {
      loading = false;
    }
  }
</script>

<ComboBox
  bind:value={() => text, typed}
  {id}
  options={() => scales.map((scale) => ({ value: formatScale(scale), text: formatScale(scale) }))}
  listLabel={t('scale.list')}
  buttonLabel={t('scale.show')}
  {placeholder}
  onopen={opened}
  onchange={settle}
/>
