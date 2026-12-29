//! `sclbench hmi propose`: the names a panel gives its tags become
//! proposals for the program's DB members and M/I/Q symbols at the same
//! address, source `hmi`. A kept `.fwx` and a kept `.hmi` project database
//! go through the same checks; only tag names are evidence for a name. A
//! tag's comment is shown beside its line but never proposed as a name or a
//! comment, and nothing is accepted by itself.

mod conflicts;
mod name;
mod output;
mod target;

pub(crate) use name::meaningful;
pub(crate) use target::exact_variable;
pub use target::{ProposalProgram, ProposalVariable};

use crate::exit::Failure;
use sclbench_db::{HmiOriginal, OriginalKind, Store, VarRef};
use sclbench_hmi::wincc::{Database as WinccDatabase, Field as WinccField};
use sclbench_hmi::{Address, Pdata, TagAddress};
use sha2::{Digest, Sha256};
use std::path::Path;
use target::{Resolver, Target};

/// What `hmi propose` is told.
pub struct Request<'a> {
    /// The kept panel to name from; the only one when `None`.
    pub panel: Option<&'a str>,
    /// The 0-based PLC connection index to name from; needed when the panel
    /// has several.
    pub connection: Option<usize>,
    pub dry_run: bool,
    pub json: bool,
}

/// One line of the report.
struct Report {
    order: usize,
    tag: String,
    address: String,
    connection: Option<String>,
    /// `skipped`, `proposed`, `would-propose`, or `candidate` before the
    /// conflict and store checks are done.
    kind: &'static str,
    reason: &'static str,
    detail: String,
    block: String,
    var: String,
    parent: String,
    name: String,
    target: String,
    why: String,
    comment: Option<String>,
    var_ref: Option<VarRef>,
    id: Option<i64>,
}

impl Report {
    fn skip(
        tag: &PanelTag,
        connection: Option<String>,
        reason: &'static str,
        detail: impl Into<String>,
    ) -> Self {
        Report {
            order: tag.order,
            tag: tag.name.clone(),
            address: tag.address_text.clone(),
            connection,
            kind: "skipped",
            reason,
            detail: detail.into(),
            block: String::new(),
            var: String::new(),
            parent: String::new(),
            name: String::new(),
            target: String::new(),
            why: String::new(),
            comment: tag.comment.clone(),
            var_ref: None,
            id: None,
        }
    }

    fn location(&self) -> String {
        let mut text = format!("tag \"{}\" at {}", self.tag, self.address);
        if let Some(connection) = &self.connection {
            text += &format!(" ({connection})");
        }
        text
    }

