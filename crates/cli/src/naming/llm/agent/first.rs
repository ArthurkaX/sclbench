//! The first message of an agent conversation: the unit's own text out of the export folder, the
//! lines of `calls.md` that name it, or the symbols it covers. A model that has them at turn 1
//! can propose at once instead of spending turns on `list_dir` and `read_file`. Each part is cut
//! to a budget of characters, at a line, with a hint how to read the rest.

mod uses;

use crate::naming::llm::units::{Kind, Unit};
use std::path::Path;
use uses::Key;

/// The most characters of the unit's own file, of its calls, of its symbols.
const FILE_CHARS: usize = 24_000;
const CALLS_CHARS: usize = 6_000;
const SYMBOL_CHARS: usize = 8_000;
/// The lines that use the members of a DB, and those that use the symbols of a unit.
const MEMBER_USE_CHARS: usize = 12_000;
const SYMBOL_USE_CHARS: usize = 8_000;
/// The most lines shown for one member, for one symbol.
const MEMBER_USE_LINES: usize = 6;
const SYMBOL_USE_LINES: usize = 4;

/// The text of the first message: what the unit is, what to name, and what the folder says of it.
pub fn message(dir: &Path, unit: &Unit) -> String {
    let vars = serde_json::json!(unit.vars);
    match unit.kind {
        Kind::Block => block_message(dir, unit, &vars),
        Kind::Symbols => symbols_message(dir, unit, &vars),
    }
}

fn block_message(dir: &Path, unit: &Unit, vars: &serde_json::Value) -> String {
    let block = &unit.block;
    let found = ["blocks", "db", "udt"].iter().find_map(|sub| {
        ["scl", "awl", "db", "udt"].iter().find_map(|ext| {
            let rel = format!("{sub}/{block}.{ext}");
            std::fs::read_to_string(dir.join(&rel))
                .ok()
                .map(|t| (rel, t))
        })
    });
    let found_db = found
        .as_ref()
        .is_some_and(|(rel, _)| rel.starts_with("db/"));
    let part = match unit.label.strip_prefix(block.as_str()).map(str::trim) {
        Some(part) if !part.is_empty() => {
            format!(", part {part} of its variables to name (the other parts are other units)")
        }
        _ => String::new(),
    };
    let mut text = format!("Unit: block {block}{part}.\nto_name: {vars}\n");
    text += &unused_line(unit);
    match found {
        Some((rel, body)) => {
            text += &format!("\n== {rel} ==\n{}\n", cut(&body, FILE_CHARS, &rel));
        }
        None => text += &format!("\n(no file of {block} found: use list_dir and grep)\n"),
    }
    if found_db {
        text += &member_uses(dir, unit);
    }
    let calls = calls_of(
        &std::fs::read_to_string(dir.join("calls.md")).unwrap_or_default(),
        block,
    );
    if !calls.is_empty() {
        text += &format!(
            "\n== calls.md, the lines that name {block} ==\n{}\n",
            cut(&calls, CALLS_CHARS, "calls.md")
        );
    }
    let uses = if found_db {
        " and the lines that access each member"
    } else {
        ""
    };
    text + &format!(
        "\nThe unit's file, calls{uses} are above; propose from them now, read more only for what they do not show."
    )
}

/// The variables of the unit that no code reads or writes: not asked for, a model may still name one.
fn unused_line(unit: &Unit) -> String {
    match unit.unused.is_empty() {
        true => String::new(),
        false => format!(
            "unused, not asked: {} (no code reads or writes them: they do not count as left; name \
             one only if the folder shows what it is)\n",
            serde_json::json!(unit.unused)
        ),
    }
}

