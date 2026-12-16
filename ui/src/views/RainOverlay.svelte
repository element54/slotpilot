<script lang="ts">
  // Rain over the whole screen of a race view while it rains in the run:
  // thin slanted streaks and a faint veil (`lib/views/rain.ts` says how
  // much, when and where). Clicks go through it. Drawn at the screen's own
  // resolution, so it stays sharp; nothing for those who asked for less
  // motion; no drawing at all while it is dry.
  import { onMount, untrack } from 'svelte';
  import {
    MAX_LENGTH,
    BURST,
    STREAK_WIDTH,
    makeStreaks,
    newRain,
    observeRain,
    rainField,
    rainLook,
    streakCount,
    streakTop,
    type RainField,
    type Streak,
  } from '../lib/views/rain';

  interface Props {
    /** Whether it rains; `null`: not known (no snapshot, or the connection
     * is lost), which changes nothing on screen. */
    raining: boolean | null;
    /** The theme shown: the colours are read again when it changes. */
    theme: string;
  }

  let { raining, theme }: Props = $props();

  let canvas: HTMLCanvasElement;
  let rain = newRain();
  /** Starts drawing, if it is not drawing already. */
  let wake = () => {};
  /** The colours are read again before the next frame. */
  let stale = true;

  $effect(() => {
    const seen = raining;
    untrack(() => {
      rain = observeRain(rain, seen, performance.now());
      wake();
    });
  });

  $effect(() => {
    void theme;
    stale = true;
  });

  onMount(() => {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const context = canvas.getContext('2d');
    if (!context) return;
    const sprite = document.createElement('canvas');
    const spriteContext = sprite.getContext('2d');
    if (!spriteContext) return;

    const ratio = window.devicePixelRatio || 1;
    let field: RainField = rainField(0, 0);
    let streaks: Streak[] = [];
    let veil = '';

    /** One streak, drawn once and stretched to each streak's length:
     * transparent at the top, the streak colour at the bottom. */
    function paintSprite() {
      const style = getComputedStyle(canvas);
      veil = style.getPropertyValue('--rain-veil').trim() || 'transparent';
      const color = style.getPropertyValue('--rain-streak').trim() || 'transparent';
      sprite.width = Math.max(1, Math.round(STREAK_WIDTH * field.unit * ratio));
      sprite.height = Math.max(1, Math.round(MAX_LENGTH * field.unit * ratio));
      spriteContext!.globalCompositeOperation = 'source-over';
      spriteContext!.fillStyle = color;
      spriteContext!.fillRect(0, 0, sprite.width, sprite.height);
      const fade = spriteContext!.createLinearGradient(0, 0, 0, sprite.height);
      fade.addColorStop(0, 'rgb(0 0 0 / 0%)');
      fade.addColorStop(1, 'rgb(0 0 0 / 100%)');
      spriteContext!.globalCompositeOperation = 'destination-in';
      spriteContext!.fillStyle = fade;
      spriteContext!.fillRect(0, 0, sprite.width, sprite.height);
      stale = false;
    }

    function fit() {
      const width = canvas.clientWidth;
      const height = canvas.clientHeight;
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
      field = rainField(width, height);
      // Enough for the burst; fewer are drawn when it is calm.
      streaks = makeStreaks(streakCount(BURST.density, field));
      stale = true;
      wake();
    }

    let frame = 0;
    function draw(now: number) {
      frame = 0;
      const look = rainLook(rain.phase, now);
      context!.setTransform(1, 0, 0, 1, 0, 0);
      context!.clearRect(0, 0, canvas.width, canvas.height);
      // Dry, or faded out: no more frames until the weather changes.
      if (look === null || field.height <= 0) return;
      if (stale) paintSprite();

      context!.globalAlpha = look.fade;
      context!.fillStyle = veil;
      context!.fillRect(0, 0, canvas.width, canvas.height);

      // In the frame turned along the fall: a streak stands at `u` and
      // falls down `v`.
      const { cos, sin, unit } = field;
      context!.setTransform(ratio * cos, ratio * sin, -ratio * sin, ratio * cos, 0, 0);
      context!.globalAlpha = look.alpha * look.fade;
      const width = STREAK_WIDTH * unit;
      const count = Math.min(streaks.length, streakCount(look.density, field));
      for (let index = 0; index < count; index++) {
        const streak = streaks[index];
        const u = streak.u * field.uSpan - width / 2;
        context!.drawImage(sprite, u, streakTop(streak, field, now), width, streak.length * unit);
      }
      frame = requestAnimationFrame(draw);
    }

    wake = () => {
      if (frame === 0) frame = requestAnimationFrame(draw);
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(canvas);

    return () => {
      wake = () => {};
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  });
</script>

<canvas bind:this={canvas} aria-hidden="true"></canvas>

<style>
  /* Over the design, under the start lights, race control's buttons and
     everything else a view puts over itself. */
  canvas {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 1;
    pointer-events: none;
  }
</style>
