import { describe, expect, it } from 'vitest';
import { fail, ok } from './notice';
import { saveResult } from './settingsForm';

describe('saveResult', () => {
  it('says saved when the page answers nothing', () => {
    expect(saveResult(undefined, 'Gespeichert.')).toEqual({
      notice: ok('Gespeichert.'),
      saved: true,
    });
  });

  it('shows nothing and saves nothing for a question declined', () => {
    expect(saveResult(null, 'Gespeichert.')).toEqual({ notice: null, saved: false });
  });

  it('shows the page’s own notice, saved only if it is a success', () => {
    expect(saveResult(fail('Ein Wort fehlt.'), 'Gespeichert.')).toEqual({
      notice: fail('Ein Wort fehlt.'),
      saved: false,
    });
    expect(saveResult(ok('Neu gestartet.'), 'Gespeichert.')).toEqual({
      notice: ok('Neu gestartet.'),
      saved: true,
    });
  });
});
