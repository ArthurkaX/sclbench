//! Motion technology objects (`IDBofFBT`) of an S7-1500 card.
//!
//! Reads `IdentES` XML (`DatablockType/@type="IDBofFBT"`, `@ofname`,
//! `HeaderData/@Version`), validates the fields `s7daemon-cli tia create`
//! accepts, rejects duplicate names or DB numbers, and formats
//! `tia-tech-objects.txt` (UTF-8, `NAME<TAB>TYPE<TAB>VERSION<TAB>NUMBER`).

use std::collections::BTreeSet;

/// A validated motion technology object to write to `tia-tech-objects.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechObject {
    pub name: String,
    pub obj_type: String,
    pub version: String,
    pub number: u32,
}

/// Outcome of classifying one `IDBofFBT` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TechObjectStatus {
    Include(TechObject),
    LeaveOut(String),
}

/// Collects valid, deduplicated motion technology objects for `tia-tech-objects.txt`.
#[derive(Debug, Default)]
pub struct TechObjectList {
    objects: Vec<TechObject>,
    seen_names: BTreeSet<String>,
    seen_numbers: BTreeSet<u32>,
}

impl TechObjectList {
    /// Classifies a block if its `IdentES` XML marks it as `IDBofFBT`.
    /// Returns `None` for any other block kind.
    pub fn try_add(
        &mut self,
        name: &str,
        number: u32,
        ident_es: Option<&[u8]>,
    ) -> Option<TechObjectStatus> {
        let xml = ident_es?;
        let text = std::str::from_utf8(xml).ok()?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let doc = roxmltree::Document::parse(text).ok()?;
        let root = doc.root_element();
        let dbt = root
            .children()
            .find(|n| n.is_element() && n.tag_name().name() == "DatablockType")?;
        if dbt.attribute("type") != Some("IDBofFBT") {
            return None;
        }

        let name = name.trim();
        let obj_type = dbt
            .attribute("ofname")
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let version = root
            .children()
            .find(|n| n.is_element() && n.tag_name().name() == "HeaderData")
            .and_then(|h| h.attribute("Version"))
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let Some(obj_type) = obj_type else {
            return Some(TechObjectStatus::LeaveOut(
                "motion technology object: missing type name".to_owned(),
            ));
        };
        let Some(version) = version else {
            return Some(TechObjectStatus::LeaveOut(format!(
                "motion technology object ({obj_type}): missing version"
            )));
        };
        if !is_valid_version(version) {
            return Some(TechObjectStatus::LeaveOut(format!(
                "motion technology object ({obj_type}): invalid version {version}"
            )));
        }
        if number == 0 {
            return Some(TechObjectStatus::LeaveOut(format!(
                "motion technology object ({obj_type}): invalid DB number 0"
            )));
        }
        if name.is_empty() {
            return Some(TechObjectStatus::LeaveOut(format!(
                "motion technology object ({obj_type}): empty name"
            )));
        }
        let name_key = name.to_ascii_lowercase();
        if self.seen_names.contains(&name_key) {
            return Some(TechObjectStatus::LeaveOut(format!(
                "motion technology object ({obj_type}): duplicate name {name}"
            )));
        }
        if self.seen_numbers.contains(&number) {
            return Some(TechObjectStatus::LeaveOut(format!(
                "motion technology object ({obj_type}): duplicate DB number {number}"
            )));
        }

        self.seen_names.insert(name_key);
        self.seen_numbers.insert(number);
        let obj = TechObject {
            name: name.to_owned(),
            obj_type: obj_type.to_owned(),
            version: version.to_owned(),
            number,
        };
        self.objects.push(obj.clone());
        Some(TechObjectStatus::Include(obj))
    }

    pub fn iter(&self) -> impl Iterator<Item = &TechObject> {
        self.objects.iter()
    }

