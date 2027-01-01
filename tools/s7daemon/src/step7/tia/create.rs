//! Reads `tia-order.txt` and optional `tia-device.txt` from a `sclbench build --target tia`
//! folder, chooses the target project path, runs `TiaClient::create`, and formats the
//! summary and `tia-create.log`. Shared by `s7daemon-cli tia create` and the TIA menu button.

use crate::step7::tia::client::TiaClient;
use crate::step7::tia::ob_attributes;
use crate::step7::tia::protocol::{
    BlockRename, CreateFileInput, CreateResult, ObAttributeInput, Progress, RenameOutcome,
    TagInput, TechObjectInput, TechParamInput, TiaError,
};
use crate::step7::tia::select::pick_free_process;
use crate::step7::tia::tech_objects;
use crate::step7::tia::tech_params;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const ORDER_FILE: &str = "tia-order.txt";
pub const DEVICE_FILE: &str = "tia-device.txt";
pub const TAGS_FILE: &str = "tia-tags.txt";
pub const GRAPHIC_FILE: &str = "tia-graphic.txt";
pub const NAMES_FILE: &str = "tia-block-names.txt";
pub const LOG_FILE: &str = "tia-create.log";
/// How `tia-order.txt` names a row holding only the declarations of an FB.
const DECLARATIONS_ONLY: &str = " (interface)";

/// A written block that STEP 7 held as LAD or FBD and TIA can redraw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicLanguage {
    Lad,
    Fbd,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicBlock {
    pub name: String,
    pub language: GraphicLanguage,
}

/// Validated contents of a `--target tia` build folder before creating a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildPlan {
    pub dir: PathBuf,
    pub files: Vec<CreateFileInput>,
    pub tags: Vec<TagInput>,
    pub device: Option<String>,
    pub device_file: PathBuf,
    pub graphic: Vec<GraphicBlock>,
    pub renames: Vec<BlockRename>,
    pub tech_objects: Vec<TechObjectInput>,
    pub tech_params: Vec<TechParamInput>,
    pub ob_attributes: Vec<ObAttributeInput>,
}

/// Accepts either a build folder or the `tia-order.txt` file inside it.
pub fn inspect_build(path: &Path) -> Result<BuildPlan, String> {
    let dir = if path.is_file() {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !name.eq_ignore_ascii_case(ORDER_FILE) {
            return Err(format!("expected {ORDER_FILE}, got {name}"));
        }
        path.parent()
            .ok_or_else(|| format!("cannot find folder of {}", path.display()))?
            .to_path_buf()
    } else {
        path.to_path_buf()
    };
    let files = load_order(&dir)?;
    let tags = load_tags(&dir)?;
    let graphic = load_graphic(&dir)?;
    let renames = load_renames(&dir)?;
    let tech_objects = tech_objects::load_tech_objects(&dir)?;
    let tech_params = tech_params::load_tech_params(&dir, &tech_objects)?;
    let ob_attributes = ob_attributes::load_ob_attributes(&dir, &files)?;
    let device = load_device(&dir);
    let device_file = dir.join(DEVICE_FILE);
    Ok(BuildPlan {
        dir,
        files,
        tags,
        device,
        device_file,
        graphic,
        renames,
        tech_objects,
        tech_params,
        ob_attributes,
    })
}

fn is_program_folder_id(name: &str) -> bool {
    name.len() == 8 && name.bytes().all(|b| b.is_ascii_digit())
}

