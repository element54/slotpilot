// Copying a certificate design built in as a design of one's own, as the
// certificates tab offers it: the designs built in, all of them field designs
// (builtin/), each copied as it is, its images included. The service does not
// know these designs, so the UI makes the copy with the calls the editor
// saves with: it makes a design, puts the images it fetched from its own
// build (ui/public/certificates/<name>/), which the service makes safe as any
// SVG put, then sends the design, in the package the administrator chose
// (lib/packageChoice.ts).

import type { Api, CertificateDesignDetail, PackageTarget } from '../api';
import { designs } from '../certificates';
import {
  copyName,
  namedPaths,
  saveDesign,
  type AddedFile,
  type CertificateDesignCalls,
  type CertificateDraft,
} from '../certificateEditor';
import { packageOf } from '../extensions';
import type { Translate } from '../i18n';
import { builtinFieldDesign, isBuiltinFieldDesign, type BuiltinFieldDesignName } from './builtin';

/** The designs built in that can be copied, in their order: all of them,
 * as all are field designs. */
export function copyableBuiltins(): BuiltinFieldDesignName[] {
  return designs.filter(isBuiltinFieldDesign);
}

/** The name of a copy of the design built in `name`, in the language of
 * the UI ("Classic (copy)"). */
export function builtinCopyName(t: Translate, name: BuiltinFieldDesignName): string {
  return copyName(t, t(`certificates.design.${name}`));
}

/** How a file of the UI is loaded (`fetch`). */
export type Load = (url: string) => Promise<Response>;

/**
 * Copies the design built in `name` as a design of one's own named as
 * `builtinCopyName` says, in the package `target` says (a new one named
 * as the copy without it): loads the images it names from the UI first
 * (nothing is made if one fails), then makes the design, puts them (at
 * other paths where the package has them already) and sends the design. A
 * refusal takes the copy out again (a new package with it, one that was
 * there keeps its other parts), and is thrown.
 */
export async function copyBuiltinDesign(
  api: CertificateDesignCalls & Pick<Api, 'deleteExtension' | 'removeExtensionPart'>,
  name: BuiltinFieldDesignName,
  t: Translate,
  target?: PackageTarget,
  load: Load = (url) => fetch(url),
): Promise<CertificateDesignDetail> {
  const builtin = builtinFieldDesign(name);
  const added: Record<string, AddedFile> = {};
  for (const path of namedPaths(builtin.design)) {
    const url = builtin.files[path];
    const response = await load(url);
    if (!response.ok) throw new Error(`${url} could not be loaded: ${response.status}`);
    added[path] = { file: await response.blob(), url };
  }
  const draft: CertificateDraft = {
    name: builtinCopyName(t, name),
    design: structuredClone(builtin.design),
    saved: {},
    added,
  };
  let made: string | null = null;
  try {
    return await saveDesign(
      api,
      { editing: null, copyOf: null, package: target },
      draft,
      (id) => (made = id),
    );
  } catch (error) {
    if (made !== null) {
      const undo =
        target?.id === undefined
          ? api.deleteExtension(packageOf(made))
          : api.removeExtensionPart(made);
      await undo.catch(() => {});
    }
    throw error;
  }
}
