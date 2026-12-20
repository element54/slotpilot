// Controllers and the track: OSRP devices with their settings and
// firmware, serial ports, Bluetooth LE, diagnostics and the connector test.

import type { Schemas } from './schemas';
import { ServiceApi } from './service';

/** The kinds of controller a track profile, the connector test or the OSRP
 * devices page can name. */
export type ControllerKind = Schemas['ControllerKind'];

/** How an OSRP device is reached. */
export type Transport = Schemas['Transport'];

/** An OSRP device found on the network. */
export type OsrpDevice = Schemas['OsrpDevice'];
export type BleSearch = Schemas['BleSearch'];
export type BleDevice = Schemas['BleDevice'];
/** A serial port of the service machine, with what its USB descriptors
 * say. */
export type SerialPort = Schemas['SerialPort'];
export type ServiceHost = Schemas['ServiceHost'];
export type UsbDevice = Schemas['UsbDevice'];

/** A track profile's `controller`: the kind of controller and how it is
 * reached. */
export type TrackController = Schemas['TrackProfileController'];

/** The connector to test: the connection as a track profile's device names
 * it, optionally the profile's device it is, and `lanes` with the simulator
 * only. */
export type ConnectorTestSpec = Schemas['ConnectorTestStart'];

/** A log entry with its `seq` and the host time since the test started
 * (`since_start_ms`, for reading the log only). */
export type ConnectorLogEntry = Schemas['LogEntry'];

/** The pins of a device as last seen; `seen_at_s`: when it was connected
 * last, in seconds since the Unix epoch. */
export type KnownPins = Schemas['KnownPinsDto'];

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

export class ControllersApi extends ServiceApi {
  trackDiagnostics(): Promise<TrackDiagnostics> {
    return this.request('GET', '/api/diagnostics/track');
  }

  /** Switches measuring how long passes take to show on or off.
   * Administrators only. */
  switchLatency(on: boolean): Promise<void> {
    return this.request('PUT', '/api/diagnostics/latency', {
      on,
    } satisfies Schemas['LatencySwitch']);
  }

  /** Forgets how long passes took to show. Administrators only. */
  clearLatency(): Promise<void> {
    return this.request('DELETE', '/api/diagnostics/latency');
  }

  /** Switches a lane's relay (`lane` counting from 0) to test the wiring;
   * in setup only. */
  testLanePower(lane: number, on: boolean): Promise<TrackDiagnostics> {
    return this.request('POST', '/api/diagnostics/track/power', {
      lane,
      on,
    } satisfies Schemas['LanePower']);
  }

  /** Lights one lamp of the LED start light `device` alone to test which
   * LEDs it has, or with `null` none; in setup only. */
  testStartLight(device: string, lamp: Lamp | null): Promise<TrackDiagnostics> {
    return this.request('POST', '/api/diagnostics/track/lights', {
      device,
      lamp,
    } satisfies Schemas['LampTest']);
  }

  /** The controller of the chosen track profile and its OSRP device, with
   * its settings read afresh (with `brief`, only what is known without
   * asking the device, e.g. for a list); or, with `device` (a found
   * device's `link`), that device through a session of its own, opened
   * now if need be. Administrators. */
  controllerPage(device: string | null = null, brief = false): Promise<ControllerPage> {
    return this.request(
      'GET',
      withDevice('/api/controller', device, brief ? { brief: 'true' } : {}),
    );
  }

  /** The OSRP devices found without connecting to any (USB serial ports,
   * the network's announcements, the last Bluetooth LE search).
   * Administrators. */
  foundControllers(): Promise<FoundDevice[]> {
    return this.request('GET', '/api/controller/devices');
  }

  /** Changes settings of the OSRP device together; whether some wait for
   * a restart. Administrators, in setup only. */
  async changeControllerSettings(
    changes: Record<string, string>,
    device: string | null = null,
  ): Promise<boolean> {
    const changed: Schemas['SettingsChanged'] = await this.request(
      'PUT',
      withDevice('/api/controller/settings', device),
      { changes } satisfies Schemas['SettingChanges'],
    );
    return changed.restart;
  }

  /** What a firmware image is, held against the OSRP device. */
  checkFirmware(image: Blob, device: string | null = null): Promise<FirmwareCheck> {
    return this.send('POST', withDevice('/api/controller/firmware/check', device), {
      headers: { 'Content-Type': 'application/octet-stream' },
      body: image,
    });
  }

