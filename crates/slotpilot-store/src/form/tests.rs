use super::*;
use serde_json::json;

const ALL: &[FieldKind] = &FieldKind::ALL;

fn refusal(value: Value, kinds: &[FieldKind]) -> (Reason, Option<String>) {
    let error = form(&value, "settings", kinds).unwrap_err();
    (error.reason, error.field)
}

fn full() -> Value {
    json!([
        {"type": "text", "key": "title", "label": {"en": "Title", "de": "Titel"},
         "help": "Shown at the top", "required": true, "placeholder": "Board",
         "default": "Club", "max_length": 40},
        {"type": "number", "key": "laps", "label": "Laps", "default": 10, "min": 0,
         "max": 100, "step": 2, "unit": {"en": "laps", "de": "Runden"}},
        {"type": "choice", "key": "size", "label": "Size", "default": "large",
         "options": [{"value": "small", "label": "Small"}, {"value": "large", "label": "Large"}]},
        {"type": "group", "key": "look", "label": "Look", "help": "Colours", "fields": [
            {"type": "color", "key": "accent", "label": "Accent", "default": "#ff000080", "alpha": true},
            {"type": "switch", "key": "dark", "label": "Dark", "default": true},
        ]},
        {"type": "secret", "key": "token", "label": "Token", "max_length": 200},
    ])
}

#[test]
fn a_form_is_read_and_written_as_it_was() {
    let read = form(&full(), "settings", ALL).unwrap();
    let keys: Vec<&str> = read.fields().map(|field| field.key.as_str()).collect();
    assert_eq!(keys, ["title", "laps", "size", "accent", "dark", "token"]);
    assert_eq!(serde_json::to_value(&read).unwrap(), full());
    let kinds: Vec<FieldKind> = read.fields().map(|field| field.kind.kind()).collect();
    assert_eq!(kinds, FieldKind::ALL);
}

#[test]
fn a_form_has_only_the_kinds_asked_for() {
    let only = [FieldKind::Text, FieldKind::Switch];
    assert_eq!(
        refusal(full(), &only),
        (Reason::BadValue, Some("settings[1].type".into()))
    );
    let fields = json!([{"type": "font", "key": "a", "label": "A"}]);
    assert_eq!(
        refusal(fields, ALL),
        (Reason::BadValue, Some("settings[0].type".into()))
    );
}

#[test]
fn each_kind_has_its_own_keys() {
    for kind in FieldKind::ALL {
        let mut keys: Vec<&str> = COMMON_KEYS.to_vec();
        keys.extend_from_slice(kind.own_keys());
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), keys.len(), "{kind:?}");
    }
    let fields = json!([{"type": "switch", "key": "a", "label": "A", "max_length": 3}]);
    assert_eq!(
        refusal(fields, ALL),
        (Reason::UnknownValue, Some("settings[0].max_length".into()))
    );
}

