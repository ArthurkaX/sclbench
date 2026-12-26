//! The sources of `generate` (and `generate-other`) lines: a copied block without its
//! declaration (an upload's) that a compiled source names, compiled first from the source STEP 7
//! generates for it and put back from the original at the end (`ops::import_build`'s
//! `prepare`, `declare`, `declared_only`). STEP 7's own `GenerateSource` of the block
//! gives the text; the build's `decl/BLOCK.txt` (and `.ret`, `.lib`) the declarations where that
//! text cannot serve, or from the start when the build wrote them and the block will be put back
//! from its original side at the end (so STEP 7's body is not used). Both the import of a build
//! and a patch (`write_build::patch`) write them.

use crate::blocks;
use crate::desktop::selection::ProgramRef;
use crate::ops::import_build::Done;
use crate::step7::{self, Step7, Wanted};
use sclbench_awl::Decl as AwlDecl;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The build's folder of the declarations of the blocks it regenerates, as decoded.
const DECLARATIONS: &str = "decl";

/// One `generate` line, its source written before any compile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub block: String,
    /// The source to compile, or why the block is not compiled (kept as it is).
    pub file: Result<PathBuf, String>,
    /// The file is the build's declarations with an empty body already: no second try.
    pub stub: bool,
    /// Why the build's declarations took the place of STEP 7's text (the import's log says it).
    pub note: Option<String>,
}

/// The build's declaration files of a block.
pub(crate) struct Decl {
    text: Option<String>,
    ret: Option<String>,
    library_names: bool,
}

impl Decl {
    /// The build's declarations can stand for the block from the start: its text is there and,
    /// for an FC, the result type its heading needs.
    fn complete(&self, block: &str) -> bool {
        let fc = block
            .get(..2)
            .is_some_and(|kind| kind.eq_ignore_ascii_case("FC"));
        self.text.is_some() && (!fc || self.ret.is_some())
    }

    pub(crate) fn of(plc_dir: &Path, block: &str) -> Decl {
        let dir = plc_dir.join(DECLARATIONS);
        let read = |ext: &str| {
            let bytes = std::fs::read(dir.join(format!("{block}.{ext}"))).ok()?;
            Some(blocks::decode(&bytes))
        };
        Decl {
            text: read("txt"),
            ret: read("ret").map(|r| r.trim().to_string()),
            library_names: dir.join(format!("{block}.lib")).is_file(),
        }
    }
}

/// Lines of a text, `\r\n` or `\n`.
fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

/// The generated source's head (without `KNOW_HOW_PROTECT` and
/// `STANDARD`, which make it compile to no block, oracle awlp1), the build's declarations, one
/// empty network, its `END_` line. Only the interface matters to the sources naming the block.
fn declare(generated: &str, decl: &str) -> Result<String, String> {
    let t = lines(generated);
    let Some(begin) = t
        .iter()
        .position(|l| l.trim() == "BEGIN")
        .filter(|&b| b > 0)
    else {
        return Err("its generated source has no BEGIN: kept as it is".into());
    };
    let first = (0..begin)
        .find(|&i| t[i].trim_start().starts_with("VAR"))
        .unwrap_or(begin);
    let head = t[..first]
        .iter()
        .filter(|l| !matches!(l.trim(), "KNOW_HOW_PROTECT" | "STANDARD"));
    let end = t[begin + 1..]
        .iter()
        .find(|l| l.trim().starts_with("END_"))
        .into_iter();
    // BEGIN right before END_FUNCTION compiles to no block (oracle awlp1): one empty network
    let body = ["BEGIN", "NETWORK", "TITLE =", ""];
    let all: Vec<&str> = (head.copied())
        .chain(lines(decl))
        .chain(body)
        .chain(end.copied())
        .collect();
    Ok(all.join("\r\n") + "\r\n")
}

/// The declarations of a source whose body failed, with an empty body: enough for the
/// sources calling its block while they compile.
pub(crate) fn source_stub(source: &str) -> Result<String, String> {
    let t = lines(source);
    let Some(begin) = t.iter().position(|l| l.trim() == "BEGIN") else {
        return Err("its source has no BEGIN".into());
    };
    let first = (0..begin)
        .find(|&i| t[i].trim_start().starts_with("VAR"))
        .unwrap_or(begin);
    let decl = t[first..begin].join("\r\n");
    declare(source, &decl)
}

