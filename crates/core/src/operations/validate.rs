use crate::errors::OpError;

use super::options::{OptionField, OptionKind, OptionValue, OptionValues};

impl OptionValues {
    /// Checks the values against `fields` and returns them with defaults filled in
    /// and values of hidden fields dropped.
    pub fn validate(&self, fields: &[OptionField]) -> Result<OptionValues, OpError> {
        if let Some(key) = self.0.keys().find(|k| !fields.iter().any(|f| &f.key == *k)) {
            return Err(invalid(format!("The option \"{key}\" is not known.")));
        }
        let mut resolved = OptionValues::default();
        for field in fields.iter().filter(|f| self.is_visible(f, fields)) {
            let value = self
                .0
                .get(&field.key)
                .or(field.default.as_ref())
                .ok_or_else(|| invalid(format!("{} needs a value.", field.label)))?;
            check(field, value)?;
            resolved.insert(field.key.clone(), value.clone());
        }
        Ok(resolved)
    }

    fn is_visible(&self, field: &OptionField, fields: &[OptionField]) -> bool {
        let Some(condition) = &field.visible_if else {
            return true;
        };
        let current = self.0.get(&condition.key).or_else(|| {
            fields
                .iter()
                .find(|f| f.key == condition.key)
                .and_then(|f| f.default.as_ref())
        });
        current == Some(&condition.equals)
    }
}

fn check(field: &OptionField, value: &OptionValue) -> Result<(), OpError> {
    let label = &field.label;
    match (&field.kind, value) {
        (OptionKind::Select { choices }, OptionValue::Text(text)) => {
            if choices.iter().any(|c| &c.value == text) {
                Ok(())
            } else {
                Err(invalid(format!("{label} has no choice \"{text}\".")))
            }
        }
        (OptionKind::Number { min, max, .. }, OptionValue::Number(number)) => {
            check_number(label, *number, *min, *max)
        }
        (OptionKind::Color, OptionValue::Text(text)) if !is_hex_color(text) => {
            Err(invalid(format!("{label} must be a color like #1a2b3c.")))
        }
        (OptionKind::PageRanges, OptionValue::Text(text)) if !is_page_ranges(text) => Err(invalid(
            format!("{label} must list pages or ranges like 1-3, 5, 7-end."),
        )),
        (OptionKind::Order, OptionValue::Order(indexes)) if has_duplicates(indexes) => Err(
            invalid(format!("{label} lists the same file more than once.")),
        ),
        (OptionKind::Toggle, OptionValue::Bool(_))
        | (
            OptionKind::Text | OptionKind::Password | OptionKind::Color | OptionKind::PageRanges,
            OptionValue::Text(_),
        )
        | (OptionKind::FileSize, OptionValue::Bytes(_))
        | (OptionKind::Order, OptionValue::Order(_))
        | (OptionKind::Edit { .. }, OptionValue::Edit(_)) => Ok(()),
        _ => Err(invalid(format!("{label} has the wrong kind of value."))),
    }
}

fn check_number(
    label: &str,
    number: f64,
    min: Option<f64>,
    max: Option<f64>,
) -> Result<(), OpError> {
    if !number.is_finite() {
        return Err(invalid(format!("{label} must be a number.")));
    }
    if let Some(min) = min.filter(|min| number < *min) {
        return Err(invalid(format!("{label} must be at least {min}.")));
    }
    if let Some(max) = max.filter(|max| number > *max) {
        return Err(invalid(format!("{label} must be at most {max}.")));
    }
    Ok(())
}

fn is_hex_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn is_page_ranges(text: &str) -> bool {
    text.split(',').all(|item| match item.split_once('-') {
        None => page(item).is_some(),
        Some((start, end)) if end.trim() == "end" => page(start).is_some(),
        Some((start, end)) => matches!((page(start), page(end)), (Some(s), Some(e)) if s <= e),
    })
}

fn page(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|n| *n >= 1)
}

fn has_duplicates(indexes: &[u32]) -> bool {
    let mut sorted = indexes.to_vec();
    sorted.sort_unstable();
    sorted.windows(2).any(|pair| pair[0] == pair[1])
}

fn invalid(message: String) -> OpError {
    OpError::InvalidOptions(message)
}

#[cfg(test)]
mod tests;
