use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use specta::Type;

use super::descriptor::EditorKind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OptionField {
    pub key: String,
    pub label: String,
    pub kind: OptionKind,
    pub default: Option<OptionValue>,
    pub visible_if: Option<VisibleIf>,
}

/// Shows a field only while the option `key` has the value `equals`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct VisibleIf {
    pub key: String,
    pub equals: OptionValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum OptionKind {
    Select {
        choices: Vec<Choice>,
    },
    Number {
        min: Option<f64>,
        max: Option<f64>,
        step: f64,
        unit: Option<String>,
    },
    Toggle,
    Text,
    Password,
    Color,
    FileSize,
    PageRanges,
    /// A reorderable list of the input files.
    Order,
    Edit {
        editor: EditorKind,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum OptionValue {
    /// Value of Select, Text, Password, Color and PageRanges fields.
    Text(String),
    Number(f64),
    Bool(bool),
    Bytes(#[specta(type = f64)] u64),
    /// Input file indexes in the chosen order.
    Order(Vec<u32>),
    Edit(#[specta(type = specta_typescript::Unknown)] serde_json::Value),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct OptionValues(pub(super) BTreeMap<String, OptionValue>);

impl OptionValues {
    pub fn get(&self, key: &str) -> Option<&OptionValue> {
        self.0.get(key)
    }

    pub fn insert(&mut self, key: impl Into<String>, value: OptionValue) {
        self.0.insert(key.into(), value);
    }
}
