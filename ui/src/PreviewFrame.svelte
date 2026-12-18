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
  // Not the view chooser's sketch of a design (views/DesignPreview.svelte).
  import type { Theme } from './lib/api';
  import {
    isReady,
    previewScale,
    previewSize,
    previewUrl,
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
</style>
