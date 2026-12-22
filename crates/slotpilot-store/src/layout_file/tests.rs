use super::*;
use serde_json::json;

const EXAMPLE: &str = include_str!("../../../../schemas/examples/extension.v1.layout.json");

/// The first layout of a manifest, without its id and name.
fn layout_of(manifest: &str) -> Value {
    let manifest: Value = serde_json::from_str(manifest).unwrap();
    crate::extensions::first_part(&manifest, Kind::Layout).unwrap()
}

/// `base` with the value at the JSON pointer `path` set, or removed for
/// `None`.
fn with(base: &Value, path: &str, value: Option<Value>) -> Value {
    let mut result = base.clone();
    let (parent, key) = path.rsplit_once('/').unwrap();
    let parent = result.pointer_mut(parent).unwrap();
    match (parent, value) {
        (Value::Object(map), Some(value)) => {
            map.insert(key.to_owned(), value);
        }
        (Value::Object(map), None) => {
            map.remove(key);
        }
        (Value::Array(list), Some(value)) => list[key.parse::<usize>().unwrap()] = value,
        (Value::Array(list), None) => {
            list.remove(key.parse::<usize>().unwrap());
        }
        _ => panic!("{path} is in no object or array"),
    }
    result
}

fn refusal(layout: &Value) -> (Reason, Option<String>) {
    let error = LayoutFile::from_value(layout).unwrap_err();
    (error.reason, error.field)
}

#[test]
fn the_example_is_read_with_every_variant() {
    let layout = LayoutFile::from_value(&layout_of(EXAMPLE)).unwrap();
    let wide = &layout.variants.wide;
    assert_eq!((wide.columns, wide.rows), (12, 12));
    assert_eq!(wide.fit_rows, [0, 11]);
    assert_eq!(wide.fit_columns, Vec::<u8>::new());
    assert_eq!(wide.padding, [32, 40]);
    assert_eq!(wide.gap, 24);
    assert_eq!(wide.blocks.len(), 4);
    let header = &wide.blocks[0];
    assert_eq!(header.block, "header");
    assert_eq!((header.x, header.y, header.w, header.h), (0, 0, 12, 1));
    assert_eq!(
        header.settings.get("weather"),
        Some(&SettingValue::Switch(true))
    );
    let image = &wide.blocks[2];
    assert_eq!(image.image.as_deref(), Some("images/sponsor.png"));
    assert_eq!(
        image.settings.get("fit"),
        Some(&SettingValue::Text("contain".into()))
    );
    let wind = &wide.blocks[3];
    assert_eq!(wind.block, "3d-board/board.wind");
    assert_eq!(
        wind.settings.get("gusts"),
        Some(&SettingValue::Number(Number::from_f64(2.5).unwrap()))
    );
    let tall = layout.variants.tall.as_ref().unwrap();
    assert_eq!((tall.columns, tall.rows), (6, 16));
    let phone = layout.variants.phone.as_ref().unwrap();
    assert_eq!(phone.fit_columns, [0]);
    let present: Vec<VariantName> = layout.variants.present().map(|(name, _)| name).collect();
    assert_eq!(present, VariantName::ALL);
}

#[test]
fn what_a_variant_leaves_out_has_a_default() {
    let layout = LayoutFile::from_value(&json!({"variants": {"wide": {
        "columns": 3, "rows": 2, "blocks": [{"block": "clock", "x": 0, "y": 0, "w": 3, "h": 2}]
    }}}))
    .unwrap();
    let wide = &layout.variants.wide;
    assert!(wide.fit_rows.is_empty() && wide.fit_columns.is_empty());
    assert_eq!((wide.padding, wide.gap), ([0, 0], 0));
    assert_eq!(wide.blocks[0].image, None);
    assert!(wide.blocks[0].settings.is_empty());
    assert_eq!(layout.variants.tall, None);
    assert_eq!(layout.variants.phone, None);
    assert_eq!(layout.variants.get(VariantName::Phone), None);
    assert_eq!(layout.variants.get(VariantName::Wide), Some(wide));
    let written = serde_json::to_value(&layout).unwrap();
    assert_eq!(
        written,
        json!({"variants": {"wide": {
            "columns": 3, "rows": 2, "fit_rows": [], "fit_columns": [], "padding": [0, 0],
            "gap": 0, "blocks": [{"block": "clock", "x": 0, "y": 0, "w": 3, "h": 2}]
        }}})
    );
}

