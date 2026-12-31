//! `sclbench compare`: declaration layouts of the same units in an upload
//! export and an offline export; `tia_verify` compares TIA Portal export texts.

pub mod tia_verify;

use crate::{
    exit::Failure,
    text::{print_diagnostics, text},
};
use sclbench_awl::{
    Decl, DeclarationTree, LayoutIssue, SplitSource, Unit, layout, parse_declarations, split_source,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::Path,
};

/// One parsed export with its UDT declarations, which layouts expand. A
/// UDT whose declarations do not parse cleanly is kept out of `udts`, so a
/// layout that needs it reports it missing; `broken` tells the two apart.
struct Export {
    data: Vec<u8>,
    split: SplitSource,
    udts: HashMap<Vec<u8>, DeclarationTree>,
    broken: BTreeSet<String>,
}

impl Export {
    fn new(data: Vec<u8>, split: SplitSource) -> Self {
        let mut udts = HashMap::new();
        let mut broken = BTreeSet::new();
        for u in split
            .units
            .iter()
            .filter(|u| u.kind == sclbench_awl::UnitKind::Type)
        {
            let parsed = parse_declarations(u, &data);
            if parsed.diagnostics.is_empty() {
                udts.insert(u.identifier.clone(), parsed.tree);
            } else {
                broken.insert(text(&u.identifier, "utf-8").to_ascii_uppercase());
            }
        }
        Self {
            data,
            split,
            udts,
            broken,
        }
    }

    /// The layout of `unit`, or why it cannot be compared: a partial
    /// layout proves nothing, equal or not.
    fn layout(&self, unit: &Unit) -> Result<DeclarationTree, String> {
        let laid = layout(unit, &self.udts);
        match laid.issues.first() {
            None => Ok(laid.tree),
            Some(LayoutIssue::MissingUdt(name)) if self.broken.contains(name) => {
                Err(format!("{name} has declaration diagnostics"))
            }
            Some(issue) => Err(issue.to_string()),
        }
    }

    /// Units by (kind, upper-case name without quotes).
    fn units(&self) -> BTreeMap<(String, String), &Unit> {
        self.split.units.iter().map(|u| (unit_key(u), u)).collect()
    }
}

fn unit_name(unit: &Unit) -> String {
    text(&unit.identifier, "utf-8")
        .trim_matches('"')
        .to_ascii_uppercase()
}

fn unit_key(unit: &Unit) -> (String, String) {
    (unit.kind.to_string(), unit_name(unit))
}

enum Outcome {
    OnlyOffline,
    OnlyUpload,
    NotComparable { reason: String },
    Different { first_path: String },
    Equal,
}

impl Outcome {
    fn status(&self) -> &'static str {
        match self {
            Self::OnlyOffline => "only_offline",
            Self::OnlyUpload => "only_upload",
            Self::NotComparable { .. } => "not_comparable",
            Self::Different { .. } => "different",
            Self::Equal => "equal",
        }
    }
}

struct Row {
    kind: String,
    id: String,
    outcome: Outcome,
}

impl Row {
    fn json(&self) -> serde_json::Value {
        let mut row =
            serde_json::json!({"kind":self.kind,"id":self.id,"status":self.outcome.status()});
        match &self.outcome {
            Outcome::NotComparable { reason } => row["reason"] = reason.as_str().into(),
            Outcome::Different { first_path } => row["first_path"] = first_path.as_str().into(),
            Outcome::Equal => row["first_path"] = serde_json::Value::Null,
            Outcome::OnlyOffline | Outcome::OnlyUpload => {}
        }
        row
    }

    fn line(&self) -> String {
        let detail = match &self.outcome {
            Outcome::Different { first_path } => format!(" at {first_path}"),
            Outcome::NotComparable { reason } => format!(" ({reason})"),
            _ => String::new(),
        };
        format!(
            "{} {} {}{detail}",
            self.kind,
            self.id,
            self.outcome.status()
        )
    }
}