/// Default project folder for a build: `<build's parent>/<name>-tia`,
/// appending `-2`, `-3`, ... if already taken. When the build folder's name is
/// an 8-digit STEP 7 program folder id (`00000001`), `<name>` comes from its
/// parent folder if that parent has a name.
pub fn default_project_dir(build_dir: &Path) -> PathBuf {
    let parent = build_dir.parent().unwrap_or_else(|| Path::new("."));
    let last = build_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty());
    let stem = match last.as_deref() {
        Some(name) if is_program_folder_id(name) => parent
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| name.to_string()),
        Some(name) => name.to_string(),
        None => "build".to_string(),
    };
    let base = format!("{stem}-tia");
    let first = parent.join(&base);
    if !first.exists() {
        return first;
    }
    for n in 2..10_000 {
        let candidate = parent.join(format!("{base}-{n}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

/// Reads `build_dir/tia-device.txt` if present and non-empty.
pub fn load_device(build_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(build_dir.join(DEVICE_FILE)).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_string())
}

/// Reads and validates `build_dir/tia-order.txt`.
pub fn load_order(build_dir: &Path) -> Result<Vec<CreateFileInput>, String> {
    let root = build_dir
        .canonicalize()
        .map_err(|e| format!("cannot access build dir {}: {e}", build_dir.display()))?;
    let plain_root = std::path::absolute(build_dir)
        .map_err(|e| format!("cannot access build dir {}: {e}", build_dir.display()))?;
    let order_path = root.join(ORDER_FILE);
    let content = fs::read_to_string(&order_path)
        .map_err(|e| format!("cannot read {}: {e}", order_path.display()))?;
    let mut files = Vec::new();
    for (lineno, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let Some((name, rel)) = line.split_once('\t') else {
            return Err(format!(
                "{ORDER_FILE}:{}: expected NAME<TAB>FILE, got {line:?}",
                lineno + 1
            ));
        };
        let name = name.trim();
        let rel = rel.trim();
        if name.is_empty() || rel.is_empty() {
            return Err(format!(
                "{ORDER_FILE}:{}: empty name or file path",
                lineno + 1
            ));
        }
        let rel_path = Path::new(rel);
        if rel_path.is_absolute()
            || rel_path
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
        {
            return Err(format!(
                "{ORDER_FILE}:{}: path escapes build dir: {rel}",
                lineno + 1
            ));
        }
        // The path sent on is the plain one: `canonicalize` gives `\\?\C:\..` on Windows,
        // which TIA Portal is not known to take
        let full = plain_root.join(rel_path);
        let canon = full
            .canonicalize()
            .map_err(|_| format!("{ORDER_FILE}:{}: missing file: {rel}", lineno + 1))?;
        if !canon.starts_with(&root) || !canon.is_file() {
            return Err(format!(
                "{ORDER_FILE}:{}: path escapes build dir or is not a file: {rel}",
                lineno + 1
            ));
        }
        let needs = if rel.to_ascii_lowercase().ends_with(".db") {
            let bytes =
                fs::read(&canon).map_err(|e| format!("cannot read {}: {e}", canon.display()))?;
            let text = String::from_utf8_lossy(&bytes);
            extract_instance_fb(&text)
        } else {
            None
        };
        files.push(CreateFileInput {
            name: name.to_string(),
            path: full.to_string_lossy().into_owned(),
            needs,
        });
    }
    if files.is_empty() {
        return Err(format!("{ORDER_FILE} is empty"));
    }
    Ok(files)
}

/// Reads `build_dir/tia-tags.txt` if present: UTF-8, four tab-separated
/// columns name, TIA type, TIA address, comment.
pub fn load_tags(build_dir: &Path) -> Result<Vec<TagInput>, String> {
    let path = build_dir.join(TAGS_FILE);
    let content = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let mut tags = Vec::new();
    for (lineno, raw) in content.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.splitn(4, '\t');
        let name = parts.next().unwrap_or_default().trim();
        let data_type = parts.next().unwrap_or_default().trim();
        let address = parts.next().unwrap_or_default().trim();
        let comment = parts.next().unwrap_or_default().trim();
        if name.is_empty() || data_type.is_empty() || address.is_empty() {
            return Err(format!(
                "{TAGS_FILE}:{}: expected NAME<TAB>TYPE<TAB>ADDRESS<TAB>COMMENT",
                lineno + 1
            ));
        }
        tags.push(TagInput {
            name: name.to_owned(),
            data_type: data_type.to_owned(),
            address: address.to_owned(),
            comment: comment.to_owned(),
        });
    }
    Ok(tags)
}

/// Reads `build_dir/tia-block-names.txt` if present: one `BLOCK<TAB>NAME`
/// line per block that gets a symbol name in TIA Portal after the import.
/// A missing file means the blocks keep their number names.
pub fn load_renames(build_dir: &Path) -> Result<Vec<BlockRename>, String> {
    let path = build_dir.join(NAMES_FILE);
    let content = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let mut renames = Vec::new();
    for (lineno, raw) in content.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let Some((block, name)) = line.split_once('\t') else {
            return Err(format!(
                "{NAMES_FILE}:{}: expected BLOCK<TAB>NAME, got {line:?}",
                lineno + 1
            ));
        };
        let block = block.trim();
        let name = name.trim();
        if block.is_empty() || name.is_empty() {
            return Err(format!("{NAMES_FILE}:{}: empty block or name", lineno + 1));
        }
        renames.push(BlockRename {
            block: block.to_owned(),
            name: name.to_owned(),
        });
    }
    Ok(renames)
}

