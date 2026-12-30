// What the scripts that take pictures of the UI share (`screenshots.ts`,
// `viewshots.ts`): the browser to take them in, a service of their own on
// a free port with a fresh data folder in the system's temporary folder,
// and the calls of the HTTP API that log in and seed it. Run under plain
// `node`, which strips the types, so nothing here imports from `src/`.

import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type APIRequestContext } from 'playwright';

/** The UI's folder, `ui/`. */
export const uiDir = resolve(dirname(fileURLToPath(import.meta.url)), '..');
/** The repository's folder. */
export const repoDir = resolve(uiDir, '..');

// ---------------------------------------------------------------------------
// Helpers

export function fail(message: string): never {
  throw new Error(message);
}

export const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));

// ---------------------------------------------------------------------------
// Browser

/** Names of a Chromium or Chrome program looked for on the `PATH`. */
const browserNames = [
  'chromium',
  'chromium-browser',
  'google-chrome',
  'google-chrome-stable',
  'chrome',
];

/** Places of Chrome and Chromium outside the `PATH` (macOS, Windows). */
const browserPaths = [
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Chromium.app/Contents/MacOS/Chromium',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
];

/** The browser to use: `SLOTPILOT_SCREENSHOT_BROWSER`, else Playwright's
 * own Chromium if installed, else one found on this machine. Downloads
 * nothing. */
export function findBrowser(): string {
  const chosen = process.env.SLOTPILOT_SCREENSHOT_BROWSER;
  if (chosen) {
    if (!existsSync(chosen))
      fail(`SLOTPILOT_SCREENSHOT_BROWSER names ${chosen}, which does not exist.`);
    return chosen;
  }
  const own = chromium.executablePath();
  if (existsSync(own)) return own;
  const dirs = (process.env.PATH ?? '').split(process.platform === 'win32' ? ';' : ':');
  for (const name of browserNames) {
    for (const dir of dirs) {
      for (const file of [join(dir, name), join(dir, `${name}.exe`)]) {
        if (dir !== '' && existsSync(file)) return file;
      }
    }
  }
  const found = browserPaths.find((path) => existsSync(path));
  if (found) return found;
  return fail(
    'No Chromium or Chrome found. Install one, or point SLOTPILOT_SCREENSHOT_BROWSER at its\n' +
      "program, or install Playwright's own Chromium with `pnpm exec playwright install chromium`.",
  );
}

// ---------------------------------------------------------------------------
// Service

/** A port nobody listens on right now. */
export function freePort(): Promise<number> {
  return new Promise((done, failed) => {
    const server = createServer();
    server.on('error', failed);
    server.listen(0, '127.0.0.1', () => {
      const address = server.address();
      const port = typeof address === 'object' && address !== null ? address.port : 0;
      server.close(() => done(port));
    });
  });
}

/** Whether nobody listens on `port` of `127.0.0.1` right now. */
export function portFree(port: number): Promise<boolean> {
  return new Promise((done) => {
    const server = createServer();
    server.on('error', () => done(false));
    server.listen(port, '127.0.0.1', () => server.close(() => done(true)));
  });
}

/** The service's debug binary, built from the workspace first: the
 * repository's, or the one in `dir` (another version's worktree), into
 * `targetDir` if given, else `CARGO_TARGET_DIR` or the workspace's
 * `target/`. For the repository's, `SLOTPILOT_SERVER_BINARY` may name one
 * built already, which is then taken as it is. */
export function buildServer(dir = repoDir, targetDir?: string): string {
  const given = process.env.SLOTPILOT_SERVER_BINARY;
  if (given && dir === repoDir && targetDir === undefined) {
    if (!existsSync(given)) fail(`SLOTPILOT_SERVER_BINARY names ${given}, which does not exist.`);
    console.log(`Taking the service ${given}, built already.`);
    return given;
  }
  console.log(`Building slotpilot-server in ${dir} …`);
  const target = resolve(dir, targetDir ?? process.env.CARGO_TARGET_DIR ?? 'target');
  const built = spawnSync('cargo', ['build', '-p', 'slotpilot-server'], {
    cwd: dir,
    env: { ...process.env, CARGO_TARGET_DIR: target },
    stdio: 'inherit',
  });
  if (built.status !== 0) fail(`\`cargo build -p slotpilot-server\` failed in ${dir}.`);
  const binary = join(
    target,
    'debug',
    `slotpilot-server${process.platform === 'win32' ? '.exe' : ''}`,
  );
  if (!existsSync(binary)) fail(`No service binary at ${binary}.`);
  return binary;
}

