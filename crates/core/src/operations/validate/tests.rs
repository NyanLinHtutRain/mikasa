use serde_json::json;

use crate::errors::OpError;
use crate::operations::{
    Choice, EditorKind, OptionField, OptionKind, OptionValue, OptionValues, VisibleIf,
};

fn field(key: &str, kind: OptionKind, default: Option<OptionValue>) -> OptionField {
    OptionField {
        key: key.into(),
        label: key.to_uppercase(),
        kind,
        default,
        visible_if: None,
    }
}

fn values(pairs: &[(&str, OptionValue)]) -> OptionValues {
    let mut values = OptionValues::default();
    for (key, value) in pairs {
        values.insert(*key, value.clone());
    }
    values
}

fn text(value: &str) -> OptionValue {
    OptionValue::Text(value.into())
}

fn check(kind: OptionKind, value: OptionValue) -> Result<OptionValues, OpError> {
    values(&[("x", value)]).validate(&[field("x", kind, None)])
}

fn error(result: Result<OptionValues, OpError>) -> String {
    match result {
        Err(OpError::InvalidOptions(message)) => message,
        Ok(values) => panic!("expected an error, got {values:?}"),
    }
}

fn select() -> OptionKind {
    OptionKind::Select {
        choices: ["fast", "small"]
            .map(|value| Choice {
                value: value.into(),
                label: value.into(),
            })
            .to_vec(),
    }
}

fn number() -> OptionKind {
    OptionKind::Number {
        min: Some(1.0),
        max: Some(100.0),
        step: 1.0,
        unit: Some("%".into()),
    }
}

#[test]
fn select_accepts_only_listed_choices() {
    assert!(check(select(), text("fast")).is_ok());
    assert_eq!(
        error(check(select(), text("slow"))),
        "X has no choice \"slow\"."
    );
}

#[test]
fn number_checks_range_and_finiteness() {
    assert!(check(number(), OptionValue::Number(100.0)).is_ok());
    assert_eq!(
        error(check(number(), OptionValue::Number(0.5))),
        "X must be at least 1."
    );
    assert_eq!(
        error(check(number(), OptionValue::Number(101.0))),
        "X must be at most 100."
    );
    assert_eq!(
        error(check(number(), OptionValue::Number(f64::NAN))),
        "X must be a number."
    );
    let unbounded = OptionKind::Number {
        min: None,
        max: None,
        step: 0.1,
        unit: None,
    };
    assert!(check(unbounded, OptionValue::Number(-5000.0)).is_ok());
}

#[test]
fn toggle_text_and_password_accept_their_kind() {
    assert!(check(OptionKind::Toggle, OptionValue::Bool(true)).is_ok());
    assert!(check(OptionKind::Text, text("Report")).is_ok());
    assert!(check(OptionKind::Password, text("secret")).is_ok());
    assert!(check(OptionKind::Toggle, text("yes")).is_err());
    assert!(check(OptionKind::Password, OptionValue::Number(1.0)).is_err());
}

#[test]
fn color_must_be_six_digit_hex() {
    assert!(check(OptionKind::Color, text("#1A2b3c")).is_ok());
    for bad in ["1a2b3c", "#abc", "#12345g", "#1a2b3c4"] {
        assert_eq!(
            error(check(OptionKind::Color, text(bad))),
            "X must be a color like #1a2b3c."
        );
    }
}

#[test]
fn file_size_takes_bytes() {
    assert!(check(OptionKind::FileSize, OptionValue::Bytes(1_000_000)).is_ok());
    assert!(check(OptionKind::FileSize, OptionValue::Number(1.0)).is_err());
}

#[test]
fn page_ranges_follow_the_grammar() {
    for good in ["1", "1-3", "2-end", "1-3, 5, 7-end", "4-4"] {
        assert!(check(OptionKind::PageRanges, text(good)).is_ok(), "{good}");
    }
    for bad in [
        "", "0", "3-1", "1-", "-2", "a", "1,,2", "+1", "1-3-5", "end",
    ] {
        assert!(check(OptionKind::PageRanges, text(bad)).is_err(), "{bad}");
    }
}

#[test]
fn order_rejects_duplicate_indexes() {
    assert!(check(OptionKind::Order, OptionValue::Order(vec![2, 0, 1])).is_ok());
    assert_eq!(
        error(check(OptionKind::Order, OptionValue::Order(vec![0, 1, 0]))),
        "X lists the same file more than once."
    );
}

#[test]
fn edit_takes_an_edit_spec() {
    let edit = OptionKind::Edit {
        editor: EditorKind::Image,
    };
    assert!(check(edit.clone(), OptionValue::Edit(json!({"crop": null}))).is_ok());
    assert_eq!(
        error(check(edit, text("crop"))),
        "X has the wrong kind of value."
    );
}

#[test]
fn defaults_fill_missing_values() {
    let fields = [field("q", number(), Some(OptionValue::Number(85.0)))];
    let resolved = OptionValues::default().validate(&fields).unwrap();
    assert_eq!(resolved.get("q"), Some(&OptionValue::Number(85.0)));
}

#[test]
fn required_value_without_default_is_an_error() {
    let fields = [field("pw", OptionKind::Password, None)];
    assert_eq!(
        error(OptionValues::default().validate(&fields)),
        "PW needs a value."
    );
}

#[test]
fn unknown_keys_are_rejected() {
    let fields = [field("q", number(), Some(OptionValue::Number(85.0)))];
    assert_eq!(
        error(values(&[("z", OptionValue::Bool(true))]).validate(&fields)),
        "The option \"z\" is not known."
    );
}

#[test]
fn hidden_fields_are_skipped_and_dropped() {
    let mode = field("mode", select(), Some(text("fast")));
    let mut size = field("size", OptionKind::FileSize, None);
    size.visible_if = Some(VisibleIf {
        key: "mode".into(),
        equals: text("small"),
    });
    let fields = [mode, size];

    let resolved = OptionValues::default().validate(&fields).unwrap();
    assert_eq!(resolved, values(&[("mode", text("fast"))]));

    let resolved = values(&[("size", OptionValue::Bytes(5))])
        .validate(&fields)
        .unwrap();
    assert_eq!(resolved.get("size"), None);

    let small = values(&[("mode", text("small"))]);
    assert_eq!(error(small.validate(&fields)), "SIZE needs a value.");
}
