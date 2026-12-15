<script lang="ts">
  // Confetti over the whole of its positioned parent: one burst from above
  // when it appears, which trickles on and is gone after 15 seconds. Clicks
  // go through it. Nothing falls for those who asked for less motion.
  import { onMount } from 'svelte';

  interface Props {
    /** CSS colours, also `var(…)`: they are read where the confetti is. */
    colors: string[];
  }

  let { colors }: Props = $props();

  /** How many pieces fall, how long the burst lasts and how long the
   * last pieces take to fade, in milliseconds. */
  const COUNT = 320;
  const BURST_MS = 9000;
  const FADE_MS = 1200;
  const END_MS = 15000;

  let canvas: HTMLCanvasElement;

  interface Piece {
    x: number;
    y: number;
    vx: number;
    vy: number;
    angle: number;
    spin: number;
    /** The phase and speed of the flutter: how far it is turned. */
    tilt: number;
    flutter: number;
    w: number;
    h: number;
    color: string;
    /** When it starts to fall. */
    start: number;
  }

  /** `color` as the browser resolves it on the canvas. */
  function resolve(color: string): string {
    canvas.style.color = color;
    const value = getComputedStyle(canvas).color;
    canvas.style.color = '';
    return value;
  }

  onMount(() => {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const context = canvas.getContext('2d');
    if (!context) return;

    const palette = colors.map(resolve);
    const ratio = window.devicePixelRatio || 1;
    let width = 0;
    let height = 0;
    function fit() {
      width = canvas.clientWidth;
      height = canvas.clientHeight;
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(canvas);

    /** Sizes follow the screen, as everything on it does. */
    const unit = Math.min(width / 1600, height / 900) || 1;
    const pieces: Piece[] = Array.from({ length: COUNT }, () => ({
      x: Math.random(),
      y: -0.05 - Math.random() * 0.2,
      vx: (Math.random() - 0.5) * 0.08,
      vy: 0.12 + Math.random() * 0.14,
      angle: Math.random() * Math.PI * 2,
      spin: (Math.random() - 0.5) * 8,
      tilt: Math.random() * Math.PI * 2,
      flutter: 6 + Math.random() * 8,
      w: (10 + Math.random() * 8) * unit,
      h: (5 + Math.random() * 5) * unit,
      color: palette[Math.floor(Math.random() * palette.length)],
      // Most at once, the rest trickling after.
      start: Math.random() ** 2 * BURST_MS,
    }));

    let frame = 0;
    let begun: number | null = null;
    let last = 0;
    function draw(now: number) {
      begun ??= now;
      const elapsed = now - begun;
      const dt = Math.min(0.05, (now - (last || now)) / 1000);
      last = now;
      context!.setTransform(ratio, 0, 0, ratio, 0, 0);
      context!.clearRect(0, 0, width, height);
      context!.globalAlpha = Math.max(0, Math.min(1, (END_MS - elapsed) / FADE_MS));
      for (const piece of pieces) {
        if (elapsed < piece.start) continue;
        piece.x += piece.vx * dt;
        piece.y += piece.vy * dt;
        piece.angle += piece.spin * dt;
        piece.tilt += piece.flutter * dt;
        if (piece.y > 1.1) continue;
        context!.save();
        context!.translate(piece.x * width, piece.y * height);
        context!.rotate(piece.angle);
        context!.scale(1, Math.cos(piece.tilt));
        context!.fillStyle = piece.color;
        context!.fillRect(-piece.w / 2, -piece.h / 2, piece.w, piece.h);
        context!.restore();
      }
      if (elapsed < END_MS) frame = requestAnimationFrame(draw);
      else context!.clearRect(0, 0, width, height);
    }
    frame = requestAnimationFrame(draw);

    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  });
</script>

<canvas bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 1;
    pointer-events: none;
  }
</style>
