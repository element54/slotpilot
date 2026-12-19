/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const source = readFileSync(new URL('./blockApi.ts', import.meta.url), 'utf8');

/** The lines of `blockApi.ts` that are code, not comments. */
const code = source
  .split('\n')
  .filter((line) => !/^\s*(?:\/\/|\/?\*)/.test(line))
  .join('\n');

/** The import and re-export statements, each on one line. */
function importsOf(text: string): string[] {
  const statements = text.match(/^(?:import|export)\b[^;]*\bfrom\s+'[^']+';/gms) ?? [];
  return statements.map((statement) => statement.replace(/\s+/g, ' '));
}

/** The modules a block's interface may name types from: those of the view
 * interface, which holds to the same rule. */
const typesFrom = ['./viewApi', '../form/described'];

describe('the block interface', () => {
  it('imports only types, from the view interface and the forms', () => {
    const imports = importsOf(source);
    expect(imports.length).toBeGreaterThan(0);
    for (const statement of imports) {
      expect(statement, statement).toMatch(/^import type \{/);
      expect(typesFrom, statement).toContain(/from '([^']+)';$/.exec(statement)?.[1]);
    }
    expect(source).not.toMatch(/^import\s+'/m);
    expect(source).not.toMatch(/\bimport\s*\(/);
  });

  it('holds only types: no value, so that it can be published as it is', () => {
    expect(code).toMatch(/^export interface BlockApi extends ViewApi \{/m);
    expect(code).not.toMatch(/^export\s+(?:const|let|var|function|class|enum|default)\b/m);
  });

  it('gives a block no commands: those are only for the blocks built in', () => {
    expect(code).not.toMatch(/command|raceControl|giveCommand|login/i);
  });
});
