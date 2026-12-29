import { describe, expect, it } from 'vitest';
import {
  draftWidth,
  fuelHeading,
  nameLines,
  rowSizes,
  towerColumns,
  type TowerColumn,
  type TowerContent,
} from './tower';

const race: TowerContent = {
  race: true,
  speed: false,
  fuel: false,
  markByName: false,
  metreDigits: 0,
};

function layout(
  content: TowerContent,
  width: number,
  scale = 1,
): Partial<Record<TowerColumn, number>> {
  return Object.fromEntries(towerColumns(content, width, scale).map((c) => [c.column, c.width]));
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
              const columns = towerColumns(
                { race: inRace, speed, fuel, markByName, metreDigits: 0 },
                width,
              );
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

describe('towerColumns with a metre lap', () => {
  it('widens the laps for laps and marks such as "1234,047"', () => {
    const plain = layout(race, W1920);
    const metre = layout({ ...race, metreDigits: 3 }, W1920);
    // Eight characters of 12 pixels in the draft's mono font.
    expect(metre.laps).toBeGreaterThanOrEqual(96);
    expect(metre.laps).toBeGreaterThan(plain.laps ?? 0);
    expect(metre.interval).toBeDefined();
    const four = layout({ ...race, metreDigits: 4 }, W1920);
    expect(four.laps).toBeGreaterThanOrEqual(108);
  });
});

describe('towerColumns at a scale', () => {
  it('fills the row with every column and its gaps scaled', () => {
    for (const scale of [1, 1.1, 1.25]) {
      const columns = towerColumns({ ...race, speed: true }, 2000, scale);
      const sum = columns.reduce((total, c) => total + c.width, 0);
      expect(sum + 412 + (columns.length - 1) * 8 * scale).toBeCloseTo(2000);
      expect(columns.find((c) => c.column === 'last')?.width).toBeGreaterThanOrEqual(96 * scale);
    }
  });
});

describe('rowSizes', () => {
  const plain = { ...race, speed: true };
  const fuel = { ...plain, fuel: true };

  it('keeps the rows of eight lanes and more as they are', () => {
    for (const rows of [8, 10, 16])
      expect(rowSizes(plain, rows, 1920, 1080)).toEqual({ grow: 1, scale: 1, name: 1 });
  });

  it('lets few rows grow to fill the board, up to a limit', () => {
    const three = rowSizes(plain, 3, 1920, 1080);
    expect(three.grow).toBe(1.75);
    const six = rowSizes(plain, 6, 1920, 1080);
    expect(six.grow).toBeGreaterThan(1);
    expect(six.grow).toBeLessThan(1.75);
    // They fit: six rows and their gaps in what the board leaves of 800.
    expect(6 * 84 * six.grow + 5 * 12).toBeLessThanOrEqual(800 - 170 + 1e-9);
  });

  it('makes the text larger only as far as the columns have room', () => {
    for (const content of [plain, fuel, { ...plain, metreDigits: 3 }]) {
      const { grow, scale, name } = rowSizes(content, 3, 1920, 1080);
      expect(scale).toBeGreaterThanOrEqual(1);
      expect(scale).toBeLessThanOrEqual(grow);
      expect(name).toBeGreaterThanOrEqual(scale);
      // Every column of the unscaled board stays, the name keeps its room.
      const wide = draftWidth(1920, 1080);
      const scaled = towerColumns(content, wide, scale);
      const unscaled = towerColumns(content, wide);
      expect(scaled.map((c) => c.column)).toEqual(unscaled.map((c) => c.column));
      const nameOf = (columns: typeof scaled) =>
        columns.find((c) => c.column === 'name')?.width ?? 0;
      expect(nameOf(scaled)).toBeGreaterThanOrEqual(Math.min(200 * scale, nameOf(unscaled)) - 1e-9);
    }
    expect(rowSizes(plain, 3, 1920, 1080).scale).toBeGreaterThan(1.1);
    // A wider screen has room for more.
    expect(rowSizes(plain, 3, 2560, 1080).scale).toBeGreaterThan(1.5);
  });

  it('writes the names large enough for the last name on a screen standing up', () => {
    // As DriverName shows it: from 11.5 pixels on, 0.62 of the first name.
    const { name } = rowSizes(plain, 3, 1080, 1920);
    const unit = Math.min(1080 / 1280, 1920 / 800);
    expect(20 * name * unit * 0.62).toBeGreaterThanOrEqual(11.5);
  });
});

describe('fuelHeading', () => {
  it('names what the column shows', () => {
    expect(fuelHeading(true, false)).toBe('column.fuel');
    expect(fuelHeading(false, true)).toBe('tires.label');
    expect(fuelHeading(true, true)).toBe('column.fuel_tires');
  });
});