/// A block STEP 7 generates no source for (an uploaded
/// block without its interface text, testproj/mega: FC64, FB105, E_FAIL) from the build's
/// declarations with an empty body, enough for the sources calling it; an FC returns what
/// `BLOCK.ret` says, else VOID.
fn declared_only(block: &str, decl: &str, ret: Option<&str>) -> String {
    let n = block.trim_start_matches(|c: char| !c.is_ascii_digit());
    let fb = block.get(..2).is_some_and(|k| k.eq_ignore_ascii_case("FB"));
    let (head, end) = match fb {
        true => (format!("FUNCTION_BLOCK FB {n}"), "END_FUNCTION_BLOCK"),
        false => (
            format!("FUNCTION FC {n} : {}", ret.unwrap_or("VOID")),
            "END_FUNCTION",
        ),
    };
    let all: Vec<&str> = [head.as_str(), "TITLE =", "VERSION : 0.1", ""]
        .into_iter()
        .chain(lines(decl))
        .chain(["BEGIN", "NETWORK", "TITLE =", "", end])
        .collect();
    all.join("\r\n") + "\r\n"
}

/// What in a generated source makes STEP 7 compile it to no block: a header keyword, or a
/// bare `STRUCT` right after a finished multi-instance declaration in a VAR section (STEP 7
/// writes one there for an inline multi-instance declaration).
pub(crate) fn compiles_no_block(text: &str) -> Option<&'static str> {
    let mut var_sections = 0usize;
    let mut previous = "";
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t == "BEGIN" {
            break;
        }
        let first = t.split_whitespace().next().unwrap_or_default();
        if first.eq_ignore_ascii_case("END_VAR") {
            var_sections = var_sections.saturating_sub(1);
            previous = t;
            continue;
        }
        if [
            "VAR",
            "VAR_INPUT",
            "VAR_OUTPUT",
            "VAR_IN_OUT",
            "VAR_TEMP",
            "VAR_STAT",
        ]
        .iter()
        .any(|v| first.eq_ignore_ascii_case(v))
        {
            var_sections += 1;
            previous = t;
            continue;
        }
        match t {
            "KNOW_HOW_PROTECT" => return Some("KNOW_HOW_PROTECT"),
            "STANDARD" => return Some("STANDARD"),
            "STRUCT" if var_sections > 0 && after_multi_instance(previous) => {
                return Some("a STRUCT after a multi-instance declaration");
            }
            _ => {}
        }
        previous = t;
    }
    None
}

/// `STATn : "FB_NAME";` or `STATn : FB 23;`: a finished inline multi-instance declaration.
fn after_multi_instance(line: &str) -> bool {
    let Some(line) = line.trim().strip_suffix(';') else {
        return false;
    };
    let Some((name, value)) = line.split_once(':') else {
        return false;
    };
    let name = name.trim();
    let Some(digits) = name
        .strip_prefix("STAT")
        .or_else(|| name.strip_prefix("stat"))
    else {
        return false;
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let value = value.trim();
    if let Some(name) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        return !name.is_empty();
    }
    let words: Vec<&str> = value.split_whitespace().collect();
    words.len() == 2
        && words[0].eq_ignore_ascii_case("FB")
        && !words[1].is_empty()
        && words[1].bytes().all(|b| b.is_ascii_digit())
}

/// The header of a generated source says the block is know-how protected: its source then has
/// neither its code nor its static variables (renprobe: TSEND, LEN, F-blocks).
fn know_how_protected(text: &str) -> bool {
    compiles_no_block(text) == Some("KNOW_HOW_PROTECT")
}

/// Why the build's declarations take the place of STEP 7's text: the import's log words.
const INITIAL_VALUES: &str =
    "its record holds initial values, which STEP 7's source lacks; the build's declarations used";
const LIBRARY_NAMES: &str =
    "an IEC function the SCL calls by the library's names; the build's declarations used";
const DECLARED_NAMES: &str =
    "its names in the build's declarations differ from STEP 7's; the build's declarations used";

