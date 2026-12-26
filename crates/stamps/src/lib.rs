//! STEP 7's time stamp conflicts of a program, from the project's files
//! alone: the blocks STEP 7 would show a conflict for when they are opened,
//! and which the user then opens and saves.
//!
//! The rules are those of "Programming with STEP 7" (manual 05/2010,
//! 15.2-15.6), read on the stamps of each block's code subblock (a UDT's
//! text subblock, `refs::stamped_subblock`):
//! - a call (`UC`/`CC` of an FC or FB, which a CALL compiles to): the
//!   interface stamp of the called block must be older than the code stamp of
//!   the caller (15.3);
//! - an FB and its instance DB: the FB's interface must not be more up to date
//!   than the DB (15.2; 15.5: an instance DB takes the FB's interface stamp
//!   when it is made);
//! - an FB held as a multi-instance: not more up to date than the FB holding
//!   it (15.2), interface against interface;
//! - a UDT: not more up to date than the block whose declarations use it (an
//!   OB, FC, FB, DB or another UDT, 15.2) nor than a DB derived from it; 15.6
//!   compares interface stamps. 15.5 and 15.6 also say "match" and
//!   "identical" for an instance DB and a derived DB; a real project's derived
//!   DBs are older than their UDTs (341 of 341 pairs), so only "newer" counts.
//!
//! A stamp equal to the one it is compared with is no conflict: the manual's
//! conflicts are a block "more up to date" than its user, and a source
//! compiled at once stamps both blocks alike. System blocks (SFC, SFB) are
//! the CPU's and are not checked, nor blocks the program lacks or blocks
//! without a stamp: the output counts them.

mod refs;
#[cfg(test)]
mod tests;

use refs::{Reference, Used};
use sclbench_s7p::{Block, BlockType, Timestamp};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// What makes one block depend on another's stamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// The user calls the used FC or FB.
    Call,
    /// The user is an instance DB of the used FB.
    Instance,
    /// The user FB holds the used FB as a multi-instance.
    MultiInstance,
    /// The user declares a variable of the used UDT, or is a DB derived from it.
    Udt,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Call => "call",
            Kind::Instance => "instance",
            Kind::MultiInstance => "multi-instance",
            Kind::Udt => "udt",
        }
    }

    /// The user's stamp the used block's interface stamp is compared with:
    /// the code of a caller, the interface otherwise.
    pub fn user_stamp(self) -> Stamp {
        match self {
            Kind::Call => Stamp::Code,
            Kind::Instance | Kind::MultiInstance | Kind::Udt => Stamp::Interface,
        }
    }
}

/// Which of a block's two time stamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stamp {
    Code,
    Interface,
}

impl Stamp {
    fn of(self, b: &Block) -> Option<Timestamp> {
        let sub = refs::stamped_subblock(b)?;
        match self {
            Stamp::Code => sub.code_timestamp(),
            Stamp::Interface => sub.interface_timestamp(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Stamp::Code => "code",
            Stamp::Interface => "interface",
        }
    }
}

/// A used block more up to date than its user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conflict {
    /// The block STEP 7 shows the conflict for: `FC10`.
    pub user: String,
    pub used: String,
    pub kind: Kind,
    /// The user's stamp compared: its code stamp for a call.
    pub user_stamp: Stamp,
    #[serde(serialize_with = "as_text")]
    pub user_time: Timestamp,
    /// The used block's interface stamp.
    #[serde(serialize_with = "as_text")]
    pub used_time: Timestamp,
}

/// A stamp as the text shows it, `2024-10-08 10:20:30`, for the tools reading the JSON.
fn as_text<S: serde::Serializer>(time: &Timestamp, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(time)
}

/// The conflicts of a program and what was not checked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Stamps {
    pub conflicts: Vec<Conflict>,
    /// Pairs of blocks compared.
    pub checked: usize,
    /// References to an SFC or SFB: the CPU's, not checked.
    pub system: usize,
    /// Blocks referenced that the program lacks.
    pub missing: BTreeSet<String>,
    /// Pairs not compared as a block has no such stamp.
    pub unstamped: usize,
    /// Instance DBs whose own interface stamp equals the interface stamp of their real FB,
    /// whether or not the DB has conflicts of other kinds.
    #[serde(skip)]
    pub matching_instance_dbs: BTreeSet<String>,
}

