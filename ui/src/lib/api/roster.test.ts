import { describe, expect, it } from 'vitest';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
  it('reads the codes of the sign-up while it is open, and nothing while closed', async () => {
    const open = fakeApi(() => json(200, { key: 'k3y', wifi_name: 'Club' }));
    expect(await open.api.signupCodes()).toEqual({ key: 'k3y', wifi_name: 'Club' });
    expect(open.calls[0].url).toBe('/api/signup/codes');
    const closed = fakeApi(() => refusal(410, 'signup_closed'));
    expect(await closed.api.signupCodes()).toBeNull();
    const failed = fakeApi(() => refusal(500, 'internal'));
    await expect(failed.api.signupCodes()).rejects.toMatchObject({ code: 'internal' });
  });

  it('manages drivers and cars', async () => {
    const { api, calls } = fakeApi(() => json(200, []));
    await api.drivers();
    await api.createDriver({
      first_name: 'Anna',
      last_name: null,
      short_name: 'ANN',
      spoken_name: null,
      birth_date: null,
    });
    await api.updateDriver(2, {
      first_name: 'Anna',
      last_name: 'Berg',
      short_name: 'ANN',
      spoken_name: 'Anna',
      birth_date: '1987-05-03',
    });
    await api.cars();
    const car = {
      name: 'BMW',
      maker: null,
      model: null,
      scale: 32,
      class: null,
    };
    await api.createCar(car);
    await api.updateCar(5, car);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/drivers',
      'POST /api/drivers',
      'PUT /api/drivers/2',
      'GET /api/cars',
      'POST /api/cars',
      'PUT /api/cars/5',
    ]);
    expect(calls[4].init.body).toBe(JSON.stringify(car));
  });

  it('deletes drivers, cars and photos', async () => {
    const { api, calls } = fakeApi(() => new Response(null, { status: 204 }));
    await api.deleteDriver(2);
    await api.deleteCar(5);
    await api.deletePhoto(2);
    await api.deleteCarPhoto(5);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'DELETE /api/drivers/2',
      'DELETE /api/cars/5',
      'DELETE /api/drivers/2/photo',
      'DELETE /api/cars/5/photo',
    ]);
  });

  it('uploads photos as they are, with their type', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const photo = new Blob(['png'], { type: 'image/png' });
    await api.uploadPhoto(2, photo);
    expect(calls[0].url).toBe('/api/drivers/2/photo');
    expect(calls[0].init.method).toBe('PUT');
    expect(calls[0].init.body).toBe(photo);
    expect(calls[0].init.headers).toEqual({ 'Content-Type': 'image/png' });
    const drawing = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    await api.uploadCarPhoto(5, drawing);
    expect(calls[1].url).toBe('/api/cars/5/photo');
    expect(calls[1].init.method).toBe('PUT');
    expect(calls[1].init.body).toBe(drawing);
    expect(calls[1].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
  });

  it('uploads and removes winner melodies of drivers and teams as they are', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const melody = new Blob(['ID3'], { type: 'audio/mpeg' });
    await api.uploadMelody(2, melody);
    await api.uploadTeamMelody(4, melody);
    await api.deleteMelody(2);
    await api.deleteTeamMelody(4);
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'PUT /api/drivers/2/melody',
      'PUT /api/teams/4/melody',
      'DELETE /api/drivers/2/melody',
      'DELETE /api/teams/4/melody',
    ]);
    expect(calls[0].init.body).toBe(melody);
    expect(calls[0].init.headers).toEqual({ 'Content-Type': 'audio/mpeg' });
  });
});
