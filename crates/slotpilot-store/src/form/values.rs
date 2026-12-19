//! The values a form takes: what an administrator fills into the settings
//! a plugin describes, checked against its [`Form`] as the UI's
//! `fieldProblem` (`ui/src/lib/form/described.ts`) checks them, with the
//! same codes, so a value the UI lets through is taken here and one
//! refused here is told by the UI in the same words.
//!
//! Values are kept by the keys of the fields, as JSON: a text, a choice
//! and a colour as a string, a number as a number, a switch as `true` or
//! `false`. A value left out, `null` or an empty text is none, and the
//! field's default applies; only a required field without a default must
//! have one.

use std::fmt;

use serde_json::{Map, Value};

use super::{Field, FieldType, Form, MAX_LENGTH};
use crate::theme::is_color;

/// Why a value is not taken, as the UI's problem codes
/// (`form.problem.<code>`) and two of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemCode {
    /// A required field without a default has no value.
    Required,
    /// A text longer than its field's `max_length` (or [`MAX_LENGTH`]).
    TooLong,
    /// Not a number, for a field of numbers.
    NotANumber,
    BelowMin,
    AboveMax,
    /// Not `min` (or 0) plus a whole number of steps.
    Step,
    /// Not a colour in hex.
    NotHex,
    /// A partly transparent colour where the field takes none.
    NoOpacity,
    /// None of the options of a choice.
    UnknownChoice,
    /// A value of another JSON type than its field's: a text, a choice or
    /// a colour that is no string, a switch that is neither `true` nor
    /// `false`.
    WrongType,
    /// A key the form has no field for.
    UnknownKey,
}

impl ProblemCode {
    pub const ALL: [ProblemCode; 11] = [
        ProblemCode::Required,
        ProblemCode::TooLong,
        ProblemCode::NotANumber,
        ProblemCode::BelowMin,
        ProblemCode::AboveMax,
        ProblemCode::Step,
        ProblemCode::NotHex,
        ProblemCode::NoOpacity,
        ProblemCode::UnknownChoice,
        ProblemCode::WrongType,
        ProblemCode::UnknownKey,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ProblemCode::Required => "required",
            ProblemCode::TooLong => "too_long",
            ProblemCode::NotANumber => "not_a_number",
            ProblemCode::BelowMin => "below_min",
            ProblemCode::AboveMax => "above_max",
            ProblemCode::Step => "step",
            ProblemCode::NotHex => "not_hex",
            ProblemCode::NoOpacity => "no_opacity",
            ProblemCode::UnknownChoice => "unknown_choice",
            ProblemCode::WrongType => "wrong_type",
            ProblemCode::UnknownKey => "unknown_key",
        }
    }
}

/// A value not taken: the key it was given under and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueProblem {
    pub key: String,
    pub code: ProblemCode,
    /// An English sentence on the case.
    pub detail: String,
}

impl fmt::Display for ValueProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.detail)
    }
}

impl std::error::Error for ValueProblem {}

/// Whether `value` stands for no value: `null` or an empty text.
fn is_none(value: &Value) -> bool {
    matches!(value, Value::Null) || value.as_str() == Some("")
}

/// Whether a number is a whole number of `step`s above `from`, as the
/// UI's `onStep` tells it.
fn on_step(value: f64, from: f64, step: f64) -> bool {
    let steps = (value - from) / step;
    (steps - steps.round()).abs() < 1e-9
}

