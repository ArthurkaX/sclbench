//! Shared row types and helpers of the comparison.

use super::super::model::LocalizedText;
use super::super::model::language_label;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
pub struct TextRow {
    pub lcid: Option<u16>,
    pub language: String,
    pub text: String,
}

impl TextRow {
    pub(super) fn from_model(text: &LocalizedText) -> Self {
        Self {
            lcid: text.lcid,
            language: text.language.clone(),
            text: text.text.clone(),
        }
    }

    pub(crate) fn label(&self) -> String {
        language_label(self.lcid, &self.language)
    }
}

pub(super) fn texts_by_language(texts: &[LocalizedText]) -> BTreeMap<String, &LocalizedText> {
    texts.iter().map(|text| (text.key(), text)).collect()
}

pub(super) fn text_rows(texts: &[LocalizedText]) -> Vec<TextRow> {
    texts.iter().map(TextRow::from_model).collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct FieldPair {
    pub name: String,
    pub a: String,
    pub b: String,
}
