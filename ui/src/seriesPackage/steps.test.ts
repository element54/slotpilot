import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { Api } from '../lib/api';
import { translate, type Translate } from '../lib/i18n';
import { withMatch } from '../lib/seriesPackage';
import { PackageImport } from '../lib/seriesPackageImport.svelte';
import {
  driverHere,
  packageContent,
  packageItem,
  packagePreview,
  unknown,
} from '../lib/testSeriesPackage';
import MatchStep from './MatchStep.svelte';
import PreviewStep from './PreviewStep.svelte';

const t: Translate = (key, params) => translate('en', key, params);

function workWith(content = packageContent()) {
  const work = new PackageImport({} as Api);
  work.upload = { id: 'u1', expires_at: '', content };
  work.here = {
    drivers: [driverHere(1, { photo: '/api/drivers/1/photo' }), driverHere(2)],
    cars: [],
    teams: [],
  };
  return work;
}
const shown = (step: typeof MatchStep | typeof PreviewStep, work: PackageImport) =>
  render(step, { props: { t, language: 'en', work } }).body;

describe('the matching', () => {
  const content = packageContent({
    drivers: [unknown('a', 1, [1]), unknown('b', null), unknown('c', 'open', [1, 2])],
  });

  it('shows who is open, and folds who was recognised or is new', () => {
    const body = shown(MatchStep, workWith(content));
    expect(body.indexOf('Name c')).toBeLessThan(body.indexOf('Name a'));
    expect(body).toContain('1 driver recognised');
    expect(body).toContain('1 new driver');
    expect(body).not.toMatch(/<details[^>]*open/);
    expect(body).not.toContain(t('roster.cars'));
  });

  it('does not hide a new one somebody here comes close to', () => {
    const near = { ...unknown('b', null), name: 'Here 22' };
    const body = shown(MatchStep, workWith(packageContent({ drivers: [near] })));
    expect(body).toContain(t('series_package.match.alike', { names: 'Here 2 (H2)' }));
    expect(body).not.toContain('<details');
  });

  it('names who an open one may be, as after a match taken back', () => {
    const candidates = [{ id: 2, known: false, name: 'Here 2', traits: {} }];
    const item = { ...unknown('b', null), open: true, candidates };
    const body = shown(MatchStep, workWith(packageContent({ drivers: [item] })));
    expect(body).toContain(t('series_package.match.alike', { names: 'Here 2 (H2)' }));
  });

  it('says in both rows that two are the same one, and opens the fold', () => {
    const work = workWith(content);
    work.choices = withMatch(work.choices, 'drivers', 'c', 1);
    const body = shown(MatchStep, work);
    expect(body).toContain('Already taken by: Name a');
    expect(body).toContain('Already taken by: Name c');
    expect(body).toMatch(/<details[^>]*open/);
  });
});

describe('the preview', () => {
  const times = {
    here_changed_at: '2026-12-12T18:00:00Z',
    there_changed_at: '2027-01-08T19:30:00Z',
    preselected: 'there',
    side: 'there',
  } as const;
  const conflict = packageItem('x', 'conflict', {
    differences: [
      { field: 'short_name', here: 'KIM', there: 'KIX' },
      { field: 'photo', here: 'own.jpg', there: 'photos/x.jpg' },
    ],
    conflict: times,
  });

  it('labels the newer side of a conflict, only if both times are known', () => {
    const work = workWith();
    work.preview = packagePreview({ drivers: [conflict] });
    const newer = `>${t('series_package.newer')}<`;
    const body = shown(PreviewStep, work);
    expect(body).toContain('1 conflict');
    expect(body.split(newer)).toHaveLength(2);
    work.preview = packagePreview({
      drivers: [{ ...conflict, conflict: { ...times, here_changed_at: null } }],
    });
    const unsure = shown(PreviewStep, work);
    expect(unsure).toContain(t('series_package.changed_unknown'));
    expect(unsure).not.toContain(newer);
  });

  it('shows the pictures of both sides', () => {
    const work = workWith();
    work.preview = packagePreview({ drivers: [conflict] });
    const body = shown(PreviewStep, work);
    expect(body).toContain('src="/api/drivers/1/photo"');
    expect(body).toContain('src="/api/series-packages/u1/photos/x.jpg"');
  });

  it('leaves what was deleted here unticked, unless something needs it', () => {
    const work = workWith();
    work.preview = packagePreview({
      drivers: [
        packageItem('a', 'deleted', { taken: false }),
        packageItem('b', 'deleted', { taken: true, required: true }),
      ],
    });
    const boxes = shown(PreviewStep, work).match(/<input[^>]*type="checkbox"[^>]*>/g) ?? [];
    expect(boxes.map((box) => /checked/.test(box))).toEqual([false, true]);
    expect(boxes.map((box) => /disabled/.test(box))).toEqual([false, true]);
  });

  it('lets a deleted result ticked to come back be unticked', () => {
    const work = workWith();
    work.takeDeleted('r', true);
    work.preview = packagePreview({ results: [packageItem('r', 'deleted', { taken: true })] });
    const [box] = shown(PreviewStep, work).match(/<input[^>]*type="checkbox"[^>]*>/g) ?? [];
    expect(box).toMatch(/checked/);
    expect(box).not.toMatch(/disabled/);
    work.takeDeleted('r', false);
    expect(work.choices.takeDeleted).toEqual([]);
  });

  it('says that a race deleted at another track still counts here', () => {
    const work = workWith();
    work.preview = packagePreview({
      days: [packageItem('d', 'kept', { reason: 'deleted_there' })],
      notes: [{ what: 'still_count', count: 1 }],
    });
    const body = shown(PreviewStep, work);
    expect(body).toContain('1 result deleted at another track still counts here.');
    expect(body).toContain(t('series_package.kept.deleted_there'));
  });

  it('says when there is nothing to do', () => {
    const work = workWith();
    work.preview = packagePreview();
    expect(shown(PreviewStep, work)).toContain(t('series_package.nothing'));
  });
});
