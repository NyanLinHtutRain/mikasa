//! Edit specs the editors build and the engines apply.
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::errors::OpError;
use crate::operations::OptionValue;

/// What the page organizer asks for: the output's pages, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PageEdit {
    pub pages: Vec<PageOp>,
}

/// One output page: a source page number from 1 and the degrees it turns clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PageOp {
    pub page: u32,
    #[serde(default)]
    pub rotate: u16,
}

impl PageEdit {
    /// Reads the spec from an option value and checks it against a document of `count` pages.
    pub fn parse(value: Option<&OptionValue>, count: u32) -> Result<Self, OpError> {
        let Some(OptionValue::Edit(value)) = value else {
            return Err(invalid_spec());
        };
        let edit: Self = serde_json::from_value(value.clone()).map_err(|_| invalid_spec())?;
        if edit.pages.is_empty() {
            return Err(OpError::InvalidOptions(
                "Keep at least one page. Open the organizer again.".into(),
            ));
        }
        let mut seen = vec![false; count as usize];
        for op in &edit.pages {
            let slot = op
                .page
                .checked_sub(1)
                .and_then(|i| seen.get_mut(i as usize));
            match slot {
                Some(seen) if !*seen && op.rotate % 90 == 0 && op.rotate < 360 => *seen = true,
                _ => return Err(invalid_spec()),
            }
        }
        Ok(edit)
    }
}

fn invalid_spec() -> OpError {
    OpError::InvalidOptions(
        "The editor sent changes Mikasa cannot read. Open the editor again.".into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn parse(value: Value) -> Result<PageEdit, OpError> {
        PageEdit::parse(Some(&OptionValue::Edit(value)), 3)
    }

    #[test]
    fn accepts_reordered_rotated_and_dropped_pages() {
        let edit = parse(json!({ "pages": [{ "page": 3, "rotate": 90 }, { "page": 1 }] }));
        let pages = edit.unwrap().pages;
        assert_eq!(
            pages,
            [
                PageOp {
                    page: 3,
                    rotate: 90
                },
                PageOp { page: 1, rotate: 0 }
            ]
        );
    }

    #[test]
    fn rejects_empty_repeated_missing_or_badly_turned_pages() {
        assert!(PageEdit::parse(None, 3).is_err());
        for pages in [
            json!([]),
            json!([{ "page": 1 }, { "page": 1 }]),
            json!([{ "page": 0 }]),
            json!([{ "page": 4 }]),
            json!([{ "page": 2, "rotate": 45 }]),
            json!([{ "page": 2, "rotate": 360 }]),
            json!("all"),
        ] {
            let result = parse(json!({ "pages": pages }));
            assert!(matches!(result, Err(OpError::InvalidOptions(_))), "{pages}");
        }
    }
}
