// The plugins tab of the extensions page (PluginsTab.svelte, with the
// question before the plugins of a package are approved in
// PluginApproval.svelte): what the tab offers at the width of the screen (a
// phone only looks: the list, on and off and the log; the settings need a
// wider screen), what a plugin brings (its views and blocks, named in the
// page's language) and the rights it asks for, its settings as a form and
// what saving them sends, a refusal of a value told at its field, the log as
// it grows while it is open, letting a plugin run, and the offer to approve
// the plugins of a package just uploaded (marking, after a replace that
// withdrew the approval, what the new version asks for beyond it). See
// docs/development/ui.md, "The plugins tab".

import { limits } from './limits';
import {
  ApiError,
  type Api,
  type ApprovalWithdrawn,
  type Plugin,
  type Extension,
  type PluginLogEntry,
  type PluginRole,
  type PluginSettingValues,
} from './api';
import type { UploadOutcome } from './extensions';
import {
  allFields,
  formResult,
  problemText,
  textIn,
  type DescribedField,
  type FormDescription,
  type FormValues,
  type ProblemCode,
} from './form/described';
import type { MessageKey, Translate } from './i18n';
import { canEditAt } from './layoutEditor';

/** How often an open log asks for new entries, in ms. */
export const LOG_POLL_MS = 2000;

/** The entries of a log the service keeps, and so the tab too. */
export const LOG_ENTRIES = 1000;

/** The longest text of a field without a `max_length` of its own, as the
 * service takes it (`form::MAX_LENGTH`). */
const MAX_TEXT_LENGTH = limits.plugin_text_length;

/** Whether a screen `width` CSS pixels wide changes the settings of
 * plugins. */
export const mayChangeAt = (width: number) => canEditAt(width);

/** What a row of the list offers besides switching the plugin on and
 * off, which every screen does. Export and delete go by package, on the
 * Installed tab. */
export type PluginAction = 'settings' | 'log';

/** The form of a plugin's own settings; none for one with a problem. The
 * service checks it as `described.ts` reads it. */
export function settingsForm(plugin: Pick<Plugin, 'plugin'>): FormDescription {
  return (plugin.plugin?.settings ?? []) as unknown as FormDescription;
}

/** The actions of the row of `plugin` on a screen `width` CSS pixels wide,
 * in the order of the buttons: settings only for a plugin with a form and
 * no problem. */
export function pluginActions(
  plugin: Pick<Plugin, 'plugin' | 'problem'>,
  width: number,
): PluginAction[] {
  const wide = mayChangeAt(width);
  const actions: PluginAction[] = [];
  if (wide && canSwitchOn(plugin) && allFields(settingsForm(plugin)).length > 0) {
    actions.push('settings');
  }
  actions.push('log');
  return actions;
}

/** Whether a plugin may be switched on: one the service can read, so its
 * views and blocks can be named before. Switching off is always offered. */
export function canSwitchOn(plugin: Pick<Plugin, 'plugin' | 'problem'>): boolean {
  return plugin.problem === undefined && plugin.plugin !== null;
}

/** The titles of the views and blocks a plugin brings, in `language`. */
export function brought(
  plugin: Pick<Plugin, 'plugin'>,
  language: string,
): { views: string[]; blocks: string[] } {
  return {
    views: (plugin.plugin?.views ?? []).map((view) => textIn(view.title, language)),
    blocks: (plugin.plugin?.blocks ?? []).map((block) => textIn(block.title, language)),
  };
}

/** The values to send for the form's values: those given, the empty ones
 * left out so that their defaults apply (the kinds of a plugin's form hold
 * texts, numbers and switches only). */
export function settingsToSend(
  description: FormDescription,
  values: FormValues,
): PluginSettingValues {
  const sent: PluginSettingValues = {};
  for (const [key, value] of Object.entries(formResult(description, values))) {
    if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean') {
      sent[key] = value;
    }
  }
  return sent;
}

/** The reasons of the service that the form's own words tell. */
const FORM_REASONS = [
  'required',
  'too_long',
  'not_a_number',
  'below_min',
  'above_max',
  'step',
  'not_hex',
  'no_opacity',
  'unknown_choice',
] as const satisfies readonly ProblemCode[];

type FormReason = (typeof FORM_REASONS)[number];

function isFormReason(reason: string | undefined): reason is FormReason {
  return (FORM_REASONS as readonly string[]).includes(reason ?? '');
}

/** The numbers the text of `reason` names, from the field; `null` where
 * the field has none (the form changed meanwhile). */
function reasonParams(
  reason: FormReason,
  field: DescribedField | undefined,
): Record<string, number> | null {
  const number = field?.type === 'number' ? field : undefined;
  const limit = (value: number | undefined, name: string) =>
    value === undefined ? null : { [name]: value };
  switch (reason) {
    case 'too_long':
      if (field?.type !== 'text') return null;
      return { max: field.max_length ?? MAX_TEXT_LENGTH };
    case 'below_min':
      return limit(number?.min, 'min');
    case 'above_max':
      return limit(number?.max, 'max');
    case 'step':
      return limit(number?.step, 'step');
    default:
      return {};
  }
}

/** A value of the settings the service did not take
 * (`plugin_settings_invalid`), as its field shows it: the key and the
 * reason in the words of the form (`form.problem.<code>`), or of the tab
 * for a value of the wrong kind and a key the form has not; `null` for any
 * other error. */