/// Reads `build_dir/tia-graphic.txt` if present: one `BLOCK<TAB>LAD|FBD`
/// line per written OB, FC or FB the original held as LAD or FBD. A missing
/// file means no block needs switching.
pub fn load_graphic(build_dir: &Path) -> Result<Vec<GraphicBlock>, String> {
    let path = build_dir.join(GRAPHIC_FILE);
    let content = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let mut blocks = Vec::new();
    for (lineno, raw) in content.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let Some((name, language)) = line.split_once('\t') else {
            return Err(format!(
                "{GRAPHIC_FILE}:{}: expected NAME<TAB>LAD|FBD, got {line:?}",
                lineno + 1
            ));
        };
        let name = name.trim();
        let language = match language.trim().to_ascii_uppercase().as_str() {
            "LAD" => GraphicLanguage::Lad,
            "FBD" => GraphicLanguage::Fbd,
            other => {
                return Err(format!(
                    "{GRAPHIC_FILE}:{}: expected LAD or FBD, got {other:?}",
                    lineno + 1
                ));
            }
        };
        if name.is_empty() {
            return Err(format!("{GRAPHIC_FILE}:{}: empty block name", lineno + 1));
        }
        blocks.push(GraphicBlock {
            name: name.to_owned(),
            language,
        });
    }
    Ok(blocks)
}

/// A short text for the end of `tia create`: which blocks
/// were LAD/FBD in STEP 7, the menu path to switch them, and the comment loss.
/// `None` when there is nothing to switch. TIA switches STL blocks on S7-300/400 only: on
/// S7-1200/1500 (V18) the menu is there with every language greyed out.
pub fn graphic_text(
    blocks: &[GraphicBlock],
    device: &str,
    renames: &[RenameOutcome],
) -> Option<String> {
    if blocks.is_empty() {
        return None;
    }
    let shown = |block: &GraphicBlock| -> String {
        renames
            .iter()
            .find(|r| r.ok && r.block.eq_ignore_ascii_case(&block.name))
            .map(|r| r.name.clone())
            .unwrap_or_else(|| block.name.clone())
    };
    let names = |language: GraphicLanguage| -> Vec<String> {
        blocks
            .iter()
            .filter(|block| block.language == language)
            .map(shown)
            .collect()
    };
    let lad = names(GraphicLanguage::Lad);
    let fbd = names(GraphicLanguage::Fbd);
    let mut by_language = Vec::new();
    if !lad.is_empty() {
        by_language.push(format!("{} LAD ({})", lad.len(), lad.join(", ")));
    }
    if !fbd.is_empty() {
        by_language.push(format!("{} FBD ({})", fbd.len(), fbd.join(", ")));
    }
    if !switches_language(device) {
        return Some(format!(
            "{} LAD/FBD blocks: {}. TIA Portal does not switch STL blocks to LAD or FBD on this CPU. To get them drawn, make the project with an S7-300/400 CPU, switch them there (right click, Switch programming language), compile, then right click the PLC, Migrate to S7-1500.",
            blocks.len(),
            by_language.join(", ")
        ));
    }
    Some(format!(
        "{} LAD/FBD blocks: {}. In TIA Portal's project tree select the blocks, right click, Switch programming language > LAD or FBD; row comments are not kept.",
        blocks.len(),
        by_language.join(", ")
    ))
}

/// S7-300 and S7-400 order numbers: `6ES7 3..` and `6ES7 4..`.
fn switches_language(device: &str) -> bool {
    let number: String = device.chars().filter(|c| !c.is_whitespace()).collect();
    number.starts_with("6ES73") || number.starts_with("6ES74")
}

/// Adds the menu path to a tray result line when the build has such blocks. The
/// blocks are not listed: a notification cuts a long line.
pub fn result_with_graphic(line: String, blocks: &[GraphicBlock], device: &str) -> String {
    if blocks.is_empty() {
        return line;
    }
    if !switches_language(device) {
        return format!(
            "{line} · {} LAD/FBD blocks ({GRAPHIC_FILE}) stay STL on this CPU",
            blocks.len()
        );
    }
    format!(
        "{line} · {} LAD/FBD blocks ({GRAPHIC_FILE}): select them in TIA, Switch programming language",
        blocks.len()
    )
}

/// Returns the normalized owner FB name (e.g. `"FB205"`) if `text` is an
/// instance DB source (`DATA_BLOCK ...` followed by `FB 205` / `FB205`).
pub fn extract_instance_fb(text: &str) -> Option<String> {
    let mut saw_header = false;
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if !saw_header {
            if upper.starts_with("DATA_BLOCK") {
                saw_header = true;
            }
            continue;
        }
        if upper.starts_with("TITLE")
            || upper.starts_with("VERSION")
            || upper.starts_with("AUTHOR")
            || upper.starts_with("FAMILY")
            || upper.starts_with("NAME")
            || upper.starts_with("KNOW_HOW_PROTECT")
            || upper.starts_with("UNLINKED")
            || upper.starts_with("READ_ONLY")
            || upper.starts_with("NON_RETAIN")
            || upper.starts_with('{')
        {
            continue;
        }
        if upper.starts_with("STRUCT") || upper.starts_with("VAR") || upper.starts_with("BEGIN") {
            return None;
        }
        if let Some(rest) = upper.strip_prefix("FB") {
            let digits = rest.trim();
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                return Some(format!("FB{digits}"));
            }
        }
        return None;
    }
    None
}

