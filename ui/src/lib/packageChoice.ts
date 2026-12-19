// Where a theme, layout or certificate design made or copied with an
// editor goes (PackageDialog.svelte): a new package, named as the part
// unless changed, or a package made here already (one uploaded is
// read-only and not offered). See docs/development/ui.md, "Packages of
// one's own".
import { mount, unmount } from 'svelte';
import PackageDialog from '../PackageDialog.svelte';
import type { Extension, PackageTarget } from './api';
import type { Translate } from './i18n';

/** A package a part can be added to. */
export interface PackageOption {
  id: string;
  name: string;
}

/** The packages a part can be added to: those made here without a
 * problem, by name. */
export function ownPackages(extensions: readonly Extension[]): PackageOption[] {
  return extensions
    .filter((extension) => extension.own && extension.problem === undefined)
    .map((extension) => ({ id: extension.id, name: extension.name ?? extension.id }))
    .sort((a, b) => a.name.localeCompare(b.name) || a.id.localeCompare(b.id));
}

/** What the dialog has chosen. */
export type PackageChoice = { kind: 'new'; name: string } | { kind: 'existing'; id: string };

/** The target the service takes for `choice`; `null` while it is none (a
 * blank name, no package picked). */
export function packageTarget(choice: PackageChoice): PackageTarget | null {
  if (choice.kind === 'existing') return choice.id === '' ? null : { id: choice.id };
  const name = choice.name.trim();
  return name === '' ? null : { name };
}

/** Asks where the part named `name` goes, offering `packages`; `null` if
 * the question is cancelled. */
export function choosePackage(
  t: Translate,
  name: string,
  packages: readonly PackageOption[],
): Promise<PackageTarget | null> {
  return new Promise((resolve) => {
    const dialog = mount(PackageDialog, {
      target: document.body,
      props: {
        t,
        name,
        packages,
        onanswer: (target: PackageTarget | null) => {
          void unmount(dialog);
          resolve(target);
        },
      },
    });
  });
}
