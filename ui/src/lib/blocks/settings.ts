// The own settings of the blocks built in: their fields as a layout's form
// describes them (lib/form/described.ts), labelled with SlotPilot's texts
// in every language, as a field of a package would be, and read back from
// the values the block's interface gives (`BlockApi.options`). See
// docs/development/views.md, "The blocks of the race".

import type { FormValues, SwitchField, Text } from '../form/described';
import { languages, translate, type MessageKey } from '../i18n';

/** SlotPilot's text of `key` in every language, as a form's label. */
export function messageText(key: MessageKey): Text {
  return Object.fromEntries(languages.map((language) => [language, translate(language, key)]));
}

/** A setting of yes or no, on unless `on` is false. */
export function switchSetting(key: string, label: MessageKey, on = true): SwitchField {
  return { type: 'switch', key, label: messageText(label), default: on };
}

/** Whether the switch `key` is on in `options`; `fallback` if they hold
 * no yes or no for it. */
export function isOn(options: Readonly<FormValues>, key: string, fallback = true): boolean {
  const value = options[key];
  return typeof value === 'boolean' ? value : fallback;
}