/// Whether `res.error` indicates the user closed the project in TIA during import.
pub fn is_project_closed_error(err: &str) -> bool {
    err.contains("the project was closed in TIA Portal during the import")
}

fn needs_create_log(res: &CreateResult) -> bool {
    res.error.is_some()
        || res.blocks.iter().any(|b| !b.ok)
        || res.errors > 0
        || res.tags_failed > 0
        || !res.tag_comment_failures.is_empty()
        || res.renames.iter().any(|r| !r.ok)
        || !res.tech_objects.is_empty()
        || !res.tech_params.is_empty()
        || !res.ob_attributes.is_empty()
        || !res.languages.is_empty()
}

/// "N blocks renamed, M kept their number", when the build asked for names.
pub fn rename_counts_line(res: &CreateResult) -> Option<String> {
    if res.renames.is_empty() {
        return None;
    }
    let renamed = res.renames.iter().filter(|r| r.ok).count();
    let kept = res.renames.len() - renamed;
    Some(format!(
        "{renamed} blocks renamed, {kept} kept their number"
    ))
}

/// One line per refused name; the block keeps its number name.
pub fn rename_refusal_lines(res: &CreateResult) -> Vec<String> {
    res.renames
        .iter()
        .filter(|r| !r.ok)
        .map(|r| {
            format!(
                "NAME REFUSED {} -> {}: {} (block keeps its number name)",
                r.block,
                r.name,
                r.error.as_deref().unwrap_or("refused")
            )
        })
        .collect()
}

/// Shared summary line for the TIA create result.
pub fn summary_line(res: &CreateResult, log_path: Option<&Path>) -> String {
    let details = log_path
        .map(|p| format!(": details in {}", p.display()))
        .unwrap_or_default();
    if let Some(err) = res.error.as_deref().filter(|e| is_project_closed_error(e)) {
        return format!("{err}{details}");
    }
    // an FB's declarations imported ahead of it (`sclbench card build`) are no block of their own
    let blocks = || (res.blocks.iter()).filter(|b| !b.ok || !b.name.ends_with(DECLARATIONS_ONLY));
    let ok = blocks().filter(|b| b.ok).count();
    let total = blocks().count();
    let failed = total - ok;
    let tags = if res.tags > 0 || res.tags_failed > 0 {
        format!(", {} tags, {} failed", res.tags, res.tags_failed)
    } else {
        String::new()
    };
    let renames = rename_counts_line(res)
        .map(|line| format!(", {line}"))
        .unwrap_or_default();
    let tech = tech_objects::summary_part(&res.tech_objects);
    if res.error.is_none() && failed == 0 && res.errors == 0 {
        return format!(
            "{total} blocks, 0 errors, {} warnings{tags}{tech}{renames}",
            res.warnings
        );
    }
    let details = match log_path {
        Some(p) => format!(": details in {}", p.display()),
        None => String::new(),
    };
    if failed > 0 {
        format!("{ok} of {total} blocks, {failed} failed{tags}{tech}{renames}{details}")
    } else if res.errors > 0 {
        format!(
            "{ok} blocks, {} errors, {} warnings{tags}{tech}{renames}{details}",
            res.errors, res.warnings
        )
    } else {
        format!(
            "{ok} of {total} blocks: {}{tags}{tech}{renames}{details}",
            res.error.as_deref().unwrap_or("failed")
        )
    }
}

