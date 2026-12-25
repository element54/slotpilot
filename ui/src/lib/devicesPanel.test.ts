import { describe, expect, it } from 'vitest';
import { connectionKinds } from './controllerConnection';
import {
  addProposedDevice,
  addableKinds,
  canAddDevice,
  canRemoveDevice,
  connectionSummary,
  kindsFor,
  losesStartLights,
  shownDevice,
} from './devicesPanel';
import {
  MAX_DEVICES,
  addStartLight,
  newDeviceForm,
  newTrackForm,
  type TrackForm,
} from './profiles';

/** A track with the simulator as main device and an OSRP relay board. */
function twoDevices(): TrackForm {
  const form = newTrackForm();
  return { ...form, devices: [...form.devices, newDeviceForm('relays', 'Relays', 'osrp_tcp')] };
}

describe('kindsFor', () => {
  it('offers every kind with a clock to the only device', () => {
    const timed = connectionKinds.filter((kind) => kind !== 'adalight');
    expect(kindsFor(newTrackForm(), 'simulator', true)).toEqual(timed);
  });

  it('offers no simulator to a device when another one is the simulator', () => {
    const kinds = kindsFor(twoDevices(), 'relays', true);
    expect(kinds).not.toContain('simulator');
    expect(kinds).toContain('osrp_serial');
  });

  it('keeps offering a device its own kind', () => {
    expect(kindsFor(twoDevices(), 'simulator', true)).toContain('simulator');
  });

  it("offers the Raspberry Pi's pins only on one, to one device", () => {
    const form = twoDevices();
    expect(kindsFor(form, 'relays', false)).not.toContain('rpi_gpio');
    expect(kindsFor(form, 'relays', true)).toContain('rpi_gpio');
    form.devices[1].kind = 'rpi_gpio';
    // A track profile made elsewhere keeps its device.
    expect(kindsFor(form, 'relays', false)).toContain('rpi_gpio');
    expect(kindsFor(form, 'simulator', true)).not.toContain('rpi_gpio');
  });
});

describe('a Control Unit', () => {
  it('is offered only to the main device, and only one', () => {
    const form = twoDevices();
    expect(kindsFor(form, 'simulator', true)).toContain('carrera_cu_serial');
    expect(kindsFor(form, 'relays', true)).not.toContain('carrera_cu_ble');
    expect(addableKinds(form, true)).not.toContain('carrera_cu_serial');
    form.devices[0].kind = 'carrera_cu_ble';
    expect(kindsFor(form, 'simulator', true)).toContain('carrera_cu_serial');
    expect(connectionSummary(form.devices[0])).toEqual({ key: 'profiles.carrera_cu.address_auto' });
    form.devices[0].address = 'C0:FF:EE:00:00:01';
    expect(connectionSummary(form.devices[0])).toEqual({ text: 'C0:FF:EE:00:00:01' });
  });
});

describe('losesStartLights', () => {
  it('says when a device with start lights at its outputs becomes an LED light', () => {
    const form = addStartLight(twoDevices(), 'relays');
    const relays = form.devices[1];
    expect(losesStartLights(relays, 'adalight')).toBe(true);
    expect(losesStartLights(relays, 'osrp_serial')).toBe(false);
  });

  it('says nothing for a device without start lights or already an LED light', () => {
    const form = twoDevices();
    expect(losesStartLights(form.devices[1], 'adalight')).toBe(false);
    const led = { ...addStartLight(form, 'relays').devices[1], kind: 'adalight' as const };
    expect(losesStartLights(led, 'adalight')).toBe(false);
  });
});

describe('addableKinds', () => {
  it('leaves out the simulator while the track has one', () => {
    expect(addableKinds(newTrackForm(), true)).not.toContain('simulator');
    const form = newTrackForm();
    form.devices = [{ ...newDeviceForm('due', 'Due', 'cockpitxp_arduino_due'), main: true }];
    expect(addableKinds(form, true)).toContain('simulator');
  });

  it("has the Raspberry Pi's pins once, if the service runs on one", () => {
    const form = newTrackForm();
    expect(addableKinds(form, false)).not.toContain('rpi_gpio');
    expect(addableKinds(form, true)).toContain('rpi_gpio');
    form.devices.push(newDeviceForm('pi', 'Pi', 'rpi_gpio'));
    expect(addableKinds(form, true)).not.toContain('rpi_gpio');
  });
});

