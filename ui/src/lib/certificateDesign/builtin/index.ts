// The certificate designs built in, all of them field designs, drawn by
// certificates/OwnDesign.svelte like a design of one's own. Their images
// are files of the UI under /certificates/<name>/ (ui/public/).

import type { CertificateDesignDetail } from '../../api';
import { classic, classicFiles } from './classic';
import { kids, kidsFiles } from './kids';
import { minimal } from './minimal';
import { motorsport, motorsportFiles } from './motorsport';
import { retro, retroFiles } from './retro';

/** The built-in designs that are field designs, by their names, in the
 * order of the designs built in. */
export const builtinFieldDesigns = {
  classic: { name: 'Classic', design: classic, files: classicFiles },
  motorsport: { name: 'Motorsport', design: motorsport, files: motorsportFiles },
  minimal: { name: 'Minimal', design: minimal, files: {} },
  retro: { name: 'Retro', design: retro, files: retroFiles },
  kids: { name: 'Kids', design: kids, files: kidsFiles },
} as const;

export type BuiltinFieldDesignName = keyof typeof builtinFieldDesigns;

/** Whether the built-in design `name` is a field design. */
export function isBuiltinFieldDesign(name: string): name is BuiltinFieldDesignName {
  return Object.hasOwn(builtinFieldDesigns, name);
}

/** The built-in design `name` as a design OwnDesign draws: its id is its
 * name, and it cannot be changed, only copied. */
export function builtinFieldDesign(name: BuiltinFieldDesignName): CertificateDesignDetail {
  const { name: title, design, files } = builtinFieldDesigns[name];
  return {
    id: name,
    name: title,
    version: '1',
    own: false,
    design,
    files: { ...files },
    other_files: [],
  };
}
