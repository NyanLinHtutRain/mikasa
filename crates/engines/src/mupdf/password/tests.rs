use super::*;

fn options(entries: &[(&str, OptionValue)]) -> OptionValues {
    let mut options = OptionValues::default();
    for (key, value) in entries {
        options.insert(*key, value.clone());
    }
    options
}

fn text(value: &str) -> OptionValue {
    OptionValue::Text(value.into())
}

#[test]
fn open_password_alone_sets_no_owner() {
    let lock = Lock::from_options(&options(&[(PASSWORD, text("secret"))])).unwrap();
    assert_eq!(lock.owner, None);
    assert_eq!(lock.secrets(), ["secret"]);
}

#[test]
fn restrictions_clear_the_print_and_copy_flags() {
    let restricted = |print: bool, copy: bool| {
        let chosen = options(&[
            (PASSWORD, text("open")),
            (RESTRICT, OptionValue::Bool(true)),
            (OWNER_PASSWORD, text("owner")),
            (ALLOW_PRINTING, OptionValue::Bool(print)),
            (ALLOW_COPYING, OptionValue::Bool(copy)),
        ]);
        Lock::from_options(&chosen).unwrap().owner.unwrap().1
    };
    assert_eq!(restricted(true, true), -4);
    assert_eq!(restricted(false, true), -2056);
    assert_eq!(restricted(true, false), -20);
    assert_eq!(restricted(false, false), -2072);
}

#[test]
fn missing_or_reused_passwords_are_rejected() {
    let restrict = (RESTRICT, OptionValue::Bool(true));
    let cases = [
        options(&[(PASSWORD, text(""))]),
        options(&[(PASSWORD, text("open")), restrict.clone()]),
        options(&[
            (PASSWORD, text("same")),
            restrict,
            (OWNER_PASSWORD, text("same")),
        ]),
    ];
    for chosen in cases {
        let result = Lock::from_options(&chosen);
        assert!(matches!(result, Err(OpError::InvalidOptions(_))));
    }
}
