import { describe, expect, it } from 'vitest';
import { type LayoutFile, starterLayout } from '../blockLayouts/format';
import type { LayoutChange, LayoutDetail } from './layouts';
import { fakeApi, json } from './testApi';

describe('Api', () => {
  it('reads, makes and changes layouts and switches them', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const sponsor = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    const layout = starterLayout();
    await api.layouts();
    await api.layout('club tv/layout');
    await api.viewPackages();
    await api.createLayout({ name: 'Club TV' });
    await api.createLayout({ name: 'Copy', copy_of: 'club tv/layout' });
    await api.createLayout({ name: 'Given', layout });
    await api.updateLayout('club tv/layout', { name: 'Club', layout });
    await api.putLayoutFile('club/tv', 'images/sponsor logo.svg', sponsor);
    await api.deleteLayoutFile('club/tv', 'images/sponsor logo.svg');
    await api.setExtensionEnabled('club tv/layout', false);
    // A layout's id is two parts of the address, each encoded.
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'GET /api/layouts',
      'GET /api/layouts/club%20tv/layout',
      'GET /api/views',
      'POST /api/layouts',
      'POST /api/layouts',
      'POST /api/layouts',
      'PUT /api/layouts/club%20tv/layout',
      'PUT /api/layouts/club/tv/files/images/sponsor%20logo.svg',
      'DELETE /api/layouts/club/tv/files/images/sponsor%20logo.svg',
      'PUT /api/extensions/club%20tv/parts/layout/enabled',
    ]);
    const bodies = calls.map((call) =>
      typeof call.init.body === 'string' ? JSON.parse(call.init.body) : call.init.body,
    );
    expect(bodies[3]).toEqual({ name: 'Club TV' });
    expect(bodies[4]).toEqual({ name: 'Copy', copy_of: 'club tv/layout' });
    expect(bodies[5]).toEqual({ name: 'Given', layout });
    expect(bodies[6]).toEqual({ name: 'Club', layout });
    expect(bodies[7]).toBe(sponsor);
    expect(calls[7].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
    expect(bodies[9]).toEqual({ enabled: false });
  });

  it('gives layouts in the shape of the layout format', () => {
    // Checked by the compiler: what the service gives is a `LayoutFile`
    // of the UI, and a `LayoutFile` is what the service takes.
    const read = (detail: LayoutDetail): LayoutFile => detail.layout;
    const sent = (layout: LayoutFile): LayoutChange => ({ name: 'Club', layout });
    const detail: LayoutDetail = {
      id: 'club',
      name: 'Club',
      version: '1.0.0',
      enabled: true,
      own: true,
      layout: starterLayout() as LayoutDetail['layout'],
      files: {},
      other_files: [],
    };
    expect(sent(read(detail)).layout).toEqual(starterLayout());
  });
});
