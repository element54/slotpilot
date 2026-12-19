// Makes the type file for plugins, `public/slotpilot-plugin.d.ts`, which
// the service serves with the UI at `/slotpilot-plugin.d.ts`: the types
// `src/lib/plugin/index.ts` exports, and every type they name, in one file
// without imports, so that an editor completes and checks a plugin's
// JavaScript against it. Run by `pnpm gen:plugin-types`; a test
// (`plugin-types.test.ts`) holds the file equal to what this makes.
//
// The types are copied as they are written, with their comments, from the
// files of the UI: interfaces and type aliases, an alias of a set of
// values (`'light' | 'dark'`, also one made with `typeof`) written out as
// them. The race data comes from the service's OpenAPI description
// (`src/lib/api-types.ts`): only the schemas the interface reaches, each
// as a type of its own name, never the whole description. A name used for
// two types, or a type of a kind this cannot copy, stops it with an
// error. See docs/development/plugins.md, "The type file".

import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import * as prettier from 'prettier';
import ts from 'typescript';

/** The module whose exports the type file describes. */
export const ENTRY = fileURLToPath(new URL('../src/lib/plugin/index.ts', import.meta.url));
/** The type file. */
export const TYPE_FILE = fileURLToPath(new URL('../public/slotpilot-plugin.d.ts', import.meta.url));
/** The list of design values, which carries the interface's version. */
const DESIGN_VALUES = new URL('../../schemas/slotpilot.design-values.json', import.meta.url);

/** The interface of the service's OpenAPI description that holds its
 * schemas, as `openapi-typescript` writes it. */
const COMPONENTS = 'components';

/** A reference to a schema, as the UI's files and `api-types.ts` write
 * one: `Schemas['Snapshot']` or `components["schemas"]["Snapshot"]`. */
