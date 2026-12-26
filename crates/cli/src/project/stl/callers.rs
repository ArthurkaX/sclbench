//! Who calls a block, with the actuals. The calling blocks are found in
//! the typed instructions the decoder makes (a CALL macro, a `UC`/`CC` of
//! the block, a multi-instance of the FB in the interface), never in the
//! STL text. The actuals come from the caller lifted to SCL, where an SCL
//! call's parameter moves are a call again, or from the caller's STL
//! (`stl_calls`): a CALL macro, or a `UC`/`CC` of a block without
//! parameters.

use super::super::{
    call_sites::{
        ActualsFrom, CallArg, CallSite, Callee, Target, Through, UseLine, multi_instances,
    },
    lift::lift_ast,
    stl::Selection,
};
use super::stl_calls::StlCaller;
use crate::project::core::subblocks::{code_subblock, network_table};
use crate::project::db::code::{program::Program, struct_actuals::Views};
use crate::project::db::scl_members::MemberNotes;
use sclbench_lift::{DeclType, Note};
use sclbench_mc7::NetworkTable;
use sclbench_s7p::{Block, BlockType};

/// More is noise for whoever reads the context.
const USES_SHOWN: usize = 40;

/// Every call of `target` from the code blocks of `blocks`, in block
/// order; an FB's instance a caller passes it through a BLOCK_DB formal
/// with the actuals the caller's callers give that formal.
pub(in crate::project) fn calls(
    target: Target,
    blocks: &[Block],
    selection: &Selection<'_>,
    program: &Program<'_>,
) -> Vec<CallSite> {
    let mut sites = direct_calls(target, blocks, selection, program);
    for site in &mut sites {
        let Some(formal) = &site.instance_formal else {
            continue;
        };
        let Some(caller) = Target::of(&site.caller) else {
            continue;
        };
        site.through = direct_calls(caller, blocks, selection, program)
            .into_iter()
            .filter_map(|outer| {
                let args = outer.args?;
                let arg = args
                    .iter()
                    .find(|a| a.formal.eq_ignore_ascii_case(formal))?;
                Some(Through {
                    caller: outer.caller,
                    actual: arg.actual.clone(),
                })
            })
            .collect();
    }
    sites
}

fn direct_calls(
    target: Target,
    blocks: &[Block],
    selection: &Selection<'_>,
    program: &Program<'_>,
) -> Vec<CallSite> {
    let callee = sclbench_lift::Program::interface(program, target.kind, target.number);
    let callee = Callee {
        target,
        interface: callee.as_ref(),
    };
    blocks
        .iter()
        .filter(|b| matches!(b.kind, BlockType::Ob | BlockType::Fc | BlockType::Fb))
        .flat_map(|b| block_calls(callee, b, selection, program))
        .collect()
}

fn block_calls(
    callee: Callee<'_>,
    b: &Block,
    selection: &Selection<'_>,
    program: &Program<'_>,
) -> Vec<CallSite> {
    let target = callee.target;
    let Some(s) = code_subblock(b) else {
        return Vec::new();
    };
    let interface = selection.interface(b, s);
    let table = network_table(b, s);
    let decoded = selection.decode(&s.code, &interface, table.as_ref());
    let starts = table.as_ref().map(NetworkTable::starts).unwrap_or_default();
    let stl = StlCaller {
        callee,
        interface: &interface,
        selection,
    }
    .sites(&decoded, &starts);
    if stl.is_empty() && multi_instances(target, &interface).is_empty() {
        return Vec::new();
    }
    let caller = format!("{}{}", b.kind, b.number);
    let lifted = match b.kind {
        BlockType::Fc | BlockType::Fb => lift_ast(b, program).ok(),
        _ => None,
    };
    let mut sites = match &lifted {
        Some(ast) => {
            let views = Views::new(&interface, callee.interface);
            let layout = |db| selection.db_layout(db);
            let notes = MemberNotes::new(selection.names, &layout);
            lifted_sites(&target.name(program), ast, &views, &|e| notes.note(e))
        }
        None => Vec::new(),
    };
    if sites.is_empty() {
        sites = stl;
    }
    if sites.is_empty() {
        sites.push(CallSite::new(None, None, ActualsFrom::Declared));
    }
    for site in &mut sites {
        site.caller.clone_from(&caller);
    }
    merged(sites)
}

/// The sites with the same instance and actuals as one, counted.
fn merged(sites: Vec<CallSite>) -> Vec<CallSite> {
    let mut kept: Vec<CallSite> = Vec::new();
    for site in sites {
        match kept
            .iter_mut()
            .find(|k| k.instance == site.instance && k.args == site.args && k.from == site.from)
        {
            Some(same) => same.times += 1,
            None => kept.push(site),
        }
    }
    kept
}

/// The calls of `target` in a lifted block: `FC12(..)`, `FB315.DB15(..)`
/// or a static declared `: FB315` called by its name; `name` is the
/// block's name in the lifted code. The uses of an instance carry the
/// `note` of their absolute DB accesses.
fn lifted_sites(
    name: &str,
    ast: &sclbench_lift::Block,
    views: &Views,
    note: &Note<'_>,
) -> Vec<CallSite> {
    let statics = ast
        .statics
        .iter()
        .filter(|v| matches!(&v.ty, DeclType::Named(ty) if ty == name))
        .map(|v| v.name.as_str())
        .collect::<Vec<_>>();
    let mut seen = Vec::new();
    ast.invokes()
        .into_iter()
        .filter_map(|invoke| {
            let (instance, root) = if invoke.block == name {
                (None, None)
            } else if let Some(db) = invoke.block.strip_prefix(&format!("{name}.")) {
                (Some(db.to_owned()), Some(db))
            } else if statics.contains(&invoke.block.as_str()) {
                (
                    Some(format!("#{}", invoke.block)),
                    Some(invoke.block.as_str()),
                )
            } else {
                return None;
            };
            let mut uses = Vec::new();
            if let Some(root) = root.filter(|root| !seen.contains(root)) {
                seen.push(root);
                uses = ast
                    .uses_of_noted(root, note)
                    .into_iter()
                    .take(USES_SHOWN)
                    .map(UseLine::from)
                    .collect();
            }
            let args = invoke
                .args
                .iter()
                .map(|a| CallArg {
                    formal: a.formal.clone(),
                    actual: a.actual.to_string(),
                    member: views.member(&a.actual, &a.formal, ast),
                })
                .collect();
            Some(CallSite {
                uses,
                ..CallSite::new(instance, Some(args), ActualsFrom::Scl)
            })
        })
        .collect()
}