    fn is_candidate(&self) -> bool {
        self.kind == "candidate"
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PanelFormat {
    Fwx,
    Project,
}

impl PanelFormat {
    fn code(self) -> &'static str {
        match self {
            PanelFormat::Fwx => "hmi-panel",
            PanelFormat::Project => "hmi-project",
        }
    }
}

enum TagLocation {
    Plc(Address),
    Internal,
    NotUnderstood(String),
}

struct PanelTag {
    order: usize,
    name: String,
    address_text: String,
    location: TagLocation,
    connection: Option<usize>,
    /// `.hmi` tags need a resolved connection even with one PLC connection;
    /// `.fwx` tags without one already have `connection = None`.
    check_connection: bool,
    comment: Option<String>,
}

struct Panel {
    name: String,
    format: PanelFormat,
    hash_prefix: String,
    connections: Vec<String>,
    tags: Vec<PanelTag>,
}

fn hash_prefix(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let hex = format!("{digest:x}");
    hex[..12].to_owned()
}

fn panel_from_fwx(name: String, hash_prefix: String, data: &Pdata) -> Panel {
    let connections: Vec<String> = data.connections.iter().map(|c| c.name.clone()).collect();
    let tags = data
        .tags
        .iter()
        .map(|tag| {
            let connection = match tag.connection {
                Some(index) => {
                    let index = usize::from(index);
                    (index < connections.len()).then_some(index)
                }
                None => None,
            };
            let location = match &tag.address {
                TagAddress::Plc(address) => TagLocation::Plc(address.clone()),
                TagAddress::Internal => TagLocation::Internal,
            };
            PanelTag {
                order: tag.index,
                name: tag.name.clone(),
                address_text: tag.address.to_string(),
                location,
                connection,
                check_connection: false,
                comment: None,
            }
        })
        .collect();
    Panel {
        name,
        format: PanelFormat::Fwx,
        hash_prefix,
        connections,
        tags,
    }
}

fn panel_from_project(name: String, hash_prefix: String, data: &WinccDatabase) -> Panel {
    let connections: Vec<String> = data.connections.iter().map(|c| c.name.clone()).collect();
    let tags = data
        .tags
        .iter()
        .map(|tag| {
            let location = if tag.understood() {
                match &tag.address {
                    WinccField::Understood(TagAddress::Plc(address)) => {
                        TagLocation::Plc(address.clone())
                    }
                    WinccField::Understood(TagAddress::Internal) => TagLocation::Internal,
                    WinccField::NotUnderstood { .. } => unreachable!("understood checked above"),
                }
            } else {
                TagLocation::NotUnderstood(
                    tag.not_understood_reason()
                        .unwrap_or_else(|| "the tag is not understood".to_owned()),
                )
            };
            let address_text = tag
                .address
                .display_text()
                .unwrap_or_else(|| "<not understood>".to_owned());
            let comment = (!tag.comment.trim().is_empty()).then(|| tag.comment.clone());
            PanelTag {
                order: tag.index,
                name: tag.name.clone(),
                address_text,
                location,
                connection: tag.connection_index,
                check_connection: true,
                comment,
            }
        })
        .collect();
    Panel {
        name,
        format: PanelFormat::Project,
        hash_prefix,
        connections,
        tags,
    }
}

fn connection_label(connections: &[String], index: Option<usize>) -> String {
    match index {
        Some(i) => connections
            .get(i)
            .map(|name| format!("connection {i} \"{name}\""))
            .unwrap_or_else(|| format!("connection {i}")),
        None => "connection ?".to_owned(),
    }
}

fn connection_conflict(connections: &[String], actual: Option<usize>) -> String {
    let list: Vec<String> = connections
        .iter()
        .enumerate()
        .map(|(i, name)| format!("{i} \"{name}\""))
        .collect();
    let others: Vec<String> = connections
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != actual)
        .map(|(i, name)| format!("{i} \"{name}\""))
        .collect();
    format!(
        "this tag is on {} while the panel also has {}; {} PLC connections ({}); which CPU is meant is not known, give --connection N",
        connection_label(connections, actual),
        match others.is_empty() {
            true => "no other".to_owned(),
            false => others.join(", "),
        },
        connections.len(),
        list.join(", ")
    )
}

fn other_connection(connections: &[String], actual: Option<usize>, selected: usize) -> String {
    format!(
        "{} is not the chosen {}",
        connection_label(connections, actual),
        connection_label(connections, Some(selected))
    )
}

