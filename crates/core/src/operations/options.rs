use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use specta::Type;

use super::descriptor::EditorKind;
use crate::errors::OpError;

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
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(OptionValue::Text(text)) => Some(text),
            _ => None,
        }
    }
    pub fn number(&self, key: &str) -> Option<f64> {
        match self.get(key) {
            Some(OptionValue::Number(number)) => Some(*number),
            _ => None,
        }
    }
    pub fn bytes(&self, key: &str) -> Option<u64> {
        match self.get(key) {
            Some(OptionValue::Bytes(bytes)) => Some(*bytes),
            _ => None,
        }
    }
    pub fn flag(&self, key: &str) -> Option<bool> {
        match self.get(key) {
            Some(OptionValue::Bool(flag)) => Some(*flag),
            _ => None,
        }
    }

    /// The input indexes the Order option `key` lists; it must name each of `count` inputs once.
    pub fn order(&self, key: &str, count: usize) -> Result<Vec<usize>, OpError> {
        let invalid = || {
            OpError::InvalidOptions(
                "Order must list each file once. Choose the files again.".into(),
            )
        };
        let Some(OptionValue::Order(indexes)) = self.get(key) else {
            return Err(invalid());
        };
        let order: Vec<usize> = indexes.iter().map(|&index| index as usize).collect();
        let mut sorted = order.clone();
        sorted.sort_unstable();
        if count == 0 || !sorted.into_iter().eq(0..count) {
            return Err(invalid());
        }
        Ok(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_lists_every_input_once() {
        let mut options = OptionValues::default();
        assert!(options.order("order", 2).is_err());
        options.insert("order", OptionValue::Order(vec![2, 0, 1]));
        assert_eq!(options.order("order", 3).unwrap(), [2, 0, 1]);
        for wrong in [vec![0, 1], vec![0, 1, 3], vec![]] {
            options.insert("order", OptionValue::Order(wrong));
            assert!(options.order("order", 3).is_err());
        }
    }
}
