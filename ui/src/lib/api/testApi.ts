// What the tests of the API client share: a fake fetch and the answers
// of the service.

import { Api } from './client';
import { ERRORS_URL } from './errors';

interface Call {
  url: string;
  init: RequestInit;
}

/** An Api whose requests are recorded and answered with `response`. */
export function fakeApi(response: (url: string) => Response | Promise<Response>) {
  const calls: Call[] = [];
  const api = new Api(async (url, init) => {
    calls.push({ url: String(url), init: init ?? {} });
    return response(String(url));
  });
  return { api, calls };
}

export const json = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });

/** A refusal as the service sends it: a problem whose `type` names `code`. */
export const refusal = (status: number, code: string, more: Record<string, unknown> = {}) =>
  new Response(
    JSON.stringify({
      type: `${ERRORS_URL}#${code}`,
      title: 'Refused',
      status,
      detail: 'What the code means.',
      ...more,
    }),
    { status, headers: { 'Content-Type': 'application/problem+json' } },
  );
