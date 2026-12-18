/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { extensionApi } from '../designValues';
import { VIEW_API } from './viewApi';

/** The import and re-export statements of `viewApi.ts`, each on one line. */
function importsOf(source: string): string[] {
  const statements = source.match(/^(?:import|export)\b[^;]*\bfrom\s+'[^']+';/gms) ?? [];
  return statements.map((statement) => statement.replace(/\s+/g, ' '));
}

/** The modules a view's interface may name types from: never a value, so
 * that nothing of the frame (texts, the connection, commands, Svelte)
 * comes with it. */
const typesFrom = [
  '../i18n',
  '../form/described',
  '../protocol',
  '../api-types',
  './ghost',
  './speed',
];

describe('the view interface', () => {
  it('has the one version of the extension interface', () => {
    expect(VIEW_API).toBe(extensionApi);
  });

  it('imports only types, and the version as its one value', () => {
    const source = readFileSync(new URL('./viewApi.ts', import.meta.url), 'utf8');
    const imports = importsOf(source);
    expect(imports.length).toBeGreaterThan(0);
    for (const statement of imports) {
      const from = /from '([^']+)';$/.exec(statement)?.[1];
      if (statement === "import { extensionApi } from '../designValues';") continue;
      expect(statement, statement).toMatch(/^import type \{/);
      expect(typesFrom, statement).toContain(from);
    }
    // No import without `from` (for its side effects only) and no dynamic one.
    expect(source).not.toMatch(/^import\s+'/m);
    expect(source).not.toMatch(/\bimport\s*\(/);
  });

  it('gives a view no commands: those are only for the views built in', () => {
    const source = readFileSync(new URL('./viewApi.ts', import.meta.url), 'utf8');
    const code = source
      .split('\n')
      .filter((line) => !/^\s*(?:\/\/|\/?\*)/.test(line))
      .join('\n');
    expect(code).toMatch(/^export interface ViewApi \{/m);
    expect(code).not.toMatch(/command|raceControl|giveCommand/i);
  });
});
