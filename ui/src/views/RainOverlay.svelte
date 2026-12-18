<script lang="ts">
  // Rain over the whole screen of a race view while it rains in the run:
  // thin slanted streaks and a faint veil (`lib/views/rain.ts` says how
  // much, when and where), now and then lightning (`lib/views/lightning.ts`:
  // the view brightening and a bolt). Clicks go through it. Drawn at the screen's own
  // resolution, so it stays sharp; nothing for those who asked for less
  // motion; no drawing at all while it is dry.
  import { onMount, untrack } from 'svelte';
  import {
    MAX_LENGTH,
    BURST,
    forgetRain,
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
  import {
    BRANCH_CORE_WIDTH,
    BRANCH_GLOW_WIDTH,
    CORE_WIDTH,
    GLOW_WIDTH,
    boltAlpha,
    flashAlpha,
    newLightning,
    stepLightning,
    type Bolt,
  } from '../lib/views/lightning';

  /** The bolt's core, white in both colour schemes: a fixed colour, allowed
   * by the guard test of the views' colours (designValues.test.ts). */
  const CORE = '#ffffff';

  interface Props {
    /** Whether it rains; `null`: not known (no snapshot, or the connection
     * is lost), which changes nothing on screen. */
    raining: boolean | null;
    /** The theme shown: the colours are read again when it changes. */
    theme: string;
    /** Changes when the view moved in time (a replay jumped, began or
     * ended): the weather seen with it counts as seen first. */
    moves?: number;
  }

  let { raining, theme, moves = 0 }: Props = $props();
  /** The moves the rain was last seen after. */
  let seenMoves = untrack(() => moves);

  let canvas: HTMLCanvasElement;
  let rain = newRain();
  /** Starts drawing, if it is not drawing already. */
  let wake = () => {};
  /** The colours are read again before the next frame. */
  let stale = true;

  $effect(() => {
    const seen = raining;
    const moved = moves !== seenMoves;
    seenMoves = moves;
    untrack(() => {
      if (moved) rain = forgetRain(rain);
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
    let flash = '';
    let glow = '';
    const lightning = newLightning();

    /** One streak, drawn once and stretched to each streak's length:
     * transparent at the top, the streak colour at the bottom. */
    function paintSprite() {
      const style = getComputedStyle(canvas);
      veil = style.getPropertyValue('--rain-veil').trim() || 'transparent';
      flash = style.getPropertyValue('--lightning-flash').trim() || 'transparent';
      glow = style.getPropertyValue('--lightning-glow').trim() || 'transparent';
      const color = style.getPropertyValue('--rain-streak').trim() || 'transparent';
      sprite.width = Math.max(1, Math.round(STREAK_WIDTH * field.unit * ratio));
      sprite.height = Math.max(1, Math.round(MAX_LENGTH * field.unit * ratio));
      spriteContext!.globalCompositeOperation = 'source-over';
      spriteContext!.fillStyle = color;
      spriteContext!.fillRect(0, 0, sprite.width, sprite.height);
      // A mask, of which only the alpha counts: fixed colours, allowed by the
      // guard test of the views' colours (designValues.test.ts).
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

      const strike = stepLightning(lightning, rain.phase, now);
      if (strike !== null) drawStrike(now - strike.at, strike.bolt);
      frame = requestAnimationFrame(draw);
    }

    /** A strike `elapsed` ms after it began: the view brightened, and the
     * bolt over it. */
    function drawStrike(elapsed: number, bolt: Bolt) {
      context!.setTransform(1, 0, 0, 1, 0, 0);
      context!.globalAlpha = flashAlpha(elapsed);
      context!.fillStyle = flash;
      context!.fillRect(0, 0, canvas.width, canvas.height);

      const alpha = boltAlpha(elapsed);
      if (alpha <= 0) return;
      context!.setTransform(ratio, 0, 0, ratio, 0, 0);
      context!.globalAlpha = alpha;
      context!.lineJoin = 'round';
      context!.lineCap = 'round';
      const left = bolt.share * field.width;
      stroke(bolt.main, left, GLOW_WIDTH, glow);
      stroke(bolt.branch, left, BRANCH_GLOW_WIDTH, glow);
      stroke(bolt.main, left, CORE_WIDTH, CORE);
      stroke(bolt.branch, left, BRANCH_CORE_WIDTH, CORE);
    }

    /** The line through `points` (x, y pairs in draft pixels from `left`
     * and the top), `width` draft pixels wide. */
    function stroke(points: number[], left: number, width: number, color: string) {
      const unit = field.unit;
      context!.beginPath();
      context!.moveTo(left + points[0] * unit, points[1] * unit);
      for (let index = 2; index < points.length; index += 2) {
        context!.lineTo(left + points[index] * unit, points[index + 1] * unit);
      }
      context!.lineWidth = width * unit;
      context!.strokeStyle = color;
      context!.stroke();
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
