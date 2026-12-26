//! The variable of a block or symbol as the name layer shows it, and the
//! program-and-blocks scope a command works on.

use crate::exit::Failure;
use sclbench_s7p::Project;
use std::path::Path;

#[derive(Debug, Clone, serde::Serialize)]
pub struct Variable {
    /// The positional name (`STAT3`, `RET_VAL`): what names refer to.
    pub var: String,
    /// `VAR_INPUT`, ..., `RETURN` for an FC's result.
    pub section: &'static str,
    /// The name the project's own texts give, or the positional one.
    pub declared: String,
    /// The name shown: `declared` or the accepted name.
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    /// The callee member a STRUCT member is called as, being passed whole to
    /// that formal (`OUT1.OUT4 of FC7`): its name is given there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_by: Option<String>,
}

impl Variable {
    /// A symbol of the program, not a variable of a block.
    pub fn is_symbol(&self) -> bool {
        self.section == super::naming::SYMBOL
    }

    /// Shown under the positional name, and one a name can be given to: an
    /// FC's result keeps `RET_VAL`.
    pub fn is_unnamed(&self) -> bool {
        self.shown_leaf() == self.var_leaf() && self.section != "RETURN"
    }

    /// The path of the STRUCT a member is in; empty for a variable or a
    /// symbol, whose key (`M 10.3`) is no path.
    pub fn parent(&self) -> &str {
        match self.is_symbol() {
            true => "",
            false => self.var.rsplit_once('.').map_or("", |(parent, _)| parent),
        }
    }

    /// The name a new name replaces: a member's last one.
    pub fn shown_leaf(&self) -> &str {
        match self.is_symbol() {
            true => &self.name,
            false => leaf(&self.name),
        }
    }

    /// The positional name a new name may not take: a member's last one.
    pub fn var_leaf(&self) -> &str {
        match self.is_symbol() {
            true => &self.var,
            false => leaf(&self.var),
        }
    }

    /// The name shown once the leaf is `name`.
    pub fn renamed(&self, name: &str) -> String {
        match (self.is_symbol(), self.name.rsplit_once('.')) {
            (false, Some((parent, _))) => format!("{parent}.{name}"),
            _ => name.to_owned(),
        }
    }
}

/// The last name of a path.
fn leaf(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(_, leaf)| leaf)
}

/// The program a command works on and its blocks.
pub struct Scope {
    pub program: String,
    pub project: Project,
}

/// The program `folder` selects, or the only live one.
pub fn scope(path: &Path, folder: Option<&str>) -> Result<Scope, Failure> {
    let project = crate::project::open(path)?;
    let program = crate::project::program_id(&project, folder)?;
    Ok(Scope { program, project })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(var: &str) -> Variable {
        Variable {
            var: var.to_owned(),
            section: "VAR",
            declared: var.to_owned(),
            name: var.to_owned(),
            ty: String::new(),
            named_by: None,
        }
    }

    #[test]
    fn a_variable_is_unnamed_until_its_name_differs() {
        let mut v = root("STAT3");
        assert!(v.is_unnamed());
        v.name = "speed".into();
        assert!(!v.is_unnamed());
        let mut member = root("STRUCT1.STAT2");
        assert!(member.is_unnamed());
        member.name = "STRUCT1.rpm".into();
        assert!(!member.is_unnamed());
        let mut result = root("RET_VAL");
        result.section = "RETURN";
        assert!(!result.is_unnamed());
    }
}
