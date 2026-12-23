<script lang="ts">
  // A driver's name in a race view or on a screen at the end: the first
  // name in the view's font size, the last name smaller below it. Where two
  // lines have no room or the second could not be read, the first name
  // stands alone (lib/views/names.ts). Long names shrink, then are cut; a
  // team's name, in one piece, takes both lines instead. The view gives the
  // font, the colour and the width.
  import { untrack } from 'svelte';
  import { LAST_SHARE, lineFit, pieceCut, showsLast, type ViewName } from '../lib/views/names';

  interface Props {
    name: ViewName;
    /** How many lines the view has room for. */
    lines?: number;
    /** Keeps the second line if there is no last name, so that cards side
     * by side line up. */
    hold?: boolean;
    /** How small a long line may get, as a share of its size; where the
     * name is written very large, less than elsewhere. */
    least?: number;
  }

  let { name, lines = 2, hold = false, least }: Props = $props();

  // Snapshots bring the same name again and again: only a change counts.
  const first = $derived(name.first);
  const last = $derived(name.last);
  const alone = $derived(name.alone);
  const year = $derived(name.year);

  let box: HTMLElement;
  let top: HTMLElement;
  let bottom = $state<HTMLElement>();
  /** The font size, in CSS pixels. */
  let size = $state(0);
  /** Where a line with a year begins, as the view aligns its text. */
  let align = $state('flex-start');
  const two = $derived(showsLast(size, lines));
  const below = $derived(two ? (last ?? (hold ? '' : null)) : null);

  /** Writes `line` as large as it fits. */
  function fitLine(line: HTMLElement, whole: boolean) {
    line.style.fontSize = line.style.lineHeight = '';
    line.classList.remove('wrap');
    // Not in whole pixels as scrollWidth: a fraction too much cuts letters.
    const room = line.getBoundingClientRect().width;
    line.style.width = 'max-content';
    const natural = line.getBoundingClientRect().width;
    line.style.width = '';
    const piece = whole && (two || (lines >= 2 && pieceCut(natural, room)));
    const { share, wrap } = lineFit(natural, room, piece, least);
    if (share === 1) return;
    const { fontSize, lineHeight } = getComputedStyle(line);
    line.style.fontSize = `${parseFloat(fontSize) * share}px`;
    if (wrap) line.classList.add('wrap');
    // The line stays as high, so that what stands below does not move.
    else line.style.lineHeight = lineHeight;
  }

  function fit() {
    fitLine(top, last === null && below === null && year === undefined);
    if (bottom) fitLine(bottom, false);
  }

  function measure() {
    const { fontSize, textAlign } = getComputedStyle(box);
    size = parseFloat(fontSize);
    align =
      textAlign === 'center'
        ? 'center'
        : textAlign === 'right' || textAlign === 'end'
          ? 'flex-end'
          : 'flex-start';
    fit();
  }

  $effect(() => {
    // The texts and lines shown; the sizes are read from the page.
    void [first, alone, below, two, year];
    untrack(fit);
  });

  $effect(() => {
    untrack(measure);
    void document.fonts?.ready.then(() => box && measure());
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    if (box.parentElement) observer.observe(box.parentElement);
    return () => observer.disconnect();
  });
</script>

<!-- The last line shown has the year of birth, if any; of a long name the
  letters are cut, not the year. -->
{#snippet line(text: string, last: boolean)}
  {#if year !== undefined && last}<span class="letters">{text}</span>
    <span class="year">({year})</span>{:else}{text}{/if}
{/snippet}

<span class="driver-name" bind:this={box} style:--last={LAST_SHARE} style:--align={align}>
  <span class="line" class:dated={year !== undefined && !below} bind:this={top}>
    {@render line(two ? first : alone, !below)}
  </span>
  {#if below !== null}
    <span class="line last" class:dated={year !== undefined && below} bind:this={bottom}>
      {@render line(below, below !== '')}
    </span>
  {/if}
</span>

<style>
  .driver-name {
    display: block;
    min-width: 0;
    max-width: 100%;
    line-height: 1.15;
  }

  .line {
    display: block;
    min-height: 1.15em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dated {
    display: flex;
    justify-content: var(--align);
    gap: 0.3em;
  }

  .letters {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .year {
    flex: none;
  }

  .last {
    font-size: calc(var(--last) * 1em);
    font-weight: 600;
    letter-spacing: normal;
    opacity: 0.85;
  }

  .line:global(.wrap) {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    white-space: normal;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
</style>
