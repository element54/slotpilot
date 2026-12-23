// The release notes GitHub hands out with a version, for the service page:
// the Markdown our changelog is written in (headings, lists, bold, italics,
// code, links), read into plain data that ReleaseNotes.svelte shows as
// elements. The text comes from the internet: whatever is not understood,
// HTML above all, stays text, and only https links become links.

export type Inline =
  | { kind: 'text'; text: string }
  | { kind: 'code'; text: string }
  | { kind: 'strong'; content: Inline[] }
  | { kind: 'em'; content: Inline[] }
  | { kind: 'link'; href: string; content: Inline[] };

export interface ListItem {
  content: Inline[];
  /** Lists within the item. */
  lists: List[];
}

export interface List {
  kind: 'list';
  ordered: boolean;
  items: ListItem[];
}

export type Block =
  | { kind: 'heading'; level: number; content: Inline[] }
  | { kind: 'paragraph'; content: Inline[] }
  | { kind: 'code'; text: string }
  | List;

/** What stands within a line, the first alternative that fits: an escaped
 * character, code, bold, italics, a picture or link, a bare address. */
const INLINE = new RegExp(
  [
    String.raw`\\(?<escaped>[!-/:-@[-\x60{-~])`,
    String.raw`\x60(?<code>[^\x60]+)\x60`,
    String.raw`\*\*(?<strong>[^\s*](?:.*?[^\s])??)\*\*`,
    String.raw`\*(?<star>[^\s*](?:[^*]*[^\s*])?)\*`,
    String.raw`(?<![\p{L}\p{N}_])_(?<score>[^\s_](?:[^_]*[^\s_])?)_(?![\p{L}\p{N}_])`,
    String.raw`(?<picture>!?)\[(?<label>(?:\\.|[^\]\\])*)\]\((?<target>[^\s()]+)\)`,
    String.raw`<?(?<address>https:\/\/[^\s<>()]*[^\s<>().,;:!?'"])>?`,
  ].join('|'),
  'gu',
);

/** `target` as an https address; `null` for anything else. */
function httpsUrl(target: string): string | null {
  const url = URL.canParse(target) ? new URL(target) : null;
  return url?.protocol === 'https:' ? url.href : null;
}

/** The parts of a line of Markdown. */
export function parseInline(line: string): Inline[] {
  const parts: Inline[] = [];
  const addText = (text: string) => {
    const last = parts.at(-1);
    if (text === '') return;
    if (last?.kind === 'text') last.text += text;
    else parts.push({ kind: 'text', text });
  };
  let end = 0;
  for (const match of line.matchAll(INLINE)) {
    addText(line.slice(end, match.index));
    end = match.index + match[0].length;
    const found = match.groups ?? {};
    const em = found.star ?? found.score;
    if (found.escaped !== undefined) addText(found.escaped);
    else if (found.code !== undefined) parts.push({ kind: 'code', text: found.code });
    else if (found.strong !== undefined)
      parts.push({ kind: 'strong', content: parseInline(found.strong) });
    else if (em !== undefined) parts.push({ kind: 'em', content: parseInline(em) });
    else if (found.address !== undefined) {
      const href = httpsUrl(found.address);
      if (href === null) addText(match[0]);
      else parts.push({ kind: 'link', href, content: [{ kind: 'text', text: found.address }] });
    } else {
      // Pictures are not loaded: only what they show is said.
      const href = found.picture === '' ? httpsUrl(found.target) : null;
      const content = parseInline(found.label);
      if (href !== null) parts.push({ kind: 'link', href, content });
      else
        for (const part of content) {
          if (part.kind === 'text') addText(part.text);
          else parts.push(part);
        }
    }
  }
  addText(line.slice(end));
  return parts;
}

/** The blocks of a Markdown text. */
export function parseNotes(markdown: string): Block[] {
  const blocks: Block[] = [];
  /** The lists open at the line, the innermost last, and how far their
   * items' text is indented. */
  let open: { list: List; indent: number; inner: number }[] = [];
  /** The text the next line goes on with, and where it goes. */
  let text: { lines: string[]; into: Inline[] } | null = null;
  let code: { lines: string[] } | null = null;

  const endText = () => {
    if (text) text.into.push(...parseInline(text.lines.join(' ')));
    text = null;
  };
  const beginText = (line: string): Inline[] => {
    endText();
    const into: Inline[] = [];
    text = { lines: [line], into };
    return into;
  };

  for (const raw of markdown.split(/\r?\n/)) {
    const line = raw.replaceAll('\t', '    ').trimEnd();
    const indent = line.length - line.trimStart().length;
    const trimmed = line.trim();

    if (trimmed.startsWith('```')) {
      endText();
      if (code) {
        blocks.push({ kind: 'code', text: code.lines.join('\n') });
        code = null;
      } else {
        code = { lines: [] };
        open = [];
      }
      continue;
    }
    if (code) {
      code.lines.push(raw);
      continue;
    }
    if (trimmed === '') {
      endText();
      continue;
    }

    const heading = /^(#{1,6}) +(.*?)(?: +#+)?$/.exec(trimmed);
    if (heading && indent < 4) {
      endText();
      open = [];
      blocks.push({
        kind: 'heading',
        level: heading[1].length,
        content: parseInline(heading[2]),
      });
      continue;
    }

    const item = /^([-*+]|\d{1,9}[.)]) +(.*)$/.exec(trimmed);
    if (item) {
      const ordered = /\d/.test(item[1]);
      while (open.length > 0 && indent < (open.at(-1)?.indent ?? 0)) open.pop();
      let current = open.at(-1);
      if (!current || indent >= current.inner || current.list.ordered !== ordered) {
        const list: List = { kind: 'list', ordered, items: [] };
        if (current && indent < current.inner) {
          open.pop();
          current = open.at(-1);
        }
        const parent = current?.list.items.at(-1);
        if (parent) parent.lists.push(list);
        else blocks.push(list);
        current = { list, indent, inner: indent + item[1].length + 1 };
        open.push(current);
      }
      current.list.items.push({ content: beginText(item[2]), lists: [] });
      continue;
    }

    if (text) {
      (text as { lines: string[] }).lines.push(trimmed);
      continue;
    }
    open = [];
    blocks.push({ kind: 'paragraph', content: beginText(trimmed) });
  }
  endText();
  if (code) blocks.push({ kind: 'code', text: (code as { lines: string[] }).lines.join('\n') });
  return blocks;
}
