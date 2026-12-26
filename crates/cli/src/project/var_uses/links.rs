//! The members of a DB an FB reaches through a STRUCT formal that callers
//! pass by pointer ([`super::formals`]): the FB is a user of those members,
//! named `FB73 via Boiler` (the formal), and a writer or a reader as its
//! code through the formal's pointer is.

use super::{
    Count, Sources, Tally, UserKey,
    formals::{FormalAccess, Passed, formal_accesses, passed},
    op_flow,
    others::{Home, located},
};
use crate::project::{
    core::subblocks::{code_subblock, network_table},
    core::variable::Variable,
    db::db_layout::Access,
    stl::stl_members::{Holds, db_accesses},
};
use sclbench_lift::{Program as _, ReadWrite};
use sclbench_mc7::{BlockKind, DbAddress, InstrKind, Operand};
use sclbench_s7p::BlockType;
use std::collections::{BTreeMap, BTreeSet};

/// An FB's formal that callers point at `byte` of `db`, with the FB's
/// accesses through it.
#[derive(Debug, Clone)]
pub struct FormalLink {
    /// How blocks sort: by kind, then number.
    key: UserKey,
    /// `FB73 via Boiler`.
    label: String,
    db: u16,
    byte: u16,
    accesses: Vec<FormalAccess>,
}

/// Every formal some caller points into a DB.
#[derive(Debug, Clone, Default)]
pub struct FormalLinks {
    links: Vec<FormalLink>,
}

impl FormalLinks {
    /// No link: counts as before.
    pub fn none() -> Self {
        Self::default()
    }

    /// The links into DB `db` as users: sort key, label and the counts of
    /// each member of `list`, one entry per formal.
    pub(super) fn users_of(
        &self,
        db: u16,
        list: &[Variable],
        layout: Option<&crate::project::db::db_layout::DbLayout>,
    ) -> Vec<(UserKey, String, Vec<Count>)> {
        let home = Home {
            db,
            positional: String::new(),
            shown: String::new(),
        };
        let mut by_label: BTreeMap<&str, (UserKey, Tally<'_>)> = BTreeMap::new();
        for link in self.links.iter().filter(|l| l.db == db) {
            let (_, tally) = by_label
                .entry(link.label.as_str())
                .or_insert_with(|| (link.key.clone(), Tally::new(list)));
            for a in &link.accesses {
                let access = Access {
                    width: a.width,
                    byte: usize::from(link.byte) + usize::from(a.byte),
                    bit: a.bit,
                };
                located(layout, access, ReadWrite::of(a.flow), &[&home], tally);
            }
        }
        by_label
            .into_iter()
            .map(|(label, (key, tally))| (key, label.to_owned(), tally.counts))
            .collect()
    }
}

impl Sources<'_> {
    /// The formals the program's callers point into DBs.
    pub(super) fn formal_links(&self) -> FormalLinks {
        let mut actuals: BTreeMap<(u16, u16), BTreeSet<(u16, u16)>> = BTreeMap::new();
        let mut passes = Vec::new();
        for b in self.blocks.iter().filter(|b| b.kind != BlockType::Db) {
            for p in self.passes_of(b) {
                actuals
                    .entry((p.instance, p.slot))
                    .or_default()
                    .insert((p.db, p.byte));
                passes.push(p);
            }
        }
        passes.sort();
        passes.dedup();
        let mut cache: BTreeMap<u16, Option<FbFormals>> = BTreeMap::new();
        let mut links = Vec::new();
        for p in passes {
            // two actuals for one formal: which one a code path meets is not known
            if actuals
                .get(&(p.instance, p.slot))
                .is_none_or(|a| a.len() != 1)
            {
                continue;
            }
            let Some(fb) = self.program.instance_fb(p.instance) else {
                continue;
            };
            let formals = cache.entry(fb).or_insert_with(|| self.fb_formals(fb));
            let Some(formals) = formals else {
                continue;
            };
            let (Some(name), Some(accesses)) =
                (formals.names.get(&p.slot), formals.accesses.get(&p.slot))
            else {
                continue;
            };
            links.push(FormalLink {
                key: formals.key.clone(),
                label: format!("FB{fb} via {name}"),
                db: p.db,
                byte: p.byte,
                accesses: accesses.clone(),
            });
        }
        FormalLinks { links }
    }

