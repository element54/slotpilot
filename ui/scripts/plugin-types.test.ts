import { readFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';
import { describe, expect, it } from 'vitest';
import { TYPE_FILE, pluginTypes } from './plugin-types.ts';

/** The example plugins and the editor's settings that check them. */
const EXAMPLES = fileURLToPath(new URL('../../examples/plugins/jsconfig.json', import.meta.url));

/** The problems the compiler finds in `program`, one line each. */
function problems(program: ts.Program): string[] {
  return ts.getPreEmitDiagnostics(program).map((diagnostic) => {
    const text = ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n');
    const where = diagnostic.file?.fileName ?? '';
    const at = diagnostic.start ?? 0;
    const line = diagnostic.file ? diagnostic.file.getLineAndCharacterOfPosition(at).line + 1 : 0;
    return `${where}:${line}: ${text}`;
  });
}

describe('the type file for plugins', () => {
  it('is what `pnpm gen:plugin-types` makes', async () => {
    expect(readFileSync(TYPE_FILE, 'utf8')).toBe(await pluginTypes());
  }, 30000);

  it('stands on its own: no import, no value, no problem', () => {
    const text = readFileSync(TYPE_FILE, 'utf8');
    expect(text).not.toMatch(/^\s*import\b/m);
    expect(text).not.toMatch(/^export (?:declare )?(?:const|let|function|class|enum)\b/m);
    expect(text).not.toMatch(/\bcomponents\b|\bSchemas\b/);
    const program = ts.createProgram([TYPE_FILE], {
      strict: true,
      noEmit: true,
      target: ts.ScriptTarget.ES2023,
      lib: ['lib.es2023.d.ts', 'lib.dom.d.ts'],
      types: [],
    });
    expect(problems(program)).toEqual([]);
  }, 30000);

  it('names what a view and a block are given, and the race data', () => {
    const text = readFileSync(TYPE_FILE, 'utf8');
    for (const name of ['ViewModule', 'ViewHandle', 'ViewApi', 'BlockModule', 'BlockApi']) {
      expect(text, name).toMatch(new RegExp(`^export interface ${name}\\b`, 'm'));
    }
    for (const name of ['Snapshot', 'Status', 'Announcement', 'Standing']) {
      expect(text, name).toMatch(new RegExp(`^export type ${name} =`, 'm'));
    }
    expect(text).toMatch(/^\/\/ The interface SlotPilot gives the code of plugins: version 1 /m);
  });

  it('checks the example plugins without a problem', () => {
    const read = ts.readConfigFile(EXAMPLES, ts.sys.readFile);
    expect(read.error).toBeUndefined();
    const config = ts.parseJsonConfigFileContent(read.config, ts.sys, dirname(EXAMPLES));
    expect(config.errors).toEqual([]);
    expect(config.fileNames.length).toBeGreaterThan(0);
    const program = ts.createProgram(config.fileNames, config.options);
    // The type file is what the examples are checked against.
    expect(program.getSourceFiles().map((file) => file.fileName)).toContain(
      TYPE_FILE.replaceAll('\\', '/'),
    );
    expect(problems(program)).toEqual([]);
  }, 30000);
});
