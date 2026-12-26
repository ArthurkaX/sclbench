//! The call of a block as `callers` and `stl_calls` report it: the site,
//! its actuals and where they were read from, the block called.

use crate::project::db::code::program::Program;
use sclbench_mc7::{BlockKind, Interface};

/// One call of a block from another.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CallSite {
    pub caller: String,
    /// The instance: `DB15` or the caller's static `#STAT0`; none for an FC.
    pub instance: Option<String>,
    /// `None` when the caller does not show them (`from` says why).
    pub args: Option<Vec<CallArg>>,
    /// Where the actuals come from, or why there are none.
    pub from: ActualsFrom,
    /// Where the lifted caller uses the instance besides calling it: its
    /// outputs read, its inputs set (`QW1200 := STAT154.OUT27;`); on the
    /// first call of an instance only.
    pub uses: Vec<UseLine>,
    /// How many calls of the caller are this one, actuals and all.
    pub times: usize,
    /// How many actuals `context --var` left out: the ones of other
    /// variables.
    #[serde(skip_serializing_if = "is_zero")]
    pub left_out: usize,
    /// The caller's BLOCK_DB formal that is the FB's instance (`OPN #dbp`,
    /// `CDB`, `UC FB n`).
    #[serde(skip)]
    pub instance_formal: Option<String>,
    /// What the caller's own callers pass for that formal, one level up.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<Through>,
}

/// An actual a caller's caller passes for the formal the call goes
/// through: `OB1` passes `DB 12`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Through {
    pub caller: String,
    pub actual: String,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// A line of lifted SCL using a variable or calling a block, with the
/// control flow it stands in: the CASE label or the loop around a use is
/// often what tells what it is for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct UseLine {
    pub line: String,
    /// The heads of the statements around it from the outside in
    /// (`CASE mode OF 5:`, `FOR i := 1 TO 20 DO`, `IF a .. ELSE`); none at
    /// the top level.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub within: Vec<String>,
}

impl From<sclbench_lift::Use> for UseLine {
    fn from(u: sclbench_lift::Use) -> Self {
        UseLine {
            line: u.line,
            within: u.within,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CallArg {
    pub formal: String,
    pub actual: String,
    /// What the actual is where its text does not say: the member at an
    /// absolute DB address of an STL CALL (`DB15.speed`, or what the
    /// access spans), the caller's member a padded view of a lifted caller
    /// shows (`STAT3_overlay.value` is `STAT3.STAT5`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
}

/// Where a call's actuals come from, or why the caller does not show them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActualsFrom {
    /// The caller lifted to SCL.
    Scl,
    /// The caller's STL: a CALL with its parameters, or a `UC`/`CC` of a
    /// block that has none.
    Stl,
    /// A `UC`/`CC` in STL of a block with parameters: the code around the
    /// call passes them (an FB's through its instance, an FC's through the
    /// list after the call), which is not read.
    Unrolled,
    /// A multi-instance of the FB the caller declares and never calls.
    Declared,
}

impl CallSite {
    /// A site of a caller still to be filled in, called once.
    pub(in crate::project) fn new(
        instance: Option<String>,
        args: Option<Vec<CallArg>>,
        from: ActualsFrom,
    ) -> Self {
        CallSite {
            caller: String::new(),
            instance,
            args,
            from,
            uses: Vec::new(),
            times: 1,
            left_out: 0,
            instance_formal: None,
            through: Vec::new(),
        }
    }
}

/// The block a call goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub kind: BlockKind,
    pub number: u16,
}

impl Target {
    /// `FB315`, `FC12`; an SFC or SFB is not a project block.
    pub fn of(name: &str) -> Option<Target> {
        let name = name.trim().to_ascii_uppercase();
        let (kind, number) = match name.get(..2)? {
            "FB" => (BlockKind::Fb, &name[2..]),
            "FC" => (BlockKind::Fc, &name[2..]),
            _ => return None,
        };
        Some(Target {
            kind,
            number: number.parse().ok()?,
        })
    }

    /// The name lifted SCL calls it by: the layer's symbol, quoted, or
    /// `FB315`.
    pub(in crate::project) fn name(self, program: &Program<'_>) -> String {
        use sclbench_lift::Program as _;
        if let Some(symbol) = program.block_symbol(self.kind, self.number) {
            return sclbench_mc7::symbol_reference(&symbol);
        }
        let kind = match self.kind {
            BlockKind::Fb => "FB",
            _ => "FC",
        };
        format!("{kind}{}", self.number)
    }

    pub(in crate::project) fn is(self, kind: BlockKind, number: u16) -> bool {
        self.kind == kind && self.number == number
    }
}

/// The block called, and its interface when the program has it.
#[derive(Clone, Copy)]
pub(in crate::project) struct Callee<'a> {
    pub target: Target,
    pub interface: Option<&'a Interface>,
}

/// The statics of `interface` that are instances of `target`.
pub(in crate::project) fn multi_instances(target: Target, interface: &Interface) -> Vec<&str> {
    interface
        .declarations()
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            interface
                .multi_instance_of(*index)
                .is_some_and(|m| target.is(m.block.kind, m.block.number))
        })
        .map(|(_, d)| d.name.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Target;
    use sclbench_mc7::BlockKind;

    #[test]
    fn a_target_is_an_fc_or_fb_of_the_project() {
        // (name, target)
        let cases = [
            ("FB315", Some((BlockKind::Fb, 315))),
            ("fc12", Some((BlockKind::Fc, 12))),
            (" FC 7", None),
            ("SFC20", None),
            ("DB1", None),
            ("FB", None),
            ("FB70000", None),
        ];
        for (name, want) in cases {
            let got = Target::of(name).map(|t| (t.kind, t.number));
            assert_eq!(got, want, "{name}");
        }
    }
}
