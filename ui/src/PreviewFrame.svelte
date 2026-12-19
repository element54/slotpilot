<script lang="ts">
  // A preview of a real page in a frame: a race view of the display at a
  // scene of the sample race or live, or the interface's sample page
  // (lib/preview.ts). The page is loaded at the size it is made for and
  // scaled down to the width of the box, at most `height` high. A race
  // view loads as a preview (`preview=1`), which acts on nothing, though
  // the frame has the cookie of whoever is logged in.
  //
  // `theme` is sent to the frame as a message once it says it listens, and
  // again whenever it changes: a saved theme or a draft whose files are
  // `blob:` addresses of this page. Without one (`undefined`) the frame
  // shows the look of the installation; going back to that after a theme
  // was sent loads the frame anew. Until the frame shows what it is given
  // it stays hidden, so it never flashes another look.
  //
  // The layout editor sends its draft (`layout`) the same way, once the
  // frame listens and at each change, and is told what the frame measured
  // of it (`onblocks`); its drag layer lies over the page (`overlay`, given
  // the scale).
  //
  // Not the view chooser's sketch of a design (views/DesignPreview.svelte).
  import type { Snippet } from 'svelte';
  import type { LayoutDetail, Theme } from './lib/api';
  import type { PreviewMeasure } from './lib/layoutEditor';
  import {
    isReady,
    layoutMessage,
    previewScale,
    previewSize,
    previewUrl,
    receivedMeasure,
    themeMessage,
    type PreviewTarget,
  } from './lib/preview';
  import type { ColorScheme } from './lib/theme';

  let {
    target,
    mode,
    theme = undefined,
    title,
    height = 360,
    layout = null,
    onblocks,
    overlay,
  }: {
    /** What the frame shows. */
    target: PreviewTarget;
    /** The colour scheme the page is shown in. */
    mode: ColorScheme;
    /** The theme shown in the target's area (`null`: the standard);
     * `undefined`: the installation's. */
    theme?: Theme | null;
    /** The frame's accessible name. */
    title: string;
    /** The most the scaled page may be high, in CSS pixels. */
    height?: number;
    /** The layout editor's draft the frame draws (`previewDetail`);
     * `null`: none sent. */
    layout?: LayoutDetail | null;
    /** Told what the frame measured of the draft it draws. */
    onblocks?: (measure: PreviewMeasure) => void;
    /** Laid over the page, given the scale (CSS pixels on the screen per
     * CSS pixel of the page). */
    overlay?: Snippet<[number]>;
  } = $props();

  /** How long a frame that never says it listens stays hidden. */
  const SHOW_ANYWAY_MS = 3_000;

  let frame = $state<HTMLIFrameElement | null>(null);
  let boxWidth = $state(0);
  /** Whether the page in the frame listens and has been sent `theme`. */
  let ready = $state(false);
  /** Whether the frame shows, ready or not, after a while. */
  let late = $state(false);
  /** Whether a theme has been sent to the page now in the frame. */
  let sent = false;
  /** Loads the frame anew when it changes. */
  let reloads = $state(0);

  const url = $derived(previewUrl(target, mode));
  const size = $derived(previewSize(target));
  const scale = $derived(previewScale(size, { width: boxWidth, height }));
  const area = $derived(target.area);

  // A new page in the frame: hidden until it listens.
  $effect(() => {
    void url;
    void reloads;
    ready = false;
    late = false;
    sent = false;
    const timer = setTimeout(() => (late = true), SHOW_ANYWAY_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const origin = window.location.origin;
    const listener = (event: MessageEvent) => {
      if (isReady(event, origin, frame?.contentWindow, area)) ready = true;
      const measure = receivedMeasure(event, origin, frame?.contentWindow);
      if (measure !== undefined) onblocks?.(measure);
    };
    window.addEventListener('message', listener);
    return () => window.removeEventListener('message', listener);
  });

  $effect(() => {
    const shown = theme;
    const page = frame?.contentWindow;
    if (!ready || !page) return;
    if (shown === undefined) {
      // Back to the installation's look: only a page loaded anew has it.
      if (sent) reloads += 1;
      return;
    }
    page.postMessage(themeMessage(area, shown), window.location.origin);
    sent = true;
  });

  $effect(() => {
    const shown = layout;
    const page = frame?.contentWindow;
    if (!ready || !page || shown === null) return;
    page.postMessage(layoutMessage(shown), window.location.origin);
  });

  /** Whether the frame shows: once the page listens and has its theme,
   * or after a while in any case. */
  const visible = $derived(ready || late);
</script>

<div class="preview-box" bind:clientWidth={boxWidth}>
  <div
    class="preview-scaled"
    style:width="{size.width * scale}px"
    style:height="{size.height * scale}px"
  >
    {#key `${url}#${reloads}`}
      <iframe
        bind:this={frame}
        src={url}
        {title}
        width={size.width}
        height={size.height}
        style:transform="scale({scale})"
        class:hidden={!visible}
        referrerpolicy="same-origin"
      ></iframe>
    {/key}
    {#if overlay && scale > 0}
      <div class="preview-overlay">{@render overlay(scale)}</div>
    {/if}
  </div>
</div>

<style>
  .preview-box {
    width: 100%;
    min-width: 0;
  }

  .preview-scaled {
    position: relative;
    overflow: hidden;
    margin-inline: auto;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg);
  }

  iframe {
    position: absolute;
    top: 0;
    left: 0;
    border: 0;
    transform-origin: 0 0;
    transition: opacity 0.15s;
  }

  iframe.hidden {
    opacity: 0;
  }

  .preview-overlay {
    position: absolute;
    inset: 0;
  }
</style>