describe('canAddDevice and canRemoveDevice', () => {
  it('keep at least one and at most MAX_DEVICES devices', () => {
    const one = newTrackForm();
    expect(canRemoveDevice(one)).toBe(false);
    expect(canRemoveDevice(twoDevices())).toBe(true);
    expect(canAddDevice(one)).toBe(true);
    const full = {
      ...one,
      devices: Array.from({ length: MAX_DEVICES }, (_, i) =>
        newDeviceForm(`d${i}`, `D${i}`, 'osrp_tcp'),
      ),
    };
    expect(canAddDevice(full)).toBe(false);
  });
});

describe('addProposedDevice', () => {
  it('adds a device with an id from its name and tells the id', () => {
    const { form, id } = addProposedDevice(newTrackForm(), 'osrp_tcp', 'ESP32 Kurve');
    expect(id).toBe('esp32-kurve');
    expect(form.devices.map((d) => d.id)).toEqual(['simulator', 'esp32-kurve']);
    expect(form.devices[1]).toMatchObject({ name: 'ESP32 Kurve', main: false, onFailure: 'pause' });
  });

  it('proposes what the device does when it fails', () => {
    // A device with nothing wired pauses the race, as proposedOnFailure says.
    const { form, id } = addProposedDevice(newTrackForm(), 'osrp_ble', 'Lights');
    expect(form.devices.find((d) => d.id === id)?.onFailure).toBe('pause');
    // An LED start light only warns: the software start lights go on.
    const led = addProposedDevice(newTrackForm(), 'adalight', 'LED light');
    expect(led.form.devices.find((d) => d.id === led.id)?.onFailure).toBe('warn');
  });

  it('adds nothing for a blank name or past MAX_DEVICES', () => {
    const start = newTrackForm();
    expect(addProposedDevice(start, 'osrp_tcp', '  ')).toEqual({ form: start, id: null });
    const full = {
      ...start,
      devices: Array.from({ length: MAX_DEVICES }, (_, i) =>
        newDeviceForm(`d${i}`, `D${i}`, 'osrp_tcp'),
      ),
    };
    expect(addProposedDevice(full, 'osrp_tcp', 'More').id).toBeNull();
  });
});

describe('connectionSummary', () => {
  const device = (kind: Parameters<typeof newDeviceForm>[2]) => newDeviceForm('d', 'D', kind);

  it('has nothing for the simulator or empty fields', () => {
    expect(connectionSummary(device('simulator'))).toBeNull();
    expect(connectionSummary(device('cockpitxp_arduino_due'))).toBeNull();
    expect(connectionSummary(device('osrp_ble'))).toBeNull();
  });

  it('shows the port, uid or address', () => {
    expect(connectionSummary({ ...device('osrp_serial'), port: ' /dev/ttyACM0 ' })).toEqual({
      text: '/dev/ttyACM0',
    });
    expect(connectionSummary({ ...device('osrp_ble'), uid: 'a1b2' })).toEqual({ text: 'A1B2' });
    expect(connectionSummary({ ...device('osrp_tcp'), uid: 'a1b2' })).toEqual({ text: 'A1B2' });
    expect(
      connectionSummary({ ...device('osrp_tcp'), tcpBy: 'address', host: '10.0.0.5' }),
    ).toEqual({ text: '10.0.0.5:7350' });
    expect(
      connectionSummary({ ...device('osrp_tcp'), tcpBy: 'address', host: 'osc', tcpPort: 9 }),
    ).toEqual({ text: 'osc:9' });
  });

  it('names the USB box by its number, or any box', () => {
    expect(connectionSummary(device('cockpitxp_usb_box'))).toEqual({
      key: 'profiles.box_number_auto',
    });
    expect(connectionSummary({ ...device('cockpitxp_usb_box'), boxNumber: 3 })).toEqual({
      key: 'profiles.devices.box',
      params: { number: 3 },
    });
  });
});

describe('shownDevice', () => {
  it('keeps the device chosen while it is there, else shows the main device', () => {
    const form = twoDevices();
    expect(shownDevice(form, 'relays')).toBe('relays');
    expect(shownDevice(form, null)).toBe('simulator');
    expect(shownDevice(form, 'gone')).toBe('simulator');
  });
});
