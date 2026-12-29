//! Targets a panel tag can name: a DB member at an exact match (same byte
//! range and type width) and an M/I/Q symbol of the same address and width,
//! checked through the program view's name rules. No project type is named
//! here: the program view implements [`ProposalProgram`].

use super::super::join::{self, Layouts, MatchKind, ProgramLayouts};
use sclbench_hmi::{Address, Area};
use std::collections::BTreeMap;

pub(super) const SYMBOLS: &str = "SYMBOLS";

/// One variable of the program as proposal checks see it, without this
/// module depending on the project model. Implemented for the program view
/// (`crates/cli/src/project/view/symbols.rs`).
#[derive(Debug, Clone)]
pub struct ProposalVariable {
    pub var: String,
    pub section: &'static str,
    pub declared: String,
    pub name: String,
    pub ty: String,
    pub named_by: Option<String>,
}

impl ProposalVariable {
    pub(super) fn is_symbol(&self) -> bool {
        self.section == "SYMBOL"
    }

    pub(super) fn is_unnamed(&self) -> bool {
        self.shown_leaf() == self.var_leaf() && self.section != "RETURN"
    }

    pub(super) fn parent(&self) -> &str {
        match self.is_symbol() {
            true => "",
            false => self.var.rsplit_once('.').map_or("", |(parent, _)| parent),
        }
    }

    pub(super) fn shown_leaf(&self) -> &str {
        match self.is_symbol() {
            true => &self.name,
            false => leaf(&self.name),
        }
    }

    pub(super) fn var_leaf(&self) -> &str {
        match self.is_symbol() {
            true => &self.var,
            false => leaf(&self.var),
        }
    }
}

fn leaf(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(_, leaf)| leaf)
}

fn plain_path(path: &str) -> String {
    path.split('.')
        .map(|segment| segment.split_once('[').map_or(segment, |(name, _)| name))
        .collect::<Vec<_>>()
        .join(".")
}

/// The DB and the variable a tag of `address` names exactly: `(DB20,
/// STAT0)`. None for an array's element, which is no variable of its own.
pub(crate) fn exact_variable(
    layouts: &BTreeMap<u16, Option<join::Layout>>,
    address: &Address,
) -> Option<(String, String)> {
    let Area::DataBlock(db) = &address.area else {
        return None;
    };
    let member = join::exact_member(layouts.get(db)?.as_ref()?, address)?;
    (!member.positional.contains('[')).then(|| (format!("DB{db}"), plain_path(&member.positional)))
}

/// What proposal generation reads of one program: its layouts, variables
/// and the name checks. The program view implements it with the program's
/// existing rules (`crates/cli/src/project/view/queries.rs`).
pub trait ProposalProgram: ProgramLayouts {
    fn database_variables(&self, db: u16) -> Option<Vec<ProposalVariable>>;
    fn symbol_variables(&self) -> Vec<ProposalVariable>;
    fn valid_name(&self, name: &str, var: &ProposalVariable) -> Option<String>;
    fn refusal(
        &self,
        name: &str,
        var: &ProposalVariable,
        variables: &[ProposalVariable],
    ) -> Option<String>;
}

/// A target a panel tag can name: a global DB member or an M/I/Q symbol.
#[derive(Clone)]
pub(super) struct Target {
    pub(super) block: String,
    pub(super) var: ProposalVariable,
    pub(super) display: String,
}

pub(super) struct Skip {
    pub(super) reason: &'static str,
    pub(super) detail: String,
}

impl Skip {
    fn new(reason: &'static str, detail: impl Into<String>) -> Self {
        Skip {
            reason,
            detail: detail.into(),
        }
    }
}

/// Resolves panel addresses against the program's DB layouts and symbols,
/// with the DB variable lists cached for the sibling-name checks.
pub(super) struct Resolver<'a, P: ProposalProgram + ?Sized> {
    program: &'a P,
    layouts: Layouts,
    symbols: Vec<ProposalVariable>,
    db_vars: BTreeMap<u16, Option<Vec<ProposalVariable>>>,
}

impl<'a, P: ProposalProgram + ?Sized> Resolver<'a, P> {
    pub(super) fn new(program: &'a P) -> Self {
        Resolver {
            program,
            layouts: Layouts::of(program),
            symbols: program.symbol_variables(),
            db_vars: BTreeMap::new(),
        }
    }

    pub(super) fn resolve(&mut self, address: &Address) -> Result<Target, Skip> {
        match &address.area {
            Area::DataBlock(db) => match join::match_address(address, &self.layouts) {
                matched if matched.kind == MatchKind::ExactMember => self.db_target(*db, address),
                matched => Err(Skip::new(match_reason(matched.kind), matched.detail)),
            },
            Area::Memory | Area::Input | Area::Output => self.symbol_target(address),
            _ => Err(Skip::new(
                "no-target",
                format!("no DB member or M/I/Q symbol target at {address}"),
            )),
        }
    }

