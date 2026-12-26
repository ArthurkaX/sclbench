//! `sclbench hmi propose`: the names a panel gives its tags become
//! proposals for the program's DB members and M/I/Q symbols at the same
//! address, source `hmi`. Only the panel's tag names are evidence here: no
//! alarm text, caption or nearby label is read for a name, and nothing is
//! accepted by itself.

mod conflicts;
mod name;
mod output;
mod target;

pub use target::{ProposalProgram, ProposalVariable};

use crate::exit::Failure;
use name::meaningful;
use sclbench_db::{Store, VarRef};
use sclbench_hmi::{Pdata, Tag, TagAddress};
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
    var_ref: Option<VarRef>,
    id: Option<i64>,
}

impl Report {
    fn skip(
        tag: &Tag,
        connection: Option<String>,
        reason: &'static str,
        detail: impl Into<String>,
    ) -> Self {
        Report {
            order: tag.index,
            tag: tag.name.clone(),
            address: tag.address.to_string(),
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

fn tag_connection(tag: &Tag, data: &Pdata) -> Option<usize> {
    let index = usize::from(tag.connection?);
    (index < data.connections.len()).then_some(index)
}

fn connection_label(data: &Pdata, index: Option<usize>) -> String {
    match index {
        Some(i) => data
            .connections
            .get(i)
            .map(|c| format!("connection {i} \"{}\"", c.name))
            .unwrap_or_else(|| format!("connection {i}")),
        None => "connection ?".to_owned(),
    }
}

fn connection_conflict(data: &Pdata, actual: Option<usize>) -> String {
    let list: Vec<String> = data
        .connections
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{i} \"{}\"", c.name))
        .collect();
    let others: Vec<String> = data
        .connections
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != actual)
        .map(|(i, c)| format!("{i} \"{}\"", c.name))
        .collect();
    format!(
        "this tag is on {} while the panel also has {}; {} PLC connections ({}); which CPU is meant is not known, give --connection N",
        connection_label(data, actual),
        match others.is_empty() {
            true => "no other".to_owned(),
            false => others.join(", "),
        },
        data.connections.len(),
        list.join(", ")
    )
}

fn other_connection(data: &Pdata, actual: Option<usize>, selected: usize) -> String {
    format!(
        "{} is not the chosen {}",
        connection_label(data, actual),
        connection_label(data, Some(selected))
    )
}

fn choose_panel(
    store: &Store,
    file: &Path,
    panel: Option<&str>,
) -> Result<(String, Pdata), Failure> {
    let panels = store
        .hmi_panels()
        .map_err(|e| Failure::input(e.to_string()))?;
    let chosen = match panel {
        Some(name) => panels.iter().find(|p| p.name == name).ok_or_else(|| {
            let names: Vec<&str> = panels.iter().map(|p| p.name.as_str()).collect();
            Failure::input(format!(
                "{}: no kept panel named {name}{}",
                file.display(),
                match names.is_empty() {
                    true => " (no panels kept)".to_owned(),
                    false => format!("; kept: {}", names.join(", ")),
                }
            ))
        })?,
        None => match panels.as_slice() {
            [one] => one,
            [] => {
                return Err(Failure::input(format!(
                    "{}: no HMI panels kept; `sclbench hmi add {} FILE.fwx...`",
                    file.display(),
                    file.display()
                )));
            }
            many => {
                let names: Vec<&str> = many.iter().map(|p| p.name.as_str()).collect();
                return Err(Failure::input(format!(
                    "{}: {} panels kept ({}); give --panel NAME",
                    file.display(),
                    many.len(),
                    names.join(", ")
                )));
            }
        },
    };
    let data = sclbench_hmi::parse(&chosen.bytes)
        .map_err(|e| Failure::diagnostics(format!("{}: {e}", file.display())))?;
    Ok((chosen.name.clone(), data))
}

fn open(path: &Path, request: &Request<'_>) -> Result<(Store, String, Pdata), Failure> {
    if !super::is_store(path) {
        return Err(Failure::input(format!(
            "{}: hmi propose takes a .sclb (`sclbench import` makes one)",
            path.display()
        )));
    }
    let store = Store::open(path).map_err(|e| Failure::input(e.to_string()))?;
    let (panel_name, data) = choose_panel(&store, path, request.panel)?;
    if let Some(index) = request.connection
        && index >= data.connections.len()
    {
        return Err(Failure::input(format!(
            "connection {index} not in panel {panel_name} ({} connection(s))",
            data.connections.len()
        )));
    }
    Ok((store, panel_name, data))
}