/// Why the value (not none) of `field` is not taken, as a code and a
/// sentence; `None` if it is.
fn problem_of(field: &Field, value: &Value) -> Option<(ProblemCode, String)> {
    let key = &field.key;
    let wrong_type = |what: &str| Some((ProblemCode::WrongType, format!("{key} is no {what}")));
    match &field.kind {
        FieldType::Text { max_length, .. } | FieldType::Secret { max_length } => {
            let Some(text) = value.as_str() else {
                return wrong_type("text");
            };
            let max = max_length.unwrap_or(MAX_LENGTH);
            (text.chars().count() > max as usize).then(|| {
                (
                    ProblemCode::TooLong,
                    format!("{key} is longer than {max} characters"),
                )
            })
        }
        FieldType::Number { min, max, step, .. } => {
            let Some(number) = value.as_f64().filter(|number| number.is_finite()) else {
                return Some((ProblemCode::NotANumber, format!("{key} is no number")));
            };
            let min = min.as_ref().and_then(|min| min.as_f64());
            let max = max.as_ref().and_then(|max| max.as_f64());
            let step = step.as_ref().and_then(|step| step.as_f64());
            if let Some(min) = min.filter(|min| number < *min) {
                return Some((ProblemCode::BelowMin, format!("{key} is below {min}")));
            }
            if let Some(max) = max.filter(|max| number > *max) {
                return Some((ProblemCode::AboveMax, format!("{key} is above {max}")));
            }
            let from = min.unwrap_or(0.0);
            step.filter(|step| !on_step(number, from, *step))
                .map(|step| {
                    (
                        ProblemCode::Step,
                        format!("{key} is not {from} plus a whole number of steps of {step}"),
                    )
                })
        }
        FieldType::Choice { options, .. } => {
            let Some(chosen) = value.as_str() else {
                return wrong_type("text");
            };
            (!options.iter().any(|option| option.value == chosen)).then(|| {
                (
                    ProblemCode::UnknownChoice,
                    format!("{key}: {chosen:?} is none of the options"),
                )
            })
        }
        FieldType::Color { alpha, .. } => {
            let Some(color) = value.as_str() else {
                return wrong_type("text");
            };
            if !is_color(color) {
                Some((ProblemCode::NotHex, format!("{key} is no colour in hex")))
            } else if color.len() == 9 && !alpha {
                Some((
                    ProblemCode::NoOpacity,
                    format!("{key} may not be partly transparent"),
                ))
            } else {
                None
            }
        }
        FieldType::Switch { .. } => (!value.is_boolean()).then(|| {
            (
                ProblemCode::WrongType,
                format!("{key} is neither on nor off"),
            )
        }),
    }
}

/// The default of `field`, if it has one; a switch is off unless its
/// default says otherwise.
fn default_of(field: &Field) -> Option<Value> {
    match &field.kind {
        FieldType::Text { default, .. }
        | FieldType::Choice { default, .. }
        | FieldType::Color { default, .. } => default.clone().map(Value::String),
        FieldType::Number { default, .. } => default.clone().map(Value::Number),
        FieldType::Switch { default } => Some(Value::Bool(default.unwrap_or(false))),
        FieldType::Secret { .. } => None,
    }
}

impl Form {
    /// Checks `values` given by key against the fields: each key one of a
    /// field, each value one its field takes, and a value for every
    /// required field without a default. Gives the values to keep: those
    /// given, without the ones that are none. The first problem, in the
    /// order of the fields (an unknown key before them), is the error.
    pub fn check_values(
        &self,
        values: &Map<String, Value>,
    ) -> Result<Map<String, Value>, ValueProblem> {
        if let Some(key) = values
            .keys()
            .find(|key| !self.fields().any(|field| &field.key == *key))
        {
            return Err(ValueProblem {
                key: key.clone(),
                code: ProblemCode::UnknownKey,
                detail: format!("{key} is none of the settings"),
            });
        }
        let mut kept = Map::new();
        for field in self.fields() {
            match values.get(&field.key).filter(|value| !is_none(value)) {
                None if field.required && default_of(field).is_none() => {
                    return Err(ValueProblem {
                        key: field.key.clone(),
                        code: ProblemCode::Required,
                        detail: format!("{} needs a value", field.key),
                    });
                }
                None => {}
                Some(value) => {
                    if let Some((code, detail)) = problem_of(field, value) {
                        return Err(ValueProblem {
                            key: field.key.clone(),
                            code,
                            detail,
                        });
                    }
                    kept.insert(field.key.clone(), value.clone());
                }
            }
        }
        Ok(kept)
    }

    /// The values of `stored` the fields still take, each on its own:
    /// those of fields gone, or against a field's rules since the form
    /// changed, are left out.
    pub fn kept_values(&self, stored: &Map<String, Value>) -> Map<String, Value> {
        self.fields()
            .filter_map(|field| {
                let value = stored.get(&field.key).filter(|value| !is_none(value))?;
                problem_of(field, value)
                    .is_none()
                    .then(|| (field.key.clone(), value.clone()))
            })
            .collect()
    }

