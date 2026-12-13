import { describe, expect, it } from 'vitest';
import type { SerialPort, UsbDevice } from './api';
import { serialPortOptions, usbDetail } from './serialPorts';

const serial = (number: string) => `serial ${number}`;

function usb(fields: Partial<UsbDevice> = {}): UsbDevice {
  return {
    vid: 0x2e8a,
    pid: 0x0009,
    manufacturer: null,
    product: null,
    serial_number: null,
    ...fields,
  };
}

describe('usbDetail', () => {
  it('names the maker, the product and the serial number', () => {
    const pico = usb({
      manufacturer: 'Raspberry Pi',
      product: 'Pico 2',
      serial_number: 'E6614103E7',
    });
    expect(usbDetail(pico, serial)).toBe('Raspberry Pi · Pico 2 · serial E6614103E7');
    expect(usbDetail(usb({ product: 'CP2102' }), serial)).toBe('CP2102');
  });

  it('gives the USB ids where the device names neither maker nor product', () => {
    expect(usbDetail(usb(), serial)).toBe('USB 2E8A:0009');
    expect(usbDetail(usb({ vid: 0x1a86, pid: 0x7523, serial_number: '1' }), serial)).toBe(
      'USB 1A86:7523 · serial 1',
    );
  });
});

describe('serialPortOptions', () => {
  it('lists each port by name, its USB device below where known', () => {
    const ports: SerialPort[] = [
      { name: '/dev/ttyACM0', usb: true, device: usb({ product: 'Pico 2' }) },
      { name: '/dev/ttyUSB0', usb: true, device: null },
      { name: '/dev/ttyS0', usb: false, device: null },
    ];
    expect(serialPortOptions(ports, serial)).toEqual([
      { value: '/dev/ttyACM0', text: '/dev/ttyACM0', detail: 'Pico 2' },
      { value: '/dev/ttyUSB0', text: '/dev/ttyUSB0' },
      { value: '/dev/ttyS0', text: '/dev/ttyS0' },
    ]);
  });

  it('keeps a stable by-id link right after its port, with the same USB device', () => {
    const pico = usb({ manufacturer: 'Raspberry Pi', product: 'Pico 2' });
    const byId = '/dev/serial/by-id/usb-Raspberry_Pi_Pico_2_E6614103E7-if00';
    const ports: SerialPort[] = [
      { name: '/dev/ttyACM0', usb: true, device: pico },
      { name: byId, usb: true, device: pico },
    ];
    expect(serialPortOptions(ports, serial)).toEqual([
      { value: '/dev/ttyACM0', text: '/dev/ttyACM0', detail: 'Raspberry Pi · Pico 2' },
      { value: byId, text: byId, detail: 'Raspberry Pi · Pico 2' },
    ]);
  });
});