const SCHEMA_REFERENCE =
  /\b(?:Schemas|components\s*\[\s*['"]schemas['"]\s*\])\s*\[\s*['"](\w+)['"]\s*\]/g;

/** The head of the file: what it is and how to use it. */
function head(api: number, features: readonly string[]): string {
  const named = features.length === 0 ? 'none yet' : features.join(', ');
  return `// The interface SlotPilot gives the code of plugins: version ${api} (\`view.api\`).
// Features added since (\`view.has(name)\`, a manifest's \`features\`): ${named}.
//
// Made by SlotPilot from its own code; do not edit. Every SlotPilot serves
// the file of its version at /slotpilot-plugin.d.ts. An addition to the
// interface keeps the version and adds to this file; only a change that
// breaks plugins raises it.
//
// The views and blocks of a plugin run in the browser. Their modules are
// JavaScript; an editor that knows TypeScript checks them against this
// file with \`// @ts-check\` and JSDoc, e.g. in a folder whose
// \`jsconfig.json\` maps the name \`slotpilot-plugin\` to this file:
//
//   /** @import { ViewApi, ViewHandle } from 'slotpilot-plugin' */
//   /** @param {HTMLElement} target @param {ViewApi} view @returns {ViewHandle} */
//   export function mount(target, view) { … }
//
// See the plugin format in SlotPilot's handbook, and the example plugins
// in its repository (examples/plugins/).
`;
}

/** A declaration found and how it is written. */
interface Written {
  name: string;
  text: string;
}

/** The type file, formatted. */
export async function pluginTypes(): Promise<string> {
  const program = ts.createProgram([ENTRY], {
    target: ts.ScriptTarget.ES2023,
    module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    resolveJsonModule: true,
    strict: true,
    noEmit: true,
    skipLibCheck: true,
    types: [],
  });
  const checker = program.getTypeChecker();
  const entry = program.getSourceFile(ENTRY);
  if (entry === undefined) throw new Error(`${ENTRY} not found`);
  const entrySymbol = checker.getSymbolAtLocation(entry);
  if (entrySymbol === undefined) throw new Error(`${ENTRY} is not a module`);

  const schemas = schemasOf(program);
  /** Local declarations by name, in the order found. */
  const locals = new Map<string, Written>();
  /** The declaration behind each local name, to find a name used twice. */
  const origins = new Map<string, ts.Declaration>();
  /** Schemas by name. */
  const reached = new Map<string, Written>();
  const pending: ts.Symbol[] = [];
  const pendingSchemas: string[] = [];

  const resolved = (symbol: ts.Symbol): ts.Symbol =>
    symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol;

  /** The text of `node` with its references to schemas by their names,
   * which it asks for. */
  const withSchemaNames = (text: string): string =>
    text.replace(SCHEMA_REFERENCE, (_, name: string) => {
      pendingSchemas.push(name);
      return name;
    });

  /** Asks for every type `node` names, but the schemas' own wrappers. */
  const visit = (node: ts.Node): void => {
    let name: ts.Node | undefined;
    if (ts.isTypeReferenceNode(node)) name = node.typeName;
    else if (ts.isExpressionWithTypeArguments(node)) name = node.expression;
    if (name !== undefined && !/^(?:Schemas|components)$/.test(name.getText())) {
      const symbol = checker.getSymbolAtLocation(name);
      if (symbol !== undefined) pending.push(symbol);
    }
    ts.forEachChild(node, visit);
  };

  // The exports in the order the entry lists them.
  for (const statement of entry.statements) {
    if (!ts.isExportDeclaration(statement)) continue;
    const clause = statement.exportClause;
    if (clause === undefined || !ts.isNamedExports(clause)) {
      throw new Error('the entry exports only by name');
    }
    for (const element of clause.elements) {
      const symbol = checker.getSymbolAtLocation(element.name);
      if (symbol !== undefined) pending.push(symbol);
    }
  }
  if (checker.getExportsOfModule(entrySymbol).length !== pending.length) {
    throw new Error('the entry exports more than its export lists');
  }

  while (pending.length > 0 || pendingSchemas.length > 0) {
    const symbol = pending.shift();
    if (symbol === undefined) {
      const name = pendingSchemas.shift()!;
      if (reached.has(name)) continue;
      const schema = schemas.get(name);
      if (schema === undefined) throw new Error(`no schema ${name} in api-types.ts`);
      reached.set(name, {
        name,
        text: `${schema.doc}export type ${name} = ${withSchemaNames(schema.type)};`,
      });
      continue;
    }
    const target = resolved(symbol);
    if (target.flags & ts.SymbolFlags.TypeParameter) continue;
    const declaration = target.declarations?.[0];
    if (declaration === undefined) continue;
    const file = declaration.getSourceFile();
    if (program.isSourceFileDefaultLibrary(file) || file.fileName.includes('/node_modules/')) {
      continue;
    }
    const name = target.getName();
    const known = origins.get(name);
    if (known !== undefined) {
      if (known !== declaration) throw new Error(`two types named ${name}`);
      continue;
    }
    origins.set(name, declaration);
    if (ts.isTypeAliasDeclaration(declaration)) {
      const schema =
        /^\s*(?:Schemas|components\s*\[\s*['"]schemas['"]\s*\])\s*\[\s*['"](\w+)['"]\s*\]\s*$/.exec(
          declaration.type.getText(),
        )?.[1];
      if (schema !== undefined) {
        pendingSchemas.push(schema);
        if (schema !== name) {
          locals.set(name, { name, text: `${docOf(declaration)}export type ${name} = ${schema};` });
        }
        continue;
      }
      const values = literalsOf(checker, declaration);
      if (values !== null) {
        locals.set(name, { name, text: `${docOf(declaration)}export type ${name} = ${values};` });
        continue;
      }
      if (hasTypeQuery(declaration.type)) {
        throw new Error(`${name} uses typeof for more than a set of values`);
      }
    } else if (!ts.isInterfaceDeclaration(declaration)) {
      throw new Error(`${name} is neither an interface nor a type alias`);
    }
    const own = declaration.getText().replace(/^export\s+/, '');
    locals.set(name, { name, text: `${docOf(declaration)}export ${withSchemaNames(own)}` });
    visit(declaration);
  }

  for (const name of reached.keys()) {
    if (locals.has(name)) throw new Error(`two types named ${name}`);
  }
  const design = JSON.parse(readFileSync(DESIGN_VALUES, 'utf8')) as { api: number };
  const text = [
    head(design.api, featuresOf(program)),
    '// The interface of views and blocks.',
    '',
    ...[...locals.values()].map((written) => written.text),
    '// The race data, as the service sends it (its OpenAPI description).',
    '',
    ...[...reached.values()]
      .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))
      .map((written) => written.text),
  ].join('\n\n');
  const config = (await prettier.resolveConfig(TYPE_FILE)) ?? {};
  return prettier.format(text, { ...config, plugins: [], parser: 'typescript' });
}

/** The schemas of `api-types.ts` by name: the text of each one's type and
 * its comment. */
function schemasOf(program: ts.Program): Map<string, { type: string; doc: string }> {
  const file = program
    .getSourceFiles()
    .find((source) => source.fileName.endsWith('/src/lib/api-types.ts'));
  if (file === undefined) throw new Error('api-types.ts is not reached');
  const components = file.statements.find(
    (statement): statement is ts.InterfaceDeclaration =>
      ts.isInterfaceDeclaration(statement) && statement.name.text === COMPONENTS,
  );
  const holder = components?.members.find(
    (member): member is ts.PropertySignature =>
      ts.isPropertySignature(member) && member.name.getText() === 'schemas',
  );
  if (holder?.type === undefined || !ts.isTypeLiteralNode(holder.type)) {
    throw new Error('api-types.ts has no components.schemas');
  }
  const found = new Map<string, { type: string; doc: string }>();
  for (const member of holder.type.members) {
    if (!ts.isPropertySignature(member) || member.type === undefined) continue;
    found.set(member.name.getText().replace(/^['"]|['"]$/g, ''), {
      type: member.type.getText(),
      doc: docOf(member),
    });
  }
  return found;
}

/** The doc comment just before `node`, with a line break after it; empty
 * for none. */
function docOf(node: ts.Node): string {
  const source = node.getSourceFile().text;
  const ranges = ts.getLeadingCommentRanges(source, node.getFullStart()) ?? [];
  const last = ranges.at(-1);
  if (last === undefined || last.kind !== ts.SyntaxKind.MultiLineCommentTrivia) return '';
  const comment = source.slice(last.pos, last.end);
  return comment.startsWith('/**') ? `${comment}\n` : '';
}

/** The values of a type alias that is a set of literal values (strings,
 * numbers, booleans), as a union written out; `null` for any other. */
function literalsOf(checker: ts.TypeChecker, declaration: ts.TypeAliasDeclaration): string | null {
  const type = checker.getTypeAtLocation(declaration.name);
  const parts = type.isUnion() ? type.types : [type];
  const literal = parts.every(
    (part) =>
      part.isStringLiteral() ||
      part.isNumberLiteral() ||
      (part.flags & ts.TypeFlags.BooleanLiteral) !== 0,
  );
  if (!literal) return null;
  return checker.typeToString(
    type,
    undefined,
    ts.TypeFormatFlags.NoTruncation | ts.TypeFormatFlags.InTypeAlias,
  );
}

/** Whether `node` holds a `typeof`. */
function hasTypeQuery(node: ts.Node): boolean {
  return ts.isTypeQueryNode(node) || (ts.forEachChild(node, hasTypeQuery) ?? false);
}

/** The names of `VIEW_FEATURES` in `viewApi.ts`. */
function featuresOf(program: ts.Program): string[] {
  const file = program
    .getSourceFiles()
    .find((source) => source.fileName.endsWith('/src/lib/views/viewApi.ts'));
  let names: string[] | null = null;
  file?.forEachChild(function find(node) {
    if (
      ts.isVariableDeclaration(node) &&
      node.name.getText() === 'VIEW_FEATURES' &&
      node.initializer !== undefined &&
      ts.isArrayLiteralExpression(node.initializer)
    ) {
      names = node.initializer.elements.map((element) => {
        if (!ts.isStringLiteral(element)) throw new Error('VIEW_FEATURES holds a non-string');
        return element.text;
      });
    }
    node.forEachChild(find);
  });
  if (names === null) throw new Error('VIEW_FEATURES not found in viewApi.ts');
  return names;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  writeFileSync(TYPE_FILE, await pluginTypes());
  console.log(`wrote ${TYPE_FILE}`);
}