/// Writes per-block errors and compile error messages to `tia-create.log`
/// beside the new project folder.
pub fn write_create_log(into: &Path, res: &CreateResult) -> Result<PathBuf, String> {
    let parent = into.parent().unwrap_or(into);
    let _ = fs::create_dir_all(parent);
    let log_path = parent.join(LOG_FILE);
    let mut text = String::new();
    if !res.project_path.is_empty() {
        let _ = writeln!(text, "project: {}", res.project_path);
    }
    if let Some(err) = &res.error {
        let _ = writeln!(text, "error: {err}");
        if is_project_closed_error(err) {
            let not_done: Vec<&str> = res
                .blocks
                .iter()
                .filter(|b| !b.ok)
                .map(|b| b.name.as_str())
                .collect();
            if !not_done.is_empty() {
                let _ = writeln!(
                    text,
                    "not done ({}): {}",
                    not_done.len(),
                    not_done.join(", ")
                );
            }
            fs::write(&log_path, text)
                .map_err(|e| format!("cannot write {}: {e}", log_path.display()))?;
            return Ok(log_path);
        }
    }
    let _ = writeln!(
        text,
        "compile: {} (errors {}, warnings {})",
        res.compile_state, res.errors, res.warnings
    );
    for b in &res.blocks {
        if !b.ok {
            let _ = writeln!(
                text,
                "FAILED {}: {}",
                b.name,
                b.error.as_deref().unwrap_or("import failed")
            );
        }
    }
    for f in &res.tag_failures {
        let _ = writeln!(text, "TAG FAILED {}: {}", f.name, f.error);
    }
    for f in &res.tag_comment_failures {
        let _ = writeln!(text, "TAG COMMENT FAILED {}: {}", f.name, f.error);
    }
    for line in &res.languages {
        let _ = writeln!(text, "{line}");
    }
    tech_objects::write_log_lines(&mut text, &res.tech_objects);
    tech_params::write_log_lines(&mut text, &res.tech_params);
    ob_attributes::write_log_lines(&mut text, &res.ob_attributes);
    if let Some(line) = rename_counts_line(res) {
        let _ = writeln!(text, "names: {line}");
    }
    for r in &res.renames {
        if !r.ok {
            let _ = writeln!(
                text,
                "NAME REFUSED {} -> {}: {}",
                r.block,
                r.name,
                r.error.as_deref().unwrap_or("refused")
            );
        }
    }
    for m in &res.messages {
        if m.path.is_empty() {
            let _ = writeln!(text, "COMPILE : {}", m.description);
        } else {
            let _ = writeln!(text, "COMPILE {}: {}", m.path, m.description);
        }
    }
    fs::write(&log_path, text).map_err(|e| format!("cannot write {}: {e}", log_path.display()))?;
    Ok(log_path)
}