    pub(super) fn db_target(&mut self, db: u16, address: &Address) -> Result<Target, Skip> {
        let layout = self.layouts.layout(db).ok_or_else(|| {
            Skip::new(
                "unreadable-layout",
                format!("DB{db} has no readable layout"),
            )
        })?;
        let member = join::exact_member(layout, address).ok_or_else(|| {
            Skip::new(
                "no-block",
                format!("DB{db} has no member exactly at {address}"),
            )
        })?;
        let bit = address.width_bits == 1 && address.elements <= 1;
        let same_width = if bit {
            member.bit.is_some()
        } else {
            address.elements <= 1
                && usize::from(address.width_bits) == member.size.max(1).saturating_mul(8)
        };
        if !same_width {
            return Err(Skip::new(
                "type-width",
                format!(
                    "tag at {address} is {} bit(s) wide, {} [{}] is {} byte(s)",
                    address.width_bits,
                    member.shown,
                    member.ty,
                    member.size.max(1)
                ),
            ));
        }
        if member.positional.contains('[') {
            return Err(Skip::new(
                "no-target",
                format!(
                    "DB{db} member {} is an array element, not a variable of its own",
                    member.shown
                ),
            ));
        }
        let path = plain_path(&member.positional);
        if !self.db_vars.contains_key(&db) {
            let vars = self.program.database_variables(db);
            self.db_vars.insert(db, vars);
        }
        let vars = self.db_vars.get(&db).and_then(Option::as_ref);
        let Some(var) = vars.and_then(|list| list.iter().find(|v| v.var == path).cloned()) else {
            return Err(Skip::new(
                "no-target",
                format!(
                    "DB{db} member {} has no variable the name layer can name",
                    member.shown
                ),
            ));
        };
        if var.ty == "STRUCT" || var.ty.starts_with("ARRAY[") {
            return Err(Skip::new(
                "no-target",
                format!("DB{db}.{} is a {ty}, not one member", var.var, ty = var.ty),
            ));
        }
        let display = format!("DB{db}.{}", var.var);
        Ok(Target {
            block: format!("DB{db}"),
            var,
            display,
        })
    }

    pub(super) fn symbol_target(&mut self, address: &Address) -> Result<Target, Skip> {
        let key = symbol_key_for(address);
        if let Some(key) = &key
            && let Some(var) = self.symbols.iter().find(|v| v.var == *key).cloned()
        {
            let display = var.var.clone();
            return Ok(Target {
                block: SYMBOLS.to_owned(),
                var,
                display,
            });
        }
        let Some(area) = area_char(address) else {
            return Err(Skip::new("no-target", "unknown area"));
        };
        let same_byte: Vec<String> = self
            .symbols
            .iter()
            .filter(|v| {
                symbol_part(&v.var).is_some_and(|(a, byte)| a == area && byte == address.byte)
            })
            .map(|v| format!("{} ({})", v.var, v.name))
            .collect();
        let name = key.unwrap_or_else(|| format!("{address}"));
        if same_byte.is_empty() {
            Err(Skip::new(
                "no-symbol",
                format!("no symbol at {name} in the program"),
            ))
        } else {
            Err(Skip::new(
                "width-mismatch",
                format!(
                    "no symbol at {name} of that width; the same byte is named by {}",
                    same_byte.join(", ")
                ),
            ))
        }
    }

    pub(super) fn variables(&self, target: &Target) -> &[ProposalVariable] {
        if target.block == SYMBOLS {
            return &self.symbols;
        }
        target
            .block
            .strip_prefix("DB")
            .and_then(|number| number.parse::<u16>().ok())
            .and_then(|db| self.db_vars.get(&db))
            .and_then(Option::as_ref)
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn sibling_conflict(
        &self,
        target: &Target,
        candidate: &str,
    ) -> Option<ProposalVariable> {
        let parent = target.var.parent();
        self.variables(target)
            .iter()
            .find(|other| {
                other.var != target.var.var
                    && other.parent() == parent
                    && (other.shown_leaf().eq_ignore_ascii_case(candidate)
                        || other.var_leaf().eq_ignore_ascii_case(candidate))
            })
            .cloned()
    }

    pub(super) fn refusal(&self, target: &Target, candidate: &str) -> Option<String> {
        self.program
            .refusal(candidate, &target.var, self.variables(target))
    }
}

fn match_reason(kind: MatchKind) -> &'static str {
    match kind {
        MatchKind::ExactMember => "no-target",
        MatchKind::BitInWord => "bit-in-word",
        MatchKind::MemberInWiderTag => "member-in-wider-tag",
        MatchKind::TagInsideWiderMember => "tag-inside-wider-member",
        MatchKind::PartialOverlap => "partial-overlap",
        MatchKind::NoBlock => "no-block",
        MatchKind::UnreadableLayout => "unreadable-layout",
        MatchKind::NonDb => "no-target",
    }
}

fn area_char(address: &Address) -> Option<char> {
    match address.area {
        Area::Memory => Some('M'),
        Area::Input => Some('I'),
        Area::Output => Some('Q'),
        _ => None,
    }
}

fn symbol_key_for(address: &Address) -> Option<String> {
    let prefix = area_char(address)?;
    if address.elements > 1 {
        return None;
    }
    match address.width_bits {
        1 => Some(format!("{prefix} {}.{}", address.byte, address.bit.min(7))),
        8 => Some(format!("{prefix}B {}", address.byte)),
        16 => Some(format!("{prefix}W {}", address.byte)),
        32 => Some(format!("{prefix}D {}", address.byte)),
        _ => None,
    }
}

fn symbol_part(key: &str) -> Option<(char, u16)> {
    let (area, rest) = key.split_once(' ')?;
    let first = area.chars().next()?;
    if !matches!(first, 'M' | 'I' | 'Q') {
        return None;
    }
    let byte = rest.split('.').next()?.parse::<u16>().ok()?;
    Some((first, byte))
}