/// The declaration names of a block source or of a declarations text, in order, with their
/// sections and nested members. `None` when the declarations do not parse cleanly.
fn declaration_names(text: &str) -> Option<Vec<String>> {
    let wrapped;
    let source = if text.lines().any(|l| l.trim() == "BEGIN") {
        text
    } else {
        wrapped = format!("FUNCTION_BLOCK FB 1\r\n{text}\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n");
        &wrapped
    };
    let split = sclbench_awl::split_source(source.as_bytes());
    if !split.diagnostics.is_empty() {
        return None;
    }
    let unit = split.units.first()?;
    let parsed = sclbench_awl::parse_declarations(unit, source.as_bytes());
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    fn collect(declarations: &[AwlDecl], out: &mut Vec<String>) {
        for declaration in declarations {
            out.push(String::from_utf8_lossy(&declaration.name).to_ascii_uppercase());
            collect(&declaration.children, out);
        }
    }
    let mut out = Vec::new();
    for section in &parsed.tree.sections {
        out.push(format!(
            "SECTION:{}",
            String::from_utf8_lossy(&section.name).to_ascii_uppercase()
        ));
        collect(&section.declarations, &mut out);
    }
    Some(out)
}

/// Whether STEP 7's text and the build's declarations name the same interface differently.
fn declaration_names_differ(generated: &str, decl: &str) -> bool {
    let (Some(generated), Some(decl)) = (declaration_names(generated), declaration_names(decl))
    else {
        return false;
    };
    generated != decl
}

/// What `Write-Generated` makes of STEP 7's text of one block; `Ok(None)`: the text as it is.
#[cfg(test)]
fn from_text(text: &str, decl: &Decl) -> Result<Option<String>, String> {
    Ok(declared(text, decl)?.map(|(t, _)| t))
}

/// `from_text` with why the declarations went in (none for know-how protection, which says
/// nothing in the import's log).
fn declared(text: &str, decl: &Decl) -> Result<Option<(String, Option<&'static str>)>, String> {
    if know_how_protected(text) {
        let Some(d) = &decl.text else {
            return Err(
                "know-how protected and the build has no declarations for it: kept as it is".into(),
            );
        };
        return declare(text, d).map(|t| Some((t, None)));
    }
    let Some(d) = &decl.text else {
        return Ok(None);
    };
    // STEP 7's generated source of an uploaded block carries no initial values (megaimp9:
    // FB301's 108 bytes); an upload's IEC stub is declared positionally (IN0) where the lifted
    // SCL calls it by the library's names (megaimp13): the build's declarations take its place
    if d.contains(":=") {
        return declare(text, d).map(|t| Some((t, Some(INITIAL_VALUES))));
    }
    if decl.library_names {
        return declare(text, d).map(|t| Some((t, Some(LIBRARY_NAMES))));
    }
    if declaration_names_differ(text, d) {
        return declare(text, d).map(|t| Some((t, Some(DECLARED_NAMES))));
    }
    Ok(None)
}

/// The stub of a block from the build's declarations, or why there is none.
pub(crate) fn stub(block: &str, decl: &Decl, why: &str) -> Result<String, String> {
    match &decl.text {
        Some(d) => Ok(declared_only(block, d, decl.ret.as_deref())),
        None => Err(format!(
            "{why}, and the build has no declarations for it ({DECLARATIONS}/{block}.txt): not compiled"
        )),
    }
}

