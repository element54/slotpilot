<script lang="ts">
  // A described colour: the browser's colour picker, the hex value to
  // type (`#rgb`, `#rrggbb`, with `alpha` also `#rrggbbaa`) and, with
  // `alpha`, the opacity as a slider. Empty, the picker and the slider
  // start from the placeholder where it is a hex colour (a theme's base
  // value); Reset empties it again (or puts the default back).
  import IconButton from '../IconButton.svelte';
  import { hexColor, withOpacity, type ColorField } from '../lib/form/described';
  import { formatNumber } from '../lib/format';
  import type { Translate } from '../lib/i18n';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';

  interface Props {
    t: Translate;
    language: string;
    field: ColorField;
    id: string;
    placeholder: string;
    describedBy: string | undefined;
    invalid: boolean;
    value: string;
    ontouch: () => void;
  }

  let {
    t,
    language,
    field,
    id,
    placeholder,
    describedBy,
    invalid,
    value = $bindable(),
    ontouch,
  }: Props = $props();

  /** What the picker and the slider show: the value, else the
   * placeholder, else opaque black. */
  const shown = $derived(
    hexColor(value) ?? hexColor(placeholder) ?? { rgb: '#000000', opacity: 1 },
  );
  const percent = $derived(Math.round(shown.opacity * 100));
  const initial = $derived(field.default ?? '');

  function pick(rgb: string) {
    value = withOpacity(rgb, field.alpha ? shown.opacity : 1);
    ontouch();
  }

  function fade(percent: number) {
    value = withOpacity(shown.rgb, percent / 100);
    ontouch();
  }
</script>

<span class="color-field">
  <input
    type="color"
    aria-label={t('form.color_picker')}
    value={shown.rgb}
    oninput={(event) => pick(event.currentTarget.value)}
  />
  <input
    {id}
    class="mono"
    type="text"
    autocomplete="off"
    spellcheck="false"
    placeholder={placeholder || undefined}
    aria-required={field.required || undefined}
    aria-invalid={invalid || undefined}
    aria-describedby={describedBy}
    bind:value={() => value, (text) => (value = text.trim())}
    onblur={ontouch}
  />
  {#if value !== initial}
    <IconButton icon={RotateCcw} label={t('form.reset')} onclick={() => (value = initial)} />
  {/if}
</span>
{#if field.alpha}
  <span class="opacity">
    <input
      type="range"
      min="0"
      max="100"
      step="1"
      aria-label={t('form.opacity')}
      aria-valuetext="{formatNumber(percent, language)} %"
      value={percent}
      oninput={(event) => fade(event.currentTarget.valueAsNumber)}
    />
    <span class="muted">{t('form.opacity')} {formatNumber(percent, language)} %</span>
  </span>
{/if}

<style>
  .color-field,
  .opacity {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .color-field input[type='color'] {
    flex: none;
    width: 52px;
  }

  .color-field input[type='text'],
  .opacity input {
    flex: 1;
    min-width: 0;
  }

  .opacity .muted {
    flex: none;
    min-width: 9em;
  }
</style>
