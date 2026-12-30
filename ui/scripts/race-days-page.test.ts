import { chromium, type Browser, type Page } from 'playwright';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { bundle, openTestPage, testBrowser } from './component-page.ts';

const executablePath = testBrowser();

// In a browser: what is shown depends on effects, which Node does not run.
describe.skipIf(executablePath === null)('the page of series and race days', () => {
  let browser: Browser;
  let script: string;

  beforeAll(async () => {
    [browser, script] = await Promise.all([
      chromium.launch({ executablePath: executablePath! }),
      bundle('raceDays.svelte.ts'),
    ]);
  }, 120_000);
  afterAll(() => browser?.close());

  /** What the page has to show: the names on the certificates to print,
   * and the title of a series' or a race day's own page. */
  const printed = (page: Page, name: string) =>
    page.locator('section.certificates').getByText(name).first().waitFor();
  const viewed = (page: Page, title: string) =>
    page.locator('article.sheet').getByRole('heading', { name: title }).first().waitFor();
  /** On to another address without the page's own buttons. */
  const goTo = (page: Page, path: string) =>
    page.evaluate(
      `history.pushState(null, '', ${JSON.stringify(path)}); dispatchEvent(new PopStateEvent('popstate'))`,
    );

  const items = [
    { what: 'a series', path: '/race-days/series/3', title: 'Winter Cup', first: 'Carla' },
    { what: 'a race day', path: '/race-days/dates/5', title: 'Opening night', first: 'Anna' },
  ];

  it.each(items)(
    'opens the certificates of $what with a click, and goes back',
    async ({ path, title, first }) => {
      const { page, problems } = await openTestPage(browser, script, `${path}/view`);
      await page.getByRole('link', { name: 'Certificates' }).click();
      await printed(page, first);
      expect(new URL(page.url()).pathname).toBe(`${path}/certificates`);
      await page.getByRole('button', { name: 'Back' }).click();
      await viewed(page, title);
      expect(await page.locator('section.certificates').count()).toBe(0);

      // The same by the browser's own buttons.
      await page.goBack();
      await printed(page, first);
      await page.goBack();
      await viewed(page, title);
      await page.goForward();
      await printed(page, first);
      expect(problems).toEqual([]);
      await page.close();
    },
    30_000,
  );

  it('shows another series or race day in place of the one before', async () => {
    const { page, problems } = await openTestPage(browser, script, '/race-days/series/3/view');
    await viewed(page, 'Winter Cup');
    await goTo(page, '/race-days/series/3/certificates');
    await printed(page, 'Carla');
    await goTo(page, '/race-days/series/4/certificates');
    await printed(page, 'Dieter');
    expect(await page.getByText('Carla').count()).toBe(0);
    await goTo(page, '/race-days/dates/5/certificates');
    await printed(page, 'Anna');
    await goTo(page, '/race-days/dates/6/view');
    await viewed(page, 'Second night');
    await goTo(page, '/race-days/series/4/view');
    await viewed(page, 'Summer Cup');
    await page.goBack();
    await viewed(page, 'Second night');
    await page.goBack();
    await printed(page, 'Anna');
    await goTo(page, '/race-days/dates');
    await page.getByRole('tab', { name: 'Dates' }).waitFor();
    await page.goBack();
    await printed(page, 'Anna');
    expect(problems).toEqual([]);
    await page.close();
  }, 30_000);
});
