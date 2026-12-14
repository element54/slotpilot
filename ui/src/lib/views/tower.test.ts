import { describe, expect, it } from 'vitest';
import { draftWidth, nameLines, towerColumns, type TowerColumn, type TowerContent } from './tower';

const race: TowerContent = { race: true, speed: false, fuel: false, markByName: false };

function layout(content: TowerContent, width: number): Partial<Record<TowerColumn, number>> {
  return Object.fromEntries(towerColumns(content, width).map((c) => [c.column, c.width]));
}

const W1280 = draftWidth(1280, 800);
const W1920 = draftWidth(1920, 1080);

describe('draftWidth', () => {
  it('is the window in pixels of the draft, never less than the draft', () => {
    expect(draftWidth(1280, 800)).toBe(1280);
    expect(draftWidth(1920, 1080)).toBeCloseTo(1422.2, 1);
    expect(draftWidth(1280, 720)).toBeCloseTo(1422.2, 1);
    expect(draftWidth(800, 1280)).toBe(1280);
  });
});

describe('nameLines', () => {
  it('gives the last name a line of its own while the rows are high enough', () => {
    expect(nameLines(2, 1280, 800)).toBe(2);
    expect(nameLines(8, 1280, 800)).toBe(2);
    expect(nameLines(8, 1920, 1080)).toBe(2);
    expect(nameLines(12, 1920, 1080)).toBe(2);
    expect(nameLines(16, 1920, 1080)).toBe(2);
    expect(nameLines(24, 1920, 1080)).toBe(1);
    expect(nameLines(0, 1280, 800)).toBe(2);
  });
});

describe('towerColumns', () => {
  it('always fills the row exactly and leaves the name room', () => {
    for (const width of [W1280, 1366, W1920, 1900])
      for (const inRace of [true, false])
        for (const speed of [true, false])
          for (const fuel of [true, false])
            for (const markByName of [true, false]) {
              if (fuel && markByName) continue;
              const columns = towerColumns({ race: inRace, speed, fuel, markByName }, width);
              const sum = columns.reduce((total, c) => total + c.width, 0);
              // Padding, the right-hand column and the gaps.
              expect(sum + 412 + (columns.length - 1) * 8).toBeCloseTo(width);
              const name = columns.find((c) => c.column === 'name')?.width ?? 0;
              expect(name).toBeGreaterThanOrEqual(markByName ? 270 : 160);
            }
  });

  it('keeps every column in a race without fuel', () => {
    expect(Object.keys(layout(race, W1280))).toEqual([
      'position',
      'lane',
      'name',
      'laps',
      'last',
      'best',
      'gap',
      'interval',
    ]);
    expect(layout({ ...race, speed: true }, W1280).interval).toBeDefined();
  });

  it('narrows the tank first', () => {
    const { name, fuel, gap, last } = layout({ ...race, fuel: true }, 1500);
    expect(name).toBe(200);
    expect(fuel).toBeLessThan(200);
    expect(gap).toBe(136);
    expect(last).toBe(120);
  });

  it('drops the interval with fuel on a narrow window only', () => {
    for (const speed of [true, false]) {
      const content = { ...race, fuel: true, speed };
      expect(layout(content, W1280).interval).toBeUndefined();
      expect(layout(content, W1280).gap).toBeGreaterThanOrEqual(120);
      expect(layout(content, W1920).interval).toBeDefined();
    }
  });

  it('gives a wide window to the name', () => {
    const wide = layout({ ...race, fuel: true }, 2000);
    expect(wide.fuel).toBe(200);
    expect(wide.name).toBeGreaterThan(400);
  });
});
