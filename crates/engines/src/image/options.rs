use super::pixels;
use image::Rgb;
use mikasa_core::catalog::Format;
use mikasa_core::operations::{OptionField, OptionKind, OptionValue, OptionValues, VisibleIf};
use mikasa_core::settings::{IMAGE_QUALITY_OPTION, Settings};
const KEEP_TRANSPARENCY: &str = "keepTransparency";
const BACKGROUND: &str = "background";
const WHITE: &str = "#ffffff";
/// How one conversion encodes its output, resolved from the job's options and settings.
pub struct Encoding {
    pub quality: u8,
    /// `None` keeps transparency; otherwise transparent pixels are laid on this color.
    pub background: Option<Rgb<u8>>,
    pub keep_metadata: bool,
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
        }
    }
}
/// The options shown for converting to `output`.
pub fn fields(output: Format) -> Vec<OptionField> {
    let mut fields = Vec::new();
    if matches!(
        output,
        Format::Jpg | Format::Webp | Format::Heic | Format::Avif
    ) {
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
fn field(key: &str, label: &str, kind: OptionKind, default: Option<OptionValue>) -> OptionField {
    OptionField {
        key: key.into(),
        label: label.into(),
        kind,
        default,
        visible_if: None,
    }
}