fn choose_panel(store: &Store, file: &Path, panel: Option<&str>) -> Result<Panel, Failure> {
    let originals = store
        .hmi_originals()
        .map_err(|e| Failure::input(e.to_string()))?;
    let hmi: Vec<&HmiOriginal> = originals
        .iter()
        .filter(|o| matches!(o.kind, OriginalKind::HmiPanel | OriginalKind::HmiProject))
        .collect();
    let describe = |panel: &HmiOriginal| {
        let format = match panel.kind {
            OriginalKind::HmiPanel => PanelFormat::Fwx,
            _ => PanelFormat::Project,
        };
        format!("{} ({})", panel.name, format.code())
    };
    let chosen = match panel {
        Some(name) => match hmi.iter().find(|o| o.name == name) {
            Some(meta) => *meta,
            None => {
                let kept = match hmi.is_empty() {
                    true => "no HMI panels or .hmi project databases kept".to_owned(),
                    false => format!(
                        "kept: {}",
                        hmi.iter()
                            .map(|o| describe(o))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                };
                return Err(Failure::input(format!(
                    "{}: no kept panel named {name}; {kept}",
                    file.display()
                )));
            }
        },
        None => match hmi.as_slice() {
            [one] => *one,
            [] => {
                return Err(Failure::input(format!(
                    "{}: no HMI panels or .hmi project databases kept; `sclbench hmi add {} FILE.fwx|FILE.hmi...`",
                    file.display(),
                    file.display()
                )));
            }
            many => {
                let names: Vec<String> = many.iter().map(|o| describe(o)).collect();
                return Err(Failure::input(format!(
                    "{}: {} panels kept ({}); give --panel NAME",
                    file.display(),
                    many.len(),
                    names.join(", ")
                )));
            }
        },
    };
    let bytes = store
        .hmi_original_bytes(chosen.id)
        .map_err(|e| Failure::input(e.to_string()))?
        .ok_or_else(|| Failure::input(format!("kept panel {} is missing", chosen.name)))?;
    let hash_prefix = hash_prefix(&bytes);
    let panel = match chosen.kind {
        OriginalKind::HmiPanel => {
            let data = sclbench_hmi::parse(&bytes)
                .map_err(|e| Failure::diagnostics(format!("{}: {e}", file.display())))?;
            panel_from_fwx(chosen.name.clone(), hash_prefix, &data)
        }
        OriginalKind::HmiProject => {
            let data = sclbench_hmi::wincc::parse(&bytes)
                .map_err(|e| Failure::diagnostics(format!("{}: {e}", file.display())))?;
            panel_from_project(chosen.name.clone(), hash_prefix, &data)
        }
        _ => {
            return Err(Failure::input(format!(
                "kept file {} is not an HMI panel",
                chosen.name
            )));
        }
    };
    Ok(panel)
}

fn open(path: &Path, request: &Request<'_>) -> Result<(Store, Panel), Failure> {
    if !super::is_store(path) {
        return Err(Failure::input(format!(
            "{}: hmi propose takes a .sclb (`sclbench import` makes one)",
            path.display()
        )));
    }
    let store = Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let panel = choose_panel(&store, path, request.panel)?;
    if let Some(index) = request.connection
        && index >= panel.connections.len()
    {
        return Err(Failure::input(format!(
            "connection {index} not in panel {} ({} connection(s))",
            panel.name,
            panel.connections.len()
        )));
    }
    Ok((store, panel))
}

pub fn run<P: ProposalProgram + ?Sized>(
    path: &Path,
    program: &P,
    request: &Request<'_>,
) -> Result<(), Failure> {
    let (mut store, panel) = open(path, request)?;
    let rows = store
        .names(None)
        .map_err(|e| Failure::input(e.to_string()))?;
    let mut reports = gather(program, &panel, request);
    conflicts::resolve_conflicts(&mut reports, &rows);
    conflicts::check_store(&mut reports, &rows, &mut store, request.dry_run)?;
    output::output(
        &panel.name,
        program.program_id(),
        &reports,
        request.dry_run,
        request.json,
    )
}

fn gather<P: ProposalProgram + ?Sized>(
    program: &P,
    panel: &Panel,
    request: &Request<'_>,
) -> Vec<Report> {
    let mut resolver = Resolver::new(program);
    let multi = panel.connections.len() > 1;
    let mut reports = Vec::with_capacity(panel.tags.len());
    for tag in &panel.tags {
        reports.push(one_tag(tag, &mut resolver, program, panel, request, multi));
    }
    reports.sort_by_key(|r| r.order);
    reports
}

fn one_tag<P: ProposalProgram + ?Sized>(
    tag: &PanelTag,
    resolver: &mut Resolver<'_, P>,
    program: &P,
    panel: &Panel,
    request: &Request<'_>,
    multi: bool,
) -> Report {
    let connection = tag.connection;
    let shown_connection = match multi || request.connection.is_some() {
        true => Some(connection_label(&panel.connections, connection)),
        false => None,
    };
    if let Some(report) = tag_gate(tag, panel, request, connection, multi, &shown_connection) {
        return report;
    }
    let TagLocation::Plc(address) = &tag.location else {
        return Report::skip(
            tag,
            shown_connection,
            "internal",
            "internal HMI tag, no PLC address",
        );
    };
    let target = match resolver.resolve(address) {
        Ok(target) => target,
        Err(skip) => return Report::skip(tag, shown_connection, skip.reason, skip.detail),
    };
    target_report(
        tag,
        resolver,
        program,
        panel,
        request,
        multi,
        connection,
        shown_connection,
        target,
    )
}

fn tag_gate(
    tag: &PanelTag,
    panel: &Panel,
    request: &Request<'_>,
    connection: Option<usize>,
    multi: bool,
    shown_connection: &Option<String>,
) -> Option<Report> {
    match &tag.location {
        TagLocation::Internal => {
            return Some(Report::skip(
                tag,
                shown_connection.clone(),
                "internal",
                "internal HMI tag, no PLC address",
            ));
        }
        TagLocation::NotUnderstood(reason) => {
            return Some(Report::skip(
                tag,
                shown_connection.clone(),
                "not-understood",
                reason.clone(),
            ));
        }
        TagLocation::Plc(_) => {}
    }
    if !meaningful(tag.name.trim()) {
        return Some(Report::skip(
            tag,
            shown_connection.clone(),
            "not-meaningful",
            "the tag name is an address in disguise or a default name",
        ));
    }
    if tag.check_connection && connection.is_none() {
        return Some(Report::skip(
            tag,
            shown_connection.clone(),
            "no-connection",
            "the tag has no resolved PLC connection",
        ));
    }
    if let Some(selected) = request.connection {
        if connection != Some(selected) {
            return Some(Report::skip(
                tag,
                shown_connection.clone(),
                "other-connection",
                other_connection(&panel.connections, connection, selected),
            ));
        }
    } else if multi {
        return Some(Report::skip(
            tag,
            shown_connection.clone(),
            "conflict",
            connection_conflict(&panel.connections, connection),
        ));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn target_report<P: ProposalProgram + ?Sized>(
    tag: &PanelTag,
    resolver: &Resolver<'_, P>,
    program: &P,
    panel: &Panel,
    request: &Request<'_>,
    multi: bool,
    connection: Option<usize>,
    shown_connection: Option<String>,
    target: Target,
) -> Report {
    let candidate = match candidate_name(tag, resolver, program, &target, shown_connection.clone())
    {
        Candidate::Name(candidate) => candidate,
        Candidate::Skip(report) => return *report,
    };
    let why = why_text(tag, panel, request, multi, connection);
    let var_ref = VarRef {
        program: program.program_id().to_owned(),
        block: target.block.clone(),
        var: target.var.var.clone(),
    };
    Report {
        order: tag.order,
        tag: tag.name.clone(),
        address: tag.address_text.clone(),
        connection: shown_connection,
        kind: "candidate",
        reason: "",
        detail: String::new(),
        block: target.block,
        var: target.var.var.clone(),
        parent: target.var.parent().to_owned(),
        name: candidate,
        target: target.display,
        why,
        comment: tag.comment.clone(),
        var_ref: Some(var_ref),
        id: None,
    }
}

enum Candidate {
    Name(String),
    Skip(Box<Report>),
}

fn candidate_name<P: ProposalProgram + ?Sized>(
    tag: &PanelTag,
    resolver: &Resolver<'_, P>,
    program: &P,
    target: &Target,
    connection: Option<String>,
) -> Candidate {
    if !target.var.is_unnamed() {
        return Candidate::Skip(Box::new(already_named(tag, connection, target)));
    }
    let Some(candidate) = program.valid_name(tag.name.trim(), &target.var) else {
        return Candidate::Skip(Box::new(Report::skip(
            tag,
            connection,
            "invalid-name",
            format!("no name the checks take can stand for {}", target.display),
        )));
    };
    if target.var.shown_leaf() == candidate {
        return Candidate::Skip(Box::new(already_named(tag, connection, target)));
    }
    if let Some(other) = resolver.sibling_conflict(target, &candidate) {
        let detail = format!(
            "name \"{candidate}\" for {} collides with {} ({}) in the same {}",
            target.display,
            other.var,
            other.name,
            conflicts::place(&other)
        );
        return Candidate::Skip(Box::new(Report::skip(tag, connection, "conflict", detail)));
    }
    if let Some(why) = resolver.refusal(target, &candidate) {
        // a name the variable has was caught from the data above; a
        // refusal here is a rule about the name itself
        return Candidate::Skip(Box::new(Report::skip(tag, connection, "invalid-name", why)));
    }
    Candidate::Name(candidate)
}

fn why_text(
    tag: &PanelTag,
    panel: &Panel,
    request: &Request<'_>,
    multi: bool,
    connection: Option<usize>,
) -> String {
    let connection_text =
        match panel.format == PanelFormat::Project || multi || request.connection.is_some() {
            true => match connection {
                Some(_) => format!(" ({})", connection_label(&panel.connections, connection)),
                None => String::new(),
            },
            false => String::new(),
        };
    let format_text = match panel.format {
        PanelFormat::Fwx => format!("sha256 {}", panel.hash_prefix),
        PanelFormat::Project => format!(
            "format {}, sha256 {}",
            panel.format.code(),
            panel.hash_prefix
        ),
    };
    format!(
        "panel {} ({format_text}): tag \"{}\" at {}{}",
        panel.name, tag.name, tag.address_text, connection_text
    )
}

fn already_named(tag: &PanelTag, connection: Option<String>, target: &Target) -> Report {
    Report::skip(
        tag,
        connection,
        "already-named",
        format!(
            "{} is named '{}' already; left alone",
            target.display, target.var.name
        ),
    )
}
