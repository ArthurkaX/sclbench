//! `sclbench inspect`: block headers or declaration trees of AWL/SCL
//! sources, or the entry counts of an SDF symbol table.

use crate::{
    exit::Failure,
    text::{diagnostics, print_diagnostics, text},
};
use sclbench_awl::{Decl, DeclarationTree, layout, parse_declarations, parse_sdf, split_source};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
};

// Serialized directly, so the field order is the JSON key order.
#[derive(Serialize)]
struct BlockJson {
    kind: String,
    id: String,
    line_start: usize,
    line_end: usize,
    byte_start: usize,
    byte_end: usize,
    title: Option<String>,
    attributes: Vec<(String, String)>,
}

#[derive(Serialize)]
struct FileJson<'a> {
    file: &'a str,
    blocks: Vec<BlockJson>,
    summary: BTreeMap<String, usize>,
    diagnostics: Vec<sclbench_awl::DiagnosticView<'a>>,
}

/// Every file is inspected; an unreadable file ends with exit code 1 after
/// the others, diagnostics in any file with exit code 2.
pub fn run(files: &[PathBuf], json: bool, decl: bool, encoding: &str) -> Result<(), Failure> {
    let mut io_failed = false;
    let mut errors = false;
    for file in files {
        let shown = file.display().to_string();
        let data = match fs::read(file) {
            Ok(data) => data,
            Err(err) => {
                eprintln!("{shown}: {err}");
                io_failed = true;
                continue;
            }
        };
        errors |= if file
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sdf"))
        {
            sdf(&shown, &data, json, encoding)?
        } else if decl {
            declarations(&shown, &data, json, encoding)?
        } else {
            blocks(&shown, &data, json, encoding)?
        };
    }
    if io_failed {
        return Err(Failure::input_reported());
    }
    if errors {
        return Err(Failure::diagnostics_reported());
    }
    Ok(())
}

/// Returns whether the file has diagnostics.
fn sdf(shown: &str, data: &[u8], json: bool, encoding: &str) -> Result<bool, Failure> {
    let parsed = parse_sdf(data);
    let mut types = BTreeMap::<String, usize>::new();
    for entry in &parsed.entries {
        *types
            .entry(text(&entry.data_type, encoding).trim().into())
            .or_default() += 1;
    }
    if json {
        outln!(
            "{}",
            serde_json::json!({"file":shown,"type":"sdf","entries":parsed.entries.len(),"data_types":types,"diagnostics":diagnostics(shown, &parsed.diagnostics, encoding)})
        )?;
    } else {
        outln!(
            "{shown}: {} SDF entries, {} data types",
            parsed.entries.len(),
            types.len()
        )?;
        print_diagnostics(shown, &parsed.diagnostics, encoding);
    }
    Ok(!parsed.diagnostics.is_empty())
}

