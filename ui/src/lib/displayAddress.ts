// Which address the links and QR codes of the view chooser carry: the
// address displays reach the service at (`/api/display-address`) where the
// page's own would not do, else the page's own.

import type { DisplayAddress, NoDisplayAddress } from './api';

/** Whether `hostname` (as `location.hostname` gives it) names this machine
 * only: `localhost`, `127.*` or `::1`. Phones cannot reach such an
 * address. */
export function isLoopbackHost(hostname: string): boolean {
  const host = hostname.toLowerCase().replace(/^\[(.*)\]$/, '$1');
  return (
    host === 'localhost' ||
    host.endsWith('.localhost') ||
    /^127\.\d+\.\d+\.\d+$/.test(host) ||
    host === '::1' ||
    host === '0:0:0:0:0:0:0:1'
  );
}

/** Where the links point and why. */
export type LinkBase =
  /** The address administrators fixed. */
  | { kind: 'fixed'; origin: string }
  /** The address the service worked out, since the page is open on the
   * service's own machine. */
  | { kind: 'automatic'; origin: string }
  /** The page's own address. */
  | { kind: 'page'; origin: string }
  /** The page's own address on the service's machine, which phones cannot
   * reach, as the service found no other (`reason`). */
  | { kind: 'unreachable'; origin: string; reason: NoDisplayAddress };

/** Where the links of a page at `page` point: the fixed address always, the
 * one worked out when the page is open on a loopback address, else the
 * page's own. `display` is `null` while it is not known. */
export function linkBase(
  page: { origin: string; hostname: string },
  display: DisplayAddress | null,
): LinkBase {
  if (display?.source === 'fixed' && display.address !== null) {
    return { kind: 'fixed', origin: display.address };
  }
  if (display === null || !isLoopbackHost(page.hostname)) {
    return { kind: 'page', origin: page.origin };
  }
  if (display.address !== null) return { kind: 'automatic', origin: display.address };
  return { kind: 'unreachable', origin: page.origin, reason: display.reason ?? 'no_network' };
}
