<script lang="ts">
  // An LED start light in the track profile editor: how its LEDs are laid
  // out and wired, how bright they are, and which LEDs each lamp of its
  // type has (its type is chosen in StartLightsList.svelte),
  // painted on a picture of the strip or matrix: choose a lamp, then click
  // or drag over the LEDs (or move with the arrow keys and press the space
  // bar). Logic in lib/ledLight.ts.
  import HelpTip from './HelpTip.svelte';
  import Shuffle from '@lucide/svelte/icons/rotate-ccw';
  import type { MessageKey, Params } from './lib/i18n';
  import { lampSlots, lampText, type LampSlot } from './lib/lamps';
  import {
    CORNERS,
    MAX_LEDS,
    assigned,
    lampsByLed,
    ledSize,
    ledsOf,
    redistributed,
    reshaped,
    type Corner,
    type LedLightForm,
  } from './lib/ledLight';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    light: LedLightForm;
    /** Called with a change of the light as it is then. */
    onchange: (change: (light: LedLightForm) => LedLightForm) => void;
    /** The light's name, for screen readers. */
    label: string;
  }

  let { t, light, onchange, label }: Props = $props();

  const id = $props.id();

  let slotIndex = $state(0);
  const slots = $derived(lampSlots(light.type));
  /** The lamp chosen; the first when the type has fewer lamps. */
  const chosenIndex = $derived(slotIndex < slots.length ? slotIndex : 0);
  const slot = $derived<LampSlot>(slots[chosenIndex]);
  const size = $derived(ledSize(light));
  const cells = $derived(lampsByLed(light));
  const chosen = $derived(new Set(ledsOf(light.lamps, slot)));

  /** The LED the keyboard is at; one LED of the picture takes part in the
   * order of the Tab key. */
  let focused = $state(1);
  const tabStop = $derived(Math.min(focused, Math.max(cells.length, 1)));
  /** While dragging: whether LEDs are given to the lamp or taken away, by
   * what the first one did. */
  let painting = $state<boolean | null>(null);
  let grid = $state<HTMLElement>();

  function lampLabel(each: LampSlot): string {
    const { key, params } = lampText(each, light.type);
    return t(key, params);
  }

  function ledLabel(index: number): string {
    const cell = cells[index];
    const lamps = [
      ...cell.reds.map((number) => lampLabel({ color: 'red', index: number - 1 })),
      ...cell.ambers.map((number) => lampLabel({ color: 'amber', index: number - 1 })),
      ...(cell.green ? [t('profiles.light_green')] : []),
      ...(cell.yellow ? [t('profiles.light_yellow')] : []),
    ];
    return `${t('profiles.leds.led', { number: index + 1 })}: ${
      lamps.join(', ') || t('profiles.leds.no_lamp')
    }`;
  }

  function paint(led: number, on: boolean) {
    onchange((now) => assigned(now, slot, led, on));
  }

  function ledAt(event: PointerEvent): number | null {
    const under = document.elementFromPoint(event.clientX, event.clientY);
    const cell = under instanceof Element ? under.closest<HTMLElement>('[data-led]') : null;
    return cell && grid?.contains(cell) ? Number(cell.dataset.led) : null;
  }

  function down(event: PointerEvent) {
    const led = event.button === 0 ? ledAt(event) : null;
    if (led === null) return;
    painting = !chosen.has(led);
    focused = led;
    paint(led, painting);
  }

  function move(event: PointerEvent) {
    if (painting === null) return;
    const led = ledAt(event);
    if (led !== null) paint(led, painting);
  }

  const STEPS: Partial<Record<string, (columns: number) => number>> = {
    ArrowLeft: () => -1,
    ArrowRight: () => 1,
    ArrowUp: (columns) => -columns,
    ArrowDown: (columns) => columns,
  };

  function key(event: KeyboardEvent, led: number) {
    if (event.key === ' ' || event.key === 'Enter') {
      event.preventDefault();
      paint(led, !chosen.has(led));
      return;
    }
    const step = STEPS[event.key]?.(light.shape === 'matrix' ? (size?.columns ?? 1) : 1);
    if (step === undefined) return;
    event.preventDefault();
    const next = led + step;
    if (next < 1 || next > cells.length) return;
    focused = next;
    grid?.querySelector<HTMLElement>(`[data-led="${next}"]`)?.focus();
  }

  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }

  /** A size field is taken when it is left, so that a size typed in half
   * does not cut the lamps. */
  function resize(field: 'leds' | 'rows' | 'columns', input: HTMLInputElement) {
    const value = numberOf(input);
    onchange((now) => reshaped(now, { [field]: value }));
  }
</script>

<svelte:window onpointerup={() => (painting = null)} onpointercancel={() => (painting = null)} />