pub fn run<P: ProposalProgram + ?Sized>(
    path: &Path,
    program: &P,
    request: &Request<'_>,
) -> Result<(), Failure> {
    let (mut store, panel_name, data) = open(path, request)?;
    let rows = store
        .names(None)
        .map_err(|e| Failure::input(e.to_string()))?;
    let mut reports = gather(program, &panel_name, &data, request);
    conflicts::resolve_conflicts(&mut reports, &rows);
    conflicts::check_store(&mut reports, &rows, &mut store, request.dry_run)?;
    output::output(
        &panel_name,
        program.program_id(),
        &reports,
        request.dry_run,
        request.json,
    )
}

fn gather<P: ProposalProgram + ?Sized>(
    program: &P,
    panel_name: &str,
    data: &Pdata,
    request: &Request<'_>,
) -> Vec<Report> {
    let mut resolver = Resolver::new(program);
    let multi = data.connections.len() > 1;
    let mut reports = Vec::with_capacity(data.tags.len());
    for tag in &data.tags {
        reports.push(one_tag(
            tag,
            &mut resolver,
            program,
            panel_name,
            data,
            request,
            multi,
        ));
    }
    reports.sort_by_key(|r| r.order);
    reports
}

#[allow(clippy::too_many_arguments)]
fn one_tag<P: ProposalProgram + ?Sized>(
    tag: &Tag,
    resolver: &mut Resolver<'_, P>,
    program: &P,
    panel_name: &str,
    data: &Pdata,
    request: &Request<'_>,
    multi: bool,
) -> Report {
    let connection = tag_connection(tag, data);
    let shown_connection = match multi || request.connection.is_some() {
        true => Some(connection_label(data, connection)),
        false => None,
    };
    if let Some(report) = tag_gate(tag, data, request, connection, multi, &shown_connection) {
        return report;
    }
    let TagAddress::Plc(address) = &tag.address else {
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
        panel_name,
        data,
        request,
        multi,
        connection,
        shown_connection,
        target,
    )
}

fn tag_gate(
    tag: &Tag,
    data: &Pdata,
    request: &Request<'_>,
    connection: Option<usize>,
    multi: bool,
    shown_connection: &Option<String>,
) -> Option<Report> {
    if matches!(tag.address, TagAddress::Internal) {
        return Some(Report::skip(
            tag,
            shown_connection.clone(),
            "internal",
            "internal HMI tag, no PLC address",
        ));
    }
    if !meaningful(tag.name.trim()) {
        return Some(Report::skip(
            tag,
            shown_connection.clone(),
            "not-meaningful",
            "the tag name is an address in disguise or a default name",
        ));
    }
    if let Some(selected) = request.connection {
        if connection != Some(selected) {
            return Some(Report::skip(
                tag,
                shown_connection.clone(),
                "other-connection",
                other_connection(data, connection, selected),
            ));
        }
    } else if multi {
        return Some(Report::skip(
            tag,
            shown_connection.clone(),
            "conflict",
            connection_conflict(data, connection),
        ));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn target_report<P: ProposalProgram + ?Sized>(
    tag: &Tag,
    resolver: &Resolver<'_, P>,
    program: &P,
    panel_name: &str,
    data: &Pdata,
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
    let why = why_text(tag, panel_name, data, request, multi, connection);
    let var_ref = VarRef {
        program: program.program_id().to_owned(),
        block: target.block.clone(),
        var: target.var.var.clone(),
    };
    Report {
        order: tag.index,
        tag: tag.name.clone(),
        address: tag.address.to_string(),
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
        var_ref: Some(var_ref),
        id: None,
    }
}

enum Candidate {
    Name(String),
    Skip(Box<Report>),
}

fn candidate_name<P: ProposalProgram + ?Sized>(
    tag: &Tag,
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
    tag: &Tag,
    panel_name: &str,
    data: &Pdata,
    request: &Request<'_>,
    multi: bool,
    connection: Option<usize>,
) -> String {
    match multi || request.connection.is_some() {
        true => format!(
            "panel {panel_name}: tag \"{}\" at {} ({})",
            tag.name,
            tag.address,
            connection_label(data, connection)
        ),
        false => format!(
            "panel {panel_name}: tag \"{}\" at {}",
            tag.name, tag.address
        ),
    }
}

fn already_named(tag: &Tag, connection: Option<String>, target: &Target) -> Report {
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
