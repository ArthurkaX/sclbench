//! What each kept panel or `.hmi` project database gave: its addresses
//! against the programs' DBs and symbols, and the names its tags claim.

use super::{
    Names, PlcProgram,
    conflicts::{Claim, Claims, same_member},
};
use crate::{
    exit::Failure,
    hmi::{
        join::{
            AddressGroup, Layout, MatchKind, PanelJoin, ProgramLayouts, join_panel, join_project,
        },
        propose::{exact_variable, meaningful},
    },
    io::given,
};
use sclbench_db::{NameRow, NameSource, NameStatus, OriginalKind, Store};
use std::collections::BTreeMap;

#[derive(serde::Serialize)]
pub(super) struct Panel {
    pub name: String,
    pub format: &'static str,
    pub bytes: u64,
    pub imported_at: String,
    /// Why nothing below is counted: today's reader refuses the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    pub tags: usize,
    pub alarms: usize,
    pub text_lists: usize,
    /// The PLC addresses its tags, alarms and screens name.
    pub addresses: usize,
    /// Of them: those a DB of the project holds or its code uses.
    pub in_project: usize,
    /// The others: a DB the project lacks, or an address no code uses.
    pub not_in_project: Vec<String>,
    /// Several PLC connections: its names are not compared.
    pub several_connections: bool,
    pub names: Names,
    pub conflicts: usize,
}

struct Counted {
    tags: usize,
    alarms: usize,
    text_lists: usize,
    joins: Vec<PanelJoin>,
}

