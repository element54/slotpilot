/// <reference types="node" />
import { existsSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { designs } from '../../certificates';
import { certificateProblems } from '../validate';
import { builtinFieldDesign, builtinFieldDesigns, isBuiltinFieldDesign } from '.';

describe('the field designs built in', () => {
  it('are classic and minimal, of the designs built in', () => {
    expect(Object.keys(builtinFieldDesigns)).toEqual(['classic', 'minimal']);
    for (const name of Object.keys(builtinFieldDesigns)) expect(designs).toContain(name);
    expect(isBuiltinFieldDesign('classic')).toBe(true);
    expect(isBuiltinFieldDesign('motorsport')).toBe(false);
  });

  it('keep every rule of a design of one’s own, so they can be copied as they are', () => {
    for (const [name, { design }] of Object.entries(builtinFieldDesigns)) {
      expect(certificateProblems(design), name).toEqual([]);
    }
  });

  it('name only images the UI has', () => {
    for (const name of Object.keys(builtinFieldDesigns) as (keyof typeof builtinFieldDesigns)[]) {
      const detail = builtinFieldDesign(name);
      expect(detail.id).toBe(name);
      expect(detail.own).toBe(false);
      const named = [
        detail.design.background?.file,
        ...detail.design.fields.map((field) => ('file' in field ? field.file : undefined)),
      ].filter((path) => path !== undefined);
      for (const path of named) {
        const url = detail.files[path];
        expect(url, `${name}: ${path}`).toMatch(/^\/certificates\/[a-z]+\/[a-z-]+\.svg$/);
        expect(existsSync(new URL(`../../../../public${url}`, import.meta.url)), url).toBe(true);
      }
    }
  });
});
