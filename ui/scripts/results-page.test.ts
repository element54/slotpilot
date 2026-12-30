import { chromium, type Browser, type Page } from 'playwright';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { bundle, goTo, openTestPage, testBrowser } from './component-page.ts';

const executablePath = testBrowser();

// In a browser: what is shown depends on effects, which Node does not run.
describe.skipIf(executablePath === null)('the page of the saved results', () => {
  let browser: Browser;
  let script: string;

  beforeAll(async () => {
    [browser, script] = await Promise.all([
      chromium.launch({ executablePath: executablePath! }),
      bundle('results.svelte.ts'),
    ]);
  }, 120_000);
  afterAll(() => browser?.close());

  const printed = (page: Page, name: string) =>
    page.locator('section.certificates').getByText(name).first().waitFor();
  const viewed = (page: Page, title: string) =>
    page.locator('article.sheet').getByRole('heading', { name: title }).first().waitFor();

  it('opens the certificates of a result with a click, and goes back', async () => {
    const { page, problems } = await openTestPage(browser, script, '/results/1/view');
    await page.getByRole('link', { name: 'Certificates' }).click();
    await printed(page, 'Anna');
    await page.getByRole('button', { name: 'Back' }).click();
    await viewed(page, 'First race');
    expect(problems).toEqual([]);
    await page.close();
  }, 30_000);

  it('shows the certificates of another result than the one before', async () => {
    const { page, problems } = await openTestPage(browser, script, '/results/1/view');
    await viewed(page, 'First race');
    await goTo(page, '/results/2/certificates');
    await printed(page, 'Bernd');
    expect(await page.getByText('Anna').count()).toBe(0);
    await page.goBack();
    await viewed(page, 'First race');
    await page.goForward();
    await printed(page, 'Bernd');
    await goTo(page, '/results/1/certificates');
    await printed(page, 'Anna');
    await goTo(page, '/results/2/view');
    await viewed(page, 'Second race');
    await goTo(page, '/results');
    await page.getByRole('heading', { name: 'Results' }).waitFor();
    await page.goBack();
    await viewed(page, 'Second race');
    expect(problems).toEqual([]);
    await page.close();
  }, 30_000);

  it('does not let a late answer take the place of the result shown', async () => {
    const { page, problems } = await openTestPage(browser, script, '/results/1/view');
    await viewed(page, 'First race');
    // The second is asked for, and left before its answer comes.
    await page.evaluate(`(async () => {
      for (const path of ['/results/2/view', '/results/1/certificates']) {
        history.pushState(null, '', path);
        dispatchEvent(new PopStateEvent('popstate'));
        await new Promise((done) => setTimeout(done, 5));
      }
    })()`);
    await page.waitForFunction(`window.answered.includes('/api/results/2')`);
    await printed(page, 'Anna');
    expect(problems).toEqual([]);
    await page.close();
  }, 30_000);
});
