import { describe, expect, it } from 'vitest';
import ChevronsRight from '@lucide/svelte/icons/chevrons-right';
import Pause from '@lucide/svelte/icons/pause';
import Play from '@lucide/svelte/icons/play';
import X from '@lucide/svelte/icons/x';
import { commandIcon, designIcons, pageIcons } from './icons';
import { pages } from './menu';
import { designs } from './views/route';

describe('icons', () => {
  it('gives the start of the next run its own icon', () => {
    expect(commandIcon('start', 'setup')).toBe(Play);
    expect(commandIcon('start', 'between_runs')).toBe(ChevronsRight);
  });

  it('shows calling the start off while the lights count down', () => {
    expect(commandIcon('pause', 'running')).toBe(Pause);
    expect(commandIcon('pause', 'setup', true)).toBe(X);
  });

  it('tells every page in the menu apart', () => {
    const icons = pages.map((page) => pageIcons[page]);
    expect(new Set(icons).size).toBe(icons.length);
  });

  it('tells every race view apart', () => {
    const icons = designs.map((design) => designIcons[design]);
    expect(new Set(icons).size).toBe(icons.length);
  });
});
