use super::*;
use std::path::PathBuf;

fn load_from(text: &str) -> Settings {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(FILE_NAME), text).unwrap();
    Settings::load(dir.path())
}

#[test]
fn defaults_match_requirements() {
    let settings = Settings::default();
    assert_eq!(settings.output_location, OutputLocation::NextToOriginal);
    assert!(settings.keep_metadata);
    assert_eq!(settings.image_quality, 85);
    assert_eq!(settings.concurrency, None);
    assert_eq!(settings.clean_style, CleanStyle::RichText);
    assert_eq!(settings.clean_font, None);
    assert_eq!(settings.clean_font_size, None);
    assert_eq!(
        settings.clean_hotkey.as_deref(),
        Some("CommandOrControl+Shift+V")
    );
    assert!(!settings.launch_at_login);
    assert!(!settings.update_check);
    assert_eq!(settings.libre_office_path, None);
}

#[test]
fn image_quality_option_defaults_to_the_setting() {
    use crate::operations::OptionKind;
    let field = |key: &str| OptionField {
        key: key.into(),
        label: key.into(),
        kind: OptionKind::Number {
            min: Some(1.0),
            max: Some(100.0),
            step: 1.0,
            unit: None,
        },
        default: None,
        visible_if: None,
    };
    let mut fields = [field(IMAGE_QUALITY_OPTION), field("other")];
    let settings = Settings {
        image_quality: 60,
        ..Settings::default()
    };
    settings.apply_option_defaults(&mut fields);
    assert_eq!(fields[0].default, Some(OptionValue::Number(60.0)));
    assert_eq!(fields[1].default, None);
}
#[test]
fn missing_file_loads_defaults() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(Settings::load(dir.path()), Settings::default());
    assert_eq!(
        Settings::load(&dir.path().join("missing")),
        Settings::default()
    );
}

#[test]
fn round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings {
        output_location: OutputLocation::Folder(PathBuf::from("/tmp/out")),
        keep_metadata: false,
        image_quality: 70,
        concurrency: Some(3),
        clean_style: CleanStyle::Markdown,
        clean_font: Some("Inter".into()),
        clean_font_size: Some(12.5),
        clean_hotkey: None,
        launch_at_login: true,
        update_check: true,
        libre_office_path: Some(PathBuf::from("/opt/libreoffice/program/soffice")),
    };
    settings.save(dir.path()).unwrap();
    assert_eq!(Settings::load(dir.path()), settings);
}

#[test]
fn save_creates_folder_and_leaves_no_temp_file() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    Settings::default().save(&config).unwrap();
    Settings::default().save(&config).unwrap();
    let names: Vec<_> = fs::read_dir(&config)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, [FILE_NAME]);
}

#[test]
fn corrupted_file_loads_defaults() {
    assert_eq!(load_from("{ not json"), Settings::default());
    assert_eq!(load_from("[1, 2]"), Settings::default());
    assert_eq!(load_from(""), Settings::default());
}

#[test]
fn partial_file_keeps_stored_fields() {
    let settings = load_from(r#"{ "imageQuality": 60, "updateCheck": true }"#);
    assert_eq!(
        settings,
        Settings {
            image_quality: 60,
            update_check: true,
            ..Settings::default()
        }
    );
}

#[test]
fn unknown_fields_are_ignored() {
    let settings = load_from(r#"{ "keepMetadata": false, "theme": "dark" }"#);
    assert_eq!(
        settings,
        Settings {
            keep_metadata: false,
            ..Settings::default()
        }
    );
}

#[test]
fn invalid_fields_fall_back_one_by_one() {
    let settings = load_from(
        r#"{
            "keepMetadata": "yes",
            "imageQuality": 0,
            "concurrency": 0,
            "cleanFontSize": -4,
            "cleanStyle": "fancy",
            "outputLocation": { "folder": "/tmp/out" },
            "launchAtLogin": true
        }"#,
    );
    assert_eq!(
        settings,
        Settings {
            output_location: OutputLocation::Folder(PathBuf::from("/tmp/out")),
            launch_at_login: true,
            ..Settings::default()
        }
    );
}

#[test]
fn out_of_range_quality_falls_back() {
    assert_eq!(load_from(r#"{ "imageQuality": 101 }"#).image_quality, 85);
    assert_eq!(load_from(r#"{ "imageQuality": 300 }"#).image_quality, 85);
}

#[test]
fn job_concurrency_resolves_auto() {
    let auto = Settings::default().job_concurrency();
    let cores = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    assert_eq!(auto, (cores / 2).max(1));
    let fixed = Settings {
        concurrency: Some(3),
        ..Settings::default()
    };
    assert_eq!(fixed.job_concurrency(), 3);
}
