import { describe, expect, it } from 'vitest';
import { MetreLapPrompt } from './metreLapDialog.svelte';

/** A display's storage, as it stays over a reload. */
function storage() {
  const kept = new Map<string, string>();
  return {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => void kept.set(key, value),
    removeItem: (key: string) => void kept.delete(key),
  };
}

describe('MetreLapPrompt', () => {
  it('opens by itself once metre laps are asked for, and closes once they are in', () => {
    const prompt = new MetreLapPrompt(storage());
    prompt.follow(null, false);
    expect(prompt.open).toBe(false);
    prompt.follow('1', false);
    expect(prompt.open).toBe(true);
    prompt.follow(null, false);
    expect(prompt.open).toBe(false);
  });

  it('waits for another dialog to close', () => {
    const prompt = new MetreLapPrompt(storage());
    prompt.follow('1', true);
    expect(prompt.open).toBe(false);
    prompt.follow('1', false);
    expect(prompt.open).toBe(true);
    // Its own does not close it.
    prompt.follow('1', true);
    expect(prompt.open).toBe(true);
  });

  it('stays closed after "Later" for this heat, also after a reload, until opened again', () => {
    const kept = storage();
    const prompt = new MetreLapPrompt(kept);
    prompt.follow('1', false);
    prompt.later();
    prompt.follow('1', false);
    expect(prompt.open).toBe(false);
    const reloaded = new MetreLapPrompt(kept);
    reloaded.follow('1', false);
    expect(reloaded.open).toBe(false);
    reloaded.reopen();
    expect(reloaded.open).toBe(true);
  });

  it('opens again in the next heat, and in the same one driven again', () => {
    const prompt = new MetreLapPrompt(storage());
    prompt.follow('1', false);
    prompt.later();
    prompt.follow('2', false);
    expect(prompt.open).toBe(true);
    prompt.later();
    prompt.follow(null, false);
    prompt.settled();
    prompt.follow('2', false);
    expect(prompt.open).toBe(true);
  });
});
