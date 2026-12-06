// Short tones made in the browser, e.g. for the start lights: no files and
// no network needed.

let context: AudioContext | null = null

/** Plays a beep of `hz` for `seconds`. Browsers allow it only after a click
 * on the page, as for speech. */
export function beep(hz: number, seconds: number): void {
  context ??= new AudioContext()
  const at = context.currentTime
  const oscillator = context.createOscillator()
  const gain = context.createGain()
  oscillator.type = 'sine'
  oscillator.frequency.value = hz
  // Fade in and out quickly so the beep does not click.
  gain.gain.setValueAtTime(0, at)
  gain.gain.linearRampToValueAtTime(0.4, at + 0.01)
  gain.gain.setValueAtTime(0.4, at + seconds - 0.03)
  gain.gain.linearRampToValueAtTime(0, at + seconds)
  oscillator.connect(gain).connect(context.destination)
  oscillator.start(at)
  oscillator.stop(at + seconds)
}

/** The tone of the start lights: a short low beep for each red light, a
 * longer high one for the start. */
export function lightsBeep(tone: 'red' | 'go'): void {
  if (tone === 'red') beep(660, 0.15)
  else beep(1320, 0.6)
}
