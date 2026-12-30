// The errors of requests: the codes the service refuses with, read from
// its problem's `type`, and `ApiError`.

import type { Schemas } from './schemas';

type ApiErrorCode = Schemas['ErrorCode'];

/** Every code the UI knows; one the service sends that is not among them
 * reads as `internal`. A record, so the compiler finds a code missing. */
const knownCodes: Record<ApiErrorCode, true> = {
  bad_request: true,
  unauthorized: true,
  forbidden: true,
  setup_done: true,
  wrong_credentials: true,
  too_many_attempts: true,
  invalid_name: true,
  password_too_short: true,
  password_too_long: true,
  name_taken: true,
  unknown_user: true,
  last_admin: true,
  own_account: true,
  invalid_lifetime: true,
  login_only: true,
  invalid_expiry: true,
  unknown_token: true,
  invalid_origin: true,
  invalid_display_address: true,
  unknown_driver: true,
  unknown_car: true,
  unknown_team: true,
  driver_twice: true,
  drivers_without_lane: true,
  empty_name: true,
  invalid_short_name: true,
  invalid_birth_date: true,
  ambiguous_driver: true,
  invalid_scale: true,
  unsupported_photo: true,
  invalid_svg: true,
  photo_too_large: true,
  unsupported_melody: true,
  melody_too_large: true,
  unknown_slide_image: true,
  too_many_slide_images: true,
  invalid_slideshow: true,
  unknown_profile: true,
  invalid_profile: true,
  profile_in_use: true,
  last_profile: true,
  name_too_long: true,
  unknown_preset: true,
  unknown_voice: true,
  unknown_result: true,
  nothing_to_replay: true,
  unknown_series: true,
  unknown_round: true,
  unknown_scheme: true,
  series_closed: true,
  series_under_way: true,
  series_too_large: true,
  not_countable: true,
  wrong_entrants: true,
  invalid_scheme: true,
  invalid_series: true,
  unknown_evening: true,
  unknown_evening_template: true,
  unknown_section: true,
  evening_open: true,
  evening_finished: true,
  evening_run_under_way: true,
  invalid_evening: true,
  evening_not_planned: true,
  evening_driven_elsewhere: true,
  unknown_track: true,
  unknown_race_profile: true,
  invalid_result_file: true,
  no_run: true,
  text_too_long: true,
  speech_unavailable: true,
  speech_busy: true,
  speech_failed: true,
  unknown_speech_entry: true,
  not_in_setup: true,
  not_connected: true,
  not_allowed: true,
  no_profiles: true,
  no_entrants: true,
  not_simulated: true,
  chaos_switch_on: true,
  not_ready: true,
  invalid: true,
  mark_too_large: true,
  websocket_only: true,
  unknown_lane: true,
  no_relay: true,
  test_running: true,
  test_not_running: true,
  unsupported: true,
  unknown_setting: true,
  invalid_setting_value: true,
  invalid_device_name: true,
  serial_only: true,
  device_refused: true,
  device_not_read: true,
  device_in_test: true,
  device_busy: true,
  update_running: true,
  old_firmware: true,
  foreign_configuration: true,
  profile_device: true,
  no_osrp_device: true,
  wrong_board: true,
  old_osrp_image: true,
  firmware_on_trial: true,
  not_update_image: true,
  image_too_large: true,
  invalid_backup: true,
  backup_too_new: true,
  backup_too_old: true,
  backup_too_large: true,
  invalid_backup_settings: true,
  unknown_backup: true,
  backup_failed: true,
  import_records_damaged: true,
  import_running: true,
  unknown_upload: true,
  import_too_large: true,
  invalid_import_source: true,
  unknown_import_format: true,
  invalid_import_choice: true,
  unknown_import: true,
  invalid_series_package: true,
  series_package_too_new: true,
  series_package_too_large: true,
  invalid_series_package_choice: true,
  series_package_outdated: true,
  invalid_roster: true,
  profile_exists: true,
  unknown_entry: true,
  unknown_penalty: true,
  penalty_revoked: true,
  penalty_not_allowed: true,
  unknown_correction: true,
  correction_not_allowed: true,
  no_such_lap: true,
  invalid_lap_time: true,
  invalid_laps: true,
  not_latest_correction: true,
  run_under_way: true,
  catalog_unavailable: true,
  voice_exists: true,
  download_running: true,
  invalid_voice: true,
  voice_too_large: true,
  updates_unreachable: true,
  updates_refused: true,
  updates_unreadable: true,
  shutting_down: true,
  signup_closed: true,
  too_many_signups: true,
  invalid_signup: true,
  unknown_signup: true,
  signup_decided: true,
  invalid_wifi: true,
  invalid_signup_hours: true,
  no_wifi: true,
  extension_exists: true,
  extension_invalid: true,
  extension_kind_unsupported: true,
  unknown_extension: true,
  builtin_theme: true,
  unknown_theme: true,
  theme_unusable: true,
  theme_invalid: true,
  unknown_certificate_design: true,
  certificate_design_invalid: true,
  certificate_design_unusable: true,
  unknown_layout: true,
  layout_invalid: true,
  layout_unusable: true,
  unknown_plugin: true,
  plugin_unusable: true,
  plugin_settings_invalid: true,
  extension_not_switchable: true,
  extension_read_only: true,
  extension_last_part: true,
  too_large: true,
  not_found: true,
  method_not_allowed: true,
  internal: true,
};

const errorCodes: readonly string[] = Object.keys(knownCodes);

/** The handbook's page of errors: a refusal is a problem whose `type` is
 * this address, `#` and the code. */
export const ERRORS_URL = 'https://element54.github.io/slotpilot/latest/reference/errors.html';

/** The code of a refusal's body, a problem: the part of its `type` after
 * `#`. A `type` of another address, a code the UI does not know or no
 * problem at all reads as `internal`. */
export function problemCode(body: unknown): ApiErrorCode {
  const type = (body as { type?: unknown } | null)?.type;
  const prefix = `${ERRORS_URL}#`;
  if (typeof type !== 'string' || !type.startsWith(prefix)) return 'internal';
  const code = type.slice(prefix.length);
  return errorCodes.includes(code) ? (code as ApiErrorCode) : 'internal';
}

/** A refused request; `network` if the service could not be reached. */
/** What a refusal says beyond its code, where it has it: the reason for
 * programs (e.g. `forbidden_file` of `extension_invalid`), the file it is
 * in and the field whose value is not taken. */
export interface ProblemDetails {
  reason?: string;
  file?: string;
  field?: string;
}

export class ApiError extends Error {
  readonly code: ApiErrorCode | 'network';
  /** With `too_many_attempts`: seconds until the next try. */
  readonly retryAfterS: number | undefined;
  readonly details: ProblemDetails;
  /** The service's English sentence on the case (the problem's `detail`),
   * for logs; the UI shows its own text per code. */
  readonly detail: string | undefined;

  constructor(
    code: ApiErrorCode | 'network',
    retryAfterS?: number,
    details: ProblemDetails = {},
    detail?: string,
  ) {
    super(code);
    this.code = code;
    this.retryAfterS = retryAfterS;
    this.details = details;
    this.detail = detail;
  }
}
