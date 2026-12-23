import { describe, expect, it } from 'vitest';
import changelog from '../../../CHANGELOG.md?raw';
import { parseInline, parseNotes, type Block, type Inline } from './releaseNotes';

const text = (value: string): Inline => ({ kind: 'text', text: value });

/** The text of parts, without their marks. */
function plain(parts: Inline[]): string {
  return parts.map((part) => ('text' in part ? part.text : plain(part.content))).join('');
}

describe('the text of a line', () => {
  it('knows bold, italics, code and links', () => {
    expect(parseInline('**ui:** A `b` of *c* and _d_ ([e](https://f.example/g))')).toEqual([
      { kind: 'strong', content: [text('ui:')] },
      text(' A '),
      { kind: 'code', text: 'b' },
      text(' of '),
      { kind: 'em', content: [text('c')] },
      text(' and '),
      { kind: 'em', content: [text('d')] },
      text(' ('),
      { kind: 'link', href: 'https://f.example/g', content: [text('e')] },
      text(')'),
    ]);
  });

  it('leaves stars and underscores that mark nothing', () => {
    for (const line of ['a_b_c', '2 * 3 * 4', 'watchdog_s and lap_ms', '** a **'])
      expect(parseInline(line)).toEqual([text(line)]);
    expect(parseInline(String.raw`\*a\*`)).toEqual([text('*a*')]);
  });

  it('links an address that stands in the text', () => {
    const link = {
      kind: 'link',
      href: 'https://a.example/b',
      content: [text('https://a.example/b')],
    };
    expect(parseInline('See https://a.example/b.')).toEqual([text('See '), link, text('.')]);
    expect(parseInline('<https://a.example/b>')).toEqual([link]);
  });

  it('makes links of https addresses only', () => {
    for (const target of [
      'javascript:alert`1`',
      'JaVaScRiPt:alert',
      'data:text/html,x',
      'http://a.example',
      '/api/service/stop',
      '//a.example',
      '#part',
      'https://',
    ])
      expect(parseInline(`[go](${target})`), target).toEqual([text('go')]);
    expect(parseInline('http://a.example')).toEqual([text('http://a.example')]);
  });

  it('keeps HTML as text and loads no pictures', () => {
    const html = '<img src=x onerror=alert> <b>x</b>';
    expect(parseInline(html)).toEqual([text(html)]);
    expect(parseInline('![a car](https://a.example/car.png)')).toEqual([text('a car')]);
  });
});

describe('the blocks of the notes', () => {
  it('tells headings, paragraphs and lists within lists apart', () => {
    const notes = [
      'One',
      'text.',
      '',
      '### Racing',
      '',
      '- a',
      '  goes on',
      '- b',
      '  - c',
      '',
      '    - d',
      '- e',
      'After a list',
      '',
      '1. first',
      '2. second',
      '',
      'End',
    ].join('\r\n');
    expect(parseNotes(notes)).toEqual([
      { kind: 'paragraph', content: [text('One text.')] },
      { kind: 'heading', level: 3, content: [text('Racing')] },
      {
        kind: 'list',
        ordered: false,
        items: [
          { content: [text('a goes on')], lists: [] },
          {
            content: [text('b')],
            lists: [
              {
                kind: 'list',
                ordered: false,
                items: [
                  {
                    content: [text('c')],
                    lists: [
                      {
                        kind: 'list',
                        ordered: false,
                        items: [{ content: [text('d')], lists: [] }],
                      },
                    ],
                  },
                ],
              },
            ],
          },
          { content: [text('e After a list')], lists: [] },
        ],
      },
      {
        kind: 'list',
        ordered: true,
        items: [
          { content: [text('first')], lists: [] },
          { content: [text('second')], lists: [] },
        ],
      },
      { kind: 'paragraph', content: [text('End')] },
    ] satisfies Block[]);
  });

  it('keeps a code block as it is, also one without an end', () => {
    const code: Block[] = [{ kind: 'code', text: '# no heading\n  - <b>' }];
    expect(parseNotes('```sh\n# no heading\n  - <b>\n```')).toEqual(code);
    expect(parseNotes('```\n# no heading\n  - <b>')).toEqual(code);
    expect(parseNotes('')).toEqual([]);
  });

  it('reads our own changelog without leaving marks behind', () => {
    const blocks = parseNotes(changelog);
    const lines: string[] = [];
    const read = (block: Block) => {
      if (block.kind === 'code') return;
      if (block.kind !== 'list') return lines.push(plain(block.content));
      for (const item of block.items) {
        lines.push(plain(item.content));
        item.lists.forEach(read);
      }
    };
    blocks.forEach(read);
    expect(blocks.filter((block) => block.kind === 'heading').length).toBeGreaterThan(10);
    expect(lines.length).toBeGreaterThan(200);
    expect(lines.filter((line) => /\*\*|\]\(|^#|^- /.test(line))).toEqual([]);
  });
});
