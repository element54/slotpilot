import { describe, expect, it } from 'vitest';
import { fakeApi, json } from './testApi';

describe('Api', () => {
  it('asks for statistics with the period and track as the query', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    await api.statistics({});
    await api.statistics({ from: '2026-01-01T00:00:00Z', track: 'home club' });
    await api.driverStatistics(7, { to: '2026-02-01T00:00:00Z' });
    await api.carStatistics(3, { period: 'last_month' });
    await api.teamStatistics(4, { track: 'home' });
    await api.activity({ period: 'this_month', series: 2 });
    await api.duel(7, 8, { track: 'home' });
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/statistics',
      'GET /api/statistics?from=2026-01-01T00%3A00%3A00Z&track=home+club',
      'GET /api/statistics/drivers/7?to=2026-02-01T00%3A00%3A00Z',
      'GET /api/statistics/cars/3?period=last_month',
      'GET /api/statistics/teams/4?track=home',
      'GET /api/statistics/activity?period=this_month&series=2',
      'GET /api/statistics/duel?first=7&second=8&track=home',
    ]);
  });
});