pub fn run(upload: &Path, offline: &Path, json: bool) -> Result<(), Failure> {
    let (a, b) = match (fs::read(upload), fs::read(offline)) {
        (Ok(a), Ok(b)) => (a, b),
        (a, b) => {
            let mut messages = Vec::new();
            if let Err(e) = a {
                messages.push(format!("{}: {e}", upload.display()));
            }
            if let Err(e) = b {
                messages.push(format!("{}: {e}", offline.display()));
            }
            return Err(Failure::input(messages.join("\n")));
        }
    };
    let (split_a, split_b) = (split_source(&a), split_source(&b));
    // Refused: a block cut short swallows the blocks after it, and a
    // comparison of what is left would report them missing on one side.
    // The diagnostics say where; declaration diagnostics make one block
    // not comparable instead (`Export::layout`).
    if !split_a.diagnostics.is_empty() || !split_b.diagnostics.is_empty() {
        let shown = |path: &Path| path.display().to_string();
        print_diagnostics(&shown(upload), &split_a.diagnostics, "utf-8");
        print_diagnostics(&shown(offline), &split_b.diagnostics, "utf-8");
        return Err(Failure::diagnostics("parse diagnostics in input exports"));
    }
    let (a, b) = (Export::new(a, split_a), Export::new(b, split_b));
    let rows = compare_exports(&a, &b);
    let mut counts = BTreeMap::<String, usize>::new();
    for row in &rows {
        *counts.entry(row.outcome.status().into()).or_default() += 1;
    }
    if json {
        let rows = rows.iter().map(Row::json).collect::<Vec<_>>();
        outln!("{}", serde_json::json!({"counts":counts,"blocks":rows}))?;
    } else {
        outln!(
            "{}",
            counts
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        )?;
        for row in rows {
            outln!("{}", row.line())?;
        }
    }
    Ok(())
}

/// One row per unit of either export, ordered by kind and name.
fn compare_exports(a: &Export, b: &Export) -> Vec<Row> {
    let offline_fbs = b
        .split
        .units
        .iter()
        .filter(|u| u.kind == sclbench_awl::UnitKind::FunctionBlock)
        .map(unit_name)
        .collect::<BTreeSet<_>>();
    let left = a.units();
    let right = b.units();
    let keys = left
        .keys()
        .chain(right.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    keys.into_iter()
        .map(|key| {
            let outcome = match (left.get(&key), right.get(&key)) {
                (Some(x), Some(y)) => compare_units(x, y, a, b, &offline_fbs),
                (Some(_), None) => Outcome::OnlyUpload,
                // Every key comes from one side or the other, so (None, None)
                // cannot occur.
                (None, _) => Outcome::OnlyOffline,
            };
            let (kind, id) = key;
            Row { kind, id, outcome }
        })
        .collect()
}

fn compare_units(
    x: &Unit,
    y: &Unit,
    a: &Export,
    b: &Export,
    offline_fbs: &BTreeSet<String>,
) -> Outcome {
    // An instance DB's layout comes from its FB; without that FB in the
    // offline export there is nothing to compare it with.
    if let Some(reference) = parse_declarations(x, &a.data).tree.reference
        && reference
            .trim_ascii()
            .to_ascii_uppercase()
            .starts_with(b"FB ")
    {
        let fb = String::from_utf8_lossy(reference.trim_ascii()).to_ascii_uppercase();
        if !offline_fbs.contains(&fb) {
            let reason = format!(
                "{} missing",
                String::from_utf8_lossy(reference.trim_ascii())
            );
            return Outcome::NotComparable { reason };
        }
    }
    let (lx, ly) = match (a.layout(x), b.layout(y)) {
        (Ok(lx), Ok(ly)) => (lx, ly),
        (Err(reason), _) => {
            return Outcome::NotComparable {
                reason: format!("upload: {reason}"),
            };
        }
        (_, Err(reason)) => {
            return Outcome::NotComparable {
                reason: format!("offline: {reason}"),
            };
        }
    };
    match first_layout_difference(&lx, &ly) {
        Some(first_path) => Outcome::Different { first_path },
        None => Outcome::Equal,
    }
}

fn first_layout_difference(a: &DeclarationTree, b: &DeclarationTree) -> Option<String> {
    fn decls(a: &[Decl], b: &[Decl], path: &str) -> Option<String> {
        if a.len() != b.len() {
            return Some(format!("{path}.length"));
        }
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            let p = format!("{path}[{i}]");
            if x.ty != y.ty {
                return Some(format!("{p}.type"));
            }
            if let Some(d) = decls(&x.children, &y.children, &format!("{p}.child")) {
                return Some(d);
            }
        }
        None
    }
    if a.sections.len() != b.sections.len() {
        return Some("sections.length".into());
    }
    for (i, (x, y)) in a.sections.iter().zip(&b.sections).enumerate() {
        if x.name != y.name {
            return Some(format!("section[{i}].name"));
        }
        if let Some(d) = decls(
            &x.declarations,
            &y.declarations,
            &format!("{}", String::from_utf8_lossy(&x.name)),
        ) {
            return Some(d);
        }
    }
    if a.return_type != b.return_type {
        return Some("return_type".into());
    }
    if a.reference != b.reference {
        return Some("reference".into());
    }
    None
}