/// The rules, each with a sample breaking it, the reason and the field
/// told. The UI's checks of layouts mirror this table.
#[test]
fn each_rule_is_told_with_its_reason_and_field() {
    let full = layout_of(EXAMPLE);
    let set = |path: &str, value: Value| with(&full, path, Some(value));
    let without = |path: &str| with(&full, path, None);
    let wide = "/variants/wide";
    let block = "/variants/wide/blocks/0";
    let at = "layout.variants.wide";
    let too_many: Vec<Value> = (0..=MAX_BLOCKS)
        .map(|_| json!({"block": "clock", "x": 0, "y": 0, "w": 1, "h": 1}))
        .collect();
    let many_settings: Map<String, Value> = (0..=MAX_SETTINGS)
        .map(|n| (format!("s{n}"), json!(n)))
        .collect();
    for (sample, reason, field) in [
        (json!([]), Reason::BadManifest, "layout".to_owned()),
        (
            set("/grid", json!(12)),
            Reason::UnknownValue,
            "layout.grid".into(),
        ),
        (
            without("/variants"),
            Reason::BadValue,
            "layout.variants".into(),
        ),
        (
            set("/variants", json!([])),
            Reason::BadValue,
            "layout.variants".into(),
        ),
        (
            set("/variants/square", json!({})),
            Reason::UnknownValue,
            "layout.variants.square".into(),
        ),
        (without(wide), Reason::BadValue, at.into()),
        (set(wide, json!(1)), Reason::BadValue, at.into()),
        (
            set(&format!("{wide}/areas"), json!([])),
            Reason::UnknownValue,
            format!("{at}.areas"),
        ),
        (
            without(&format!("{wide}/columns")),
            Reason::BadValue,
            format!("{at}.columns"),
        ),
        (
            set(&format!("{wide}/columns"), json!(0)),
            Reason::BadValue,
            format!("{at}.columns"),
        ),
        (
            set(&format!("{wide}/rows"), json!(25)),
            Reason::BadValue,
            format!("{at}.rows"),
        ),
        (
            set(&format!("{wide}/rows"), json!(12.5)),
            Reason::BadValue,
            format!("{at}.rows"),
        ),
        (
            set(&format!("{wide}/rows"), json!("12")),
            Reason::BadValue,
            format!("{at}.rows"),
        ),
        (
            set(&format!("{wide}/fit_rows"), json!(0)),
            Reason::BadValue,
            format!("{at}.fit_rows"),
        ),
        (
            set(&format!("{wide}/fit_rows"), json!([0, 12])),
            Reason::BadValue,
            format!("{at}.fit_rows[1]"),
        ),
        (
            set(&format!("{wide}/fit_rows"), json!([3, 3])),
            Reason::BadValue,
            format!("{at}.fit_rows[1]"),
        ),
        (
            set(&format!("{wide}/fit_columns"), json!([-1])),
            Reason::BadValue,
            format!("{at}.fit_columns[0]"),
        ),
        (
            set(&format!("{wide}/padding"), json!(32)),
            Reason::BadValue,
            format!("{at}.padding"),
        ),
        (
            set(&format!("{wide}/padding"), json!([1, 2, 3])),
            Reason::BadValue,
            format!("{at}.padding"),
        ),
        (
            set(&format!("{wide}/padding"), json!([0, 201])),
            Reason::BadValue,
            format!("{at}.padding[1]"),
        ),
        (
            set(&format!("{wide}/gap"), json!(201)),
            Reason::BadValue,
            format!("{at}.gap"),
        ),
        (
            without(&format!("{wide}/blocks")),
            Reason::BadValue,
            format!("{at}.blocks"),
        ),
        (
            set(&format!("{wide}/blocks"), json!(too_many)),
            Reason::BadValue,
            format!("{at}.blocks"),
        ),
        (
            set(block, json!("clock")),
            Reason::BadValue,
            format!("{at}.blocks[0]"),
        ),
        (
            without(&format!("{block}/block")),
            Reason::BadValue,
            format!("{at}.blocks[0].block"),
        ),
        (
            set(&format!("{block}/block"), json!("Header")),
            Reason::BadValue,
            format!("{at}.blocks[0].block"),
        ),
        (
            set(&format!("{block}/rotate"), json!(90)),
            Reason::UnknownValue,
            format!("{at}.blocks[0].rotate"),
        ),
        (
            set(&format!("{block}/image"), json!("images/sponsor.png")),
            Reason::UnknownValue,
            format!("{at}.blocks[0].image"),
        ),
        (
            without(&format!("{block}/x")),
            Reason::BadValue,
            format!("{at}.blocks[0].x"),
        ),
        (
            set(&format!("{block}/x"), json!(12)),
            Reason::BadValue,
            format!("{at}.blocks[0].x"),
        ),
        (
            set(&format!("{block}/y"), json!(-1)),
            Reason::BadValue,
            format!("{at}.blocks[0].y"),
        ),
        (
            set(&format!("{block}/w"), json!(0)),
            Reason::BadValue,
            format!("{at}.blocks[0].w"),
        ),
        (
            set(&format!("{block}/h"), json!(13)),
            Reason::BadValue,
            format!("{at}.blocks[0].h"),
        ),
        (
            set(&format!("{block}/x"), json!(1)),
            Reason::BadValue,
            format!("{at}.blocks[0].x"),
        ),
        (
            set("/variants/wide/blocks/1/y", json!(3)),
            Reason::BadValue,
            format!("{at}.blocks[1].y"),
        ),
        (
            set("/variants/wide/blocks/2/image", json!("images/sponsor.gif")),
            Reason::WrongFileKind,
            format!("{at}.blocks[2].image"),
        ),
        (
            set("/variants/wide/blocks/2/image", json!("../sponsor.png")),
            Reason::UnsafePath,
            format!("{at}.blocks[2].image"),
        ),
        (
            set(&format!("{block}/settings"), json!([])),
            Reason::BadValue,
            format!("{at}.blocks[0].settings"),
        ),
        (
            set(&format!("{block}/settings"), Value::Object(many_settings)),
            Reason::BadValue,
            format!("{at}.blocks[0].settings"),
        ),
        (
            set(&format!("{block}/settings/Weather"), json!(true)),
            Reason::BadValue,
            format!("{at}.blocks[0].settings.Weather"),
        ),
        (
            set(&format!("{block}/settings/weather"), json!(null)),
            Reason::BadValue,
            format!("{at}.blocks[0].settings.weather"),
        ),
        (
            set(&format!("{block}/settings/weather"), json!({"on": true})),
            Reason::BadValue,
            format!("{at}.blocks[0].settings.weather"),
        ),
        (
            set(&format!("{block}/settings/title"), json!("x".repeat(501))),
            Reason::BadValue,
            format!("{at}.blocks[0].settings.title"),
        ),
        (
            set("/variants/tall/columns", json!(30)),
            Reason::BadValue,
            "layout.variants.tall.columns".into(),
        ),
        (
            set("/variants/phone/blocks/1/h", json!(4)),
            Reason::BadValue,
            "layout.variants.phone.blocks[1].y".into(),
        ),
    ] {
        assert_eq!(
            refusal(&sample),
            (reason, Some(field.clone())),
            "{field}: {sample:#}"
        );
    }
}

