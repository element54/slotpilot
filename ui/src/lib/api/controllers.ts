// Controllers and the track: OSRP devices with their settings and
// firmware, serial ports, Bluetooth LE, diagnostics and the connector test.

import type { Schemas } from './schemas';

/** The kinds of controller a track profile, the connector test or the OSRP
 * devices page can name. */
export type ControllerKind = Schemas['ControllerKind'];

/** How an OSRP device is reached. */
export type Transport = Schemas['Transport'];

/** An OSRP device found on the network. */
export type OsrpDevice = Schemas['OsrpDevice'];
export type BleSearch = Schemas['BleSearch'];

/** The search for Carrera Control Units over Bluetooth LE. */
export type CarreraCuSearch = Schemas['CarreraCuSearch'];
export type BleDevice = Schemas['BleDevice'];
/** A serial port of the service machine, with what its USB descriptors
 * say. */
export type SerialPort = Schemas['SerialPort'];
export type ServiceHost = Schemas['ServiceHost'];
export type UsbDevice = Schemas['UsbDevice'];

/** A track profile's `controller`: the kind of controller and how it is
 * reached. */
export type TrackController = Exclude<
  TrackConnectionFile,
  { kind: 'legacy_arduino_due' | 'legacy_usb_box' }
>;
/** The same as a file may hold it, with the kinds of versions up to 0.2.0
 * (`currentConnection` turns them into the new ones). */
export type TrackConnectionFile = Schemas['TrackProfileController'];

/** The connector to test: the connection as a track profile's device names
 * it, optionally the profile's device it is, and `lanes` with the simulator
 * only. */
export type ConnectorTestSpec = Schemas['ConnectorTestStart'];

/** A log entry with its `seq` and the host time since the test started
 * (`since_start_ms`, for reading the log only). */
export type ConnectorLogEntry = Schemas['LogEntry'];

/** The pins of a device as last seen; `seen_at_s`: when it was connected
 * or asked for them last, in seconds since the Unix epoch. */
export type KnownPins = Schemas['KnownPinsDto'];

/** The pins a device named when asked for them, with its firmware. */
export type DevicePins = Schemas['DevicePins'];

/** How the connector test stands; `next` is the `seq` to ask for next. */
export type ConnectorTestStatus = Schemas['TestStatus'];

/** What the page for testing the track profile shows. */
export type TrackDiagnostics = Schemas['Diagnostics'];
/** A device of the track profile on that page; only a connected one has a
 * clock, levels and information. */
export type DeviceDiagnostics = Schemas['DeviceDiagnosticsDto'];

/** A lamp of a start light by its place (`red_1`, `green`, `amber_3`, …):
 * one lit alone for a test, or one a light at the track has wired. */
export type Lamp = Schemas['Lamp'];

/** The controller of the chosen track profile and its OSRP device, as the
 * controller page shows them. */
export type ControllerPage = Schemas['ControllerPage'];
export type ControllerDevice = Schemas['ControllerDevice'];
export type FoundDevice = Schemas['FoundDevice'];
/** A setting of an OSRP device, as the device describes it. */
export type ControllerSetting = Schemas['ControllerSetting'];
/** What a firmware image is, held against the connected device. */
export type FirmwareCheck = Schemas['FirmwareCheck'];
/** How the firmware update stands. */
export type FirmwareUpdate = Schemas['FirmwareUpdate'];

/** A display's measurements summed up, in ms. */
export type DisplayLatency = Schemas['DisplayLatency'];

/** `path` about the found device `device` (its `link`), or about the
 * track profile's device for `null`; with the query parameters `more`. */
export function withDevice(
  path: string,
  device: string | null,
  more: Record<string, string> = {},
): string {
  const query = new URLSearchParams({ ...(device ? { device } : {}), ...more }).toString();
  return query ? `${path}?${query}` : path;
}
