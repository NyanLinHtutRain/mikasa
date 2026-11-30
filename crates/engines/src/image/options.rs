use super::pixels;
use crate::svg;
use image::Rgb;
use mikasa_core::catalog::Format;
use mikasa_core::operations::{
    Choice, OptionField, OptionKind, OptionValue, OptionValues, VisibleIf,
};
use mikasa_core::settings::{IMAGE_QUALITY_OPTION, Settings};
const KEEP_TRANSPARENCY: &str = "keepTransparency";
const BACKGROUND: &str = "background";
const CUSTOM_WIDTH: &str = "customWidth";
const WIDTH: &str = "width";
const DEFAULT_WIDTH: f64 = 2048.0;
const WHITE: &str = "#ffffff";
/// How one conversion encodes its output, resolved from the job's options and settings.
pub struct Encoding {
    pub quality: u8,
    /// `None` keeps transparency; otherwise transparent pixels are laid on this color.
    pub background: Option<Rgb<u8>>,
    pub keep_metadata: bool,
    /// Pixel width for SVG input, set only when a custom width is on; `None` uses the SVG's size.
    pub width: Option<u32>,
}
impl Encoding {
    pub fn new(options: &OptionValues, to: Format, settings: &Settings) -> Self {
        let quality = options
            .number(IMAGE_QUALITY_OPTION)
            .map_or(settings.image_quality, |quality| {
                quality.clamp(1.0, 100.0) as u8
            });
        let keep_transparency =
            pixels::has_alpha(to) && options.flag(KEEP_TRANSPARENCY) != Some(false);
        let background = (!keep_transparency).then(|| {
            let hex = options.text(BACKGROUND).unwrap_or(WHITE);
            pixels::parse_color(hex).unwrap_or(Rgb([255, 255, 255]))
        });
        Self {
            quality,
            background,
            keep_metadata: settings.keep_metadata,
            width: svg_width(options),
        }
    }
}
/// The options shown for converting to `output`.
pub fn fields(output: Format) -> Vec<OptionField> {
    let mut fields = Vec::new();
    if has_quality(output) {
        fields.push(field(
            IMAGE_QUALITY_OPTION,
            "Quality",
            OptionKind::Number {
                min: Some(1.0),
                max: Some(100.0),
                step: 1.0,
                unit: None,
            },
            None,
        ));
    }
    let mut background = field(
        BACKGROUND,
        "Background color",
        OptionKind::Color,
        Some(OptionValue::Text(WHITE.into())),
    );
    if pixels::has_alpha(output) {
        fields.push(field(
            KEEP_TRANSPARENCY,
            "Keep transparency",
            OptionKind::Toggle,
            Some(OptionValue::Bool(true)),
        ));
        background.visible_if = Some(VisibleIf {
            key: KEEP_TRANSPARENCY.into(),
            equals: OptionValue::Bool(false),
        });
    }
    fields.push(background);
    fields
}
/// True for outputs whose encoder takes a quality setting.
pub fn has_quality(format: Format) -> bool {
    matches!(
        format,
        Format::Jpg | Format::Webp | Format::Heic | Format::Avif
    )
}
/// The chosen pixel width for SVG input; `None` uses the SVG's own size.
pub fn svg_width(options: &OptionValues) -> Option<u32> {
    options
        .number(WIDTH)
        .map(|width| width.clamp(1.0, f64::from(svg::MAX_SIDE)) as u32)
}
/// [`fields`] plus [`svg_width_fields`].
pub fn svg_fields(output: Format) -> Vec<OptionField> {
    let mut fields = fields(output);
    fields.extend(svg_width_fields());
    fields
}
/// A custom width toggle and the width it enables, for SVG input.
pub fn svg_width_fields() -> [OptionField; 2] {
    let toggle = field(
        CUSTOM_WIDTH,
        "Custom width",
        OptionKind::Toggle,
        Some(OptionValue::Bool(false)),
    );
    let kind = OptionKind::Number {
        min: Some(1.0),
        max: Some(f64::from(svg::MAX_SIDE)),
        step: 1.0,
        unit: Some("px".into()),
    };
    let mut width = field(
        WIDTH,
        "Width",
        kind,
        Some(OptionValue::Number(DEFAULT_WIDTH)),
    );
    width.visible_if = Some(VisibleIf {
        key: CUSTOM_WIDTH.into(),
        equals: OptionValue::Bool(true),
    });
    [toggle, width]
}
pub fn field(
    key: &str,
    label: &str,
    kind: OptionKind,
    default: Option<OptionValue>,
) -> OptionField {
    OptionField {
        key: key.into(),
        label: label.into(),
        kind,
        default,
        visible_if: None,
    }
}
/// A select field of `(value, label)` choices, starting on `default`.
pub fn select(key: &str, label: &str, choices: &[(&str, &str)], default: &str) -> OptionField {
    let choices = choices
        .iter()
        .map(|(value, label)| Choice {
            value: (*value).into(),
            label: (*label).into(),
        })
        .collect();
    field(
        key,
        label,
        OptionKind::Select { choices },
        Some(OptionValue::Text(default.into())),
    )
}
/// `field`, shown only while the option `key` is `equals`.
pub fn shown_when(mut field: OptionField, key: &str, equals: &str) -> OptionField {
    field.visible_if = Some(VisibleIf {
        key: key.into(),
        equals: OptionValue::Text(equals.into()),
    });
    field
}
