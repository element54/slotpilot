// Keyboard shortcuts of race control. Only commands that cannot lose a
// race have one: Enter starts (also the next run or heat), Escape pauses
// (as chaos does, and calls a countdown off), the space bar pauses and
// resumes. Ending, discarding and restarting stay on their buttons.

import type { RaceCommand } from './protocol';

/** What a shortcut does: a command, or show the list of shortcuts. */
type Shortcut = RaceCommand | 'help';

/** A key as the help and the buttons name it. */
export type ShortcutKey = 'enter' | 'escape' | 'space';

/** The shortcut of `key` while `offered` commands are on the buttons. */
export function shortcutFor(key: string, offered: readonly RaceCommand[]): Shortcut | null {
  const ifOffered = (command: RaceCommand) => (offered.includes(command) ? command : null);
  switch (key) {
    case '?':
      return 'help';
    case 'Enter':
      return ifOffered('start');
    case 'Escape':
      return ifOffered('pause');
    case ' ':
      return ifOffered('pause') ?? ifOffered('resume');
    default:
      return null;
  }
}

/** The keys that give `command`, to show on its button. */
export function keysOf(command: RaceCommand): ShortcutKey[] {
  switch (command) {
    case 'start':
      return ['enter'];
    case 'pause':
      return ['space', 'escape'];
    case 'resume':
      return ['space'];
    default:
      return [];
  }
}

/** The element a key goes to, as far as shortcuts care. */
interface KeyTarget {
  tagName?: string;
  isContentEditable?: boolean;
}

/** Whether `target` is a field, which takes every key. */
export function isField(target: KeyTarget | null): boolean {
  if (!target) return false;
  return (
    ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName ?? '') ||
    target.isContentEditable === true
  );
}

/** Whether `target` uses `key` itself, so it is no shortcut: fields take
 * every key, and focused buttons and links click on Enter and space. */
export function usesKey(target: KeyTarget | null, key: string): boolean {
  if (isField(target)) return true;
  return (key === 'Enter' || key === ' ') && ['BUTTON', 'A'].includes(target?.tagName ?? '');
}

/** Takes the focus from the button `click` hit by mouse or finger, so that
 * the next space bar pauses and does not press it again; pressed by the
 * keyboard (no `detail`) it keeps it. Heard on the way down (`capture`), so
 * that a question the button asks gives it no focus back either. Whether it
 * did. */
export function releaseFocus(click: Pick<MouseEvent, 'detail' | 'target'>): boolean {
  if (click.detail === 0) return false;
  const button = (click.target as Element | null)?.closest<HTMLElement>('button');
  button?.blur();
  return button != null;
}
