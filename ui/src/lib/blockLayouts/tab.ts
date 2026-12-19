// The layouts tab of the extensions page (LayoutsTab.svelte): the layouts
// of one's own as listed, each with its layout for its sketch; what the tab
// offers at the width of the screen (a phone only looks: the list, a
// preview, on and off and export; making, copying, editing and deleting
// need a wider screen); the views built in that may be copied as a layout
// of one's own (those made of blocks); what making a new layout, a copy or
// the copy of a view built in sends; and what the preview of a layout can
// show. See docs/development/ui.md, "The layouts tab".

import type { Api, LayoutSummary, NewLayout } from '../api';
import { labelText, type Label, type Language, type Translate } from '../i18n';
import { builtinDraft, canEditAt, copyName, layoutChange, MAX_NAME } from '../layoutEditor';
import { viewEntries, viewEntry, type ViewEntry, type ViewId } from '../views/directory';
import type { BuiltinLayout } from './builtin';
import type { LayoutFile } from './format';
import { readLayout } from './validate';

/** A layout of the list, with its layout for the sketch: `null` for one
 * with a problem, or one that could not be read. */
export interface ListedLayout extends LayoutSummary {
  layout: LayoutFile | null;
}

/** The layouts of the packages (`GET /api/layouts`), each usable one with
 * its layout (`GET /api/layouts/{package}/{part}`); one that cannot be read (deleted
 * meanwhile, or of a form this UI does not know) has none. */
export async function loadLayouts(api: Pick<Api, 'layouts' | 'layout'>): Promise<ListedLayout[]> {
  const layouts = await api.layouts();
  return Promise.all(
    layouts.map(async (summary) => {
      if (summary.problem !== undefined) return { ...summary, layout: null };
      const layout = await api.layout(summary.id).then(
        (detail) => readLayout(detail.layout),
        () => null,
      );
      return { ...summary, layout };
    }),
  );
}

/** Whether a screen `width` CSS pixels wide makes layouts: new ones and
 * copies of views built in. */
export const mayMakeAt = (width: number) => canEditAt(width);

/** What a row of the list offers besides switching the layout on and off,
 * which every screen does. */
export type LayoutAction = 'preview' | 'edit' | 'copy' | 'export' | 'delete';

/** The actions of the row of `layout` on a screen `width` CSS pixels wide,
 * in the order of the buttons; `edit` only where the page has an editor
 * and for a layout of a package made with it (one of an uploaded package
 * is copied). A layout with a problem can be neither shown, edited nor
 * copied. */
export function layoutActions(
  layout: Pick<ListedLayout, 'problem' | 'layout' | 'own'>,
  width: number,
  editor: boolean,
): LayoutAction[] {
  const usable = layout.problem === undefined && layout.layout !== null;
  const wide = canEditAt(width);
  const actions: LayoutAction[] = [];
  if (usable) actions.push('preview');
  if (usable && wide && editor && layout.own) actions.push('edit');
  if (usable && wide) actions.push('copy');
  actions.push('export');
  if (wide) actions.push('delete');
  return actions;
}

/** A view built in that may be copied as a layout of one's own. */
export interface LayoutTemplate {
  id: ViewId;
  title: Label;
  layout: BuiltinLayout;
}

/** The views built in that are made of blocks (their entry has a
 * `layout`), in the order of the directory. */
export function layoutTemplates(entries: readonly ViewEntry[] = viewEntries()): LayoutTemplate[] {
  return entries.flatMap((entry) =>
    entry.layout === null ? [] : [{ id: entry.id, title: entry.names.title, layout: entry.layout }],
  );
}

/** The name of a copy of `name`, shortened so that it keeps the longest
 * name the service takes. */
function copyNamed(t: Translate, name: string): string {
  const characters = Array.from(name);
  const over = Array.from(copyName(t, name)).length - MAX_NAME;
  if (over <= 0) return copyName(t, name);
  return copyName(t, characters.slice(0, characters.length - over).join(''));
}

/** A new layout: the service starts it on the starter layout. */
export function newLayout(t: Translate): NewLayout {
  return { name: t('layouts.new_name') };
}

/** A copy of the layout of one's own `layout`, with its images. */
export function copyOfLayout(t: Translate, layout: Pick<LayoutSummary, 'id' | 'name'>): NewLayout {
  return { name: copyNamed(t, layout.name), copy_of: layout.id };
}

/** A copy of the view built in `template` as a layout of one's own: its
 * layout alone, drawn as a grid (`builtinDraft`). */
export function templateCopy(t: Translate, language: Language, template: LayoutTemplate) {
  const name = copyNamed(t, labelText(template.title, t, language));
  return layoutChange(builtinDraft(template.layout, name)) satisfies NewLayout;
}

/** What the preview of a layout shows: the race view displays show for it
 * (`live`), or why it shows none: it is off, it has a problem, or displays
 * do not have it yet (the list of views follows a change a moment later). */
export type LayoutPreview =
  { kind: 'live'; view: ViewId } | { kind: 'off' } | { kind: 'problem' } | { kind: 'waiting' };

/** The preview of `layout`; `entryOf` finds the view displays know. */
export function layoutPreview(
  layout: Pick<ListedLayout, 'id' | 'enabled' | 'problem' | 'layout'>,
  entryOf: (id: ViewId) => Pick<ViewEntry, 'kind'> | null = viewEntry,
): LayoutPreview {
  if (layout.problem !== undefined || layout.layout === null) return { kind: 'problem' };
  if (!layout.enabled) return { kind: 'off' };
  return entryOf(layout.id)?.kind === 'layout'
    ? { kind: 'live', view: layout.id }
    : { kind: 'waiting' };
}