/** The data folders `newDataDir` made, the only ones `removeDataDir`
 * deletes. */
const dataDirs = new Set<string>();

/** A new data folder for a service of a script, in the system's temporary
 * folder: `slotpilot-<script>-…`. */
export function newDataDir(script = 'screenshots'): string {
  const dir = mkdtempSync(join(tmpdir(), `slotpilot-${script}-`));
  dataDirs.add(dir);
  return dir;
}

/** Deletes `dir`, and only ever a folder that `newDataDir` made. */
export function removeDataDir(dir: string) {
  if (dataDirs.delete(dir)) rmSync(dir, { recursive: true, force: true });
}

/** Stops `server` and waits until it has ended. */
export async function stopServer(server: ChildProcess) {
  if (server.exitCode !== null || server.signalCode !== null) return;
  const ended = new Promise((done) => server.once('exit', done));
  server.kill();
  await ended;
}

/** The service's last console lines, shown if it ends too soon. */
const serverOutput: string[] = [];

/** The last console lines of the services started, the latest last. */
export const serverLog = (): string[] => [...serverOutput];

/** Starts the service on `port` of `host` with `dataDir`, serving the
 * built UI; `-v`, so its log page has a few lines to show. `cwd` is the
 * folder it runs in, the repository's unless given (another version's
 * worktree). */
export function startServer(
  binary: string,
  port: number,
  dataDir: string,
  host = '127.0.0.1',
  cwd = repoDir,
): ChildProcess {
  const env = { ...process.env };
  delete env.RUST_LOG;
  const server = spawn(binary, ['--no-browser', '-v'], {
    cwd,
    env: {
      ...env,
      SLOTPILOT_ADDR: `${host}:${port}`,
      SLOTPILOT_DATA_DIR: dataDir,
      SLOTPILOT_UI_DIR: join(cwd, 'ui', 'dist'),
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const keep = (chunk: Buffer) => {
    serverOutput.push(...chunk.toString().split('\n'));
    serverOutput.splice(0, Math.max(0, serverOutput.length - 40));
  };
  server.stdout?.on('data', keep);
  server.stderr?.on('data', keep);
  return server;
}

/** Waits until the service answers. */
export async function waitForServer(base: string, server: ChildProcess) {
  for (let i = 0; i < 300; i++) {
    if (server.exitCode !== null || server.signalCode !== null) {
      fail(
        `The service ended at once (${server.signalCode ?? `exit code ${server.exitCode}`}):\n${serverOutput.join('\n')}`,
      );
    }
    try {
      if ((await fetch(`${base}/api/me`)).ok) return;
    } catch {
      // Not listening yet.
    }
    await sleep(100);
  }
  fail('The service did not answer within 30 s.');
}

// ---------------------------------------------------------------------------
// The HTTP API

/** The JSON answer of a request, failing on an error status. */
export async function call<T = unknown>(
  api: APIRequestContext,
  method: 'GET' | 'POST' | 'PUT' | 'DELETE',
  path: string,
  body?: unknown,
): Promise<T> {
  const response = await api.fetch(path, { method, data: body });
  if (!response.ok()) {
    fail(`${method} ${path}: ${response.status()} ${await response.text()}`);
  }
  const text = await response.text();
  return (text === '' ? null : JSON.parse(text)) as T;
}

/** Sends a race control command (`POST /api/commands`). */
export const command = (api: APIRequestContext, body: Record<string, unknown>) =>
  call(api, 'POST', '/api/commands', body);

/** Creates the first administrator of a fresh installation, which logs
 * `api` in as them. */
export const setUpAdministrator = (api: APIRequestContext, name: string, password: string) =>
  call(api, 'POST', '/api/setup', { name, password });

/** Logs `api` (and the pages of its browser context) in as `name`. */
export const logIn = (api: APIRequestContext, name: string, password: string) =>
  call(api, 'POST', '/api/login', { name, password });
