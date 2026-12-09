// Before the first administrator exists, the app shows nothing but the
// page that creates them: no race control, no race views, no menu.

import type { Me } from './api';

/** Whether the service still waits for its first administrator. If it does
 * not answer, the app opens as usual and says so itself. */
export async function needsSetup(me: () => Promise<Me>): Promise<boolean> {
  try {
    return (await me()).state === 'setup';
  } catch {
    return false;
  }
}