/// Shared execution path for creating a TIA project from a validated build plan.
pub fn run_create(
    pid: Option<u32>,
    plan: &BuildPlan,
    into: &Path,
    device: &str,
    name: &str,
    on_announce: &mut dyn FnMut(u32),
    on_progress: &mut dyn FnMut(&Progress),
) -> Result<(CreateResult, Option<PathBuf>), TiaError> {
    let into_abs = std::path::absolute(into)
        .map_err(|e| TiaError::Other(format!("--into {}: {e}", into.display())))?;
    let into_str = into_abs.to_string_lossy();
    // List processes in a short-lived helper so its newest-version Openness load never blocks attaching to an older TIA.
    let procs = {
        let mut lister = TiaClient::spawn_beside_exe()?;
        let p = lister.processes()?;
        lister.quit();
        p
    };
    let proc_info = pick_free_process(&procs, pid)?;
    let chosen = proc_info.pid;
    on_announce(chosen);
    let mut client = TiaClient::spawn_beside_exe()?;
    client.attach(chosen)?;
    let res = client.create_with_tech_params(
        &into_str,
        name,
        device,
        &plan.files,
        &plan.tags,
        &plan.renames,
        &plan.tech_objects,
        &plan.ob_attributes,
        &plan.tech_params,
        on_progress,
    )?;
    client.quit();

    let log_path = if needs_create_log(&res) {
        write_create_log(&into_abs, &res).ok()
    } else {
        None
    };
    Ok((res, log_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step7::tia::protocol::CreateBlockOutcome;

    #[test]
    fn extract_instance_fb_recognizes_instance_and_skips_global_db() {
        let inst = "DATA_BLOCK DB 221\r\nTITLE =\r\nVERSION : 0.0\r\n\r\n FB 205\r\nBEGIN\r\n";
        assert_eq!(extract_instance_fb(inst).as_deref(), Some("FB205"));

        let compact = "DATA_BLOCK DB12\nFB12\nBEGIN\n";
        assert_eq!(extract_instance_fb(compact).as_deref(), Some("FB12"));

        let global = "DATA_BLOCK DB 110\nTITLE =\nVERSION : 0.0\n  STRUCT\n    x : INT;\n  END_STRUCT;\nBEGIN\n";
        assert_eq!(extract_instance_fb(global), None);
    }

    #[test]
    fn load_order_reads_needs_and_rejects_missing_or_escaping_paths() {
        let tmp = std::env::temp_dir().join(format!("s7daemon-tia-create-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        fs::write(
            tmp.join("FB205.awl"),
            "FUNCTION_BLOCK FB205\nEND_FUNCTION_BLOCK\n",
        )
        .unwrap();
        fs::write(
            tmp.join("DB221.db"),
            "DATA_BLOCK DB 221\nTITLE =\nVERSION : 0.0\n\n FB 205\nBEGIN\nEND_DATA_BLOCK\n",
        )
        .unwrap();
        fs::write(
            tmp.join("DB110.db"),
            "DATA_BLOCK DB 110\nSTRUCT\n  x : INT;\nEND_STRUCT;\nBEGIN\nEND_DATA_BLOCK\n",
        )
        .unwrap();
        fs::write(
            tmp.join(ORDER_FILE),
            "FB205\tFB205.awl\nDB221\tDB221.db\nDB110\tDB110.db\n",
        )
        .unwrap();

        let loaded = load_order(&tmp).unwrap();
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded[0].name, "FB205");
        assert_eq!(loaded[0].needs, None);
        assert_eq!(loaded[1].name, "DB221");
        assert_eq!(Path::new(&loaded[1].path), tmp.join("DB221.db"));
        assert_eq!(loaded[1].needs.as_deref(), Some("FB205"));
        assert_eq!(loaded[2].name, "DB110");
        assert_eq!(loaded[2].needs, None);

        // inspect_build accepts either dir or tia-order.txt
        let plan = inspect_build(&tmp.join(ORDER_FILE)).unwrap();
        assert_eq!(plan.files.len(), 3);
        assert_eq!(plan.device, None);

        // Missing file rejected
        fs::write(tmp.join(ORDER_FILE), "FC1\tFC1.scl\n").unwrap();
        let err = load_order(&tmp).unwrap_err();
        assert!(err.contains("missing file"), "{err}");

        // Escaping path rejected
        fs::write(tmp.join(ORDER_FILE), "FC1\t../escape.scl\n").unwrap();
        let err = load_order(&tmp).unwrap_err();
        assert!(err.contains("escapes build dir"), "{err}");

        // Device file loading
        assert_eq!(load_device(&tmp), None);
        fs::write(tmp.join(DEVICE_FILE), "6ES7 315-2EH14-0AB0/V3.2\r\n").unwrap();
        assert_eq!(
            load_device(&tmp).as_deref(),
            Some("6ES7 315-2EH14-0AB0/V3.2")
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn default_project_dir_picks_free_suffix_when_taken() {
        let tmp =
            std::env::temp_dir().join(format!("s7daemon-tia-default-dir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let build = tmp.join("mybuild");
        fs::create_dir_all(&build).unwrap();

        let p1 = default_project_dir(&build);
        assert_eq!(p1, tmp.join("mybuild-tia"));
        fs::create_dir_all(&p1).unwrap();

        let p2 = default_project_dir(&build);
        assert_eq!(p2, tmp.join("mybuild-tia-2"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn default_project_dir_uses_parent_name_for_8_digit_folder() {
        let tmp = std::env::temp_dir().join(format!("s7daemon-tia-8digit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let line = tmp.join("line1");
        let build = line.join("00000001");
        fs::create_dir_all(&build).unwrap();

        let p1 = default_project_dir(&build);
        assert_eq!(p1, line.join("line1-tia"));
        fs::create_dir_all(&p1).unwrap();

        let p2 = default_project_dir(&build);
        assert_eq!(p2, line.join("line1-tia-2"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn default_project_dir_keeps_8_digit_name_when_parent_has_no_name() {
        let p = default_project_dir(Path::new("/00000001"));
        assert_eq!(p, Path::new("/00000001-tia"));
    }

    #[test]
    fn tags_file_loads_and_failures_are_logged_and_counted() {
        let tmp = std::env::temp_dir().join(format!("s7daemon-tia-tags-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join(TAGS_FILE),
            "Start\tBool\t%I0.0\tstart button\nCount\tInt\t%MW10\t\n",
        )
        .unwrap();
        let tags = load_tags(&tmp).unwrap();
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].name, "Start");
        assert_eq!(tags[0].data_type, "Bool");
        assert_eq!(tags[0].address, "%I0.0");
        assert_eq!(tags[0].comment, "start button");
        assert_eq!(tags[1].comment, "");
        assert!(load_tags(&tmp.join("missing")).unwrap().is_empty());
        fs::write(tmp.join("FC1.scl"), "FUNCTION FC1 : VOID\nEND_FUNCTION\n").unwrap();
        fs::write(tmp.join(ORDER_FILE), "FC1\tFC1.scl\n").unwrap();
        let plan = inspect_build(&tmp).unwrap();
        assert_eq!(plan.tags, tags);

        let res = CreateResult {
            blocks: vec![CreateBlockOutcome {
                name: "FC1".into(),
                ok: true,
                error: None,
            }],
            tags: 2,
            tags_failed: 1,
            tag_failures: vec![crate::step7::tia::protocol::TagFailure {
                name: "Count".into(),
                error: "bad address".into(),
            }],
            tag_comment_failures: vec![crate::step7::tia::protocol::TagFailure {
                name: "Start".into(),
                error: "Comment.Items not found".into(),
            }],
            ..Default::default()
        };
        assert_eq!(
            summary_line(&res, None),
            "1 blocks, 0 errors, 0 warnings, 2 tags, 1 failed"
        );
        let into = tmp.join("new");
        let log = write_create_log(&into, &res).unwrap();
        let text = fs::read_to_string(log).unwrap();
        assert!(text.contains("TAG FAILED Count: bad address"), "{text}");
        assert!(
            text.contains("TAG COMMENT FAILED Start: Comment.Items not found"),
            "{text}"
        );
        assert!(needs_create_log(&res));
        let only_comment = CreateResult {
            blocks: vec![CreateBlockOutcome {
                name: "FC1".into(),
                ok: true,
                error: None,
            }],
            tags: 1,
            tag_comment_failures: vec![crate::step7::tia::protocol::TagFailure {
                name: "Start".into(),
                error: "Comment.Items not found".into(),
            }],
            ..Default::default()
        };
        assert!(needs_create_log(&only_comment));
        assert_eq!(
            summary_line(&only_comment, None),
            "1 blocks, 0 errors, 0 warnings, 1 tags, 0 failed"
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn summary_line_formats_success_and_failure() {
        let ok_res = CreateResult {
            project_path: "P.ap18".into(),
            compile_state: "Success".into(),
            errors: 0,
            warnings: 81,
            messages: Vec::new(),
            blocks: (0..136)
                .map(|i| CreateBlockOutcome {
                    name: format!("FC{i}"),
                    ok: true,
                    error: None,
                })
                .collect(),
            error: None,
            ..Default::default()
        };
        assert_eq!(
            summary_line(&ok_res, None),
            "136 blocks, 0 errors, 81 warnings"
        );

        let mut fail_res = ok_res;
        for b in fail_res.blocks.iter_mut().take(5) {
            b.ok = false;
            b.error = Some("err".into());
        }
        assert_eq!(
            summary_line(&fail_res, Some(Path::new("/w/tia-create.log"))),
            "131 of 136 blocks, 5 failed: details in /w/tia-create.log"
        );
    }

    #[test]
    fn project_closed_log_and_summary_are_concise() {
        let tmp =
            std::env::temp_dir().join(format!("s7daemon-tia-closed-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let into = tmp.join("line1-tia");
        let res = CreateResult {
            project_path: "P.ap18".into(),
            compile_state: String::new(),
            errors: 0,
            warnings: 0,
            messages: Vec::new(),
            blocks: (1..=15)
                .map(|i| CreateBlockOutcome {
                    name: format!("FB{i}"),
                    ok: i <= 11,
                    error: (i > 11).then(|| "not imported: project was closed".into()),
                })
                .collect(),
            error: Some(
                "the project was closed in TIA Portal during the import (11 of 15 blocks done)"
                    .into(),
            ),
            ..Default::default()
        };
        let log_path = write_create_log(&into, &res).unwrap();
        let text = fs::read_to_string(&log_path).unwrap();
        assert!(text.contains(
            "error: the project was closed in TIA Portal during the import (11 of 15 blocks done)"
        ));
        assert!(text.contains("not done (4): FB12, FB13, FB14, FB15"));
        assert!(!text.contains("FAILED "));
        assert_eq!(
            summary_line(&res, Some(&log_path)),
            format!(
                "the project was closed in TIA Portal during the import (11 of 15 blocks done): details in {}",
                log_path.display()
            )
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn graphic_file_is_optional_and_rejects_bad_lines() {
        let tmp = std::env::temp_dir().join(format!("s7daemon-tia-graphic-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        assert!(load_graphic(&tmp).unwrap().is_empty());

        fs::write(tmp.join(GRAPHIC_FILE), "FC1\tLAD\nFB2\tFBD\nFC3\tSTL\n").unwrap();
        let err = load_graphic(&tmp).unwrap_err();
        assert!(err.contains("expected LAD or FBD"), "{err}");

        fs::write(tmp.join(GRAPHIC_FILE), "FC1\tLAD\r\nFB2\tFBD\r\n").unwrap();
        let blocks = load_graphic(&tmp).unwrap();
        assert_eq!(
            blocks,
            vec![
                GraphicBlock {
                    name: "FC1".into(),
                    language: GraphicLanguage::Lad,
                },
                GraphicBlock {
                    name: "FB2".into(),
                    language: GraphicLanguage::Fbd,
                },
            ]
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn graphic_text_names_blocks_by_language_and_menu_path() {
        const S7_300: &str = "6ES7 315-2EH14-0AB0/V3.2";
        const S7_1500: &str = "6ES7 511-1AK02-0AB0/V2.9";
        let blocks = vec![
            GraphicBlock {
                name: "FC1".into(),
                language: GraphicLanguage::Lad,
            },
            GraphicBlock {
                name: "FC3".into(),
                language: GraphicLanguage::Lad,
            },
            GraphicBlock {
                name: "FB2".into(),
                language: GraphicLanguage::Fbd,
            },
        ];
        let text = graphic_text(&blocks, S7_300, &[]).unwrap();
        assert!(text.contains("3 LAD/FBD blocks"), "{text}");
        assert!(text.contains("2 LAD (FC1, FC3)"), "{text}");
        assert!(text.contains("1 FBD (FB2)"), "{text}");
        assert!(text.contains("project tree"), "{text}");
        assert!(
            text.contains("Switch programming language > LAD or FBD"),
            "{text}"
        );
        assert!(text.contains("row comments are not kept"), "{text}");
        let text = graphic_text(&blocks, S7_1500, &[]).unwrap();
        assert!(text.contains("2 LAD (FC1, FC3)"), "{text}");
        assert!(text.contains("does not switch STL blocks"), "{text}");
        assert!(
            text.contains("compile, then right click the PLC, Migrate to S7-1500"),
            "{text}"
        );
        assert_eq!(
            result_with_graphic("2 blocks, 0 errors".into(), &blocks, S7_1500),
            "2 blocks, 0 errors · 3 LAD/FBD blocks (tia-graphic.txt) stay STL on this CPU"
        );
        assert_eq!(graphic_text(&[], S7_300, &[]), None);
        assert_eq!(
            result_with_graphic("2 blocks, 0 errors".into(), &blocks, S7_300),
            "2 blocks, 0 errors · 3 LAD/FBD blocks (tia-graphic.txt): select them in TIA, Switch programming language"
        );
        assert_eq!(
            result_with_graphic("2 blocks, 0 errors".into(), &[], S7_300),
            "2 blocks, 0 errors"
        );
    }

    #[test]
    fn load_order_accepts_xml_rows_and_refuses_missing_xml() {
        let tmp = std::env::temp_dir().join(format!("s7daemon-tia-xml-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        fs::write(tmp.join("FC1.scl"), "FUNCTION FC1 : VOID\nEND_FUNCTION\n").unwrap();
        fs::write(tmp.join("OB1.xml"), "<Document/>").unwrap();
        fs::write(tmp.join("FB2.XML"), "<Document/>").unwrap();
        fs::write(
            tmp.join(ORDER_FILE),
            "FC1\tFC1.scl\nOB1\tOB1.xml\nFB2\tFB2.XML\n",
        )
        .unwrap();

        let loaded = load_order(&tmp).unwrap();
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded[0].name, "FC1");
        assert_eq!(loaded[1].name, "OB1");
        assert_eq!(loaded[1].needs, None);
        assert_eq!(Path::new(&loaded[1].path), tmp.join("OB1.xml"));
        assert_eq!(loaded[2].name, "FB2");
        assert_eq!(loaded[2].needs, None);

        fs::write(tmp.join(ORDER_FILE), "OB1\tmissing.xml\n").unwrap();
        let err = load_order(&tmp).unwrap_err();
        assert!(err.contains("missing file"), "{err}");

        let res = CreateResult {
            blocks: vec![
                CreateBlockOutcome {
                    name: "FC1".into(),
                    ok: true,
                    error: None,
                },
                CreateBlockOutcome {
                    name: "OB1".into(),
                    ok: false,
                    error: Some("invalid SimaticML".into()),
                },
                CreateBlockOutcome {
                    name: "FB2".into(),
                    ok: true,
                    error: None,
                },
            ],
            ..Default::default()
        };
        let into = tmp.join("proj");
        let log = write_create_log(&into, &res).unwrap();
        let text = fs::read_to_string(&log).unwrap();
        assert!(text.contains("FAILED OB1: invalid SimaticML"), "{text}");
        assert_eq!(
            summary_line(&res, Some(&log)),
            format!("2 of 3 blocks, 1 failed: details in {}", log.display())
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