impl Stamps {
    /// The conflicts among `blocks`, one program's.
    pub fn of(blocks: &[Block]) -> Self {
        let by_key: BTreeMap<(BlockType, u32), &Block> =
            blocks.iter().map(|b| ((b.kind, b.number), b)).collect();
        let mut stamps = Stamps::default();
        for reference in blocks.iter().flat_map(refs::references) {
            stamps.check(&reference, &by_key);
        }
        stamps
    }

    fn check(&mut self, reference: &Reference, by_key: &BTreeMap<(BlockType, u32), &Block>) {
        let (kind, number) = match reference.used {
            Used::System => {
                self.system += 1;
                return;
            }
            Used::Block(kind, number) => (kind, number),
        };
        let Some(used) = by_key.get(&(kind, number)) else {
            self.missing.insert(format!("{kind}{number}"));
            return;
        };
        let user = reference.user;
        let user_stamp = reference.kind.user_stamp();
        let (Some(user_time), Some(used_time)) = (user_stamp.of(user), Stamp::Interface.of(used))
        else {
            self.unstamped += 1;
            return;
        };
        self.checked += 1;
        if reference.kind == Kind::Instance
            && matches!(reference.used, Used::Block(BlockType::Fb, _))
            && user_time == used_time
        {
            self.matching_instance_dbs
                .insert(format!("{}{}", user.kind, user.number));
        }
        if used_time > user_time {
            self.conflicts.push(Conflict {
                user: format!("{}{}", user.kind, user.number),
                used: format!("{kind}{number}"),
                kind: reference.kind,
                user_stamp,
                user_time,
                used_time,
            });
        }
    }

    /// The blocks to open and save, each once, in the order of the conflicts.
    pub fn to_open(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        (self.conflicts.iter())
            .filter(|c| seen.insert(c.user.as_str()))
            .map(|c| c.user.clone())
            .collect()
    }

    /// `time stamp conflicts N (call A, ...), blocks to open K; checked M`
    /// with what was not checked after it.
    pub fn summary(&self) -> String {
        let mut by_kind: BTreeMap<Kind, usize> = BTreeMap::new();
        for c in &self.conflicts {
            *by_kind.entry(c.kind).or_default() += 1;
        }
        let kinds = (by_kind.iter())
            .map(|(kind, n)| format!("{} {n}", kind.label()))
            .collect::<Vec<_>>();
        let mut line = format!("time stamp conflicts {}", self.conflicts.len());
        if !kinds.is_empty() {
            line += &format!(" ({})", kinds.join(", "));
        }
        line += &format!(
            ", blocks to open {}; pairs checked {}",
            self.to_open().len(),
            self.checked
        );
        let mut skipped = Vec::new();
        if self.system > 0 {
            skipped.push(format!("{} of system blocks", self.system));
        }
        if !self.missing.is_empty() {
            let names = self.missing.iter().cloned().collect::<Vec<_>>();
            skipped.push(format!("blocks the program lacks: {}", names.join(", ")));
        }
        if self.unstamped > 0 {
            skipped.push(format!("{} without a stamp", self.unstamped));
        }
        if !skipped.is_empty() {
            line += &format!("; not checked: {}", skipped.join("; "));
        }
        line
    }

    /// The JSON `project stamps` prints and `verify` carries.
    pub fn json(&self) -> serde_json::Value {
        let mut value = serde_json::to_value(self).unwrap_or_default();
        value["open"] = serde_json::json!(self.to_open());
        value
    }
}

impl Conflict {
    /// `FC10  call FC12  FC10 code 2024-10-08 10:20:30 < FC12 interface 2024-10-09 08:00:00`.
    pub fn line(&self) -> String {
        format!(
            "{}\t{} {}\t{} {} {} < {} interface {}",
            self.user,
            self.kind.label(),
            self.used,
            self.user,
            self.user_stamp.label(),
            self.user_time,
            self.used,
            self.used_time
        )
    }
}

/// For each block `user`, the set of blocks `used` it depends on (calls, multi-instances, UDTs,
/// instance FB).
pub fn dependencies(blocks: &[Block]) -> BTreeMap<String, BTreeSet<String>> {
    let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for r in blocks.iter().flat_map(refs::references) {
        if let Used::Block(kind, number) = r.used {
            let user = format!("{}{}", r.user.kind, r.user.number);
            let used = format!("{kind}{number}");
            deps.entry(user).or_default().insert(used);
        }
    }
    deps
}