/// How a DB is spelled in code: `DB5`, `DB 5`, and its symbol in quotes when the table has one.
fn db_aliases(dir: &Path, block: &str) -> Vec<String> {
    let number = block.trim_start_matches("DB");
    let mut aliases = vec![block.to_owned(), format!("DB {number}")];
    let csv = std::fs::read_to_string(dir.join("symbols.csv")).unwrap_or_default();
    let row = csv
        .lines()
        .find(|l| l.split(',').next() == Some(&format!("DB {number}")));
    let name = row.and_then(|l| l.split(',').nth(1));
    aliases.extend(
        name.filter(|n| !n.starts_with("DB "))
            .map(|n| format!("\"{n}\"")),
    );
    aliases
}

/// Per member still to name, the lines of all blocks that access it directly, and the members
/// nothing accesses directly.
fn member_uses(dir: &Path, unit: &Unit) -> String {
    let aliases = db_aliases(dir, &unit.block);
    let keys: Vec<Key> = unit
        .vars
        .iter()
        .map(|v| match v.rsplit_once('.') {
            Some((prefix, leaf)) => Key::nested(
                v.clone(),
                aliases.clone(),
                prefix.split('.').count(),
                leaf.to_owned(),
            ),
            None => Key::exact(
                v.clone(),
                aliases.iter().map(|a| format!("{a}.{v}")).collect(),
            ),
        })
        .collect();
    let hits = uses::scan(dir, &keys);
    let block = &unit.block;
    let grep = |m: &str| match m.rsplit_once('.') {
        Some((_, leaf)) => format!("grep -n '\\.{leaf}\\b' blocks/*"),
        None => format!("grep -n '{block}.{m}' blocks/*"),
    };
    let r = uses::render(&keys, &hits, MEMBER_USE_LINES, MEMBER_USE_CHARS, &grep);
    let mut text = String::new();
    if !r.text.is_empty() {
        text += &format!(
            "\n== lines that access each member directly, all blocks (W write, R read; block:line) ==\n{}",
            r.text
        );
    }
    if !r.unseen.is_empty() {
        text += &format!(
            "... budget reached; members not shown: {}. For their lines: {}\n",
            r.unseen.join(", "),
            grep("<member>")
        );
    }
    if !r.none.is_empty() {
        text += &format!(
            "\n== no direct access: reached through a computed address or a whole-DB copy, or unused ==\n{}\n",
            r.none.join(", ")
        );
    }
    text
}

/// The section of `calls.md` about `block` (who calls it), and the lines of other sections where
/// `block` is the caller (what it passes to its callees).
fn calls_of(calls: &str, block: &str) -> String {
    let header = format!("## {block}");
    let caller = format!("- {block} ");
    let (mut own, mut passes) = (Vec::new(), Vec::new());
    let (mut section, mut inside) = ("", false);
    for line in calls.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            section = name.trim();
            inside = line.trim_end() == header;
            if inside {
                own.push(line.to_owned());
            }
        } else if inside {
            own.push(line.to_owned());
        } else if line.starts_with(&caller) {
            passes.push(format!("{line}   [calls {section}]"));
        }
    }
    own.extend(passes);
    own.join("\n")
}

fn symbols_message(dir: &Path, unit: &Unit, vars: &serde_json::Value) -> String {
    let csv = std::fs::read_to_string(dir.join("symbols.csv")).unwrap_or_default();
    let mut lines = csv.lines();
    let mut rows: Vec<String> = lines.next().map(str::to_owned).into_iter().collect();
    // the first column of a row is the address; an address has no comma
    rows.extend(
        lines
            .filter(|l| {
                l.split(',')
                    .next()
                    .is_some_and(|a| unit.vars.iter().any(|v| v == a))
            })
            .map(str::to_owned),
    );
    let mut text = format!(
        "Unit: a group of symbols (addresses) of the program, {}.\nto_name: {vars}\n",
        unit.label
    );
    if rows.len() > 1 {
        text += &format!(
            "\n== symbols.csv, the rows of this unit ==\n{}\n",
            cut(&rows.join("\n"), SYMBOL_CHARS, "symbols.csv")
        );
    }
    text += &symbol_uses(dir, unit);
    text + "\nThe rows say which blocks use each address (users), and the use lines are above; grep \
            those blocks for more, and io.csv for the plant's IO list. Propose what the evidence shows."
}

