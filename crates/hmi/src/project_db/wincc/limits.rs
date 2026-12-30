//! Project tags can have a one-sided range. A missing bound is distinct from
//! a bound we could not resolve. Keep decimal spelling without rounding it.
use super::screens::{Issues, columns, issue, load, value};
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    pub tag_index: usize,
    pub low: Option<Field<String>>,
    pub high: Option<Field<String>>,
}

type Id = [u8; 16];
pub(super) struct Constants(HashMap<Id, Option<String>>);

impl Constants {
    pub(super) fn read(
        db: &mdf::Database<'_>,
        tags: &Table,
        basics: &HashMap<Id, BasicRow>,
        warnings: &mut Vec<Warning>,
        issues: &mut Issues,
    ) -> Self {
        let mut values = HashMap::new();
        if !columns(
            tags,
            &["LimitLowId", "LimitLowType", "LimitHighId", "LimitHighType"],
            issues,
        ) {
            return Self(values);
        }
        let Some(t) = load(db, "HmiConstValueTable", warnings, issues) else {
            return Self(values);
        };
        if !columns(&t, &["Id", "InternalValue"], issues) {
            return Self(values);
        }
        for r in t.rows() {
            let Some(id) = value(&t, r, "Id").and_then(Value::as_guid) else {
                issue(issues, "invalid constant ID");
                continue;
            };
            let number = match value(&t, r, "InternalValue") {
                Some(Value::Text(v))
                    if basics.get(&id).is_some_and(BasicRow::active)
                        && v.parse::<f64>().is_ok_and(f64::is_finite) =>
                {
                    Some(v.clone())
                }
                _ => None,
            };
            if values.insert(id, number).is_some() {
                values.insert(id, None);
                issue(issues, "duplicate constant ID");
            }
        }
        Self(values)
    }
    fn bound(
        &self,
        kind: &Value,
        id: &Value,
        active_tags: &HashMap<Id, TagLink>,
    ) -> Option<Field<String>> {
        // Observed constant object type on both paired projects. A GUID alone
        // cannot identify a constant when the expression uses a different type.
        const CONSTANT: i64 = -535359107;
        const TAG: i64 = 1179361025;
        let reason = match (kind, id) {
            (Value::Null, Value::Null) => return None,
            (Value::Integer(CONSTANT), Value::Guid(key)) => match self.0.get(key) {
                Some(Some(n)) => return Some(Field::Understood(n.clone())),
                Some(None) => "ambiguous, inactive or nonnumeric constant".into(),
                None => "constant not found".into(),
            },
            (Value::Integer(TAG), Value::Guid(key)) => match active_tags.get(key) {
                Some(tag) => format!("tag reference {}", tag.name),
                None => "tag reference not found among active tags".into(),
            },
            (Value::Integer(k), _) if *k != CONSTANT => {
                format!("unsupported limit reference type {k}")
            }
            _ => "invalid limit type or reference".into(),
        };
        Some(Field::NotUnderstood {
            raw: id.as_guid().map(|g| guid_hex(&g)),
            reason,
        })
    }
    pub(super) fn range(
        &self,
        t: &Table,
        r: &Row,
        tag_index: usize,
        active_tags: &HashMap<Id, TagLink>,
    ) -> Option<Limits> {
        let low = self.bound(
            value(t, r, "LimitLowType")?,
            value(t, r, "LimitLowId")?,
            active_tags,
        );
        let high = self.bound(
            value(t, r, "LimitHighType")?,
            value(t, r, "LimitHighId")?,
            active_tags,
        );
        (low.is_some() || high.is_some()).then_some(Limits {
            tag_index,
            low,
            high,
        })
    }
}
