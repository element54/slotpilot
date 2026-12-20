// The Raspberry Pi's own GPIO pins as a device of a track: which there
// are, by BCM number, and which may have a second job on the Pi.

import { limits } from './limits';

/** The first and the last pin a track may use; the same as
 * `RPI_GPIO_PINS` in the store (Rust). GPIO 0 and 1 are the Pi's own (they
 * read the identification of an add-on board). */
export const RPI_GPIO_FIRST = limits.rpi_gpio_first;
export const RPI_GPIO_LAST = limits.rpi_gpio_last;

/** Whether the Pi offers the pin. */
export function isGpioPin(pin: number): boolean {
  return Number.isInteger(pin) && pin >= RPI_GPIO_FIRST && pin <= RPI_GPIO_LAST;
}

/** How the connector names a pin. */
export function gpioLabel(pin: number): string {
  return `GPIO${pin}`;
}

/** What a pin may be in use for on the Pi itself, once that is switched on
 * in its configuration. */
export type GpioJob = 'i2c' | 'spi' | 'serial';

const JOBS: Readonly<Record<GpioJob, readonly number[]>> = {
  i2c: [2, 3],
  spi: [7, 8, 9, 10, 11],
  serial: [14, 15],
};

/** The second jobs of `pins`, each with those of them that have it, in
 * the order of the pins. */
export function gpioJobs(pins: readonly number[]): { job: GpioJob; pins: number[] }[] {
  const jobs = Object.keys(JOBS) as GpioJob[];
  return jobs
    .map((job) => ({ job, pins: JOBS[job].filter((pin) => pins.includes(pin)) }))
    .filter((entry) => entry.pins.length > 0);
}
