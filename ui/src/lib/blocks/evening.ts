// The block `evening`: where the race evening under way stands, as the
// screen between its sections shows it (EveningScreen.svelte,
// lib/evening.ts): what comes next, and every section with its state. The
// sections driven may be left out.

import { planOf, type PlanStep, type SnapshotEvening } from '../evening';
import type { FormDescription, FormValues } from '../form/described';
import type { Translate } from '../i18n';
import { isOn, switchSetting } from './settings';

/** Its own settings: the line of what comes next, and the sections
 * driven. */
export const eveningSettings: FormDescription = [
  switchSetting('next', 'blocks.evening.next'),
  switchSetting('done', 'blocks.evening.done'),
];

/** The sections shown of `evening`; none without an evening. */
export function eveningSteps(
  evening: SnapshotEvening | undefined,
  options: Readonly<FormValues>,
  t: Translate,
): PlanStep[] {
  if (!evening) return [];
  const done = isOn(options, 'done');
  return planOf(evening, t).filter((step) => done || step.status !== 'done');
}
