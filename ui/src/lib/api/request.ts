import { ApiError, problemCode, type ProblemDetails } from './errors';

type Fetch = (url: string, init: RequestInit) => Promise<Response>;

/** What every area of the API client builds on: the fetch, and how a
 * request is sent and its answer or refusal read. */
export class ApiBase {
  protected fetch: Fetch;

  constructor(fetchFn: Fetch = (url, init) => fetch(url, init)) {
    this.fetch = fetchFn;
  }

  protected request<T>(method: string, url: string, body?: unknown): Promise<T> {
    return this.send(
      method,
      url,
      body === undefined
        ? {}
        : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) },
    );
  }

  protected async send<T>(method: string, url: string, extra: RequestInit): Promise<T> {
    // The session cookie goes along on its own: same origin.
    const init: RequestInit = { method, ...extra, credentials: 'same-origin' };
    let response: Response;
    try {
      response = await this.fetch(url, init);
    } catch {
      throw new ApiError('network');
    }
    if (response.ok) {
      // Some answers have no body: every 204, and a 202 without more to say
      // than that the service goes on with it.
      const text = await response.text();
      return (text === '' ? undefined : JSON.parse(text)) as T;
    }
    const refusal = (await response.json().catch(() => null)) as {
      retry_after_s?: unknown;
      reason?: unknown;
      file?: unknown;
      field?: unknown;
      detail?: unknown;
    } | null;
    const retry = refusal?.retry_after_s;
    const details: ProblemDetails = {};
    for (const key of ['reason', 'file', 'field'] as const) {
      const value = refusal?.[key];
      if (typeof value === 'string') details[key] = value;
    }
    const detail = refusal?.detail;
    throw new ApiError(
      problemCode(refusal),
      typeof retry === 'number' ? retry : undefined,
      details,
      typeof detail === 'string' ? detail : undefined,
    );
  }
}