/// A text into `dir/BLOCK.awl` in STEP 7's code page.
pub(crate) fn put(dir: &Path, block: &str, text: &str) -> Result<PathBuf, String> {
    let path = dir.join(format!("{block}.awl"));
    let bytes = blocks::encode_cp1252(text)
        .map_err(|c| format!("the character {c:?} has no place in cp1252"))?;
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Why a block compiled from SCL gets its declarations without asking STEP 7: its
/// GenerateSource fails (`E_FAIL`) every time, seconds apiece (a write's log: 4 of 4).
pub const FROM_SCL: &str = "compiled from SCL, STEP 7 generates no source for it";

/// Why a generate block with the build's own declarations is not asked from STEP 7: it will be
/// put back from its original side at the end, so its generated body is never used.
pub const BUILD_DECLARATIONS: &str =
    "the build wrote its declarations, STEP 7's generated source is not used";

/// The block names the project at `path` holds for `program`, for whether a generated block
/// will really be put back from it.
pub fn held_by(
    s7: &mut dyn Step7,
    program: &ProgramRef,
    path: &Path,
    helper: &Path,
) -> BTreeSet<String> {
    s7.programs(Some(path), helper)
        .unwrap_or_default()
        .into_iter()
        .find(|p| p.program.name == program.name)
        .and_then(|p| p.blocks)
        .map(|held| held.into_iter().map(|b| b.name).collect())
        .unwrap_or_default()
}

/// Every `generate` block's source, generated in one call before any compile: a block compiled
/// again has a newer interface, and the source STEP 7 generates for a block holding it as a
/// multi-instance then calls it with members it does not have (`ops::import_build`, import of a
/// rebuilt upload). After the symbol table, as the build's symbols name the blocks in the text.
/// The blocks of `scl` (compiled from SCL) and those with the build's own declarations
/// (`decl/BLOCK.txt`, and `.ret` for an FC) that `put_back` says will be put back from their
/// original side are not asked for: their declarations with an empty body at once, what
/// `ops::import_build` writes after STEP 7's `E_FAIL` for the others.
pub fn prepare(
    s7: &mut dyn Step7,
    program: &ProgramRef,
    blocks: &[String],
    scl: &BTreeSet<String>,
    put_back: &BTreeSet<String>,
    plc_dir: &Path,
    dir: &Path,
) -> Vec<Prepared> {
    let failed = |why: String| {
        let each = |b: &String| Prepared {
            block: b.clone(),
            file: Err(why.clone()),
            stub: false,
            note: None,
        };
        blocks.iter().map(each).collect()
    };
    let _ = std::fs::remove_dir_all(dir);
    if let Err(e) = std::fs::create_dir_all(dir) {
        return failed(format!("{}: {e}", dir.display()));
    }
    let ready: BTreeSet<String> = (blocks.iter())
        .filter(|b| put_back.contains(*b) && Decl::of(plc_dir, b).complete(b))
        .cloned()
        .collect();
    let wanted: Vec<Wanted> = (blocks.iter())
        .filter(|b| !scl.contains(*b) && !ready.contains(*b))
        .map(|b| Wanted::block(program.clone(), b))
        .collect();
    let generated = match wanted.is_empty() {
        true => Ok(Default::default()),
        false => s7.generate(Some(&wanted), &dir.join("step7")),
    };
    let made = |block: &String| -> Result<PathBuf, String> {
        if scl.contains(block) {
            return Err(FROM_SCL.into());
        }
        if ready.contains(block) {
            return Err(BUILD_DECLARATIONS.into());
        }
        let g = generated
            .as_ref()
            .map_err(|e| format!("no source generated: {e}"))?;
        match (g.blocks.iter()).find(|b| b.block.eq_ignore_ascii_case(block)) {
            None => Err(NOT_IN_PROJECT.into()),
            Some(b) => (b.result.clone()).map_err(|e| format!("no source generated: {e}")),
        }
    };
    let one = |block: &String| {
        let decl = Decl::of(plc_dir, block);
        let (text, stub, note) = match made(block) {
            Err(why) if why == NOT_IN_PROJECT => (Err(why), false, None),
            Err(why) => {
                let note = format!("{why}; written from the build's declarations, the body empty");
                (self::stub(block, &decl, &why), true, Some(note))
            }
            Ok(path) => match std::fs::read(&path) {
                Err(e) => (Err(format!("{}: {e}", path.display())), false, None),
                Ok(bytes) => {
                    let text = blocks::decode(&bytes);
                    match declared(&text, &decl) {
                        Err(why) => (Err(why), false, None),
                        Ok(None) => (Ok(text), false, None),
                        Ok(Some((t, why))) => (Ok(t), false, why.map(str::to_string)),
                    }
                }
            },
        };
        Prepared {
            block: block.clone(),
            file: text.and_then(|t| put(dir, block, &t)),
            stub,
            note,
        }
    };
    blocks.iter().map(one).collect()
}

/// Why a `generate` block is not compiled: the project lacks it.
pub const NOT_IN_PROJECT: &str = "not in the project";

/// One prepared block compiled (the helper's block write: a temporary source, compiled,
/// removed); a source that writes no block (a real upload's FC calling SFB 13 with DBs the upload
/// holds as global DBs) once more as its declarations with an empty body. `true`: compiled, its
/// original goes back at the end.
pub fn compile(
    s7: &mut dyn Step7,
    program: &ProgramRef,
    p: &Prepared,
    plc_dir: &Path,
    out: &Path,
) -> (Done, bool) {
    let kept = |note: String| (Done::new(&p.block, "generate", "kept", note), false);
    let file = match &p.file {
        Ok(file) => file,
        Err(why) => return kept(format!("generated: {why}")),
    };
    let written = match p.stub {
        true => s7.write_stub(program, &p.block, file, out),
        false => s7.write(program, &p.block, file, out),
    };
    let why = match written {
        Ok(_) => {
            return (
                Done::new(&p.block, "generate", "kept", "generated: ok"),
                true,
            );
        }
        Err(e) => first_error(out, &p.block).unwrap_or(e),
    };
    let decl = Decl::of(plc_dir, &p.block);
    let stub = match p.stub {
        true => Err(format!("the generated source wrote no block ({why})")),
        false => stub(
            &p.block,
            &decl,
            &format!("the generated source wrote no block ({why})"),
        ),
    };
    let dir = file.parent().unwrap_or(Path::new("."));
    let stub = stub.and_then(|t| put(dir, &format!("{}.stub", p.block), &t));
    match stub.and_then(|f| s7.write_stub(program, &p.block, &f, out)) {
        Ok(_) => (
            Done::new(
                &p.block,
                "generate",
                "kept",
                format!(
                    "generated: its source wrote no block ({why}); compiled from the build's declarations, the body empty"
                ),
            ),
            true,
        ),
        Err(e) => kept(format!("generated: {e}")),
    }
}

/// The compiler's first error of a block write, as the helper's pane gave it.
fn first_error(out: &Path, block: &str) -> Option<String> {
    let errors = step7::read_compile_errors(out, &step7::source_name(block));
    errors.first().map(|e| e.format_short())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GENERATED: &str = "FUNCTION_BLOCK FB 7\r\nTITLE =\r\nKNOW_HOW_PROTECT\r\nVERSION : 0.1\r\n\r\nVAR_INPUT\r\n  IN0 : BOOL ;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n\r\nEND_FUNCTION_BLOCK\r\n";

    /// Know-how protection, initial values and an IEC stub take the build's declarations;
    /// a plain text stays STEP 7's; protection without declarations is refused with its reason.
    /// The text compiled in place of STEP 7's (`None`: STEP 7's own), or the reason for none.
    type Want<'a> = Result<Option<&'a str>, &'a str>;

    #[test]
    fn the_text_compiled_for_a_generated_block() {
        let decl = |text: Option<&str>, lib: bool| Decl {
            text: text.map(str::to_string),
            ret: None,
            library_names: lib,
        };
        let declared = "VAR_INPUT\r\n  run : BOOL ;\r\nEND_VAR";
        let want = "FUNCTION_BLOCK FB 7\r\nTITLE =\r\nVERSION : 0.1\r\n\r\nVAR_INPUT\r\n  run : BOOL ;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n\r\nEND_FUNCTION_BLOCK\r\n";
        let plain = GENERATED.replace("KNOW_HOW_PROTECT\r\n", "");
        let valued = "VAR\r\n  n : INT := 5;\r\nEND_VAR";
        let table: [(&str, Decl, Want); 5] = [
            (GENERATED, decl(Some(declared), false), Ok(Some(want))),
            (
                GENERATED,
                decl(None, false),
                Err("know-how protected and the build has no declarations for it: kept as it is"),
            ),
            (&plain, decl(Some(declared), false), Ok(Some(want))),
            (&plain, decl(Some(declared), true), Ok(Some(want))),
            (&plain, decl(None, false), Ok(None)),
        ];
        for (text, d, want) in table {
            let got = from_text(text, &d);
            let got = got.as_ref().map(|t| t.as_deref()).map_err(String::as_str);
            assert_eq!(got, want, "{text}");
        }
        let with_values = from_text(&plain, &decl(Some(valued), false))
            .unwrap()
            .unwrap();
        assert!(with_values.contains("n : INT := 5;"), "{with_values}");
    }

    #[test]
    fn declarations_name_a_generated_block_the_way_its_callers_do() {
        let decl = |text: &str| Decl {
            text: Some(text.to_string()),
            ret: None,
            library_names: false,
        };
        let named = "VAR_INPUT\r\n  run : BOOL ;\r\nEND_VAR";
        let plain = GENERATED.replace("KNOW_HOW_PROTECT\r\n", "");
        assert!(from_text(&plain, &decl(named)).unwrap().is_some());
        // The generated text already carries the names: unchanged.
        let agreed = "FUNCTION_BLOCK FB 7\r\nVAR_INPUT\r\n  run : BOOL ;\r\nEND_VAR\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n";
        assert_eq!(from_text(agreed, &decl(named)).unwrap(), None);
        // Positional declarations on both sides: unchanged.
        let positional = "VAR_INPUT\r\n  IN0 : BOOL ;\r\nEND_VAR";
        assert_eq!(from_text(&plain, &decl(positional)).unwrap(), None);
        // A nested member with our name is part of the interface too.
        let nested = "VAR\r\n  Data : STRUCT\r\n    first : INT ;\r\n  END_STRUCT ;\r\nEND_VAR";
        let nested_generated = "FUNCTION_BLOCK FB 7\r\nVAR\r\n  Data : STRUCT\r\n    STAT1 : INT ;\r\n  END_STRUCT ;\r\nEND_VAR\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n";
        assert!(
            from_text(nested_generated, &decl(nested))
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn a_stub_from_the_declarations() {
        let table = [
            ("FB12", None, "FUNCTION_BLOCK FB 12", "END_FUNCTION_BLOCK"),
            ("FC3", Some("INT"), "FUNCTION FC 3 : INT", "END_FUNCTION"),
            ("FC4", None, "FUNCTION FC 4 : VOID", "END_FUNCTION"),
        ];
        for (block, ret, head, end) in table {
            let text = declared_only(block, "VAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR", ret);
            let want = format!(
                "{head}\r\nTITLE =\r\nVERSION : 0.1\r\n\r\nVAR_INPUT\r\n  a : BOOL ;\r\nEND_VAR\r\nBEGIN\r\nNETWORK\r\nTITLE =\r\n\r\n{end}\r\n"
            );
            assert_eq!(text, want, "{block}");
        }
    }

    #[test]
    fn only_a_struct_after_a_multi_instance_declaration_skips_a_generated_source() {
        let skipped = Some("a STRUCT after a multi-instance declaration");
        let cases = [
            (
                "global DB",
                "DATA_BLOCK DB 1\r\nTITLE =\r\nVERSION : 0.1\r\n\r\nSTRUCT\r\n  A : INT ;\r\nEND_STRUCT ;\r\nBEGIN\r\nEND_DATA_BLOCK\r\n",
                None,
            ),
            (
                "UDT",
                "TYPE UDT 1\r\nVERSION : 0.1\r\n  STRUCT\r\n    A : INT ;\r\n  END_STRUCT ;\r\nEND_TYPE\r\n",
                None,
            ),
            (
                "array of structures",
                "FUNCTION_BLOCK FB 7\r\nVAR\r\n  Arr : ARRAY [0..1] OF\r\n  STRUCT\r\n    A : INT ;\r\n  END_STRUCT ;\r\nEND_VAR\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
                None,
            ),
            (
                "named STRUCT",
                "FUNCTION_BLOCK FB 7\r\nVAR\r\n  X : STRUCT\r\n    A : INT ;\r\n  END_STRUCT ;\r\nEND_VAR\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
                None,
            ),
            (
                "multi-instance outside VAR",
                "DATA_BLOCK DB 1\r\nVERSION : 0.1\r\nSTAT0 : \"OTHER\";\r\nSTRUCT\r\n  A : INT ;\r\nEND_STRUCT ;\r\nBEGIN\r\nEND_DATA_BLOCK\r\n",
                None,
            ),
            (
                "quoted multi-instance in VAR",
                "FUNCTION_BLOCK \"PLE\"\r\nVAR\r\n  STAT0 : \"OTHER\";\r\n  STRUCT \r\n VAR_INPUT\r\n   IN1 : BOOL ;\r\n END_VAR\r\nEND_VAR\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
                skipped,
            ),
            (
                "numbered multi-instance in VAR",
                "FUNCTION_BLOCK FB 7\r\nVAR\r\n  STAT12 : FB 23;\r\n  STRUCT\r\n    IN1 : BOOL ;\r\n  END_STRUCT ;\r\nEND_VAR\r\nBEGIN\r\nEND_FUNCTION_BLOCK\r\n",
                skipped,
            ),
        ];
        for (name, text, want) in cases {
            assert_eq!(compiles_no_block(text), want, "{name}");
        }
    }

    #[test]
    fn a_source_without_begin_is_kept() {
        assert_eq!(
            declare("FUNCTION FC 1 : VOID\r\nEND_FUNCTION\r\n", "VAR\r\nEND_VAR"),
            Err("its generated source has no BEGIN: kept as it is".to_string())
        );
    }
}
