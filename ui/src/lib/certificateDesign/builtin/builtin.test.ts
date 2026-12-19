/// <reference types="node" />
import { existsSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { designs } from '../../certificates';
import { namedPaths } from '../../certificateEditor';
import { certificateProblems } from '../validate';
import { builtinFieldDesign, builtinFieldDesigns, isBuiltinFieldDesign } from '.';

describe('the field designs built in', () => {
  it('are every design built in, in their order', () => {
    expect(Object.keys(builtinFieldDesigns)).toEqual([...designs]);
    expect(isBuiltinFieldDesign('classic')).toBe(true);
    expect(isBuiltinFieldDesign('kids')).toBe(true);
    expect(isBuiltinFieldDesign('club/certificate')).toBe(false);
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
      const named = namedPaths(detail.design);
      expect(Object.keys(detail.files).sort(), name).toEqual([...named].sort());
      for (const path of named) {
        const url = detail.files[path];
        expect(url, `${name}: ${path}`).toMatch(/^\/certificates\/[a-z]+\/[a-z-]+\.svg$/);
        expect(existsSync(new URL(`../../../../public${url}`, import.meta.url)), url).toBe(true);
      }
    }
  });
});
