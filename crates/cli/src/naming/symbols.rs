//! `sclbench symbols`: the program's symbols for an agent naming them:
//! each address or block with its type, the name shown, the name the
//! project's table gives, the proposals waiting and the blocks that use
//! it. A symbol is renamed as a variable of the block `SYMBOLS`.

use super::{failure, open};
use crate::{
    exit::Failure,
    project::{
        globals::{SYMBOLS, Symbol, add_every_block, stored_note, symbols},
        names::Names,
        variables::scope,
    },
};
use sclbench_db::{NameRow, NameStatus};
use std::path::Path;

/// What `symbols` is told.
pub struct Request<'a> {
    pub folder: Option<&'a str>,
    /// Only the symbols still shown under their address and with no
    /// proposal waiting.
    pub unnamed: bool,
    /// Only the symbols shown under a name.
    pub named: bool,
    /// Only the symbols with a proposal waiting.
    pub waiting: bool,
    /// Only the symbols these blocks use, and the blocks themselves.
    pub blocks: &'a [String],
    pub json: bool,
}

pub fn run(path: &Path, request: &Request<'_>) -> Result<(), Failure> {
    let scope = scope(path, request.folder)?;
    let rows = match crate::project::is_store(path) {
        true => open(path)?.names(None).map_err(failure)?,
        false => Vec::new(),
    };
    let names = Names::of_rows(&rows, &scope.program, &[NameStatus::Accepted]);
    let mut list = symbols(&scope, &names)?;
    let blocks = scope
        .project
        .blocks(Some(&scope.program))
        .map_err(|e| Failure::input(e.to_string()))?;
    add_every_block(&mut list, &blocks);
    let asked = request
        .blocks
        .iter()
        .map(|b| {
            b.split_whitespace()
                .collect::<String>()
                .to_ascii_uppercase()
        })
        .collect::<Vec<_>>();
    let waiting = |s: &Symbol| {
        rows.iter()
            .filter(|row| {
                row.status == NameStatus::Proposed
                    && row.var.program == scope.program
                    && row.var.block == SYMBOLS
                    && row.var.var == s.variable.var
            })
            .collect::<Vec<_>>()
    };
    let list = list
        .into_iter()
        .filter(|s| {
            let unnamed = s.variable.name == s.variable.var;
            let has = !waiting(s).is_empty();
            !(request.unnamed && (!unnamed || has)
                || request.named && unnamed
                || request.waiting && !has)
                && used_by(s, &asked)
        })
        .collect::<Vec<_>>();
    if request.json {
        let records = list
            .iter()
            .map(|s| {
                let mut record = serde_json::to_value(s).map_err(failure)?;
                record["proposed"] = waiting(s).iter().map(|r| proposal(r)).collect();
                Ok(record)
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        return outln!("{}", serde_json::Value::Array(records));
    }
    outln!(
        "# address\ttype\tname shown\t[(was ...)]\tusers\t[(stored TYPE ×n)]\t[// comment]\t[proposed #id name]"
    )?;
    for s in &list {
        outln!("{}", line(s, &waiting(s)))?;
    }
    Ok(())
}

/// Whether one of the blocks `asked` (`FB10`) uses `s` or is `s`; every
/// symbol when none is asked.
fn used_by(s: &Symbol, asked: &[String]) -> bool {
    let own = s.variable.var.replace(' ', "");
    asked.is_empty()
        || asked
            .iter()
            .any(|b| *b == own || s.users.iter().any(|u| u.block == *b))
}

/// `M 10.3  BOOL  pump_on  (was M 10.3)  FC1, FB2 ×3  // comment  proposed #4 x`;
/// a word SCL code stores `L 50` into shows `(stored INT)` after its users.
fn line(s: &Symbol, waiting: &[&NameRow]) -> String {
    let v = &s.variable;
    let mut line = format!("{}\t{}\t{}", v.var, v.ty, v.name);
    if v.name != v.declared {
        line += &format!("\t(was {})", v.declared);
    }
    let users = s
        .users
        .iter()
        .map(|u| match u.times {
            1 => u.block.clone(),
            n => format!("{} ×{n}", u.block),
        })
        .collect::<Vec<_>>();
    line += &match users.is_empty() {
        true => "\tunused".to_owned(),
        false => format!("\t{}", users.join(", ")),
    };
    if let Some(note) = stored_note(s) {
        line += &format!("\t({note})");
    }
    if !s.comment.is_empty() {
        line += &format!("\t// {}", s.comment);
    }
    for row in waiting {
        line += &format!("\tproposed #{} {}", row.id, row.name);
    }
    line
}

fn proposal(row: &NameRow) -> serde_json::Value {
    serde_json::json!({ "id": row.id, "name": row.name, "why": row.why })
}

#[cfg(test)]
mod tests {
    use super::used_by;
    use crate::project::{
        globals::{SYMBOL, Symbol, User},
        variables::Variable,
    };

    #[test]
    fn a_block_asked_takes_its_symbols_and_itself() {
        let symbol = |key: &str, users: &[&str]| Symbol {
            variable: Variable {
                var: key.into(),
                section: SYMBOL,
                declared: key.into(),
                name: key.into(),
                ty: "BOOL".into(),
                named_by: None,
            },
            comment: String::new(),
            users: users
                .iter()
                .map(|b| User {
                    block: (*b).into(),
                    times: 1,
                })
                .collect(),
            stored: Default::default(),
        };
        let asked = ["FB10".to_owned()];
        // (symbol, taken)
        let cases = [
            (symbol("M 1.0", &["FB10", "FC2"]), true),
            (symbol("M 1.1", &["FB100"]), false),
            (symbol("FB 10", &["OB1"]), true),
            (symbol("FB 100", &[]), false),
        ];
        for (s, taken) in &cases {
            assert_eq!(used_by(s, &asked), *taken, "{}", s.variable.var);
            assert!(used_by(s, &[]));
        }
    }
}
