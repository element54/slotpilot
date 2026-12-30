//! The limits the service puts on what it takes, written to
//! `schemas/slotpilot.limits.json` for the UI, which reads its limits from
//! there instead of writing them out a second time (`ui/src/lib/limits.ts`).
//! The schema files and the OpenAPI specification hold most limits of the
//! files and the API already; this file holds those they do not state.
//!
//! The test `the_limits_file_is_up_to_date` fails when the file is not what
//! the code says; `UPDATE_LIMITS=1 cargo test -p slotpilot-server
//! the_limits_file` writes it anew.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use slotpilot_store::{
    auto_backup, certificate_file, certificates, evening, extensions, form, layout_file, melodies,
    photo_image, photos, presets, profile, record, run_names, series, settings, signups, slideshow,
    speech_entries, theme,
};

use crate::data_import_api::uploads::KEPT_FOR;
use crate::{auth, command_log_api, cors, signup_api, speech, speech_settings_api, speech_table};

/// Each limit by the name the UI reads it by; the file has them sorted by
/// name.
fn limits() -> Vec<(&'static str, Value)> {
    let hours = |duration: std::time::Duration| duration.as_secs() / 3600;
    let import_files = slotpilot_import::Limits::default();
    vec![
        // Race control.
        (
            "lap_adjustment",
            json!(slotpilot_core::correction::MAX_LAP_ADJUSTMENT),
        ),
        (
            "penalty_laps",
            json!(slotpilot_core::penalty::MAX_PENALTY_LAPS),
        ),
        (
            "penalty_name_chars",
            json!(slotpilot_core::penalty::MAX_PENALTY_NAME_CHARS),
        ),
        ("run_name_chars", json!(run_names::MAX_RUN_NAME_CHARS)),
        ("evening_sections", json!(evening::MAX_EVENING_SECTIONS)),
        (
            "evenings_at_once",
            json!(slotpilot_store::MAX_EVENINGS_AT_ONCE),
        ),
        ("evening_name_chars", json!(evening::MAX_EVENING_NAME_CHARS)),
        ("preset_name_chars", json!(presets::MAX_PRESET_NAME_CHARS)),
        // Race series.
        ("series_name_chars", json!(series::MAX_SERIES_NAME_CHARS)),
        ("series_points", json!(series::MAX_POINTS)),
        ("series_drop_results", json!(series::MAX_DROP_RESULTS)),
        ("series_scheme_places", json!(series::MAX_SCHEME_PLACES)),
        // Track profiles.
        ("lanes", json!(profile::MAX_LANES)),
        ("simulator_lanes", json!(profile::SIMULATOR_LANES)),
        ("carrera_cu_lanes", json!(profile::CARRERA_CU_LANES)),
        (
            "carrera_cu_timing_points",
            json!(profile::CARRERA_CU_TIMING_POINTS),
        ),
        ("bepfe_pins", json!(profile::BEPFE_MAX_PINS)),
        ("rpi_gpio_first", json!(profile::RPI_GPIO_PINS.start())),
        ("rpi_gpio_last", json!(profile::RPI_GPIO_PINS.end())),
        ("devices", json!(profile::MAX_DEVICES)),
        ("device_id_chars", json!(profile::DeviceId::MAX_LEN)),
        ("input", json!(profile::MAX_INPUT)),
        ("output", json!(profile::MAX_OUTPUT)),
        ("start_lights", json!(profile::MAX_START_LIGHTS)),
        ("leds", json!(profile::MAX_LEDS)),
        ("timing_points", json!(profile::MAX_TIMING_POINTS)),
        ("sensor_bounce", json!(profile::MAX_SENSOR_BOUNCE)),
        ("marks_per_lap", json!(profile::MAX_MARKS_PER_LAP)),
        (
            "device_name_bytes",
            json!(slotpilot_cc_osrp::device::MAX_NAME_BYTES),
        ),
        (
            "start_button_hold_s_min",
            json!(profile::MIN_START_BUTTON_HOLD.as_secs_f64()),
        ),
        (
            "start_button_hold_s_max",
            json!(profile::MAX_START_BUTTON_HOLD.as_secs_f64()),
        ),
        (
            "start_button_hold_s_default",
            json!(profile::DEFAULT_START_BUTTON_HOLD.as_secs_f64()),
        ),
        // Race profiles.
        ("style_factor", json!(profile::MAX_STYLE_FACTOR)),
        // Data imports.
        ("import_file_bytes", json!(import_files.file_bytes)),
        ("import_total_bytes", json!(import_files.total_bytes)),
        ("import_files", json!(import_files.files)),
        ("import_upload_hours", json!(hours(KEPT_FOR))),
        // Drivers, guests and speech.
        ("short_name_chars", json!(record::SHORT_NAME_CHARS)),
        ("photo_bytes", json!(photos::MAX_PHOTO_BYTES)),
        ("photo_edge", json!(photo_image::MAX_PHOTO_EDGE)),
        ("signup_name_chars", json!(signups::MAX_SIGNUP_NAME_CHARS)),
        (
            "signup_spoken_chars",
            json!(signups::MAX_SIGNUP_SPOKEN_CHARS),
        ),
        ("signup_hours", json!(signups::MAX_SIGNUP_HOURS)),
        ("wifi_name_bytes", json!(signups::MAX_WIFI_NAME_BYTES)),
        (
            "wifi_password_chars",
            json!(signups::MAX_WIFI_PASSWORD_CHARS),
        ),
        (
            "wifi_password_chars_min",
            json!(signups::MIN_WIFI_PASSWORD_CHARS),
        ),
        ("signups_per_hour", json!(signup_api::MAX_PER_HOUR)),
        (
            "signups_per_device_per_hour",
            json!(signup_api::MAX_PER_CLIENT_PER_HOUR),
        ),
        (
            "pronunciation_chars",
            json!(speech_settings_api::MAX_WORD_CHARS),
        ),
        ("spoken_text_chars", json!(speech::MAX_TEXT_CHARS)),
        ("speech_entries", json!(speech_entries::MAX_SPEECH_ENTRIES)),
        (
            "speech_entry_id_chars",
            json!(speech_entries::MAX_SPEECH_ENTRY_ID_CHARS),
        ),
        (
            "speech_fallback_s_min",
            json!(speech_entries::FALLBACK_AFTER_S.start()),
        ),
        (
            "speech_fallback_s_max",
            json!(speech_entries::FALLBACK_AFTER_S.end()),
        ),
        (
            "speech_fallback_s_default",
            json!(speech_entries::DEFAULT_FALLBACK_AFTER_S),
        ),
        ("speech_last_entry_s", json!(speech_table::LAST_ENTRY_S)),
        ("melody_bytes", json!(melodies::MAX_MELODY_BYTES)),
        // Users and settings.
        ("user_name_chars", json!(auth::MAX_NAME_CHARS)),
        ("password_chars_min", json!(auth::MIN_PASSWORD_CHARS)),
        (
            "session_lifetime_hours_min",
            json!(hours(auth::MIN_SESSION_LIFETIME)),
        ),
        (
            "session_lifetime_hours_max",
            json!(hours(auth::MAX_SESSION_LIFETIME)),
        ),
        (
            "command_log_keep_days",
            json!(command_log_api::MAX_KEEP_DAYS),
        ),
        (
            "outlier_percent_min",
            json!(settings::OUTLIER_PERCENTS.start()),
        ),
        (
            "outlier_percent_max",
            json!(settings::OUTLIER_PERCENTS.end()),
        ),
        ("auto_backups_kept", json!(auto_backup::MAX_KEEP)),
        ("token_days", json!(auth::MAX_TOKEN_DAYS)),
        ("cors_origins", json!(cors::MAX_ORIGINS)),
        // The slide show.
        ("slide_images", json!(slideshow::MAX_SLIDE_IMAGES)),
        ("slide_seconds_min", json!(slideshow::SLIDE_SECONDS.start())),
        ("slide_seconds_max", json!(slideshow::SLIDE_SECONDS.end())),
        (
            "slide_wait_seconds_min",
            json!(slideshow::WAIT_SECONDS.start()),
        ),
        (
            "slide_wait_seconds_max",
            json!(slideshow::WAIT_SECONDS.end()),
        ),
        // Extensions: packages, layouts, certificate designs and plugins.
        ("extension_id_chars", json!(extensions::MAX_ID_CHARS)),
        ("extension_name_chars", json!(extensions::MAX_NAME_CHARS)),
        ("extension_files", json!(extensions::MAX_FILES)),
        (
            "extension_unpacked_bytes",
            json!(extensions::MAX_UNPACKED_BYTES),
        ),
        ("extension_font_bytes", json!(extensions::MAX_FONT_BYTES)),
        ("extension_image_bytes", json!(extensions::MAX_IMAGE_BYTES)),
        ("extension_image_edge", json!(extensions::MAX_IMAGE_EDGE)),
        ("extension_text_bytes", json!(extensions::MAX_TEXT_BYTES)),
        ("extension_parts", json!(extensions::MAX_PARTS)),
        ("extension_path_chars", json!(extensions::MAX_PATH_CHARS)),
        ("extension_path_depth", json!(extensions::MAX_PATH_DEPTH)),
        ("font_files", json!(theme::MAX_FONT_FILES)),
        ("font_family_chars", json!(theme::MAX_FAMILY_CHARS)),
        ("layout_grid", json!(layout_file::MAX_GRID)),
        ("layout_blocks", json!(layout_file::MAX_BLOCKS)),
        ("layout_spacing", json!(layout_file::MAX_SPACING)),
        ("layout_settings", json!(layout_file::MAX_SETTINGS)),
        (
            "layout_setting_text_chars",
            json!(layout_file::MAX_SETTING_TEXT_CHARS),
        ),
        (
            "certificate_print_text_chars",
            json!(certificates::MAX_CERTIFICATE_TEXT_CHARS),
        ),
        ("certificate_fields", json!(certificate_file::MAX_FIELDS)),
        ("certificate_fonts", json!(certificate_file::MAX_FONTS)),
        (
            "certificate_text_chars",
            json!(certificate_file::MAX_TEXT_CHARS),
        ),
        (
            "certificate_text_size_min",
            json!(certificate_file::MIN_TEXT_SIZE.get()),
        ),
        (
            "certificate_text_size_max",
            json!(certificate_file::MAX_TEXT_SIZE.get()),
        ),
        (
            "certificate_field_edge_min",
            json!(certificate_file::MIN_FIELD_EDGE.get()),
        ),
        ("plugin_text_length", json!(form::MAX_LENGTH)),
    ]
}

/// The file's text. A `BTreeMap`, so the order never depends on the
/// features `serde_json` was built with.
fn file() -> String {
    let mut object = BTreeMap::new();
    object.insert(
        "$comment",
        json!(
            "The service's limits for the UI. Made by the test the_limits_file_is_up_to_date \
             of slotpilot-server; never edited by hand."
        ),
    );
    for (name, value) in limits() {
        assert!(object.insert(name, value).is_none(), "{name} twice");
    }
    format!("{}\n", serde_json::to_string_pretty(&object).unwrap())
}

#[test]
fn the_limits_file_is_up_to_date() {
    const LIMITS_FILE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schemas/slotpilot.limits.json"
    );
    let made = file();
    if std::env::var_os("UPDATE_LIMITS").is_some() {
        std::fs::write(LIMITS_FILE, &made).unwrap();
    }
    let file = std::fs::read_to_string(LIMITS_FILE).unwrap_or_default();
    assert!(
        file == made,
        "schemas/slotpilot.limits.json is not what the code says; write it anew with \
         `UPDATE_LIMITS=1 cargo test -p slotpilot-server the_limits_file`"
    );
}
