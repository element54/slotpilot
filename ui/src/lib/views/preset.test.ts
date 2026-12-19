import { describe, expect, it, vi } from 'vitest';
import { openPreset } from './preset';

describe('openPreset', () => {
  it('gives the settings only once the theme of the preset is shown', async () => {
    let shown: () => void = () => {};
    const showTheme = vi.fn(() => new Promise<void>((resolve) => (shown = resolve)));
    let settings: unknown = null;
    void openPreset(
      () => Promise.resolve({ settings: { design: 'tower', mode: 'dark', theme: 'club' } }),
      showTheme,
      () => true,
    ).then((opened) => (settings = opened));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(showTheme).toHaveBeenCalledWith('club');
    expect(settings).toBeNull();
    shown();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(settings).toMatchObject({ design: 'slotpilot-tower', mode: 'dark', theme: 'club' });
  });

  it("shows the installation's theme for an old preset, its colour scheme read from its theme", async () => {
    const showTheme = vi.fn(() => Promise.resolve());
    const settings = await openPreset(
      () => Promise.resolve({ settings: { design: 'tv', theme: 'dark' } }),
      showTheme,
      () => true,
    );
    expect(showTheme).toHaveBeenCalledWith(null);
    expect(settings).toMatchObject({ mode: 'dark', theme: null });
  });

  it('fails as loading the preset does, without asking for a theme', async () => {
    const showTheme = vi.fn(() => Promise.resolve());
    await expect(
      openPreset(
        () => Promise.reject(new Error('offline')),
        showTheme,
        () => true,
      ),
    ).rejects.toThrow('offline');
    expect(showTheme).not.toHaveBeenCalled();
  });

  it('keeps a view of a package pending until the page has the views of packages', async () => {
    const showTheme = vi.fn(() => Promise.resolve());
    const load = () =>
      Promise.resolve({ settings: { design: 'club/tv', options: { size: 'big' } } });
    expect(await openPreset(load, showTheme, () => false)).toMatchObject({
      design: 'club/tv',
      pending: true,
      options: { size: 'big' },
    });
    // Loaded without it: the first view, as for any view not known.
    expect(await openPreset(load, showTheme, () => true)).toMatchObject({
      design: 'slotpilot-tv',
      pending: false,
      options: { size: 'big' },
    });
  });
});