{#snippet sizeField(field: 'leds' | 'rows' | 'columns')}
  <label class="narrow">
    <span>{t(`profiles.leds.${field}`)}</span>
    <input
      type="number"
      min="1"
      max={MAX_LEDS}
      step="1"
      value={light[field] ?? ''}
      onchange={(e) => resize(field, e.currentTarget)}
    />
  </label>
{/snippet}

<div class="fields led-light">
  <div class="pair wrap">
    <label>
      <span>{t('profiles.leds.shape')}</span>
      <select
        value={light.shape}
        onchange={(e) => {
          const shape = e.currentTarget.value === 'matrix' ? 'matrix' : 'strip';
          onchange((now) => reshaped(now, { shape }));
        }}
      >
        <option value="strip">{t('profiles.leds.strip')}</option>
        <option value="matrix">{t('profiles.leds.matrix')}</option>
      </select>
    </label>
    {#if light.shape === 'strip'}
      {@render sizeField('leds')}
    {:else}
      {@render sizeField('rows')}
      {@render sizeField('columns')}
      <label>
        <span>{t('profiles.leds.start')}</span>
        <select
          value={light.start}
          onchange={(e) => {
            const start = e.currentTarget.value as Corner;
            onchange((now) => ({ ...now, start }));
          }}
        >
          {#each CORNERS as corner (corner)}
            <option value={corner}>{t(`profiles.leds.start.${corner}`)}</option>
          {/each}
        </select>
      </label>
    {/if}
    <label class="narrow">
      <span>{t('profiles.leds.brightness')}</span>
      <input
        type="number"
        min="1"
        max="100"
        step="1"
        value={light.brightness ?? ''}
        oninput={(e) => {
          const brightness = numberOf(e.currentTarget);
          onchange((now) => ({ ...now, brightness }));
        }}
      />
    </label>
  </div>
  {#if light.shape === 'matrix'}
    <div class="with-help">
      <label class="check">
        <input
          type="checkbox"
          checked={light.zigzag}
          onchange={(e) => {
            const zigzag = e.currentTarget.checked;
            onchange((now) => ({ ...now, zigzag }));
          }}
        />
        <span>{t('profiles.leds.zigzag')}</span>
      </label>
      <HelpTip {t} topic={t('profiles.leds.zigzag')} text={t('profiles.leds.matrix_hint')} />
    </div>
  {/if}
  <p class="hint">{t('profiles.leds.brightness_hint')}</p>

  {#if size !== null}
    <p class="hint" id="{id}-hint">{t('profiles.leds.hint')}</p>
    <div class="buttons" role="radiogroup" aria-label={t('profiles.leds.lamp')}>
      {#each slots as each, index (`${light.type}/${index}`)}
        <label class="lamp check" class:chosen={index === chosenIndex}>
          <input
            type="radio"
            name="{id}-lamp"
            value={index}
            checked={index === chosenIndex}
            onchange={() => (slotIndex = index)}
          />
          <span class="dot" data-color={each.color} aria-hidden="true"></span>
          <span>{lampLabel(each)}</span>
          <span class="muted">{ledsOf(light.lamps, each).length}</span>
        </label>
      {/each}
    </div>
    <!-- Dragging works on the picture as a whole; each LED is a button of
         its own for the keyboard. -->
    <div
      class="leds"
      class:strip={light.shape === 'strip'}
      style:--columns={size.columns}
      role="group"
      aria-label={`${label}: ${t('profiles.leds.grid', { lamp: lampLabel(slot) })}`}
      aria-describedby="{id}-hint"
      bind:this={grid}
      onpointerdown={down}
      onpointermove={move}
    >
      {#each cells as cell, index (index)}
        <button
          type="button"
          class="led"
          class:on={chosen.has(index + 1)}
          data-color={slot.color}
          data-led={index + 1}
          tabindex={index + 1 === tabStop ? 0 : -1}
          aria-pressed={chosen.has(index + 1)}
          aria-label={ledLabel(index)}
          title={ledLabel(index)}
          onkeydown={(e) => key(e, index + 1)}
          onfocus={() => (focused = index + 1)}
        >
          <span class="marks" aria-hidden="true">
            {#if cell.reds.length > 0}<i data-color="red"></i>{/if}
            {#if cell.ambers.length > 0}<i data-color="amber"></i>{/if}
            {#if cell.green}<i data-color="green"></i>{/if}
            {#if cell.yellow}<i data-color="yellow"></i>{/if}
          </span>
        </button>
      {/each}
    </div>
    <div>
      <button type="button" onclick={() => onchange(redistributed)}>
        <Shuffle />{t('profiles.leds.distribute')}
      </button>
    </div>
  {/if}
</div>

<style>
  .led-light {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  /* These wrap by their own width, also on a phone. */
  .wrap {
    flex-flow: row wrap;
    align-items: end;
  }

  .wrap > label {
    flex: 1 1 110px;
  }

  .lamp {
    flex: none;
    white-space: nowrap;
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
  }

  .lamp.chosen {
    border-color: var(--accent);
    background: var(--row-hover);
  }

  [data-color='red'] {
    --lamp: var(--lamp-red);
  }

  [data-color='green'] {
    --lamp: var(--lamp-green);
  }

  /* A drag tree's ambers are the same amber as the yellow. */
  [data-color='yellow'],
  [data-color='amber'] {
    --lamp: var(--lamp-yellow);
  }

  .dot {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--lamp);
  }

  /* The LEDs as on the housing of the start lights on screen. A matrix
     keeps its columns and shrinks with the page; a strip wraps. */
  .leds {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 28px));
    gap: 2px;
    width: fit-content;
    max-width: 100%;
    box-sizing: border-box;
    padding: 8px;
    border-radius: 10px;
    background: var(--lamp-housing);
    touch-action: none;
    user-select: none;
  }

  .leds.strip {
    grid-template-columns: repeat(auto-fill, 24px);
    width: auto;
  }

  .led {
    position: relative;
    display: block;
    box-sizing: border-box;
    min-width: 0;
    width: 100%;
    height: auto;
    min-height: 0;
    aspect-ratio: 1;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 4px;
    background: var(--lamp-off);
    cursor: crosshair;
  }

  .led.on {
    background: var(--lamp);
  }

  .led:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  /* Which colours an LED shows, also of the lamps not chosen. */
  .marks {
    position: absolute;
    inset: auto 0 8%;
    display: flex;
    justify-content: center;
    gap: 6%;
  }

  .marks i {
    width: 18%;
    aspect-ratio: 1;
    border: 1px solid var(--lamp-housing);
    border-radius: 50%;
    background: var(--lamp);
  }
</style>