#[test]
fn each_rule_is_told_with_its_reason_and_field() {
    let field = |extra: Value| {
        let mut base = json!({"key": "a", "label": "A"});
        for (key, value) in extra.as_object().unwrap() {
            base[key] = value.clone();
        }
        json!([base])
    };
    let too_many: Vec<Value> = (0..=MAX_FIELDS)
        .map(|n| json!({"type": "switch", "key": format!("s{n}"), "label": "S"}))
        .collect();
    let at = "settings[0]";
    for (sample, reason, place) in [
        (json!({}), Reason::BadValue, "settings".to_owned()),
        (json!([3]), Reason::BadValue, at.to_owned()),
        (Value::Array(too_many), Reason::BadValue, "settings".into()),
        (
            field(json!({"type": "text", "key": "A"})),
            Reason::BadValue,
            format!("{at}.key"),
        ),
        (
            field(json!({"type": "text", "key": "a".repeat(MAX_KEY_CHARS + 1)})),
            Reason::BadValue,
            format!("{at}.key"),
        ),
        (
            json!([{"type": "text", "key": "a", "label": "A"},
                   {"type": "group", "key": "a", "label": "G", "fields": []}]),
            Reason::BadValue,
            "settings[1].key".into(),
        ),
        (
            json!([{"type": "text", "key": "a", "label": "A"},
                   {"type": "group", "key": "g", "label": "G",
                    "fields": [{"type": "switch", "key": "a", "label": "B"}]}]),
            Reason::BadValue,
            "settings[1].fields[0].key".into(),
        ),
        (
            json!([{"type": "group", "key": "g", "label": "G",
                    "fields": [{"type": "group", "key": "h", "label": "H", "fields": []}]}]),
            Reason::BadValue,
            "settings[0].fields[0].type".into(),
        ),
        (
            json!([{"type": "group", "key": "g", "label": "G", "rows": 2, "fields": []}]),
            Reason::UnknownValue,
            "settings[0].rows".into(),
        ),
        (
            field(json!({"type": "text", "label": ""})),
            Reason::BadValue,
            format!("{at}.label"),
        ),
        (
            field(json!({"type": "text", "label": "x".repeat(MAX_LABEL_CHARS + 1)})),
            Reason::BadValue,
            format!("{at}.label"),
        ),
        (
            field(json!({"type": "text", "label": {}})),
            Reason::BadValue,
            format!("{at}.label"),
        ),
        (
            field(json!({"type": "text", "label": {"english": "A"}})),
            Reason::BadValue,
            format!("{at}.label.english"),
        ),
        (
            field(json!({"type": "text", "label": {"en": 3}})),
            Reason::BadValue,
            format!("{at}.label.en"),
        ),
        (
            field(json!({"type": "text", "required": "yes"})),
            Reason::BadValue,
            format!("{at}.required"),
        ),
        (
            field(json!({"type": "text", "max_length": 0})),
            Reason::BadValue,
            format!("{at}.max_length"),
        ),
        (
            field(json!({"type": "text", "max_length": MAX_LENGTH + 1})),
            Reason::BadValue,
            format!("{at}.max_length"),
        ),
        (
            field(json!({"type": "text", "default": "abc", "max_length": 2})),
            Reason::BadValue,
            format!("{at}.default"),
        ),
        (
            field(json!({"type": "text", "default": "x".repeat(MAX_TEXT_CHARS + 1)})),
            Reason::BadValue,
            format!("{at}.default"),
        ),
        (
            field(json!({"type": "number", "default": "3"})),
            Reason::BadValue,
            format!("{at}.default"),
        ),
        (
            field(json!({"type": "number", "min": 5, "max": 4})),
            Reason::BadValue,
            format!("{at}.max"),
        ),
        (
            field(json!({"type": "number", "step": 0})),
            Reason::BadValue,
            format!("{at}.step"),
        ),
        (
            field(json!({"type": "number", "default": 11, "max": 10})),
            Reason::BadValue,
            format!("{at}.default"),
        ),
        (
            field(json!({"type": "number", "default": 4, "min": 1, "step": 2})),
            Reason::BadValue,
            format!("{at}.default"),
        ),
        (
            field(json!({"type": "choice", "options": []})),
            Reason::BadValue,
            format!("{at}.options"),
        ),
        (
            field(json!({"type": "choice", "options": [{"value": "", "label": "E"}]})),
            Reason::BadValue,
            format!("{at}.options[0].value"),
        ),
        (
            field(json!({"type": "choice", "options": [
                {"value": "a", "label": "A"}, {"value": "a", "label": "B"}]})),
            Reason::BadValue,
            format!("{at}.options[1].value"),
        ),
        (
            field(json!({"type": "choice", "options": [{"value": "a", "label": "A", "icon": 1}]})),
            Reason::UnknownValue,
            format!("{at}.options[0].icon"),
        ),
        (
            field(
                json!({"type": "choice", "default": "b", "options": [{"value": "a", "label": "A"}]}),
            ),
            Reason::BadValue,
            format!("{at}.default"),
        ),
        (
            field(json!({"type": "color", "default": "red"})),
            Reason::BadColor,
            format!("{at}.default"),
        ),
        (
            field(json!({"type": "color", "default": "#ff000080"})),
            Reason::BadColor,
            format!("{at}.default"),
        ),
        (
            field(json!({"type": "switch", "default": "on"})),
            Reason::BadValue,
            format!("{at}.default"),
        ),
        (
            field(json!({"type": "secret", "default": "x"})),
            Reason::UnknownValue,
            format!("{at}.default"),
        ),
    ] {
        assert_eq!(
            refusal(sample.clone(), ALL),
            (reason, Some(place)),
            "{sample}"
        );
    }
}

#[test]
fn texts_may_be_given_per_language() {
    for label in [
        json!("Board"),
        json!({"en": "Board"}),
        json!({"de": "Tafel", "pt-BR": "Quadro"}),
    ] {
        let fields = json!([{"type": "switch", "key": "a", "label": label}]);
        assert!(form(&fields, "s", ALL).is_ok(), "{label}");
    }
    assert!(is_language("en") && is_language("gsw") && is_language("zh-Hant"));
    assert!(!is_language("EN") && !is_language("e") && !is_language("en-") && !is_language(""));
}

#[test]
fn an_empty_form_is_a_form() {
    assert!(form(&json!([]), "s", ALL).unwrap().is_empty());
    let exactly: Vec<Value> = (0..MAX_FIELDS)
        .map(|n| json!({"type": "switch", "key": format!("s{n}"), "label": "S"}))
        .collect();
    assert_eq!(
        form(&Value::Array(exactly), "s", ALL)
            .unwrap()
            .fields()
            .count(),
        MAX_FIELDS
    );
}