pub(super) fn panels(
    store: &Store,
    programs: &[PlcProgram<'_>],
    rows: &[NameRow],
    claims: &mut Claims,
) -> Result<Vec<Panel>, Failure> {
    let mut panels = Vec::new();
    let members: Vec<Members<'_>> = programs.iter().map(|p| Members::of(p, rows)).collect();
    for original in store
        .hmi_originals()
        .map_err(|e| Failure::input(e.to_string()))?
    {
        let bytes = store
            .hmi_original_bytes(original.id)
            .map_err(|e| Failure::input(e.to_string()))?
            .ok_or_else(|| Failure::input(format!("kept panel {} is missing", original.name)))?;
        let read = read(original.kind, &original.name, &bytes, programs);
        let prefix = format!("panel {} (", original.name);
        let mut panel = Panel {
            format: original.kind.code(),
            bytes: original.bytes,
            imported_at: original.imported_at,
            problem: None,
            tags: 0,
            alarms: 0,
            text_lists: 0,
            addresses: 0,
            in_project: 0,
            not_in_project: Vec::new(),
            several_connections: false,
            names: Names::from(rows, NameSource::Hmi, &prefix),
            conflicts: 0,
            name: original.name,
        };
        match read {
            Err(problem) => panel.problem = Some(problem),
            Ok(counted) => count(&mut panel, &counted, programs, &members, claims),
        }
        panels.push(panel);
    }
    Ok(panels)
}

fn read(
    kind: OriginalKind,
    name: &str,
    bytes: &[u8],
    programs: &[PlcProgram<'_>],
) -> Result<Counted, String> {
    let views = programs.iter().map(|p| p.view);
    match kind {
        OriginalKind::HmiProject => {
            let data = sclbench_hmi::wincc::parse(bytes).map_err(|e| e.to_string())?;
            Ok(Counted {
                tags: data.tags.len(),
                alarms: data.alarms.len(),
                text_lists: data.text_lists.len(),
                joins: views.map(|v| join_project(name, &data, v)).collect(),
            })
        }
        _ => {
            let data = sclbench_hmi::parse(bytes).map_err(|e| e.to_string())?;
            Ok(Counted {
                tags: data.tags.len(),
                alarms: data.alarms.len(),
                text_lists: data.text_lists.len(),
                joins: views.map(|v| join_panel(name, &data, v)).collect(),
            })
        }
    }
}

/// The accepted names of a program's DB members, found by address.
struct Members<'a> {
    layouts: BTreeMap<u16, Option<Layout>>,
    accepted: BTreeMap<(&'a str, &'a str), &'a NameRow>,
}

impl<'a> Members<'a> {
    fn of(program: &PlcProgram<'_>, rows: &'a [NameRow]) -> Self {
        let id = program.view.id();
        let accepted: BTreeMap<_, _> = rows
            .iter()
            .filter(|r| r.status == NameStatus::Accepted && r.var.program == id)
            .filter(|r| r.var.block.starts_with("DB"))
            .map(|r| ((r.var.block.as_str(), r.var.var.as_str()), r))
            .collect();
        let layouts = match accepted.is_empty() {
            true => BTreeMap::new(),
            false => program.view.layouts(),
        };
        Members { layouts, accepted }
    }

    /// The accepted name of the member at the group's address, when neither
    /// the panel gave it nor one of its tags there agrees with it.
    fn against(&self, panel: &str, group: &AddressGroup, tags: &[&str]) -> Option<Claim> {
        let (block, var) = exact_variable(&self.layouts, &group.raw_address)?;
        let row = self.accepted.get(&(block.as_str(), var.as_str()))?;
        let own = row.source == NameSource::Hmi && row.why.starts_with(&format!("panel {panel} ("));
        if own || tags.iter().any(|tag| same_member(tag, &row.name)) {
            return None;
        }
        Some(Claim {
            source: "project",
            from: format!("accepted name, source {}", row.source.code()),
            name: row.name.clone(),
        })
    }
}

fn count(
    panel: &mut Panel,
    counted: &Counted,
    programs: &[PlcProgram<'_>],
    members: &[Members<'_>],
    claims: &mut Claims,
) {
    panel.tags = counted.tags;
    panel.alarms = counted.alarms;
    panel.text_lists = counted.text_lists;
    panel.several_connections = counted.joins.iter().any(|join| join.multi_connection);
    // an address counts once, in the project when any program has it
    let mut addresses: BTreeMap<(Option<&str>, &str), bool> = BTreeMap::new();
    for ((join, program), members) in counted.joins.iter().zip(programs).zip(members) {
        for group in &join.groups {
            let has = has(group, program);
            let key = (group.connection.as_deref(), group.address.as_str());
            *addresses.entry(key).or_default() |= has;
            if has && !panel.several_connections {
                claim(&panel.name, group, program, members, claims);
            }
        }
    }
    panel.addresses = addresses.len();
    panel.in_project = addresses.values().filter(|has| **has).count();
    let mut others: Vec<String> = addresses
        .iter()
        .filter(|(_, has)| !**has)
        .map(|((_, address), _)| (*address).to_owned())
        .collect();
    others.dedup();
    panel.not_in_project = others;
}

/// Whether the program has the address: a DB member lies there, or the
/// code uses the I/Q/M/T/C.
fn has(group: &AddressGroup, program: &PlcProgram<'_>) -> bool {
    match group.match_kind {
        MatchKind::NoBlock | MatchKind::UnreadableLayout => false,
        MatchKind::NonDb => given::uses(&program.used, &group.address),
        _ => true,
    }
}

fn claim(
    panel: &str,
    group: &AddressGroup,
    program: &PlcProgram<'_>,
    members: &Members<'_>,
    claims: &mut Claims,
) {
    let address = given::key_of(&group.address).unwrap_or_else(|| group.address.clone());
    // a tag called by its address (`DB20_DBW150`) names nothing
    let tags: Vec<&str> = group
        .items
        .iter()
        .filter_map(|i| i.tag_name.as_deref())
        .filter(|name| meaningful(name))
        .collect();
    if !tags.is_empty()
        && let Some(claim) = members.against(panel, group, &tags)
    {
        claims.add(program.view.id(), &address, "project", claim);
    }
    for name in tags {
        claims.add(
            program.view.id(),
            &address,
            &format!("panel {panel}"),
            Claim {
                source: "panel",
                from: panel.to_owned(),
                name: name.to_owned(),
            },
        );
    }
}