    /// The formals block `b` points at DBs, from its STL.
    fn passes_of(&self, b: &sclbench_s7p::Block) -> Vec<Passed> {
        let Some((decoded, _)) = self.decoded(b) else {
            return Vec::new();
        };
        let all = &decoded.instructions;
        if !all
            .iter()
            .any(|i| matches!(i.kind, InstrKind::BlockCall { .. }))
        {
            return Vec::new();
        }
        let starts = code_subblock(b)
            .and_then(|s| network_table(b, s))
            .map(|table| table.starts())
            .unwrap_or_default();
        let touched = db_accesses(all, &starts);
        let cells: Vec<Option<DbAddress>> = touched
            .iter()
            .map(|t| t.operand.map(|t| t.address))
            .collect();
        let calls: Vec<Option<u16>> = all
            .iter()
            .zip(&touched)
            .map(|(instr, t)| {
                let InstrKind::BlockCall {
                    block:
                        Operand::Block {
                            kind: BlockKind::Fb,
                            number,
                        },
                    ..
                } = &instr.kind
                else {
                    return None;
                };
                let Some(Holds::Db(instance)) = t.di else {
                    return None;
                };
                (self.program.instance_fb(instance) == Some(*number)).then_some(instance)
            })
            .collect();
        passed(all, &cells, &calls)
    }

    /// FB `fb`'s formals by slot: their names and the accesses its code
    /// makes through each pointer.
    fn fb_formals(&self, fb: u16) -> Option<FbFormals> {
        let b = self
            .blocks
            .iter()
            .find(|b| b.kind == BlockType::Fb && u16::try_from(b.number) == Ok(fb))?;
        let (decoded, interface) = self.decoded(b)?;
        Some(FbFormals {
            key: (b.kind.to_string(), b.number),
            names: interface
                .instance()
                .into_iter()
                .map(|s| (s.byte, s.name))
                .collect(),
            accesses: formal_accesses(&decoded.instructions, op_flow),
        })
    }
}

/// What an FB's code and interface say of the formals it keeps a pointer
/// to.
struct FbFormals {
    key: UserKey,
    names: BTreeMap<u16, String>,
    accesses: BTreeMap<u16, Vec<FormalAccess>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{
        db::db_layout::tests::{layout, unnamed},
        var_uses::tests::{bound, exact, variable},
    };
    use sclbench_lift::Flow;
    use sclbench_mc7::Width;

    fn access(width: Width, byte: u16, bit: u8, flow: Flow) -> FormalAccess {
        FormalAccess {
            width,
            byte,
            bit,
            flow,
        }
    }

    fn link(label: &str, db: u16, byte: u16, accesses: Vec<FormalAccess>) -> FormalLink {
        FormalLink {
            key: ("FB".into(), 5),
            label: label.into(),
            db,
            byte,
            accesses,
        }
    }

    /// DB 15: BOOL at 0.0, BOOL at 0.1, INT at 2. A formal pointed at byte
    /// 0 reaches them where the FB addresses them; one pointed at byte 2,
    /// the INT as its byte 0; a link into another DB is not counted for this
    /// one, and each formal is a user of its own.
    #[test]
    fn a_formal_pointed_into_a_db_makes_its_fb_a_user_of_the_members_there() {
        let list = vec![
            variable("STAT0", "VAR", "a", "BOOL"),
            variable("STAT1", "VAR", "b", "BOOL"),
            variable("STAT2", "VAR", "c", "INT"),
        ];
        let built = layout(&[5], &[0x11, 4, 3, 1, 4, 1, 4, 5, 4], 4, &unnamed());
        let links = FormalLinks {
            links: vec![
                link(
                    "FB5 via IO3",
                    15,
                    0,
                    vec![
                        access(Width::Bit, 0, 0, Flow::Out),
                        access(Width::Word, 2, 0, Flow::In),
                    ],
                ),
                link(
                    "FB5 via IO3",
                    15,
                    2,
                    vec![access(Width::Word, 0, 0, Flow::Out)],
                ),
                link(
                    "FB5 via IO9",
                    15,
                    0,
                    vec![access(Width::Bit, 0, 1, Flow::In)],
                ),
                link(
                    "FB5 via IO3",
                    16,
                    0,
                    vec![access(Width::Bit, 0, 1, Flow::Out)],
                ),
            ],
        };
        let got = links.users_of(15, &list, Some(&built));
        let by_label: Vec<_> = got
            .iter()
            .map(|(_, label, counts)| (label.as_str(), counts.clone()))
            .collect();
        assert_eq!(
            by_label,
            [
                ("FB5 via IO3", vec![exact(0, 1), exact(0, 0), exact(1, 1)]),
                ("FB5 via IO9", vec![exact(0, 0), exact(1, 0), exact(0, 0)]),
            ]
        );
        // no layout: any member may be reached
        let unknown = links.users_of(15, &list, None);
        assert!(unknown[0].2.iter().all(|c| *c == bound(0, 0)));
    }
}
