//! A record of a parsed section that could not be read: kept in the result
//! with the section, index and reason instead of vanishing.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedRecord {
    pub section: String,
    pub index: usize,
    pub reason: String,
}
