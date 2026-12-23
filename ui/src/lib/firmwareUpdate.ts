// How a device's page shows a firmware update of its device, from the click
// until its result: which phase it is in, how long sending still takes, and
// what the page shows meanwhile. The update has the device on a connection
// of its own, so the page has no device then; that is no failure.

import type { ControllerPage, FirmwareUpdate } from './api';
import type { Translate } from './i18n';

/** Where an update stands: the file goes to the service, the service sends
 * it to the device, which checks it, restarts with it, runs it on trial
 * and keeps it, or something went wrong. */
export type UpdatePhase =
  'uploading' | 'sending' | 'checking' | 'restarting' | 'trial' | 'done' | 'failed';

/** Whether the service is still at the update. */
export function underWay(update: Pick<FirmwareUpdate, 'state'> | null): boolean {
  return (
    update !== null &&
    (update.state === 'running' || update.state === 'restarting' || update.state === 'confirming')
  );
}

/** The phase of `update`, or of one whose file is still `uploading`; `null`
 * without one. */
export function updatePhase(
  update: Pick<FirmwareUpdate, 'state' | 'sent' | 'total'> | null,
  uploading: boolean,
): UpdatePhase | null {
  if (uploading) return 'uploading';
  switch (update?.state) {
    case 'running':
      return update.sent < update.total ? 'sending' : 'checking';
    case 'restarting':
      return 'restarting';
    case 'confirming':
      return 'trial';
    case 'done':
      return 'done';
    case 'failed':
      return 'failed';
    default:
      return null;
  }
}

/** How much of the image is sent, in whole percent; 100 only once all is. */
export function sentPercent(update: Pick<FirmwareUpdate, 'sent' | 'total'>): number {
  return update.total === 0 ? 0 : Math.floor((update.sent * 100) / update.total);
}

/** A time left as people say it: in minutes from a minute and a half, else
 * in steps of five seconds. */
export function aboutLeft(seconds: number, t: Translate): string {
  return seconds >= 90
    ? t('controller_page.firmware.left_min', { minutes: Math.round(seconds / 60) })
    : t('controller_page.firmware.left_s', { seconds: Math.max(5, Math.ceil(seconds / 5) * 5) });
}

/** What a device's page shows below its head besides the update:
 * the device with its tabs; `nothing`, while the update says all there is;
 * that it loads; that the race's connection comes back after the update;
 * or why there is no device. */
export type PageContent =
  'device' | 'nothing' | 'loading' | 'reconnecting' | 'old_firmware' | 'not_connected' | 'no_osrp';

export interface PageState {
  /** The page as last read; `null` before, or when it could not be. */
  page: Pick<ControllerPage, 'device' | 'state' | 'kind' | 'old_firmware'> | null;
  /** The last update, of whichever device. */
  update: FirmwareUpdate | null;
  /** The file of an update of this device goes to the service. */
  uploading: boolean;
  /** This page showed the update while it was under way. */
  followed: boolean;
  /** Reading the page failed. */
  failed: boolean;
  /** The firmware tab is chosen. */
  firmwareTab: boolean;
}

/** What the page of a device shows. */
export function pageShows({ page, update, uploading, followed, failed, firmwareTab }: PageState): {
  content: PageContent;
  update: boolean;
  error: boolean;
} {
  const own = update !== null && update.this_device && update.state !== 'idle';
  const going = own && underWay(update);
  const device = page !== null && page.device !== null;
  return {
    content: contentOf(page, going, followed && own),
    // A result from before this page was opened only where it is looked for.
    update:
      uploading ||
      (own && (going || followed || (device ? firmwareTab : update.state === 'failed'))),
    // The break an update makes is no failure.
    error: failed && !going,
  };

  function contentOf(shown: PageState['page'], busy: boolean, ended: boolean): PageContent {
    if (busy) return 'nothing';
    if (shown === null) return failed ? 'nothing' : 'loading';
    if (shown.device !== null) return 'device';
    if (shown.state === 'updating' || (ended && shown.state === 'connecting')) {
      return 'reconnecting';
    }
    if (shown.old_firmware) return 'old_firmware';
    return shown.kind.startsWith('osrp_') ? 'not_connected' : 'no_osrp';
  }
}