export function settingsRefusal(
  error: unknown,
  description: FormDescription,
  t: Translate,
  language: string,
): { field: string; text: string } | null {
  if (!(error instanceof ApiError) || error.code !== 'plugin_settings_invalid') return null;
  const { field, reason } = error.details;
  if (field === undefined) return null;
  if (reason === 'wrong_type' || reason === 'unknown_key') {
    return { field, text: t(`plugins.problem.${reason}`) };
  }
  const described = allFields(description).find((each) => each.key === field);
  const params = isFormReason(reason) ? reasonParams(reason, described) : null;
  if (!isFormReason(reason) || params === null) {
    return { field, text: t('api_error.plugin_settings_invalid') };
  }
  return { field, text: problemText(t, language, { code: reason, params }) };
}

/** The number of the last entry, which the next question asks after. */
export function logAfter(entries: readonly PluginLogEntry[]): number | undefined {
  return entries.at(-1)?.n;
}

/** The log with the entries that came, each once, keeping the last
 * `max`. */
export function appendLog(
  entries: readonly PluginLogEntry[],
  fresh: readonly PluginLogEntry[],
  max = LOG_ENTRIES,
): PluginLogEntry[] {
  const last = logAfter(entries) ?? 0;
  return [...entries, ...fresh.filter((entry) => entry.n > last)].slice(-max);
}

/** Where in a file of the plugin an entry is about, `file:line:column` as
 * far as it says; `null` for none. */
export function logPlace(entry: Pick<PluginLogEntry, 'file' | 'line' | 'column'>): string | null {
  if (entry.file === undefined) return null;
  if (entry.line === undefined) return entry.file;
  if (entry.column === undefined) return `${entry.file}:${entry.line}`;
  return `${entry.file}:${entry.line}:${entry.column}`;
}

/** What a plugin asks for beyond the approval its package lost when it
 * was replaced: it is new, or it asks for more rights. */
export type ApprovalChange = 'new' | 'more_rights';

/** A plugin as the question before its package is approved names it:
 * its name, the titles of its views and blocks in `language`, the rights
 * it asks for (`null` for one the service cannot read) and what it asks
 * for beyond a withdrawn approval (`null` for nothing, or none
 * withdrawn). */
export interface ApprovalItem {
  name: string;
  views: string[];
  blocks: string[];
  role: PluginRole | null;
  change: ApprovalChange | null;
}

/** The plugins of a package as the question before it is approved names
 * them, in the order given, marked by `withdrawn` (what the upload that
 * withdrew the approval named). */
export function approvalItems(
  plugins: readonly Plugin[],
  language: string,
  withdrawn: ApprovalWithdrawn | null = null,
): ApprovalItem[] {
  const changeOf = (id: string): ApprovalChange | null => {
    if (withdrawn?.new_plugins.includes(id)) return 'new';
    if (withdrawn?.more_rights.includes(id)) return 'more_rights';
    return null;
  };
  return plugins.map((plugin) => ({
    name: plugin.name,
    ...brought(plugin, language),
    role: plugin.plugin?.role ?? null,
    change: changeOf(plugin.id),
  }));
}

/** Whether the plugin runs: it is on and its package's plugins are
 * approved. */
export function runs(plugin: Pick<Plugin, 'enabled' | 'approved'>): boolean {
  return plugin.enabled && plugin.approved;
}

/** Lets `plugin` run once the administrator said yes to its package: the
 * question named every plugin of it, so approving lets those of them that
 * are on run too. Switches it on if it is off. */
export async function letRun(
  api: Pick<Api, 'setExtensionEnabled' | 'setExtensionApproval'>,
  plugin: Plugin,
): Promise<void> {
  if (!plugin.approved) await api.setExtensionApproval(plugin.package, true);
  if (!plugin.enabled) await api.setExtensionEnabled(plugin.id, true);
}

/** What the offer to approve a package's plugins did: approved them, left
 * them waiting, or asked nothing as they are approved already or none can
 * be used. */
export type SwitchOnOutcome = 'on' | 'off' | 'already' | 'unusable';

/** Offers to approve the plugins of the package an upload added or
 * replaced: asks (`ask`, the question with every plugin of the package,
 * what it brings and the hint that its code runs with the login of whoever
 * looks) and approves them only on yes. A new plugin is on, so it then
 * runs. A replaced package keeps its approval unless it asks for more;
 * then the service withdrew it, and `ask` gets what it named, to mark the
 * plugins. `null` for an upload that brought no plugin. */
export async function offerApproval(
  api: Pick<Api, 'plugins' | 'setExtensionApproval'>,
  outcome: UploadOutcome,
  ask: (
    extension: Extension,
    plugins: Plugin[],
    withdrawn: ApprovalWithdrawn | null,
  ) => Promise<boolean>,
): Promise<SwitchOnOutcome | null> {
  if (outcome.kind === 'kept') return null;
  const { extension } = outcome;
  if (!extension.parts.some((part) => part.kind === 'plugin')) return null;
  if (extension.plugins_approved) return 'already';
  const plugins = (await api.plugins()).filter((plugin) => plugin.package === extension.id);
  if (!plugins.some(canSwitchOn)) return 'unusable';
  if (!(await ask(extension, plugins, extension.approval_withdrawn ?? null))) return 'off';
  await api.setExtensionApproval(extension.id, true);
  return 'on';
}

/** What the notice after an upload adds about the package's plugins:
 * that they run, that they wait for approval, or that they wait because
 * the new version asks for more than was approved (the service withdrew
 * the approval); `null` for nothing to say. */
export function approvalNotice(
  outcome: UploadOutcome,
  switched: SwitchOnOutcome | null,
): MessageKey | null {
  if (outcome.kind === 'kept') return null;
  if (switched === 'on' || switched === 'already') return 'plugins.uploaded_on';
  const withdrawn = outcome.extension.approval_withdrawn !== undefined;
  if (withdrawn && (switched === 'off' || switched === 'unusable')) {
    return 'plugins.uploaded_withdrawn';
  }
  if (switched === 'off') return 'plugins.uploaded_off';
  return null;
}