#[test]
fn what_is_allowed_up_to_the_limits_is_read() {
    let full = layout_of(EXAMPLE);
    let set = |path: &str, value: Value| with(&full, path, Some(value));
    let block = "/variants/wide/blocks/0";
    let at_most: Vec<Value> = (0..MAX_BLOCKS)
        .map(|_| json!({"block": "clock", "x": 0, "y": 0, "w": 1, "h": 1}))
        .collect();
    let settings: Map<String, Value> = (0..MAX_SETTINGS)
        .map(|n| (format!("s{n}"), json!(n)))
        .collect();
    let grid = json!({"columns": 24, "rows": 24, "fit_rows": (0..24).collect::<Vec<_>>(),
        "padding": [200, 0], "gap": 200,
        "blocks": [{"block": "clock", "x": 23, "y": 0, "w": 1, "h": 24}]});
    for sample in [
        set("/variants/wide/blocks", json!(at_most)),
        set("/variants/wide/blocks", json!([])),
        set("/variants/wide", grid),
        set(&format!("{block}/settings"), Value::Object(settings)),
        set(
            &format!("{block}/settings/a{}", "_".repeat(31)),
            json!("x".repeat(500)),
        ),
        set(&format!("{block}/settings/level"), json!(-3)),
        // Overlapping blocks are drawn one over the other.
        set(
            "/variants/wide/blocks/1",
            json!({"block": "clock", "x": 0, "y": 0, "w": 12, "h": 12}),
        ),
        // A block the service does not know is no error.
        set(&format!("{block}/block"), json!("weather-radar")),
        // The logo may name an image of its own, or none.
        set(
            block,
            json!({"block": "logo", "x": 0, "y": 0, "w": 1, "h": 1}),
        ),
    ] {
        assert!(LayoutFile::from_value(&sample).is_ok(), "{sample:#}");
    }
}

#[test]
fn the_types_of_blocks_built_in_and_of_plugins_have_their_patterns() {
    let forty = "a".repeat(40);
    for block in [
        "clock",
        "lane-cards",
        "a",
        forty.as_str(),
        "3d-board/board.wind",
        "club/wind.gusts",
        "9/9.9",
        "club/a.3d",
        &format!("{forty}/{forty}.{forty}"),
    ] {
        assert!(is_block_type(block), "{block}");
    }
    for block in [
        "",
        "3d",
        "-clock",
        "Clock",
        "lane_cards",
        &format!("{forty}a"),
        "club/a.",
        ".wind",
        "club.wind",
        "/a.wind",
        "club/.wind",
        "club/a/b.wind",
        "club/a.wind.gusts",
        "-club/a.wind",
        "club/-a.wind",
        "club/a.-wind",
        "club/a.Wind",
        &format!("club/a.{forty}a"),
        &format!("club/{forty}a.wind"),
    ] {
        assert!(!is_block_type(block), "{block}");
    }
}

