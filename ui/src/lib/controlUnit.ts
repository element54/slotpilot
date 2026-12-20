// A Carrera Digital Control Unit as the track's main device, in race
// control and the track test: what it reports of itself and how the run
// keeps its fuel.

import type { MessageKey, Params } from './i18n';
import type { DeviceStatus, Status } from './protocol';

type Translate = (key: MessageKey, params?: Params) => string;

/** What a connected Control Unit reports of itself. */
export type ControlUnitState = NonNullable<DeviceStatus['control_unit']>;

/** How the run on a Control Unit keeps its fuel. */
export type ControlUnitRun = NonNullable<Status['control_unit']>;

/** What the Control Unit's start lights show, in words: the cars drive,
 * all stopped, the countdown with its reds, lights out, a false start. */
export function controlUnitLights(lights: number, t: Translate): string {
  if (lights === 0) return t('control_unit.lights.drive');
  if (lights === 1) return t('control_unit.lights.halted');
  if (lights <= 6) return t('control_unit.lights.counting', { red: lights - 1 });
  if (lights === 7) return t('control_unit.lights.out');
  return t('control_unit.lights.false_start');
}

/** The Control Unit's state in one line: firmware, start lights, fuel
 * switch and pit lane adapter. */
export function controlUnitText(state: ControlUnitState, t: Translate): string {
  return [
    t('control_unit.firmware', { firmware: state.firmware }),
    controlUnitLights(state.lights, t),
    t(`control_unit.fuel_mode.${state.fuel_mode}`),
    t(state.pit_lane ? 'control_unit.pit_lane' : 'control_unit.no_pit_lane'),
  ].join(' · ');
}

/** What race control is told of a run's fuel on a Control Unit: where it
 * comes from and, as a warning, that the switch changed during the run
 * (the run keeps how it began) or that the Control Unit's fuel has no pit
 * lane adapter to report it; none off a Control Unit. */
export function controlUnitNotices(
  run: ControlUnitRun | null | undefined,
  t: Translate,
): { text: string; warning: boolean }[] {
  if (!run) return [];
  const notices = [
    {
      text: t(
        run.fuel === 'control_unit'
          ? run.pit_lane
            ? 'control_unit.fuel.control_unit_pit'
            : 'control_unit.fuel.control_unit'
          : 'control_unit.fuel.race_profile',
      ),
      warning: false,
    },
  ];
  if (run.fuel === 'control_unit' && !run.pit_lane) {
    notices.push({ text: t('control_unit.fuel.no_adapter'), warning: true });
  }
  if (run.changed) notices.push({ text: t('control_unit.fuel.changed'), warning: true });
  return notices;
}
