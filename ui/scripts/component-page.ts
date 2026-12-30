// Components in a real browser, for the few tests that need what Vitest's
// Node has not: effects, clicks and the browser's history. A test page (a
// module that mounts a component, `src/testPages/`) is bundled in memory
// and opened by Playwright in the browser of the scripts that take
// pictures (`findBrowser`); nothing listens on a port.

import { build, type Rollup } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { join } from 'node:path';
import type { Browser, Page } from 'playwright';
import { findBrowser, uiDir } from './service.ts';

/** Where the test pages are, as far as the browser knows. */
const origin = 'http://slotpilot.test';

/** The browser for tests, or `null` where none is installed: they are
 * skipped then. */
export function testBrowser(): string | null {
  try {
    return findBrowser();
  } catch {
    return null;
  }
}

/** The test page `src/testPages/<name>` with what it needs, as one script. */
export async function bundle(name: string): Promise<string> {
  const made = await build({
    configFile: false,
    root: uiDir,
    logLevel: 'error',
    plugins: [svelte()],
    publicDir: false,
    build: {
      write: false,
      minify: false,
      cssCodeSplit: false,
      rolldownOptions: {
        input: join(uiDir, 'src/testPages', name),
        output: { format: 'iife' },
      },
    },
  });
  const { output } = (Array.isArray(made) ? made[0] : made) as Rollup.RollupOutput;
  const script = output.find((file) => file.type === 'chunk');
  if (script === undefined) throw new Error(`${name} gave no script.`);
  return script.code;
}

/** Opens a bundled test page at `path`; `problems` fills with every error
 * the page throws or logs. */
export async function openTestPage(browser: Browser, script: string, path: string) {
  const page: Page = await browser.newPage();
  const problems: string[] = [];
  page.on('pageerror', (error) => problems.push(error.message));
  await page.route(`${origin}/**`, (route) => {
    const { pathname } = new URL(route.request().url());
    if (pathname === '/test-page.js') {
      return route.fulfill({ contentType: 'text/javascript', body: script });
    }
    if (route.request().resourceType() === 'document') {
      return route.fulfill({
        contentType: 'text/html',
        body: '<!doctype html><meta charset="utf-8"><div id="app"></div><script src="/test-page.js"></script>',
      });
    }
    return route.fulfill({ status: 404, body: '' });
  });
  await page.goto(`${origin}${path}`);
  return { page, problems };
}

/** On to another address without the page's own buttons, as a jump in the
 * browser's history. */
export const goTo = (page: Page, path: string) =>
  page.evaluate(
    `history.pushState(null, '', ${JSON.stringify(path)}); dispatchEvent(new PopStateEvent('popstate'))`,
  );