    /// The value of every field as it is in effect: the one kept of
    /// `stored` ([`kept_values`](Self::kept_values)), else its default;
    /// left out for a field with neither.
    pub fn values_in_effect(&self, stored: &Map<String, Value>) -> Map<String, Value> {
        let mut kept = self.kept_values(stored);
        self.fields()
            .filter_map(|field| {
                let value = kept.remove(&field.key).or_else(|| default_of(field))?;
                Some((field.key.clone(), value))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::{FieldKind, form};
    use super::*;

    fn the_form() -> Form {
        form(
            &json!([
                {"type": "text", "key": "club", "label": "Club", "required": true, "max_length": 5},
                {"type": "text", "key": "motto", "label": "Motto", "default": "Go"},
                {"type": "number", "key": "laps", "label": "Laps", "min": 2, "max": 20, "step": 2,
                 "default": 10},
                {"type": "choice", "key": "size", "label": "Size",
                 "options": [{"value": "small", "label": "Small"}, {"value": "large", "label": "Large"}]},
                {"type": "group", "key": "look", "label": "Look", "fields": [
                    {"type": "color", "key": "accent", "label": "Accent"},
                    {"type": "color", "key": "shade", "label": "Shade", "alpha": true},
                    {"type": "switch", "key": "dark", "label": "Dark"},
                ]},
            ]),
            "settings",
            &FieldKind::ALL,
        )
        .unwrap()
    }

    fn values(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    fn problem(value: Value) -> (String, &'static str) {
        let problem = the_form().check_values(&values(value)).unwrap_err();
        (problem.key, problem.code.as_str())
    }

    #[test]
    fn values_that_keep_the_rules_are_taken_without_the_empty_ones() {
        let given = json!({
            "club": "SRC", "motto": "", "laps": 4, "size": "large",
            "accent": "#ff0000", "shade": "#ff000080", "dark": true,
        });
        let kept = the_form().check_values(&values(given)).unwrap();
        assert_eq!(
            Value::Object(kept),
            json!({"club": "SRC", "laps": 4, "size": "large", "accent": "#ff0000",
                   "shade": "#ff000080", "dark": true})
        );
        // Only the required field without a default must be there.
        let kept = the_form()
            .check_values(&values(json!({"club": "SRC", "size": null})))
            .unwrap();
        assert_eq!(Value::Object(kept), json!({"club": "SRC"}));
    }

    #[test]
    fn each_rule_is_told_with_its_key_and_code() {
        for (given, key, code) in [
            (json!({}), "club", "required"),
            (json!({"club": ""}), "club", "required"),
            (json!({"club": "SRC", "other": 1}), "other", "unknown_key"),
            (json!({"club": "Longer"}), "club", "too_long"),
            (json!({"club": 5}), "club", "wrong_type"),
            (json!({"club": "SRC", "laps": "4"}), "laps", "not_a_number"),
            (json!({"club": "SRC", "laps": 0}), "laps", "below_min"),
            (json!({"club": "SRC", "laps": 22}), "laps", "above_max"),
            (json!({"club": "SRC", "laps": 5}), "laps", "step"),
            (
                json!({"club": "SRC", "size": "huge"}),
                "size",
                "unknown_choice",
            ),
            (json!({"club": "SRC", "size": 1}), "size", "wrong_type"),
            (json!({"club": "SRC", "accent": "red"}), "accent", "not_hex"),
            (
                json!({"club": "SRC", "accent": "#ff000080"}),
                "accent",
                "no_opacity",
            ),
            (json!({"club": "SRC", "dark": "on"}), "dark", "wrong_type"),
        ] {
            assert_eq!(problem(given.clone()), (key.to_owned(), code), "{given}");
        }
        // Characters are counted, not bytes.
        assert!(
            the_form()
                .check_values(&values(json!({"club": "Größe"})))
                .is_ok()
        );
    }

    #[test]
    fn values_kept_follow_the_form_as_it_is_now() {
        let stored = values(json!({
            "club": "Longer", "laps": 6, "size": "huge", "gone": 1, "dark": true, "motto": "",
        }));
        assert_eq!(
            Value::Object(the_form().kept_values(&stored)),
            json!({"laps": 6, "dark": true})
        );
        assert_eq!(
            Value::Object(the_form().values_in_effect(&stored)),
            json!({"motto": "Go", "laps": 6, "dark": true})
        );
        assert_eq!(
            Value::Object(the_form().values_in_effect(&Map::new())),
            json!({"motto": "Go", "laps": 10, "dark": false})
        );
    }

    #[test]
    fn every_code_is_one_the_ui_knows_or_its_own() {
        let ui = include_str!("../../../../ui/src/lib/form/described.ts");
        let (_, codes) = ui.split_once("export type ProblemCode =").unwrap();
        let (codes, _) = codes.split_once(';').unwrap();
        for code in ProblemCode::ALL {
            let own = matches!(code, ProblemCode::WrongType | ProblemCode::UnknownKey);
            assert_eq!(
                codes.contains(&format!("'{}'", code.as_str())),
                !own,
                "{}",
                code.as_str()
            );
        }
    }
}
