// The extensions page (ExtensionsPage.svelte with ThemesTab.svelte,
// LayoutsTab.svelte, whose own logic is in blockLayouts/tab.ts,
// CertificatesTab.svelte and PluginsTab.svelte, whose own logic is in
// plugins.ts): readable problems of packages, themes and
// certificate designs, uploading a package with a question before one is
// replaced, the themes to choose per area, what deleting a theme or a
// certificate design changes, and the names of the built-in themes in the
// UI language (also for the logo's text, Logo.svelte).

import {
  ApiError,
  apiErrorText,
  type Api,
  type Appearance,
  type CertificateDesignSummary,
  type ChosenThemes,
  type Extension,
  type ExtensionPart,
  type ExtensionProblem,
  type LayoutSummary,
  type Plugin,
  type ProblemDetails,
  type ThemeSummary,
} from './api';
import { STANDARD_THEME } from './appearance/state.svelte';
import { isBuiltinDesign } from './certificates';
import { areas, type Area } from './designValues';
import { languages, type Language, type MessageKey, type Translate } from './i18n';
import { defaultView } from './views/directory';
import { viewPath } from './views/route';

/** Every reason a package or theme is refused or not loaded, as the
 * service names it (`reason` of a refusal, `code` of a problem). */
export const PROBLEM_REASONS = [
  'not_a_zip',
  'too_many_entries',
  'unpacked_too_large',
  'file_too_large',
  'image_too_large',
  'unsafe_path',
  'bad_path',
  'duplicate_path',
  'forbidden_file',
  'type_mismatch',
  'no_manifest',
  'bad_manifest',
  'wrong_format',
  'api_too_new',
  'kind_unsupported',
  'api_mismatch',
  'feature_missing',
  'bad_id',
  'id_mismatch',
  'reserved_id',
  'unknown_value',
  'bad_color',
  'bad_family',
  'unknown_family',
  'bad_value',
  'missing_file',
  'wrong_file_kind',
  'unreadable',
] as const satisfies readonly ExtensionProblem['code'][];

type ProblemReason = (typeof PROBLEM_REASONS)[number];

/** Fails to compile while the service names a reason the list lacks. */
const everyReasonListed: [Exclude<ExtensionProblem['code'], ProblemReason>] extends [never]
  ? true
  : never = true;
void everyReasonListed;

function isReason(reason: string | undefined): reason is ProblemReason {
  return (PROBLEM_REASONS as readonly string[]).includes(reason ?? '');
}

/** Where a problem is: its file and the value of the manifest. */
function whereText(t: Translate, { file, field }: ProblemDetails): string | null {
  if (file && field) return t('extensions.where_both', { file, field });
  if (file) return t('extensions.where_file', { file });
  if (field) return t('extensions.where_field', { field });
  return null;
}

/** The reason as a sentence with where it is; `null` for a reason this
 * UI does not know (from a newer service). */
function reasonText(t: Translate, reason: string | undefined, where: ProblemDetails) {
  if (!isReason(reason)) return null;
  return [t(`extensions.reason.${reason}`), whereText(t, where)]
    .filter((part) => part !== null)
    .join(' ');
}

/** The reason alone, as a field shows it (the theme editor); `null` for
 * a reason this UI does not know. */
export function reasonOnlyText(t: Translate, reason: string | undefined): string | null {
  return isReason(reason) ? t(`extensions.reason.${reason}`) : null;
}

/** Why a package or theme is not loaded, in the UI language; the
 * service's English detail for a reason this UI does not know. */
export function problemText(problem: ExtensionProblem, t: Translate): string {
  // The value of an unsupported kind is `kind`, which says nothing more.
  const where = problem.code === 'kind_unsupported' ? { file: problem.file } : problem;
  return reasonText(t, problem.code, where) ?? problem.detail;
}

/** The text of a refused upload, choice or change of a theme: the code's
 * text, the area a choice was refused for, and the reason with its file
 * and value where the service gives them. */
export function extensionErrorText(error: unknown, t: Translate): string {
  const text = apiErrorText(error, t);
  if (!(error instanceof ApiError)) return text;
  const { reason, file, field } = error.details;
  const area = areas.find((area) => area === field);
  const parts = [text];
  if (area !== undefined) parts.push(t('themes.area_of', { area: t(`themes.area.${area}`) }));
  const why = reasonText(t, reason, area === undefined ? { file, field } : { file });
  if (why !== null) parts.push(why);
  return parts.join(' ');
}

/** What an upload did: added a package, replaced one with the same id
 * (after asking), or kept the one there. */
export type UploadOutcome = { kind: 'added' | 'replaced'; extension: Extension } | { kind: 'kept' };

/** Uploads the package `file`; if one with its id is there already,
 * replaces it only once `askReplace` says yes. Other refusals are thrown. */
export async function uploadPackage(
  api: Pick<Api, 'uploadExtension'>,
  file: Blob,
  askReplace: () => Promise<boolean>,
): Promise<UploadOutcome> {
  try {
    return { kind: 'added', extension: await api.uploadExtension(file, false) };
  } catch (error) {
    if (!(error instanceof ApiError) || error.code !== 'extension_exists') throw error;
  }
  if (!(await askReplace())) return { kind: 'kept' };
  return { kind: 'replaced', extension: await api.uploadExtension(file, true) };
}

/** The themes whose name the UI gives in its own language. */
const builtinNames: Record<string, MessageKey> = {
  standard: 'themes.builtin.standard',
  'slotpilot-neon': 'themes.builtin.slotpilot-neon',
  'slotpilot-scanner': 'themes.builtin.slotpilot-scanner',
  'slotpilot-masters-of-the-circuit': 'themes.builtin.slotpilot-masters-of-the-circuit',
};