/// Per symbol, a few lines of code that use its address (`M 10.3` is `M10.3` in SCL).
fn symbol_uses(dir: &Path, unit: &Unit) -> String {
    let keys: Vec<Key> = unit
        .vars
        .iter()
        .map(|v| Key::exact(v.clone(), vec![v.clone(), v.replace(' ', "")]))
        .collect();
    let hits = uses::scan(dir, &keys);
    let grep = |a: &str| format!("grep -n '{}' blocks/*", a.replace(' ', ""));
    let r = uses::render(&keys, &hits, SYMBOL_USE_LINES, SYMBOL_USE_CHARS, &grep);
    let mut text = String::new();
    if !r.text.is_empty() {
        text += &format!(
            "\n== lines of code that use each address (W write, R read; block:line) ==\n{}",
            r.text
        );
    }
    if !r.unseen.is_empty() {
        text += &format!(
            "... budget reached; addresses not shown: {}. For their lines: grep -n '<address without space>' blocks/*\n",
            r.unseen.join(", ")
        );
    }
    text
}

/// `text` cut at a line to `limit` characters, with a note of what was left out.
fn cut(text: &str, limit: usize, rel: &str) -> String {
    if text.chars().count() <= limit {
        return text.trim_end().to_owned();
    }
    let mut kept = String::new();
    let mut lines = 0;
    for line in text.lines() {
        if kept.chars().count() + line.chars().count() + 1 > limit {
            break;
        }
        kept += line;
        kept.push('\n');
        lines += 1;
    }
    let total = text.lines().count();
    format!(
        "{kept}... cut after line {lines} of {total}: read_file {rel} offset {} for the rest",
        lines + 1
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(kind: Kind, block: &str, vars: &[&str]) -> Unit {
        Unit {
            program: "P".into(),
            block: block.into(),
            label: block.into(),
            kind,
            vars: vars.iter().map(|v| (*v).to_owned()).collect(),
            unused: Vec::new(),
        }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sclbench-first-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("blocks")).unwrap();
        dir
    }

    #[test]
    fn a_block_comes_with_its_file_and_the_calls_that_name_it() {
        let dir = folder("block");
        std::fs::write(
            dir.join("blocks/FB7.scl"),
            "FUNCTION_BLOCK FB7\nEND_FUNCTION_BLOCK\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("calls.md"),
            "# Calls\n\n## FB6\n- FB7 (scl) x1: IN0 := M1.0\n\n## FB7\n- FC9 (scl) x1: IN0 := Speed\n\n## FB8\n- FB7 (scl) x2: IN0 := TEMP1\n- FC1 (scl) x1: IN0 := 3\n",
        )
        .unwrap();
        let text = message(&dir, &unit(Kind::Block, "FB7", &["IN0", "STAT1"]));
        assert!(text.contains("to_name: [\"IN0\",\"STAT1\"]"));
        assert!(text.contains("== blocks/FB7.scl ==\nFUNCTION_BLOCK FB7"));
        assert!(text.contains("## FB7\n- FC9 (scl) x1: IN0 := Speed"));
        assert!(text.contains("- FB7 (scl) x2: IN0 := TEMP1   [calls FB8]"));
        assert!(text.contains("- FB7 (scl) x1: IN0 := M1.0   [calls FB6]"));
        assert!(!text.contains("FC1 (scl)"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_part_of_a_db_says_so_and_unused_members_are_listed_apart() {
        let dir = folder("part");
        let mut u = unit(Kind::Block, "DB5", &["STAT1.STAT0"]);
        u.label = "DB5 (2/3)".into();
        u.unused = vec!["STAT1.STAT4".into()];
        let text = message(&dir, &u);
        assert!(text.starts_with(
            "Unit: block DB5, part (2/3) of its variables to name (the other parts are other \
             units).\nto_name: [\"STAT1.STAT0\"]\nunused, not asked: [\"STAT1.STAT4\"] (no code"
        ));
        let whole = message(&dir, &unit(Kind::Block, "DB5", &["STAT0"]));
        assert!(whole.starts_with("Unit: block DB5.\nto_name: [\"STAT0\"]\n\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_large_file_is_cut_at_a_line_with_a_hint_and_a_missing_one_is_said() {
        let dir = folder("cut");
        let body: String = (1..=5000).map(|n| format!("line number {n}\n")).collect();
        std::fs::write(dir.join("blocks/FB1.scl"), &body).unwrap();
        let text = message(&dir, &unit(Kind::Block, "FB1", &["IN0"]));
        assert!(text.chars().count() < FILE_CHARS + 1000);
        assert!(
            text.contains("... cut after line ")
                && text.contains("of 5000: read_file blocks/FB1.scl offset ")
        );
        let none = message(&dir, &unit(Kind::Block, "FB2", &["IN0"]));
        assert!(none.contains("no file of FB2 found"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn symbols_bring_only_their_own_rows() {
        let dir = folder("symbols");
        std::fs::write(
            dir.join("symbols.csv"),
            "address,name,type,comment,status,users,proposal\nM 1.0,M 1.0,BOOL,,positional,FC5 x2,\nM 2.0,M 2.0,BOOL,,positional,FC6 x1,\n",
        )
        .unwrap();
        let text = message(&dir, &unit(Kind::Symbols, "SYMBOLS", &["M 1.0"]));
        assert!(text.contains("M 1.0,M 1.0,BOOL"));
        assert!(!text.contains("M 2.0,M 2.0"));
        assert!(text.contains("address,name,type"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn db_folder(name: &str) -> std::path::PathBuf {
        let dir = folder(name);
        std::fs::create_dir_all(dir.join("db")).unwrap();
        std::fs::write(dir.join("db/DB5.db"), "DATA_BLOCK DB 5\n  STAT0 : INT ;\n").unwrap();
        std::fs::write(
            dir.join("symbols.csv"),
            "address,name,type,comment,status,users,proposal\nDB 5,Recipes,DB,,positional,FC1 x1,\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("blocks/FC1.scl"),
            "// DB5.STAT0 in a comment\nDB5.STAT0 := 3;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("blocks/FC2.scl"),
            "x := \"Recipes\".STAT0 + DB5.STAT01;\nIF M1.0 THEN y := DB5.STAT1; END_IF;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("blocks/FC3.awl"),
            "      T DB 5.STAT1\n      = M 1.0\n      L M 1.05\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn a_db_member_comes_with_its_writer_and_reader_and_one_without_access_is_listed() {
        let dir = db_folder("dbuses");
        let u = unit(Kind::Block, "DB5", &["STAT0", "STAT1", "STAT2"]);
        let text = message(&dir, &u);
        assert!(
            text.contains("STAT0\n  W FC1:2  DB5.STAT0 := 3;\n  R FC2:1  x := \"Recipes\".STAT0")
        );
        assert!(!text.contains("in a comment"));
        assert!(text.contains("STAT1\n  W FC3:1  T DB 5.STAT1\n  R FC2:2"));
        assert!(text.contains("no direct access: reached through a computed address"));
        assert!(text.trim_end().contains("\nSTAT2\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn member_lines_are_capped_by_count_and_by_budget_with_a_hint() {
        let dir = db_folder("dbcut");
        let body: String = (0..20).map(|n| format!("DB5.STAT0 := {n};\n")).collect();
        std::fs::write(dir.join("blocks/FC4.scl"), body).unwrap();
        let text = message(&dir, &unit(Kind::Block, "DB5", &["STAT0"]));
        assert!(text.contains("(+") && text.contains("more lines: grep -n 'DB5.STAT0' blocks/*"));
        let members: Vec<String> = (0..2000).map(|n| format!("M{n}")).collect();
        let many: String = members.iter().map(|m| format!("DB5.{m} := 1;\n")).collect();
        std::fs::write(dir.join("blocks/FC5.scl"), many).unwrap();
        let refs: Vec<&str> = members.iter().map(String::as_str).collect();
        let big = message(&dir, &unit(Kind::Block, "DB5", &refs));
        assert!(big.contains("budget reached; members not shown: "));
        assert!(big.matches("  W FC5:").count() < 500);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_symbol_comes_with_the_lines_that_use_it() {
        let dir = db_folder("symuse");
        std::fs::write(
            dir.join("symbols.csv"),
            "address,name,type,comment,status,users,proposal\nM 1.0,M 1.0,BOOL,,positional,FC2 x1,\nM 9.0,M 9.0,BOOL,,positional,,\n",
        )
        .unwrap();
        let text = message(&dir, &unit(Kind::Symbols, "SYMBOLS", &["M 1.0", "M 9.0"]));
        assert!(text.contains("M 1.0\n  W FC3:2  = M 1.0\n  R FC2:2  IF M1.0 THEN"));
        assert!(!text.contains("L M 1.05"));
        assert!(text.contains("M 9.0\n") || text.contains("M 9.0,"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nested_db_members_match_renamed_positional_and_indexed_parents() {
        let dir = folder("dbnested");
        std::fs::create_dir_all(dir.join("db")).unwrap();
        std::fs::write(dir.join("db/DB5.db"), "DATA_BLOCK DB 5\n  STAT0 : INT ;\n").unwrap();
        std::fs::write(
            dir.join("symbols.csv"),
            "address,name,type,comment,status,users,proposal\nDB 5,Settings,DB,,positional,FC1 x1,\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("blocks/FC1.scl"),
            "// DB5.Recipe.STAT11 in a comment\n\
             DB5.Recipe.STAT11 := 1;\n\
             x := \"Settings\".Recipe.STAT11;\n\
             DB5.STAT2.STAT3 := 2;\n\
             y := DB5.STAT2.STAT3;\n\
             DB5.STAT8[i].STAT9 := 3;\n\
             z := \"Settings\".Items[i + 1].STAT12;\n\
             DB5.Items[i, j].STAT12 := 4;\n\
             DB5.Outer[i].Inner.STAT6 := 5;\n\
             DB5.Recipe.STAT10 := 9;\n\
             DB50.Recipe.STAT11 := 9;\n",
        )
        .unwrap();
        std::fs::write(dir.join("blocks/FC2.awl"), "      T DB 5.Recipe.STAT11\n").unwrap();
        let u = unit(
            Kind::Block,
            "DB5",
            &[
                "STAT9.STAT11",
                "STAT2.STAT3",
                "STAT8.STAT9",
                "STAT10.STAT12",
                "STAT4.STAT5.STAT6",
                "STAT9.STAT1",
            ],
        );
        let text = message(&dir, &u);
        assert!(text.contains(
            "STAT9.STAT11\n  W FC1:2  DB5.Recipe.STAT11 := 1;\n  W FC2:1  T DB 5.Recipe.STAT11\n  R FC1:3  x := \"Settings\".Recipe.STAT11"
        ));
        assert!(!text.contains("in a comment"));
        assert!(!text.contains("DB50.Recipe.STAT11"));
        assert!(text.contains(
            "STAT2.STAT3\n  W FC1:4  DB5.STAT2.STAT3 := 2;\n  R FC1:5  y := DB5.STAT2.STAT3;"
        ));
        assert!(text.contains("STAT8.STAT9\n  W FC1:6  DB5.STAT8[i].STAT9 := 3;"));
        assert!(text.contains(
            "STAT10.STAT12\n  W FC1:8  DB5.Items[i, j].STAT12 := 4;\n  R FC1:7  z := \"Settings\".Items[i + 1].STAT12;"
        ));
        assert!(text.contains("STAT4.STAT5.STAT6\n  W FC1:9  DB5.Outer[i].Inner.STAT6 := 5;"));
        assert!(text.contains("no direct access"));
        assert!(text.contains("\nSTAT9.STAT1\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