    pub fn len(&self) -> usize {
        self.objects.len()
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// Formats `tia-tech-objects.txt` (UTF-8, LF), or `None` when empty.
    pub fn text(&self) -> Option<String> {
        if self.objects.is_empty() {
            return None;
        }
        let mut out = String::new();
        for o in &self.objects {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                o.name, o.obj_type, o.version, o.number
            ));
        }
        Some(out)
    }

    /// One-line note for `tia-notes.txt`.
    pub fn note_for(obj: &TechObject) -> String {
        format!(
            "technology object ({} {}): made by TIA with default parameters; parameters and drive/encoder links must be set by hand",
            obj.obj_type, obj.version
        )
    }
}

fn is_valid_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if !(2..=4).contains(&parts.len()) {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ident(ofname: &str, version: &str) -> Vec<u8> {
        let of_attr = if ofname.is_empty() {
            String::new()
        } else {
            format!(r#" ofname="{ofname}""#)
        };
        let hdr = if version.is_empty() {
            String::new()
        } else {
            format!(r#"<HeaderData Author="SIMATIC" Version="{version}" />"#)
        };
        format!(
            r#"<IdentES version="2.0"><DatablockType type="IDBofFBT" oftype="FBT" ofnumber="54"{of_attr} />{hdr}</IdentES>"#
        )
        .into_bytes()
    }

    #[test]
    fn collects_valid_objects_and_skips_non_idboffbt() {
        let mut list = TechObjectList::default();
        assert!(list.text().is_none());
        let non_to = br#"<IdentES><DatablockType type="IDBofFB" ofname="PID_Compact_1500" /><HeaderData Version="2.3" /></IdentES>"#;
        assert_eq!(list.try_add("Pid_1", 8, Some(non_to)), None);

        let a = list.try_add("Axis_1", 24, Some(&ident("TO_PositioningAxis", "4.0")));
        let b = list.try_add("Axis_2", 25, Some(&ident("TO_SynchronousAxis", "4.0")));
        assert!(matches!(a, Some(TechObjectStatus::Include(_))));
        assert!(matches!(b, Some(TechObjectStatus::Include(_))));
        assert_eq!(list.len(), 2);
        assert_eq!(
            list.text().as_deref(),
            Some("Axis_1\tTO_PositioningAxis\t4.0\t24\nAxis_2\tTO_SynchronousAxis\t4.0\t25\n")
        );
        let note = TechObjectList::note_for(list.iter().next().expect("one object"));
        assert!(note.contains("default parameters"), "{note}");
        assert!(note.contains("drive/encoder links"), "{note}");
    }

    #[test]
    fn leaves_out_missing_fields_bad_version_and_duplicates() {
        let mut list = TechObjectList::default();
        assert!(matches!(
            list.try_add("NoType", 10, Some(&ident("", "4.0"))),
            Some(TechObjectStatus::LeaveOut(r)) if r.contains("missing type")
        ));
        assert!(matches!(
            list.try_add("NoVer", 11, Some(&ident("TO_SpeedAxis", ""))),
            Some(TechObjectStatus::LeaveOut(r)) if r.contains("missing version")
        ));
        assert!(matches!(
            list.try_add("BadVer", 12, Some(&ident("TO_SpeedAxis", "4"))),
            Some(TechObjectStatus::LeaveOut(r)) if r.contains("invalid version")
        ));
        assert!(matches!(
            list.try_add("ZeroDb", 0, Some(&ident("TO_SpeedAxis", "4.0"))),
            Some(TechObjectStatus::LeaveOut(r)) if r.contains("DB number 0")
        ));
        assert!(matches!(
            list.try_add("Axis_1", 24, Some(&ident("TO_PositioningAxis", "4.0"))),
            Some(TechObjectStatus::Include(_))
        ));
        assert!(matches!(
            list.try_add("axis_1", 25, Some(&ident("TO_PositioningAxis", "4.0"))),
            Some(TechObjectStatus::LeaveOut(r)) if r.contains("duplicate name")
        ));
        assert!(matches!(
            list.try_add("Axis_2", 24, Some(&ident("TO_SynchronousAxis", "4.0"))),
            Some(TechObjectStatus::LeaveOut(r)) if r.contains("duplicate DB number")
        ));
        assert_eq!(list.len(), 1);
    }
}