/** A theme's name: a built-in one's in the UI language, any other as its
 * manifest gives it. */
export function themeName(
  theme: Pick<ThemeSummary, 'id' | 'name' | 'builtin'>,
  t: Translate,
): string {
  const key = theme.builtin ? builtinNames[theme.id] : undefined;
  return key === undefined ? theme.name : t(key);
}

/** The language of the page's `lang`, English if the UI has no such one. */
export function languageOf(lang: string): Language {
  return languages.find((language) => language === lang) ?? 'en';
}

/** The themes an area may get: the standard, the built-in ones and own
 * ones without a problem, in the order of the list. */
export function themeChoices(themes: readonly ThemeSummary[]): ThemeSummary[] {
  return themes.filter((theme) => theme.problem === undefined);
}

/** The theme per area for the choice: what applies, the standard for none. */
export function choiceOf(appearance: Appearance): Record<Area, string> {
  return {
    display: appearance.display?.id ?? STANDARD_THEME,
    interface: appearance.interface?.id ?? STANDARD_THEME,
  };
}

/** The choice as the service keeps it: `null` for the standard. */
export function chosenOf(choice: Record<Area, string>): ChosenThemes {
  const stored = (id: string) => (id === STANDARD_THEME ? null : id);
  return { display: stored(choice.display), interface: stored(choice.interface) };
}

/** The areas whose chosen theme does not apply, being gone or having a
 * problem: they show the standard. */
export function unappliedAreas(appearance: Appearance): Area[] {
  return areas.filter((area) => {
    const chosen = appearance.chosen[area];
    return chosen !== null && chosen !== (appearance[area]?.id ?? null);
  });
}

/** The kinds of the parts of `extension`, each once, in the order of its
 * manifest's lists. */
export function partKinds(extension: Pick<Extension, 'parts'>): ExtensionPart['kind'][] {
  return [...new Set(extension.parts.map((part) => part.kind))];
}

/** The id of the package of the part `id` (`club` of `club/colours`); a
 * built-in theme's id (`slotpilot-neon`) is its package's. */
export function packageOf(id: string): string {
  return id.split('/')[0] ?? id;
}

/** Whether a theme's package may be deleted: not the standard or a
 * built-in one. Deleting it deletes every part of its package. */
export function mayDelete(theme: ThemeSummary): boolean {
  return !theme.builtin;
}

/** Whether a theme may be edited: one of a package made with the editor,
 * without a problem (the others may be copied). */
export function mayEdit(theme: ThemeSummary): boolean {
  return !theme.builtin && theme.own && !theme.problem;
}

/** The areas that have the theme `id` chosen. */
export function areasUsing(id: string, chosen: ChosenThemes): Area[] {
  return areas.filter((area) => chosen[area] === id);
}

/** What deleting a theme does to the areas that use it, for the question. */
export function deleteConsequence(t: Translate, used: readonly Area[]): string | undefined {
  if (used.length === 0) return undefined;
  return t(used.length > 1 ? 'themes.delete_used.both' : `themes.delete_used.${used[0]}`);
}

/** The packages none of whose parts is in the lists of themes, layouts,
 * certificate designs or plugins: packages with parts of kinds this
 * version does not load, unreadable ones and ones under an id of
 * SlotPilot's. */
export function otherPackages(
  extensions: readonly Extension[],
  themes: readonly ThemeSummary[],
  certificateDesigns: readonly CertificateDesignSummary[],
  layouts: readonly Pick<LayoutSummary, 'id'>[],
  plugins: readonly Pick<Plugin, 'id'>[],
): Extension[] {
  const listed = new Set(
    [
      ...themes.filter((theme) => !theme.builtin).map((theme) => theme.id),
      ...certificateDesigns.map((design) => design.id),
      ...layouts.map((layout) => layout.id),
      ...plugins.map((plugin) => plugin.id),
    ].map(packageOf),
  );
  return extensions.filter((extension) => !listed.has(extension.id));
}

/** The name of the certificate design `design` (as the certificate
 * settings give it): a built-in one's in the UI language, one's own as the
 * list gives it, else its id. */
export function certificateDesignName(
  design: string,
  certificateDesigns: readonly CertificateDesignSummary[],
  t: Translate,
): string {
  if (isBuiltinDesign(design)) return t(`certificates.design.${design}`);
  return certificateDesigns.find((own) => own.id === design)?.name ?? design;
}

/** What deleting the certificate design `id` changes, for the question:
 * something only if it is the design `chosen` for certificates, which then
 * falls back to the classic one. */
export function certificateDeleteConsequence(
  t: Translate,
  id: string,
  chosen: string | null,
): string | undefined {
  if (chosen !== id) return undefined;
  return t('certificate_designs.delete_chosen', { classic: t('certificates.design.classic') });
}

/** The certificate design the tab's preview shows: `shown` while it is
 * still listed without a problem, else the design `chosen` for
 * certificates if it is such a one, else the first such one; `null` if
 * there is none. */
export function previewDesign(
  certificateDesigns: readonly CertificateDesignSummary[],
  chosen: string | null,
  shown: string | null,
): string | null {
  const usable = certificateDesigns.filter((design) => design.problem === undefined);
  const listed = (id: string | null) => usable.some((design) => design.id === id);
  if (listed(shown)) return shown;
  if (listed(chosen)) return chosen;
  return usable[0]?.id ?? null;
}

/** A race view that shows the theme `id`: the first view, the TV big
 * screen. */
export function themeDisplayUrl(id: string): string {
  return `${viewPath(defaultView().id)}?theme=${encodeURIComponent(id)}`;
}
