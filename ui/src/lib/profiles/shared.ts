// What the track and race profile forms share: a profile as the service
// lists it, a form's problems, number fields and times.

import type { components } from '../api-types';
import type { MessageKey, Params } from '../i18n';

export type Schemas = components['schemas'];

/** A profile as the service lists it: its id and its file. */
export interface Profile<File> {
  id: string;
  profile: File;
  /** A track profile's logo: its address, `null` without one. */
  logo?: string | null;
}

/** A form field holding a number; `null` while empty. */
export type NumberField = number | null;

/** What is wrong with a form, as a text in the UI language. A warning
 * is shown but does not keep the form from being saved. */
export interface Problem {
  key: MessageKey;
  params?: Params;
  warning?: true;
}

/** The problems that keep a form from being saved: all but warnings. */
export function blocking(problems: Problem[]): Problem[] {
  return problems.filter((problem) => !problem.warning);
}

/** Seconds rounded to milliseconds, as the service keeps them. */
export function roundSeconds(seconds: number): number {
  return Math.round(seconds * 1000) / 1000;
}

/** Whether `value` is a time the service accepts: at least 1 ms. */
export function positiveSeconds(value: NumberField): value is number {
  return value !== null && Number.isFinite(value) && Math.round(value * 1000) >= 1;
}

export function wholeAtLeastOne(value: NumberField): value is number {
  return value !== null && Number.isInteger(value) && value >= 1;
}

export const minutes = (seconds: number) => seconds / 60;
export const seconds = (minutes: number) => roundSeconds(minutes * 60);
