import { describe, expect, it } from 'vitest';
import { can, lowers, roleOf } from './permissions';

describe('can', () => {
  it('lets spectators only watch', () => {
    expect(can(null, 'control_race')).toBe(false);
    expect(can(null, 'choose_profiles')).toBe(false);
    expect(can(null, 'simulate')).toBe(false);
    expect(can(null, 'manage_users')).toBe(false);
    expect(can(null, 'manage_backups')).toBe(false);
    expect(can(null, 'manage_service')).toBe(false);
    expect(can(null, 'manage_settings')).toBe(false);
    expect(can(null, 'view_command_log')).toBe(false);
    expect(can(null, 'view_lap_log')).toBe(false);
    expect(can(null, 'manage_roster')).toBe(false);
    expect(can(null, 'edit_race_profiles')).toBe(false);
    expect(can(null, 'edit_track_profiles')).toBe(false);
    expect(can(null, 'delete_results')).toBe(false);
    expect(can(null, 'edit_certificates')).toBe(false);
    expect(can(null, 'call_chaos')).toBe(true);
    expect(can(null, 'manage_controller')).toBe(false);
    expect(can(null, 'manage_presets')).toBe(false);
    expect(can(null, 'name_runs')).toBe(false);
  });

  it('lets race control run races but not manage users', () => {
    expect(can('race_control', 'control_race')).toBe(true);
    expect(can('race_control', 'choose_profiles')).toBe(true);
    expect(can('race_control', 'simulate')).toBe(true);
    expect(can('race_control', 'manage_users')).toBe(false);
    expect(can('race_control', 'manage_backups')).toBe(false);
    expect(can('race_control', 'manage_service')).toBe(false);
    expect(can('race_control', 'manage_settings')).toBe(false);
    expect(can('race_control', 'view_command_log')).toBe(true);
    expect(can('race_control', 'view_lap_log')).toBe(true);
    expect(can('race_control', 'delete_laps')).toBe(false);
    expect(can('race_control', 'manage_slideshow')).toBe(true);
    expect(can('race_control', 'manage_roster')).toBe(true);
    expect(can('race_control', 'edit_race_profiles')).toBe(true);
    expect(can('race_control', 'edit_track_profiles')).toBe(false);
    expect(can('race_control', 'delete_results')).toBe(true);
    expect(can('race_control', 'edit_certificates')).toBe(true);
    expect(can('race_control', 'manage_controller')).toBe(false);
    expect(can('race_control', 'manage_presets')).toBe(true);
    expect(can('race_control', 'name_runs')).toBe(true);
  });

  it('lets administrators do everything', () => {
    expect(can('admin', 'control_race')).toBe(true);
    expect(can('admin', 'choose_profiles')).toBe(true);
    expect(can('admin', 'simulate')).toBe(true);
    expect(can('admin', 'manage_users')).toBe(true);
    expect(can('admin', 'manage_backups')).toBe(true);
    expect(can('admin', 'manage_service')).toBe(true);
    expect(can('admin', 'manage_settings')).toBe(true);
    expect(can('admin', 'delete_laps')).toBe(true);
    expect(can('admin', 'edit_race_profiles')).toBe(true);
    expect(can('admin', 'edit_track_profiles')).toBe(true);
    expect(can('admin', 'manage_controller')).toBe(true);
  });
});

describe('roleOf', () => {
  it('is the role of the logged-in user, else none', () => {
    expect(roleOf({ state: 'logged_in', user: { id: 1, name: 'Anna', role: 'admin' } })).toBe(
      'admin',
    );
    expect(roleOf({ state: 'logged_out', open_race_control: false })).toBeNull();
    expect(roleOf({ state: 'setup' })).toBeNull();
    expect(roleOf(null)).toBeNull();
  });

  it('is race control without a login while race control is open to everyone', () => {
    expect(roleOf({ state: 'logged_out', open_race_control: true })).toBe('race_control');
    expect(roleOf({ state: 'logged_in', user: { id: 1, name: 'Anna', role: 'admin' } })).toBe(
      'admin',
    );
  });
});

describe('lowers', () => {
  it('says whether a role has fewer rights than another', () => {
    expect(lowers('admin', 'race_control')).toBe(true);
    expect(lowers('race_control', 'admin')).toBe(false);
    expect(lowers('admin', 'admin')).toBe(false);
  });
});
