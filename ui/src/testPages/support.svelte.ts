// What the test pages share: a service in memory and the browser's address
// as the app keeps it.
import { Api } from '../lib/api';
import { pageUrl, placeFromPath, type Editor, type Page, type Tab } from '../lib/menu';

/** A service that answers with `answers`, by path, after `delay` ms: long
 * enough to see what stands there meanwhile. What it has answered is in
 * `window.answered`, for a test to wait for. */
export function serviceOf(answers: Record<string, unknown>, delay = 30): Api {
  const answered: string[] = [];
  Object.assign(window, { answered });
  return new Api(async (url) => {
    await new Promise((done) => setTimeout(done, delay));
    const answer = answers[String(url)];
    if (answer === undefined) console.warn(`not answered: ${String(url)}`);
    // Once the page has taken it.
    setTimeout(() => answered.push(String(url)), 30);
    return answer === undefined ? new Response('{}', { status: 404 }) : Response.json(answer);
  });
}

/** What the address names, followed as `App.svelte` does. */
export class Address {
  place = $state.raw(placeFromPath(location.pathname));

  constructor() {
    window.addEventListener('popstate', () => this.#follow());
  }

  #follow() {
    this.place = placeFromPath(location.pathname);
  }

  go(page: Page, editor: Editor | null, tab?: Tab) {
    history.pushState(null, '', pageUrl(page, editor, tab));
    this.#follow();
  }
}
