import { chromium, type Browser } from 'playwright';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { bundle, goTo, openTestPage, testBrowser } from './component-page.ts';

const executablePath = testBrowser();

// In a browser: what is shown depends on effects, which Node does not run.
describe.skipIf(executablePath === null)('the statistics page', () => {
  let browser: Browser;
  let script: string;

  beforeAll(async () => {
    [browser, script] = await Promise.all([
      chromium.launch({ executablePath: executablePath! }),
      bundle('statistics.svelte.ts'),
    ]);
  }, 120_000);
  afterAll(() => browser?.close());

  it('throws nothing when a page is left while it loads', async () => {
    const { page, problems } = await openTestPage(browser, script, '/statistics');
    await goTo(page, '/statistics/7/car');
    await page.getByText('Loading').first().waitFor();
    await page.goBack();
    await page.waitForFunction(`window.answered.includes('/api/statistics/cars/7')`);
    expect(problems).toEqual([]);

    await page.goForward();
    await page.getByRole('heading', { name: 'Red Comet' }).waitFor();
    expect(problems).toEqual([]);
    await page.close();
  }, 30_000);
});
