import { describe, expect, it } from 'vitest';
import type { CertificateLayout } from './certificateDesigns';
import { ApiError } from './errors';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
  it('reads the certificate designs and chooses one of them', async () => {
    const { api, calls } = fakeApi(() => json(200, []));
    await api.certificateDesigns();
    await api.certificateDesign('club frame');
    await api.setCertificateSettings({ design: 'club-frame' });
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/certificate-designs',
      'GET /api/certificate-designs/club%20frame',
      'PUT /api/settings/certificates',
    ]);
    expect(JSON.parse(String(calls[2].init.body))).toEqual({ design: 'club-frame' });
  });

  it('makes and changes certificate designs', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const frame = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    const font = new Blob(['wOF2']);
    const design: CertificateLayout = {
      page: 'landscape',
      paper: '#ffffff',
      background: { file: 'images/frame.svg' },
      fonts: [],
      fields: [],
    };
    await api.createCertificateDesign('Club frame');
    await api.createCertificateDesign('Gala', 'club frame');
    await api.updateCertificateDesign('club frame', { name: 'Club', design });
    await api.putCertificateFile('club', 'images/frame.svg', frame);
    await api.putCertificateFile('club', 'fonts/club serif-0.woff2', font);
    await api.deleteCertificateFile('club', 'images/frame.svg');
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'POST /api/certificate-designs',
      'POST /api/certificate-designs',
      'PUT /api/certificate-designs/club%20frame',
      'PUT /api/certificate-designs/club/files/images/frame.svg',
      'PUT /api/certificate-designs/club/files/fonts/club%20serif-0.woff2',
      'DELETE /api/certificate-designs/club/files/images/frame.svg',
    ]);
    expect(JSON.parse(String(calls[0].init.body))).toEqual({ name: 'Club frame' });
    expect(JSON.parse(String(calls[1].init.body))).toEqual({
      name: 'Gala',
      copy_of: 'club frame',
    });
    expect(JSON.parse(String(calls[2].init.body))).toEqual({ name: 'Club', design });
    expect(calls[3].init.body).toBe(frame);
    expect(calls[3].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
    expect(calls[4].init.headers).toEqual({ 'Content-Type': 'application/octet-stream' });
    const refused = fakeApi(() =>
      refusal(400, 'certificate_design_invalid', {
        reason: 'missing_file',
        field: 'design.background.file',
        file: 'images/frame.svg',
      }),
    );
    const error = (await refused.api
      .deleteCertificateFile('club', 'images/frame.svg')
      .catch((e: unknown) => e)) as ApiError;
    expect(error.code).toBe('certificate_design_invalid');
    expect(error.details).toEqual({
      reason: 'missing_file',
      field: 'design.background.file',
      file: 'images/frame.svg',
    });
  });
});
