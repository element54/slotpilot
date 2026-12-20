// Texts with placeholders in braces, such as a certificate design's free
// text: `{t:awarded_to}\n{name}\n{drivers|comma}`. Independent of what
// fills them: each user brings its own vocabulary (the names it knows,
// with the formats each allows, and the words it translates) and its
// values. The service checks the same rules
// (crates/slotpilot-store/src/placeholders.rs).
//
// - `{name}` is a value; `{name|format}` the value in one of the formats
//   its name allows.
// - `{t:word}` is a word of the vocabulary in the page's language.
// - `{{` and `}}` stand for the braces themselves.
// - A line whose values are all empty is left out (a line with words or
//   plain text only stays).

/** What a text may name. */
export interface Vocabulary {
  /** The values, each with the formats it may be given in. */
  names: Readonly<Record<string, readonly string[]>>;
  /** The words, as `{t:word}` names them. */
  words: readonly string[];
}

/** A piece of a line: plain text, a value or a word. */
export type TemplatePart =
  | { kind: 'text'; text: string }
  | { kind: 'value'; name: string; format: string | null }
  | { kind: 'word'; word: string };

/** A text taken apart, line by line; `problem` says what is wrong with
 * its braces (a brace without its partner), `null` for nothing. A part
 * that names nothing known is not checked here (see `templateProblem`). */
export interface Template {
  lines: TemplatePart[][];
  problem: string | null;
}

/** Takes `text` apart into lines of parts. */
export function parseTemplate(text: string): Template {
  const lines: TemplatePart[][] = [];
  for (const line of text.split('\n')) {
    const parts: TemplatePart[] = [];
    let plain = '';
    let i = 0;
    const flush = () => {
      if (plain !== '') parts.push({ kind: 'text', text: plain });
      plain = '';
    };
    while (i < line.length) {
      const pair = line.slice(i, i + 2);
      if (pair === '{{' || pair === '}}') {
        plain += pair[0];
        i += 2;
        continue;
      }
      const char = line[i];
      if (char === '}') {
        return { lines, problem: 'a } without its { (write }} for the brace itself)' };
      }
      if (char !== '{') {
        plain += char;
        i += 1;
        continue;
      }
      const end = line.indexOf('}', i);
      if (end < 0) {
        return { lines, problem: 'a { without its } (write {{ for the brace itself)' };
      }
      flush();
      parts.push(partOf(line.slice(i + 1, end)));
      i = end + 1;
    }
    flush();
    lines.push(parts);
  }
  return { lines, problem: null };
}

/** What stands between the braces of a placeholder. */
function partOf(inside: string): TemplatePart {
  if (inside.startsWith('t:') && !inside.includes('|')) {
    return { kind: 'word', word: inside.slice(2) };
  }
  const bar = inside.indexOf('|');
  return bar < 0
    ? { kind: 'value', name: inside, format: null }
    : { kind: 'value', name: inside.slice(0, bar), format: inside.slice(bar + 1) };
}

/** A placeholder as it is written. */
function written(part: TemplatePart): string {
  if (part.kind === 'word') return `{t:${part.word}}`;
  if (part.kind === 'value')
    return part.format === null ? `{${part.name}}` : `{${part.name}|${part.format}}`;
  return part.text;
}

/** Every placeholder `vocabulary` knows, as written, for a problem. */
export function knownPlaceholders(vocabulary: Vocabulary): string[] {
  const all: string[] = [];
  for (const [name, formats] of Object.entries(vocabulary.names)) {
    all.push(`{${name}}`, ...formats.map((format) => `{${name}|${format}}`));
  }
  all.push(`{t:<word>} with a word of ${vocabulary.words.join(', ')}`);
  return all;
}

/** Whether `part` names something `vocabulary` knows. */
function isKnown(part: TemplatePart, vocabulary: Vocabulary): boolean {
  if (part.kind === 'text') return true;
  if (part.kind === 'word') return vocabulary.words.includes(part.word);
  if (!Object.hasOwn(vocabulary.names, part.name) || part.name.includes(':')) return false;
  return part.format === null || vocabulary.names[part.name].includes(part.format);
}

/** What is wrong with the placeholders of `text`, as a sentence about
 * `field` (the same as the service's); `null` for nothing. */
export function templateProblem(
  text: string,
  field: string,
  vocabulary: Vocabulary,
): string | null {
  const template = parseTemplate(text);
  if (template.problem !== null) return `${field} has ${template.problem}`;
  const unknown = unknownIn(template, vocabulary);
  if (unknown !== null) {
    return `${field} names ${unknown}, which is no placeholder: ${knownPlaceholders(vocabulary).join(', ')}`;
  }
  return null;
}

/** The first placeholder of `template` that `vocabulary` does not know,
 * as written; `null` for none. */
function unknownIn(template: Template, vocabulary: Vocabulary): string | null {
  const part = template.lines.flat().find((each) => !isKnown(each, vocabulary));
  return part === undefined ? null : written(part);
}

/** The first placeholder of `text` that `vocabulary` does not know, as
 * written (`{nmae}`); `null` for none, also for a text whose braces break
 * the rules (`parseTemplate` tells that). */
export function unknownPlaceholder(text: string, vocabulary: Vocabulary): string | null {
  const template = parseTemplate(text);
  return template.problem === null ? unknownIn(template, vocabulary) : null;
}

/** `text` with its placeholders filled in: `value(name, format)` for a
 * value, `word(word)` for a word. A line whose values are all empty is
 * left out; a text against the rules is shown as written. */
export function fillTemplate(
  text: string,
  value: (name: string, format: string | null) => string,
  word: (word: string) => string,
): string {
  const template = parseTemplate(text);
  if (template.problem !== null) return text;
  const lines: string[] = [];
  for (const parts of template.lines) {
    let line = '';
    let values = 0;
    let filled = 0;
    for (const part of parts) {
      if (part.kind === 'text') line += part.text;
      else if (part.kind === 'word') line += word(part.word);
      else {
        const shown = value(part.name, part.format);
        values += 1;
        if (shown !== '') filled += 1;
        line += shown;
      }
    }
    if (values > 0 && filled === 0) continue;
    lines.push(line);
  }
  return lines.join('\n');
}

/** Where a text field's cursor is: the selection from `start` to `end`,
 * the same for a cursor without one. */
export interface TextSelection {
  start: number;
  end: number;
}

/** `text` with `placeholder` put in where the cursor is (in place of the
 * text selected), at the end without a cursor (a field never focused),
 * and where the cursor goes after it. */
export function insertPlaceholder(
  text: string,
  placeholder: string,
  selection: TextSelection | null,
): { text: string; caret: number } {
  const within = (at: number) => Math.min(Math.max(at, 0), text.length);
  const from = selection === null ? text.length : within(Math.min(selection.start, selection.end));
  const to = selection === null ? text.length : within(Math.max(selection.start, selection.end));
  return {
    text: text.slice(0, from) + placeholder + text.slice(to),
    caret: from + placeholder.length,
  };
}