  /** Begins updating the OSRP device with `image` over its serial link;
   * `firmwareUpdate` follows it until the device kept the new firmware.
   * Administrators, in setup only. */
  updateFirmware(image: Blob, version: string | null, device: string | null = null): Promise<void> {
    const query = new URLSearchParams();
    if (version) query.set('version', version);
    if (device) query.set('device', device);
    const text = query.toString();
    return this.send('POST', `/api/controller/firmware${text ? `?${text}` : ''}`, {
      headers: { 'Content-Type': 'application/octet-stream' },
      body: image,
    });
  }

  /** How the firmware update stands. */
  firmwareUpdate(): Promise<FirmwareUpdate> {
    return this.request('GET', '/api/controller/firmware');
  }

  /** Names the OSRP device (empty for none). Administrators, in setup
   * only. */
  nameController(name: string, device: string | null = null): Promise<void> {
    return this.request('PUT', withDevice('/api/controller/name', device), {
      name,
    } satisfies Schemas['ControllerName']);
  }

  /** Restarts the OSRP device. Administrators, in setup only. */
  restartController(device: string | null = null): Promise<void> {
    return this.request('POST', withDevice('/api/controller/restart', device));
  }

  /** Which devices that are part of the machine itself the service could
   * connect to: whether it runs on a Raspberry Pi with its GPIO pins. */
  serviceHost(): Promise<ServiceHost> {
    return this.request('GET', '/api/diagnostics/host');
  }

  /** The serial ports of the service machine (USB first), each with what
   * its USB descriptors say and, on Linux, followed by its stable links in
   * `/dev/serial/by-id`; listed, never opened. */
  serialPorts(): Promise<SerialPort[]> {
    return this.request('GET', '/api/diagnostics/ports');
  }

  /** The OSRP devices found on the network so far; the first call starts
   * looking, so ask again a moment later. */
  osrpDevices(): Promise<OsrpDevice[]> {
    return this.request('GET', '/api/diagnostics/osrp');
  }

  /** The last search for OSRP devices over Bluetooth LE, and whether one
   * runs. */
  bleSearch(): Promise<BleSearch> {
    return this.request('GET', '/api/diagnostics/ble');
  }

  /** Starts a search for OSRP devices over Bluetooth LE (a few seconds);
   * refused while a run is under way. */
  startBleSearch(): Promise<void> {
    return this.request('POST', '/api/diagnostics/ble');
  }

  /** The pins a device named when it was last connected, by its uid or
   * as the device a track profile connected to last; `null` if unknown. */
  knownPins(query: { track: string } | { device: string }): Promise<KnownPins | null> {
    return this.request('GET', `/api/diagnostics/pins?${new URLSearchParams(query)}`);
  }

  /** How the connector test stands, with the log from `after` on. */
  connectorTest(after: number): Promise<ConnectorTestStatus> {
    return this.request('GET', `/api/diagnostics/connector?after=${after}`);
  }

  /** Starts a connector test; in setup only. */
  startConnectorTest(spec: ConnectorTestSpec): Promise<void> {
    return this.request('POST', '/api/diagnostics/connector', spec);
  }

  stopConnectorTest(): Promise<void> {
    return this.request('DELETE', '/api/diagnostics/connector');
  }

  /** Whether the test logs raw bytes from now on. */
  connectorTestRaw(on: boolean): Promise<void> {
    return this.request('PUT', '/api/diagnostics/connector/raw', {
      on,
    } satisfies Schemas['RawLogging']);
  }

  /** Sets every output of the controller under test (`null`: hands them
   * back). */
  connectorTestOutputs(outputs: boolean[] | null): Promise<void> {
    return this.request('PUT', '/api/diagnostics/connector/outputs', {
      outputs,
    } satisfies Schemas['TestOutputs']);
  }

  /** Sets up the pins of the OSRP device under test (a pin not given is
   * off); the test connects again with them. */
  connectorTestPins(pins: Schemas['TestPinChoice'][]): Promise<void> {
    return this.request('PUT', '/api/diagnostics/connector/pins', {
      pins,
    } satisfies Schemas['TestPins']);
  }

  /** Presses something on the simulator under test (`lane` from 0). */
  connectorTestSim(action: Schemas['SimAction'], lane: number): Promise<void> {
    return this.request('POST', '/api/diagnostics/connector/sim', {
      action,
      lane,
    } satisfies Schemas['TestSimAction']);
  }
}