/// The UI checks the types of blocks by the same forms
/// (`ui/src/lib/views/blockEntries.ts`).
#[test]
fn the_ui_knows_the_same_forms_of_block_types() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ui/src/lib/views/blockEntries.ts");
    let source = std::fs::read_to_string(path).unwrap();
    let pattern = |name: &str| -> String {
        let start = source
            .find(&format!("export const {name} = /"))
            .unwrap_or_else(|| panic!("{name}"));
        let rest = &source[start..];
        let rest = &rest[rest.find('/').unwrap() + 1..];
        rest[..rest.find("/;").unwrap()].to_owned()
    };
    let limit = MAX_BLOCK_TYPE_CHARS - 1;
    assert_eq!(
        pattern("BUILTIN_BLOCK_TYPE"),
        format!("^[a-z][a-z0-9-]{{0,{limit}}}$")
    );
    assert_eq!(
        pattern("PLUGIN_BLOCK_NAME"),
        format!("^[a-z0-9][a-z0-9-]{{0,{limit}}}$")
    );
    assert!(source.contains("isPartId(plugin) && PLUGIN_BLOCK_NAME.test(name)"));
}

#[test]
fn the_images_are_named_with_their_field() {
    let layout = LayoutFile::from_value(&layout_of(EXAMPLE)).unwrap();
    let files: Vec<(String, String, bool)> = layout
        .files()
        .into_iter()
        .map(|file| (file.field, file.path, file.font))
        .collect();
    assert_eq!(
        files,
        [
            (
                "layout.variants.wide.blocks[2].image".to_owned(),
                "images/sponsor.png".to_owned(),
                false
            ),
            (
                "layout.variants.tall.blocks[2].image".to_owned(),
                "images/club.svg".to_owned(),
                false
            ),
        ]
    );
}

#[test]
fn a_written_layout_reads_back_the_same() {
    for layout in [
        LayoutFile::from_value(&layout_of(EXAMPLE)).unwrap(),
        starter_layout(),
    ] {
        let written = serde_json::to_value(&layout).unwrap();
        assert_eq!(LayoutFile::from_value(&written).unwrap(), layout);
    }
    let written =
        serde_json::to_value(LayoutFile::from_value(&layout_of(EXAMPLE)).unwrap()).unwrap();
    assert_eq!(
        written["variants"]["wide"]["blocks"][3]["settings"],
        json!({"gusts": 2.5, "unit": "km/h"})
    );
    assert!(
        written["variants"]["wide"]["blocks"][1]
            .get("settings")
            .is_none()
    );
    assert!(
        written["variants"]["wide"]["blocks"][1]
            .get("image")
            .is_none()
    );
}

#[test]
fn the_starter_layout_is_the_example_file_with_the_usual_blocks() {
    let starter = starter_layout();
    assert_eq!(
        starter,
        LayoutFile::from_value(&layout_of(STARTER)).unwrap()
    );
    assert!(starter.files().is_empty());
    let present: Vec<VariantName> = starter.variants.present().map(|(name, _)| name).collect();
    assert_eq!(present, VariantName::ALL);
    let blocks = |variant: &Variant| -> Vec<String> {
        variant
            .blocks
            .iter()
            .map(|block| block.block.clone())
            .collect()
    };
    // The clock, the lane cards and the standings in every variant.
    for (name, variant) in starter.variants.present() {
        let present = blocks(variant);
        for block in ["clock", "lane-cards", "standings"] {
            assert!(present.contains(&block.to_owned()), "{name:?}: {block}");
        }
    }
    assert!(blocks(&starter.variants.wide).contains(&"logo".to_owned()));
    // Across, the standings stand on the right of the cards, on their rows.
    let placed = |block: &str| {
        starter
            .variants
            .wide
            .blocks
            .iter()
            .find(|placed| placed.block == block)
            .expect(block)
    };
    let (cards, standings) = (placed("lane-cards"), placed("standings"));
    assert_eq!(standings.x, cards.x + cards.w);
    assert_eq!((standings.y, standings.h), (cards.y, cards.h));
}

#[test]
fn the_variants_read_back_by_their_names() {
    for name in VariantName::ALL {
        assert_eq!(VariantName::parse(name.as_str()), Some(name));
    }
    assert_eq!(VariantName::parse("square"), None);
    assert_eq!(VariantName::Wide.reference_size(), (1600, 900));
    assert_eq!(VariantName::Tall.reference_size(), (900, 1600));
    assert_eq!(VariantName::Phone.reference_size(), (390, 844));
}

#[test]
fn version_1_needs_no_migration() {
    let layout = layout_of(EXAMPLE);
    assert_eq!(migrate(1, layout.clone()), layout);
}