/// Returns whether the file has diagnostics, from splitting or from any
/// declaration tree.
fn declarations(shown: &str, data: &[u8], json: bool, encoding: &str) -> Result<bool, Failure> {
    let parsed = split_source(data);
    let trees: Vec<_> = parsed
        .units
        .iter()
        .map(|u| parse_declarations(u, data))
        .collect();
    let errors = !parsed.diagnostics.is_empty() || trees.iter().any(|t| !t.diagnostics.is_empty());
    if json {
        let udts: HashMap<Vec<u8>, DeclarationTree> = parsed
            .units
            .iter()
            .zip(&trees)
            .filter(|(u, _)| u.kind == sclbench_awl::UnitKind::Type)
            .map(|(u, t)| (u.identifier.clone(), t.tree.clone()))
            .collect();
        let units = parsed
            .units
            .iter()
            .zip(&trees)
            .map(|(u, t)| {
                let laid = layout(u, &udts);
                serde_json::json!({
                    "kind": u.kind,
                    "id": text(&u.identifier, encoding),
                    "line_start": u.line_start,
                    "tree": tree_json(&t.tree, encoding),
                    "layout": tree_json(&laid.tree, encoding),
                    "layout_issues": laid.issues.iter().map(ToString::to_string).collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>();
        let all = (parsed.diagnostics.iter()).chain(trees.iter().flat_map(|t| &t.diagnostics));
        let views = diagnostics(shown, all, encoding);
        outln!(
            "{}",
            serde_json::json!({"file":shown,"units":units,"diagnostics":views})
        )?;
    } else {
        print_diagnostics(shown, &parsed.diagnostics, encoding);
        for (u, t) in parsed.units.iter().zip(&trees) {
            outln!("{} {}", u.kind, text(&u.identifier, encoding))?;
            for s in &t.tree.sections {
                outln!("  {}", text(&s.name, encoding))?;
                for d in &s.declarations {
                    // a constant (CONST ... END_CONST) has a value and no type
                    match (d.ty.is_empty(), &d.initial) {
                        (true, Some(value)) => outln!(
                            "    {} := {}",
                            text(&d.name, encoding),
                            text(value, encoding)
                        )?,
                        _ => outln!(
                            "    {} : {}",
                            text(&d.name, encoding),
                            text(&d.ty, encoding)
                        )?,
                    }
                }
            }
            print_diagnostics(shown, &t.diagnostics, encoding);
        }
    }
    Ok(errors)
}

/// Returns whether the file has diagnostics.
fn blocks(shown: &str, data: &[u8], json: bool, encoding: &str) -> Result<bool, Failure> {
    let parsed = split_source(data);
    let errors = !parsed.diagnostics.is_empty();
    let mut counts = BTreeMap::<String, usize>::new();
    let blocks = parsed
        .units
        .iter()
        .map(|u| {
            *counts.entry(u.kind.to_string()).or_default() += 1;
            let attributes: Vec<_> = u
                .attributes
                .iter()
                .map(|a| (text(&a.key, encoding), text(&a.value, encoding)))
                .collect();
            let title = attributes
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case("TITLE"))
                .map(|(_, value)| value.clone());
            BlockJson {
                kind: u.kind.to_string(),
                id: text(&u.identifier, encoding),
                line_start: u.line_start,
                line_end: u.line_end,
                byte_start: u.byte_start,
                byte_end: u.byte_end,
                title,
                attributes,
            }
        })
        .collect::<Vec<_>>();
    if json {
        let file = FileJson {
            file: shown,
            blocks,
            summary: counts,
            diagnostics: diagnostics(shown, &parsed.diagnostics, encoding),
        };
        // Serializing plain structs and maps of strings cannot fail.
        outln!("{}", serde_json::to_string(&file).expect("serializable"))?;
    } else {
        outln!("{shown}: {} blocks", blocks.len())?;
        for (kind, count) in counts {
            outln!("  {kind}: {count}")?;
        }
        for block in blocks {
            outln!(
                "  {} {} lines {}-{}",
                block.kind,
                block.id,
                block.line_start,
                block.line_end
            )?;
        }
        print_diagnostics(shown, &parsed.diagnostics, encoding);
    }
    Ok(errors)
}

fn decl_json(decl: &Decl, encoding: &str) -> serde_json::Value {
    serde_json::json!({
        "name": text(&decl.name, encoding),
        "type": text(&decl.ty, encoding),
        "initial": decl.initial.as_deref().map(|v| text(v, encoding)),
        "comment": decl.comment.as_deref().map(|v| text(v, encoding)),
        "attributes": decl.attributes.iter().map(|v| text(v, encoding)).collect::<Vec<_>>(),
        "children": decl.children.iter().map(|v| decl_json(v, encoding)).collect::<Vec<_>>()
    })
}

fn tree_json(tree: &DeclarationTree, encoding: &str) -> serde_json::Value {
    serde_json::json!({
        "sections": tree.sections.iter().map(|s| serde_json::json!({
            "name": text(&s.name, encoding),
            "declarations": s.declarations.iter().map(|d| decl_json(d, encoding)).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "reference": tree.reference.as_deref().map(|v| text(v, encoding)),
        "return_type": tree.return_type.as_deref().map(|v| text(v, encoding)),
        "actuals": tree.actuals.iter().map(|(p,v)| (text(p, encoding), text(v, encoding))).collect::<Vec<_>>(),
        "body": tree.body
    })
}
