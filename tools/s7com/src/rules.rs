//! The helper's decisions that need no Windows: names, types, paths, the texts it reads. The
//! COM and window calls are in the binary (`helper/`); what they decide on is here, tested on
//! any platform.

use crate::protocol::Program;

/// `ConcreteType` of a program's Blocks folder.
pub const BLOCKS_TYPE: i64 = 1_138_689;
/// `ConcreteType` of a program's Sources folder (the oracle's template names it "Sources Files").
pub const SOURCES_TYPE: i64 = 1_122_308;
const SOURCE_AWL: i64 = 1_122_309;
const SOURCE_SCL: i64 = 1_122_310;
const SOURCE_AWL_ENC: i64 = 1_139_210;
const SOURCE_SCL_ENC: i64 = 1_139_211;
/// GRAPH7, Make, GG, ZG and NET sources: no text s7daemon keeps.
const OTHER_SOURCES: std::ops::RangeInclusive<i64> = 1_122_311..=1_122_315;

/// The folder names when the type does not find one (English, German), as `ops::import_build`.
pub const BLOCKS_NAMES: [&str; 2] = ["Blocks", "Bausteine"];
pub const SOURCES_NAMES: [&str; 4] = ["Sources", "Sources Files", "Source Files", "Quellen"];

/// The prefix of the temporary source a block is written through; a source of that name is
/// s7daemon's and never exported.
pub const TEMP_PREFIX: &str = "s7sync_";

/// The marker of an online-upload scratch copy (`s7daemon-cli online-upload`): only a folder
/// holding it may receive `Upload(1)`, and never the project itself.
pub const SCRATCH_MARKER: &str = "sclbench-scratch.txt";

/// What an empty CPU listing means: a CPU always lists its system blocks, so no block read
/// from the CPU is no connection (the CPU or PLCSIM not running, or the PG/PC interface not
/// set).
pub const NO_CPU_BLOCKS: &str = "the CPU listed no blocks: check that the CPU or PLCSIM is \
                                 running and the PG/PC interface is set";

/// Whether a listing has no block on the CPU side: true for a full listing (`only` empty) whose
/// rows carry no CPU block, never for a wanted subset of blocks.
pub fn no_cpu_blocks(rows: &[crate::protocol::OnlineRow], only: &[String]) -> bool {
    only.is_empty() && !rows.iter().any(|row| row.cpu.is_some())
}

/// The temporary source a block is written through (and removed again).
pub fn temp_source(block: &str) -> String {
    format!("{TEMP_PREFIX}{block}")
}

/// Whether a source name is one of s7daemon's temporary sources (`s7sync_…`), never a user's.
pub fn is_temp_source(name: &str) -> bool {
    name.get(..TEMP_PREFIX.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(TEMP_PREFIX))
}

/// An S7 block name: OB, FB, FC, DB or UDT and its number.
pub fn is_block(name: &str) -> bool {
    ["UDT", "OB", "FB", "FC", "DB"]
        .iter()
        .any(|k| numbered(name, k))
}

/// A block `copy_blocks` takes: an S7 block or a system block (SFB, SFC) from the Standard
/// Library or an original; the reader lists no system block.
pub fn is_copied_block(name: &str) -> bool {
    is_block(name) || numbered(name, "SFB") || numbered(name, "SFC")
}

fn numbered(name: &str, kind: &str) -> bool {
    name.strip_prefix(kind)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// What a source of the Sources folder is: its file's extension (`None`: no text kept) and
/// whether STEP 7 holds it encrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceType {
    pub ext: Option<&'static str>,
    pub encrypted: bool,
}

/// A source's type from its `ConcreteType`, else its `IsEncrypted` and `FilePath`.
pub fn source_type(concrete: i64, encrypted: bool, file_path: &str) -> SourceType {
    let known = |ext, encrypted| SourceType {
        ext: Some(ext),
        encrypted,
    };
    match concrete {
        SOURCE_SCL => return known("scl", false),
        SOURCE_AWL => return known("awl", false),
        SOURCE_SCL_ENC => return known("scl", true),
        SOURCE_AWL_ENC => return known("awl", true),
        _ => {}
    }
    let lower = file_path.to_ascii_lowercase();
    let ext = if lower.ends_with(".scl") {
        Some("scl")
    } else if lower.ends_with(".awl") {
        Some("awl")
    } else if OTHER_SOURCES.contains(&concrete) {
        None
    } else {
        encrypted.then_some("awl")
    };
    SourceType { ext, encrypted }
}

/// A source of a type kept as no text (GRAPH7 and the like): not exported.
pub fn is_other_source(concrete: i64) -> bool {
    OTHER_SOURCES.contains(&concrete)
}

/// The extension of an exported source neither its type nor its path named, from its first
/// bytes: SCL assignments, its option line or an `END_IF`; else STL.
pub fn infer_ext(head: &[u8]) -> &'static str {
    let text = String::from_utf8_lossy(&head[..head.len().min(8192)]);
    if [":=", "{Scl_", "{SCL_", "END_IF"]
        .iter()
        .any(|w| text.contains(w))
    {
        "scl"
    } else {
        "awl"
    }
}

/// Why a block whose generated text is `text` is not written, as s7daemon's `blocks::unwritable`
/// refuses it before it asks: STEP 7 compiles no source with `STANDARD`, and a know-how protected
/// block's text has no code, so the write would replace its code with nothing.
pub fn protected(text: &str) -> Option<&'static str> {
    let header: Vec<&str> = text
        .lines()
        .map(str::trim)
        .skip(1)
        .take_while(|line| {
            let word = line.split([' ', ':', '=', '\t']).next().unwrap_or_default();
            !(word.starts_with("VAR") || matches!(word, "BEGIN" | "STRUCT" | "NETWORK"))
        })
        .collect();
    if header.contains(&"STANDARD") {
        Some(
            "a library block (STANDARD in its header): STEP 7 compiles no source with that keyword",
        )
    } else if header.contains(&"KNOW_HOW_PROTECT") {
        Some("a know-how protected block: STEP 7's text of it has no code")
    } else {
        None
    }
}

/// The counts line of STEP 7's symbol import log (`Error: 0, Warning(s): 0, Conflict(s): 0`),
/// from its first `Error` to the end of that line.
pub fn import_summary(log: &str) -> Option<String> {
    let at = log.find("Error")?;
    let line = log[at..].lines().next().unwrap_or_default();
    Some(line.trim_end().to_string())
}

/// A program among the project's: by its name, and by its parent when both sides know one.
pub fn program_matches(want: &Program, name: &str, parent: &str) -> bool {
    want.name == name && (want.parent.is_empty() || parent.is_empty() || want.parent == parent)
}

/// How a named S7 program resolved among a project's programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UniqueProgram {
    /// Exactly one program has that name, at this index.
    One(usize),
    /// No program has that name.
    None,
    /// Several programs share that name (`count` > 1).
    Many(usize),
}

/// Finds the unique program named `want` among `(name, has_blocks)` entries (exact match when
/// `ignore_case` is false, ASCII case-insensitive when true).
///
/// Among programs sharing `want`:
/// - one with a Blocks folder -> `One` that program
/// - two or more with a Blocks folder -> `Many(count with Blocks)`
/// - none with a Blocks folder -> `One` the first matching program, so callers keep their
///   "no Blocks folder" or empty-original behavior
/// - no match at all -> `None`
pub fn unique_program<'a>(
    programs: impl IntoIterator<Item = (&'a str, bool)>,
    want: &str,
    ignore_case: bool,
) -> UniqueProgram {
    let mut first_without = None;
    let mut first_with = None;
    let mut with_count = 0usize;
    for (i, (name, has_blocks)) in programs.into_iter().enumerate() {
        let same = match ignore_case {
            true => name.eq_ignore_ascii_case(want),
            false => name == want,
        };
        if !same {
            continue;
        }
        if has_blocks {
            first_with.get_or_insert(i);
            with_count += 1;
        } else {
            first_without.get_or_insert(i);
        }
    }
    match with_count {
        0 => match first_without {
            Some(i) => UniqueProgram::One(i),
            None => UniqueProgram::None,
        },
        1 => UniqueProgram::One(first_with.unwrap_or(0)),
        n => UniqueProgram::Many(n),
    }
}

/// The error message for `count` S7 programs sharing `name` in `where_`.
pub fn ambiguous_program_error(where_: &str, name: &str, count: usize) -> String {
    format!(
        "{where_} has {count} S7 programs named {name}: rename one of them in the project copy and run again"
    )
}

/// Parses a STEP 7 program `LogPath` (`PLANT\Station\CPU\Program`) into
/// `(station, cpu, program)`, ignoring the project name.
/// Returns `None` when the path is empty, shorter than 4 parts, has extra
/// parts (such as a `\` inside a CPU name), or has an empty part.
pub fn log_path_parts(log_path: &str) -> Option<(&str, &str, &str)> {
    let trimmed = log_path.trim().trim_matches('\\');
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split('\\').map(str::trim).collect();
    if parts.len() != 4 || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    Some((parts[1], parts[2], parts[3]))
}

fn describe_log_path(name: &str, log_path: &str) -> String {
    match log_path_parts(log_path) {
        Some((station, cpu, _)) => format!("{name} (station={station}, cpu={cpu})"),
        None => format!("{name} (LogPath={log_path})"),
    }
}

/// Selects exactly one program index by `(station, cpu, name)` against each
/// entry's `LogPath`. Refuses missing, invalid, or ambiguous matches without
/// guessing or falling back to `Parent.Name`.
pub fn select_by_location<'a>(
    entries: impl IntoIterator<Item = (&'a str, &'a str)>,
    where_: &str,
    want_name: &str,
    want_station: &str,
    want_cpu: &str,
) -> Result<usize, String> {
    let entries: Vec<(&str, &str)> = entries.into_iter().collect();
    if want_cpu.is_empty() || want_cpu.contains('\\') {
        return Err(format!(
            "{where_}: invalid CPU name '{want_cpu}' for S7 program {want_name}"
        ));
    }
    let hits: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, (_, log_path))| {
            let Some((station, cpu, prog)) = log_path_parts(log_path) else {
                return false;
            };
            prog == want_name
                && cpu == want_cpu
                && (want_station.is_empty() || station == want_station)
        })
        .map(|(i, _)| i)
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => {
            let same_name: Vec<(&str, &str)> = entries
                .iter()
                .copied()
                .filter(|(name, _)| *name == want_name)
                .collect();
            let described: Vec<String> = same_name
                .iter()
                .map(|(name, lp)| describe_log_path(name, lp))
                .collect();
            let short = same_name.iter().any(|(_, lp)| log_path_parts(lp).is_none());
            let loc = match want_station.is_empty() {
                true => format!("CPU {want_cpu}"),
                false => format!("station {want_station}, CPU {want_cpu}"),
            };
            let detail = match described.is_empty() {
                true => String::new(),
                false => format!(" (found: {})", described.join(", ")),
            };
            let short_note = match short {
                true => ": STEP 7 gave no station/CPU in LogPath for this project",
                false => "",
            };
            Err(format!(
                "{where_} has no S7 program {want_name} on {loc}{detail}{short_note}"
            ))
        }
        more => {
            let list: Vec<String> = more
                .iter()
                .map(|&i| describe_log_path(entries[i].0, entries[i].1))
                .collect();
            Err(format!(
                "{where_} has {} S7 programs named {want_name} matching CPU {want_cpu}: {}. Pass --program-folder ID to choose one",
                more.len(),
                list.join(", ")
            ))
        }
    }
}

/// A project's folder as STEP 7 lists it (`LogPath`), compared without the trailing backslashes
/// and blanks STEP 7 or the user may leave, and without case.
pub fn same_folder(a: &str, b: &str) -> bool {
    let trim = |s: &str| s.trim_end_matches(['\\', '/', ' ']).to_lowercase();
    trim(a) == trim(b)
}

/// STEP 7's Standard Library, by its folder.
pub fn is_standard_library(log_path: &str) -> bool {
    log_path
        .trim_end_matches(['\\', ' '])
        .to_ascii_lowercase()
        .ends_with(r"\s7libs\stdlib30")
}

/// A Compile() whose editor did not start: STEP 7's words for it (a VM write of a patch, the SCL
/// editor of the source before closing in the same second). Another E_FAIL is the source's own.
pub fn editor_did_not_start(error: &str) -> bool {
    error.contains("An error occurred during start of the application")
}

/// An editor process running now and whether it has a visible main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorProcess {
    pub pid: u32,
    pub windowed: bool,
}

/// The editor processes a `Compile()` waits out before it starts: those this helper started or
/// saw windowless before (`tracked`) and any windowless process now. A user's editor with a
/// visible window is left alone.
pub fn editors_to_wait(
    tracked: &std::collections::BTreeSet<u32>,
    running: &[EditorProcess],
) -> Vec<u32> {
    running
        .iter()
        .filter(|p| tracked.contains(&p.pid) || !p.windowed)
        .map(|p| p.pid)
        .collect()
}

/// Records the editor processes this helper is answerable for: one that appeared since `before`
/// (a `Compile()` started it) or runs without a visible window; a tracked PID no longer in
/// `alive` is forgotten. Other processes stay.
pub fn track_editor_pids(
    tracked: &mut std::collections::BTreeSet<u32>,
    before: &std::collections::BTreeSet<u32>,
    running: &[EditorProcess],
    alive: &std::collections::BTreeSet<u32>,
) {
    tracked.retain(|p| alive.contains(p));
    for p in running {
        if !before.contains(&p.pid) || !p.windowed {
            tracked.insert(p.pid);
        }
    }
}

/// Whether a wait for `wanted` PIDs goes on: one of them still runs before the limit.
pub fn editor_waiting(
    wanted: &[u32],
    alive: &[u32],
    elapsed: std::time::Duration,
    limit: std::time::Duration,
) -> bool {
    elapsed < limit && wanted.iter().any(|p| alive.contains(p))
}

/// The title of the editor's MDI window holding `source`: `<source> -- <project>\<station>\<cpu>`.
pub fn title_holds(title: &str, source: &str) -> bool {
    let want = format!("{source} -- ");
    title.len() >= want.len()
        && title.is_char_boundary(want.len())
        && title[..want.len()].eq_ignore_ascii_case(&want)
}

/// The controls of an editor's window its error pane may be, by class (lower case).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneControl {
    /// Edit, RichEdit: `WM_GETTEXT`. A dialog's static texts too.
    Text,
    ListBox,
    ListView,
}

/// How a control of class `class` is read, if it is (`dialog`: it sits in a message box).
pub fn pane_control(class: &str, dialog: bool) -> Option<PaneControl> {
    let lower = class.to_ascii_lowercase();
    const SKIPPED: [&str; 7] = [
        "toolbarwindow32",
        "msctls_statusbar32",
        "combobox",
        "button",
        "scrollbar",
        "systabcontrol32",
        "mdiclient",
    ];
    if SKIPPED.contains(&lower.as_str()) {
        None
    } else if lower.contains("edit") {
        Some(PaneControl::Text)
    } else if lower == "listbox" {
        Some(PaneControl::ListBox)
    } else if lower.contains("listview") {
        Some(PaneControl::ListView)
    } else if dialog && lower == "static" {
        Some(PaneControl::Text)
    } else {
        None
    }
}

/// A line read from another process's memory is kept only when it is text: no control byte but
/// the tab (an owner-drawn list box's item data that points at no string reads as garbage).
pub fn printable(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(|&b| b >= 0x20 || b == b'\t')
}

/// Joins lines read from a pane as the C helper wrote them: each ended by CRLF.
pub fn pane_text(lines: &[String]) -> String {
    let mut out = String::new();
    for l in lines.iter().filter(|l| !l.is_empty()) {
        out.push_str(l);
        if !l.ends_with('\n') {
            out.push_str("\r\n");
        }
    }
    out
}

/// The OLE DATE's 64 bits as 16 hex digits: STEP 7's `Modified`, exact for comparing.
pub fn date_bits(date: f64) -> String {
    format!("{:016x}", date.to_bits())
}

/// A block name of an online listing: one of OB, FC, FB, DB, SFC, SFB and digits (`DB3`).
/// UDTs and VATs stay in the project and are not listed.
pub fn online_name(name: &str) -> bool {
    ["OB", "FC", "FB", "DB", "SFC", "SFB"]
        .iter()
        .any(|k| numbered(name, k))
}

/// An OLE DATE (STEP 7's `Modified`: local date and time, days since 1899-12-30) as
/// `yyyy-MM-dd HH:mm:ss`, the text PowerShell's `DateTime.ToString` gave the listing. The
/// value is rounded to the nearest second: a day is a binary fraction and its last bit is
/// not a whole second.
pub fn ole_date_text(date: f64) -> String {
    if !date.is_finite() || date < 0.0 {
        return String::new();
    }
    let seconds = (date * 86_400.0).round();
    if !seconds.is_finite() || seconds > i64::MAX as f64 {
        return String::new();
    }
    let total = seconds as i64;
    let days = total.div_euclid(86_400) - 25_569;
    let rest = total.rem_euclid(86_400);
    let (y, m, d) = civil_from_unix_days(days);
    let (h, mi, s) = (rest / 3600, (rest % 3600) / 60, rest % 60);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

/// A count of days since 1970-01-01 as a civil date (Howard Hinnant's algorithm).
fn civil_from_unix_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Collapses runs of whitespace to one space, as the PowerShell script's
/// `-replace '\s+', ' '` did for an error cell and a log line.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a PLCSIM interface name is PLCSIM's own: a combo item (`PLCSIM(MPI)`,
/// `PLCSIM(PROFIBUS)`, ...) or the selected logical device (`PLCSIM.MPI.1`,
/// `PLCSIM.PROFIBUS.1`, ...). Download and state changes are refused for anything else.
pub fn is_plcsim_interface(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    lower == "plcsim" || lower.starts_with("plcsim.") || lower.starts_with("plcsim(")
}

/// A block the template copy clears from the template's program before copying (the script's
/// `$code`, VAT included).
pub fn plcsim_code(name: &str) -> bool {
    is_block(name) || numbered(name, "SFB") || numbered(name, "SFC") || numbered(name, "VAT")
}

/// A block of the online program that `download blocks` downloads (OB, FC, FB, DB).
pub fn plcsim_download(name: &str) -> bool {
    ["OB", "FC", "FB", "DB"].iter().any(|k| numbered(name, k))
}

/// The two STEP 7 download prompts the old script silenced with `UnattendedServerMode`:
/// replacing a module's system data and downloading a stale HW configuration. The smoke test
/// answers just these, and only after `require_plcsim` has proved the target is PLCSIM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlcsimPrompt {
    ReplaceSystemData,
    DownloadStaleSystemData,
    ConnectionError,
}

impl PlcsimPrompt {
    /// The button that accepts the prompt (`&All`, `&Yes` or `&OK` when `&` is dropped and
    /// case folded).
    pub fn button(self) -> &'static str {
        match self {
            PlcsimPrompt::ReplaceSystemData => "all",
            PlcsimPrompt::DownloadStaleSystemData => "yes",
            PlcsimPrompt::ConnectionError => "ok",
        }
    }
}

/// The prompt among a dialog's static texts: only the two questions a download of PLCSIM's
/// system data raises, never any other dialog STEP 7 may show.
pub fn plcsim_download_prompt(text: &str) -> Option<PlcsimPrompt> {
    let lower = one_line(text).to_ascii_lowercase();
    if lower.contains("delete the system data on the module")
        && lower.contains("replace them with offline system data")
    {
        Some(PlcsimPrompt::ReplaceSystemData)
    } else if lower.contains("system data of the hw configuration is not current")
        && lower.contains("do you want to perform a download")
    {
        Some(PlcsimPrompt::DownloadStaleSystemData)
    } else if is_connection_error(&lower) || lower.contains("unable to establish a connection") {
        Some(PlcsimPrompt::ConnectionError)
    } else {
        None
    }
}

/// The label of a dialog button as compared with `PlcsimPrompt::button`: `&` dropped, trimmed
/// and lowercased.
pub fn dialog_button_label(text: &str) -> String {
    text.chars()
        .filter(|c| *c != '&')
        .collect::<String>()
        .trim()
        .to_ascii_lowercase()
}

/// The connection errors worth another download after a reopened project: the script's pattern
/// `(?i)\bconnection\b.*\b(aborted|lost)\b|\b(aborted|lost)\b.*\bconnection\b|\btime[ -]?out\b|\btimed out\b`.
pub fn is_connection_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let at_word = |i: usize, word: &str| {
        let end = i + word.len();
        bytes[i..].starts_with(word.as_bytes())
            && (i == 0 || !is_word(bytes[i - 1]))
            && (end == bytes.len() || !is_word(bytes[end]))
    };
    let has = |word: &str| lower.match_indices(word).any(|(i, _)| at_word(i, word));
    // `(?i)\bconnection\b.*\b(aborted|lost)\b|\b(aborted|lost)\b.*\bconnection\b`
    if has("connection") && (has("aborted") || has("lost")) {
        return true;
    }
    // `\btime[ -]?out\b`: timeout, time out, time-out; `\btimed out\b`: timed + whitespace + out
    for pat in ["timeout", "time out", "time-out"] {
        if has(pat) {
            return true;
        }
    }
    let mut rest = lower.as_str();
    while let Some(i) = rest.find("timed") {
        if at_word(lower.len() - rest.len() + i, "timed") {
            let after = &rest[i + 5..];
            let trimmed = after.trim_start_matches(|c: char| c.is_ascii_whitespace());
            if trimmed.len() < after.len()
                && trimmed.starts_with("out")
                && (trimmed.len() == 3 || !is_word(trimmed.as_bytes()[3]))
            {
                return true;
            }
        }
        rest = &rest[i + 5..];
    }
    false
}

/// A diagnostic-buffer line the script drops before saving the JSON: one beginning with
/// `HH:MM:SS.mmm` (its time stamp).
fn diag_stamp(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() >= 12
        && b[..2].iter().all(u8::is_ascii_digit)
        && b[2] == b':'
        && b[3..5].iter().all(u8::is_ascii_digit)
        && b[5] == b':'
        && b[6..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'.'
        && b[9..12].iter().all(u8::is_ascii_digit)
}

/// The lines of a diagnostic buffer kept in the smoke summary: non-empty, without the
/// `HH:MM:SS.mmm` line the script's `-notmatch` leaves out, ends trimmed.
pub fn diag_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.is_empty() && !diag_stamp(l))
        .map(|l| l.trim_end().to_string())
        .collect()
}

/// Strips the trailing digits of an online block name, as the script's `-replace '\d+$', ''`.
pub fn kind_of(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit())
}

/// The `online count by kind` note: groups in first-seen order, as PowerShell's `Group-Object`.
pub fn count_by_kind(names: &[String]) -> String {
    let mut groups: Vec<(&str, usize)> = Vec::new();
    for name in names {
        let kind = kind_of(name);
        match groups.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += 1,
            None => groups.push((kind, 1)),
        }
    }
    groups
        .into_iter()
        .map(|(k, n)| format!("{k}={n}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// STEP 7's object names are not case sensitive: `DB130` and `db130` are one source.
pub fn same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// One language record of a project's `Global\Language`: six lines, a zero, the language id,
/// its variant, the ANSI and OEM code pages, and the display name in the ANSI code page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectLanguage {
    pub slot: u32,
    pub id: u32,
    pub variant: u32,
    pub ansi: u32,
    pub oem: u32,
    pub name: String,
}

/// STEP 7's error text when `Projects.Add` sees a project whose language installation lacks.
pub const INVALID_PROJECT_NAME: &str =
    "the name you want for the project or the library is not valid";

/// Whether a `Projects.Add` error is STEP 7's invalid project name error.
pub fn invalid_project_name(error: &str) -> bool {
    error.to_ascii_lowercase().contains(INVALID_PROJECT_NAME)
}

fn line(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(b"\r").unwrap_or(bytes)
}

fn field_number(bytes: &[u8], at: usize) -> Result<u32, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| format!("line {} is not text", at + 1))?
        .trim();
    text.parse()
        .map_err(|_| format!("line {} is not a number: {text:?}", at + 1))
}

fn cp1252_char(b: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}',
        '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}',
        '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}',
        '\u{178}',
    ];
    match b {
        0x80..=0x9f => HIGH[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

fn cp1251_char(b: u8) -> char {
    const HIGH: [char; 64] = [
        '\u{402}', '\u{403}', '\u{201a}', '\u{453}', '\u{201e}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{20ac}', '\u{2030}', '\u{409}', '\u{2039}', '\u{40a}', '\u{40c}', '\u{40b}',
        '\u{40f}', '\u{452}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}',
        '\u{2013}', '\u{2014}', '\u{98}', '\u{2122}', '\u{459}', '\u{203a}', '\u{45a}', '\u{45d}',
        '\u{45b}', '\u{45f}', '\u{a0}', '\u{40e}', '\u{45e}', '\u{408}', '\u{a4}', '\u{490}',
        '\u{a6}', '\u{a7}', '\u{401}', '\u{a9}', '\u{404}', '\u{ab}', '\u{ac}', '\u{ad}', '\u{ae}',
        '\u{407}', '\u{b0}', '\u{b1}', '\u{406}', '\u{456}', '\u{491}', '\u{b5}', '\u{b6}',
        '\u{b7}', '\u{451}', '\u{2116}', '\u{454}', '\u{bb}', '\u{458}', '\u{405}', '\u{455}',
        '\u{457}',
    ];
    match b {
        0x80..=0xbf => HIGH[usize::from(b - 0x80)],
        0xc0..=0xff => char::from_u32(0x410 + u32::from(b - 0xc0)).unwrap_or('\u{fffd}'),
        _ => char::from(b),
    }
}

fn decode_language(bytes: &[u8], ansi: u32) -> String {
    match ansi {
        1251 => bytes.iter().map(|&b| cp1251_char(b)).collect(),
        1252 | 437 => bytes.iter().map(|&b| cp1252_char(b)).collect(),
        _ => String::from_utf8(bytes.to_vec())
            .unwrap_or_else(|_| bytes.iter().map(|&b| cp1252_char(b)).collect()),
    }
}

/// Parses a project's `Global\Language` file. It is a sequence of six-line records: a zero,
/// the language id, its variant, the ANSI code page, the OEM code page and the display name.
pub fn parse_language(bytes: &[u8]) -> Result<Vec<ProjectLanguage>, String> {
    let mut lines: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return Err("empty file".into());
    }
    if !lines.len().is_multiple_of(6) {
        return Err(format!("{} lines: not records of 6 lines", lines.len()));
    }
    let mut out = Vec::with_capacity(lines.len() / 6);
    for (record, chunk) in lines.as_chunks::<6>().0.iter().enumerate() {
        let num = |k: usize| field_number(line(chunk[k]), record * 6 + k);
        let slot = num(0)?;
        let id = num(1)?;
        let variant = num(2)?;
        let ansi = num(3)?;
        let oem = num(4)?;
        let name = decode_language(line(chunk[5]), ansi);
        out.push(ProjectLanguage {
            slot,
            id,
            variant,
            ansi,
            oem,
            name,
        });
    }
    Ok(out)
}

/// The project's `Global\Language` records, read without changing the project.
pub fn project_language(folder: &std::path::Path) -> Result<Vec<ProjectLanguage>, String> {
    let path = folder.join("Global").join("Language");
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_language(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The `Projects.Add` error with a read-only diagnosis of `Global\Language` when STEP 7
/// refused the project's name as invalid (a project whose language STEP 7 does not have).
pub fn project_add_error(
    s7p: &str,
    error: &str,
    languages: Result<Vec<ProjectLanguage>, String>,
) -> String {
    let base = format!("{s7p} not added to STEP 7's project list: {error}");
    if !invalid_project_name(error) {
        return base;
    }
    let need = "the project needs a language entry STEP 7 has installed (the file was not changed)";
    match languages {
        Ok(found) if !found.is_empty() => {
            let list: Vec<String> = found
                .iter()
                .map(|l| format!("{} ({})", l.id, l.name))
                .collect();
            format!(
                "{base}; Global\\Language languages found: {}; {need}",
                list.join(", ")
            )
        }
        Ok(_) => format!("{base}; Global\\Language has no languages; {need}"),
        Err(why) => format!("{base}; Global\\Language could not be read ({why}); {need}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_full_listing_is_no_connection_but_a_subset_may_be_empty() {
        let row = |cpu: bool| crate::protocol::OnlineRow {
            name: "OB1".into(),
            cpu: cpu.then(|| crate::protocol::OnlineProps {
                modified: String::new(),
                size: None,
                language: String::new(),
            }),
            offline: None,
            step7: None,
        };
        assert!(no_cpu_blocks(&[], &[]));
        assert!(no_cpu_blocks(&[row(false)], &[]));
        assert!(!no_cpu_blocks(&[row(false), row(true)], &[]));
        // a wanted subset with no CPU block is not a connection error
        assert!(!no_cpu_blocks(&[row(false)], &["FC1".into()]));
    }

    #[test]
    fn an_editor_that_did_not_start_is_told_from_a_failed_source() {
        let cases = [
            (
                "compile error: Compile failed: 0x80004005 An error occurred during start of the application.",
                true,
            ),
            ("compile error: Compile failed: 0x80004005 (E_FAIL)", false),
            ("compile error: L48:C22: Non-existent function block", false),
        ];
        for (error, want) in cases {
            assert_eq!(editor_did_not_start(error), want, "{error}");
        }
    }

    #[test]
    fn block_names() {
        let table = [
            ("FC5", true, true),
            ("UDT12", true, true),
            ("DB0", true, true),
            ("OB", false, false),
            ("FC5a", false, false),
            ("SFC20", false, true),
            ("SFB4", false, true),
            ("VAT1", false, false),
            ("fc5", false, false),
            ("", false, false),
        ];
        for (name, block, copied) in table {
            assert_eq!(is_block(name), block, "{name}");
            assert_eq!(is_copied_block(name), copied, "{name}");
        }
        assert_eq!(temp_source("FB12"), "s7sync_FB12");
        assert!(is_temp_source("s7sync_FB12"));
        assert!(is_temp_source("S7SYNC_FC1"));
        assert!(!is_temp_source("s7sync"));
        assert!(!is_temp_source("Main"));
    }

    #[test]
    fn source_types() {
        let t = |ext, encrypted| SourceType { ext, encrypted };
        let table = [
            (SOURCE_SCL, false, "", t(Some("scl"), false)),
            (SOURCE_AWL, false, "", t(Some("awl"), false)),
            (SOURCE_SCL_ENC, false, "", t(Some("scl"), true)),
            (SOURCE_AWL_ENC, false, "", t(Some("awl"), true)),
            (-1, false, r"C:\p\S7Prog\x.SCL", t(Some("scl"), false)),
            (-1, false, r"C:\p\x.awl", t(Some("awl"), false)),
            (1_122_312, false, r"C:\p\x.s7g", t(None, false)),
            (-1, true, "", t(Some("awl"), true)),
            (-1, false, "", t(None, false)),
        ];
        for (concrete, encrypted, path, want) in table {
            assert_eq!(
                source_type(concrete, encrypted, path),
                want,
                "{concrete} {path}"
            );
        }
        assert!(is_other_source(1_122_315) && !is_other_source(SOURCE_SCL));
        assert_eq!(infer_ext(b"FUNCTION FC 5 : VOID\r\nx := 1;"), "scl");
        assert_eq!(infer_ext(b"{SCL_OverwriteBlocks:='y'}"), "scl");
        assert_eq!(
            infer_ext(b"FUNCTION FC 5 : VOID\r\nBEGIN\r\nNETWORK"),
            "awl"
        );
        assert_eq!(infer_ext(b""), "awl");
    }

    #[test]
    fn protected_blocks() {
        let table = [
            (
                "FUNCTION \"AD_DT_TM\" : DATE_AND_TIME\nTITLE = Add\nKNOW_HOW_PROTECT\nNAME : AD_DT_TM\nSTANDARD\nVERSION : 1.2\nVAR_INPUT\nEND_VAR\nBEGIN\nEND_FUNCTION\n",
                Some("STANDARD"),
            ),
            (
                "FUNCTION FC 9 : INT\nTITLE =\nKNOW_HOW_PROTECT\nVERSION : 1.0\nBEGIN\nEND_FUNCTION\n",
                Some("know-how"),
            ),
            // the words below the declarations are no header
            (
                "FUNCTION FC 9 : VOID\nTITLE =\nVAR_TEMP\n  STANDARD : INT ;\nEND_VAR\nBEGIN\nKNOW_HOW_PROTECT\nEND_FUNCTION\n",
                None,
            ),
            (
                "FUNCTION FC 1 : VOID\nVERSION : 0.1\nBEGIN\nEND_FUNCTION\n",
                None,
            ),
        ];
        for (text, want) in table {
            match (protected(text), want) {
                (None, None) => {}
                (Some(why), Some(w)) => assert!(why.contains(w), "{why}"),
                (got, _) => panic!("{text}: {got:?}"),
            }
        }
    }

    #[test]
    fn import_log_counts() {
        let log = "Symbol table import\r\nFile: C:\\b\\Symbols.sdf\r\nError: 0, Warning(s): 1, Conflict(s): 0  \r\nDone\r\n";
        assert_eq!(
            import_summary(log).as_deref(),
            Some("Error: 0, Warning(s): 1, Conflict(s): 0")
        );
        assert_eq!(import_summary("nothing"), None);
    }

    #[test]
    fn programs_and_folders() {
        let want = |parent: &str| Program {
            name: "S7 Program(1)".into(),
            parent: parent.into(),
            station: String::new(),
            cpu: String::new(),
        };
        let table = [
            (want("CPU1"), "S7 Program(1)", "CPU1", true),
            (want("CPU1"), "S7 Program(1)", "CPU2", false),
            (want(""), "S7 Program(1)", "CPU2", true),
            (want("CPU1"), "S7 Program(1)", "", true),
            (want("CPU1"), "S7 Program(2)", "CPU1", false),
        ];
        for (w, name, parent, hit) in table {
            assert_eq!(
                program_matches(&w, name, parent),
                hit,
                "{w:?} {name} {parent}"
            );
        }
        assert!(same_folder(r"D:\S7\Plant\", r"d:\s7\plant"));
        assert!(same_folder(r"D:\S7\plant \", r"D:\S7\plant"));
        assert!(!same_folder(r"D:\S7\plant2", r"D:\S7\plant"));
        assert!(is_standard_library(
            r"C:\Program Files (x86)\Siemens\Step7\S7libs\stdlib30"
        ));
        assert!(!is_standard_library(r"C:\Siemens\Step7\S7libs\stdlib30x"));
    }

    #[test]
    fn editor_windows_and_panes() {
        assert!(title_holds(
            r"s7sync_FC5 -- plant\SIMATIC 300\CPU1",
            "s7sync_FC5"
        ));
        assert!(title_holds(r"S7SYNC_FC5 -- plant", "s7sync_FC5"));
        assert!(!title_holds(r"s7sync_FC50 -- plant", "s7sync_FC5"));
        assert!(!title_holds("s7sync_FC5", "s7sync_FC5"));
        let table = [
            ("Edit", false, Some(PaneControl::Text)),
            ("RichEdit20A", false, Some(PaneControl::Text)),
            ("ListBox", false, Some(PaneControl::ListBox)),
            ("SysListView32", false, Some(PaneControl::ListView)),
            ("Static", true, Some(PaneControl::Text)),
            ("Static", false, None),
            ("Button", true, None),
            ("MDIClient", false, None),
            ("ComboBox", false, None),
        ];
        for (class, dialog, want) in table {
            assert_eq!(pane_control(class, dialog), want, "{class}");
        }
        assert!(printable(b"E: L 01656 C 00028: Non-existent identifier.\t"));
        assert!(!printable(b"\x01\x02ab"));
        assert!(!printable(b""));
        assert_eq!(
            pane_text(&["Block: FC270".into(), String::new(), "E: x\r\n".into()]),
            "Block: FC270\r\nE: x\r\n"
        );
        assert_eq!(date_bits(1.0), "3ff0000000000000");
    }

    #[test]
    fn plcsim_interface_and_block_kinds() {
        for (text, ok) in [
            ("PLCSIM(MPI)", true),
            ("PLCSIM(PROFIBUS)", true),
            ("PLCSIM(TCP/IP)", true),
            ("PLCSIM.MPI.1", true),
            ("PLCSIM.PROFIBUS.1", true),
            ("plcsim.tcpip.1", true),
            ("TCP/IP", false),
            ("ISO.1", false),
            ("not PLCSIM(MPI)", false),
            ("PLCSIMX", false),
            ("", false),
        ] {
            assert_eq!(is_plcsim_interface(text), ok, "{text}");
        }
        assert!(is_block("UDT1"));
        assert!(plcsim_code("VAT1"));
        assert!(!plcsim_code("System Data1"));
        assert!(plcsim_download("OB1") && plcsim_download("DB3"));
        assert!(!plcsim_download("UDT1") && !plcsim_download("SFC20"));
        assert_eq!(kind_of("System Data1"), "System Data");
        assert_eq!(
            count_by_kind(&[
                "SFC20".into(),
                "SFB4".into(),
                "FC1".into(),
                "SFC21".into(),
                "System Data1".into()
            ]),
            "SFC=2 SFB=1 FC=1 System Data=1"
        );
    }

    #[test]
    fn plcsim_download_prompts_are_exact() {
        let replace = "Do you want to delete the system data on the module [0/2/0] CPU314 completely and replace them with offline system data?";
        assert_eq!(
            plcsim_download_prompt(replace),
            Some(PlcsimPrompt::ReplaceSystemData)
        );
        let stale = "The system data of the HW configuration is not current.\r\nDo you want to perform a download?";
        assert_eq!(
            plcsim_download_prompt(stale),
            Some(PlcsimPrompt::DownloadStaleSystemData)
        );
        assert_eq!(
            plcsim_download_prompt("Online: Connection aborted."),
            Some(PlcsimPrompt::ConnectionError)
        );
        assert_eq!(
            plcsim_download_prompt(
                "Unable to establish a connection to the module CPU314 (R0/S2) in the station SIMATIC S7-300 (english)."
            ),
            Some(PlcsimPrompt::ConnectionError)
        );
        assert_eq!(plcsim_download_prompt("Download"), None);
        assert_eq!(
            plcsim_download_prompt("Do you want to delete the block?"),
            None
        );
        assert_eq!(dialog_button_label("&All"), "all");
        assert_eq!(dialog_button_label("&Yes"), "yes");
        assert_eq!(dialog_button_label("Cancel"), "cancel");
    }

    #[test]
    fn only_a_connection_error_is_retried() {
        // the rows of the PowerShell smoke test's own table
        let cases = [
            ("Online: Connection aborted", true),
            ("The connection to the module was lost.", true),
            ("Lost connection", true),
            ("Time-out while waiting for the module", true),
            ("The operation timed out", true),
            ("timed out", true),
            ("timed-out", false),
            ("no connection", false),
            ("connection lost", true),
            ("Timeout", true),
            ("Online: the module is password protected", false),
            ("The block is protected", false),
            ("No connection to the partner is configured", false),
            (
                "Error HRESULT E_FAIL has been returned from a call to a COM component.",
                false,
            ),
            ("time for a stamp, out of range", false),
        ];
        for (text, retried) in cases {
            assert_eq!(is_connection_error(text), retried, "{text}");
        }
    }

    #[test]
    fn diag_lines_drop_stamps_and_empty_lines() {
        let text = "</EVENT_ID/>\r\nEvent 1 of 2 Event ID 16# 530D \r\n04:39:18.961 PM\t11/30/2026\r\n\r\nNext \r\n";
        assert_eq!(
            diag_lines(text),
            vec!["</EVENT_ID/>", "Event 1 of 2 Event ID 16# 530D", "Next"]
        );
        assert_eq!(diag_lines("01:02:03.004 x\r\n"), Vec::<String>::new());
    }

    #[test]
    fn online_block_names() {
        let cases = [
            ("OB1", true),
            ("FC12", true),
            ("FB5", true),
            ("DB3", true),
            ("SFC20", true),
            ("SFB4", true),
            ("UDT1", false),
            ("VAT1", false),
            ("FC5a", false),
            ("fc5", false),
            ("", false),
        ];
        for (name, want) in cases {
            assert_eq!(online_name(name), want, "{name}");
        }
    }

    #[test]
    fn ole_dates_format_as_step7_text() {
        // 1899-12-30 00:00:00, 1970-01-01 00:00:00, and the probe's 2026-12-10 12:15:28
        let probe = 46366.0 + (12.0 * 3600.0 + 15.0 * 60.0 + 28.0) / 86_400.0;
        assert_eq!(ole_date_text(0.0), "1899-12-30 00:00:00");
        assert_eq!(ole_date_text(25_569.0), "1970-01-01 00:00:00");
        assert_eq!(ole_date_text(probe), "2026-12-10 12:15:28");
        // the binary fraction of a day rounds to the whole second STEP 7 shows
        assert_eq!(
            ole_date_text(probe + 1.0 / 86_400.0 * 0.6),
            "2026-12-10 12:15:29"
        );
        assert_eq!(ole_date_text(-1.0), "");
        assert_eq!(ole_date_text(f64::NAN), "");
        assert_eq!(one_line("  a\t\r\n b  c "), "a b c");
    }

    #[test]
    fn editor_processes_to_wait_are_tracked_or_windowless() {
        use super::{EditorProcess, editors_to_wait};
        use std::collections::BTreeSet;
        let running = [
            EditorProcess {
                pid: 1,
                windowed: true,
            },
            EditorProcess {
                pid: 2,
                windowed: false,
            },
            EditorProcess {
                pid: 3,
                windowed: true,
            },
        ];
        let tracked: BTreeSet<u32> = [1, 9].into_iter().collect();
        assert_eq!(editors_to_wait(&tracked, &running), vec![1, 2]);
        assert_eq!(editors_to_wait(&BTreeSet::new(), &running), vec![2]);
        assert_eq!(editors_to_wait(&tracked, &[]), Vec::<u32>::new());
        // a windowless process is added to the tracked set; a user's windowed one is not
        let before: BTreeSet<u32> = [3].into_iter().collect();
        let alive: BTreeSet<u32> = [1, 2, 3, 9].into_iter().collect();
        let mut tracked: BTreeSet<u32> = [9].into_iter().collect();
        super::track_editor_pids(&mut tracked, &before, &running, &alive);
        assert_eq!(tracked, [1, 2, 9].into_iter().collect());
        // gone PIDs are forgotten, and a new process after `before` is the helper's
        let alive: BTreeSet<u32> = [2, 3, 4].into_iter().collect();
        let running = [
            EditorProcess {
                pid: 2,
                windowed: true,
            },
            EditorProcess {
                pid: 3,
                windowed: true,
            },
            EditorProcess {
                pid: 4,
                windowed: true,
            },
        ];
        super::track_editor_pids(&mut tracked, &before, &running, &alive);
        assert_eq!(tracked, [2, 4].into_iter().collect());
    }

    #[test]
    fn editor_wait_goes_on_only_while_wanted_runs_before_limit() {
        use super::editor_waiting;
        use std::time::Duration;
        let limit = Duration::from_secs(30);
        let wanted = [10, 20];
        assert!(editor_waiting(
            &wanted,
            &[7, 20],
            Duration::from_secs(1),
            limit
        ));
        assert!(!editor_waiting(
            &wanted,
            &[7, 8],
            Duration::from_secs(1),
            limit
        ));
        assert!(!editor_waiting(&wanted, &[20], limit, limit));
        assert!(!editor_waiting(
            &wanted,
            &[20],
            Duration::from_secs(31),
            limit
        ));
        assert!(!editor_waiting(&[], &[10], Duration::ZERO, limit));
    }
}

#[cfg(test)]
mod language_tests {
    use super::*;

    const RU: &[u8] = &[
        0x30, 0x0d, 0x0a, 0x31, 0x30, 0x34, 0x39, 0x0d, 0x0a, 0x32, 0x30, 0x34, 0x0d, 0x0a, 0x31,
        0x32, 0x35, 0x31, 0x0d, 0x0a, 0x38, 0x36, 0x36, 0x0d, 0x0a, 0xd0, 0xf3, 0xf1, 0xf1, 0xea,
        0xe8, 0xe9, 0x20, 0x28, 0xd0, 0xee, 0xf1, 0xf1, 0xe8, 0xff, 0x29, 0x0d, 0x0a,
    ];
    const EN: &[u8] = b"0\r\n1033\r\n0\r\n1252\r\n437\r\nEnglish (United States)\r\n";
    const RU_NAME: &str = "\u{420}\u{443}\u{441}\u{441}\u{43a}\u{438}\u{439} (\u{420}\u{43e}\u{441}\u{441}\u{438}\u{44f})";

    #[test]
    fn source_names_are_not_case_sensitive() {
        assert!(same_name("DB130", "db130"));
        assert!(same_name("Sources", "SOURCES"));
        assert!(!same_name("DB130", "DB131"));
    }

    #[test]
    fn a_russian_language_record_is_read_in_cp1251() {
        assert_eq!(RU.len(), 43);
        let got = parse_language(RU).unwrap();
        assert_eq!(
            got,
            [ProjectLanguage {
                slot: 0,
                id: 1049,
                variant: 204,
                ansi: 1251,
                oem: 866,
                name: RU_NAME.into(),
            }]
        );
    }

    #[test]
    fn a_language_file_holds_several_records() {
        let mut both = EN.to_vec();
        both.extend_from_slice(RU);
        let got = parse_language(&both).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            (got[0].id, got[0].name.as_str()),
            (1033, "English (United States)")
        );
        assert_eq!((got[1].id, got[1].name.as_str()), (1049, RU_NAME));
        let mut reversed = RU.to_vec();
        reversed.extend_from_slice(EN);
        assert_eq!(
            parse_language(&reversed)
                .unwrap()
                .iter()
                .map(|l| l.id)
                .collect::<Vec<_>>(),
            [1049, 1033]
        );
    }

    #[test]
    fn malformed_language_files_are_errors() {
        for bad in [
            b"".as_slice(),
            b"0\r\n1033\r\n".as_slice(),
            b"0\r\n1033\r\n0\r\n1252\r\n437\r\nX\r\n0\r\n".as_slice(),
            b"x\r\n1033\r\n0\r\n1252\r\n437\r\nEnglish\r\n".as_slice(),
        ] {
            assert!(parse_language(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_add_error_names_the_languages_and_that_the_project_was_not_changed() {
        let line = project_add_error(
            r"C:\P\P.s7p",
            "Add failed: 0x800a0007 The name you want for the project or the library is not valid",
            parse_language(RU),
        );
        assert!(line.contains("languages found: 1049 ("), "{line}");
        assert!(line.contains(RU_NAME), "{line}");
        assert!(
            line.contains("needs a language entry STEP 7 has installed"),
            "{line}"
        );
        assert!(line.contains("the file was not changed"), "{line}");
        let other = project_add_error(r"C:\P\P.s7p", "no .s7p", parse_language(RU));
        assert_eq!(
            other,
            r"C:\P\P.s7p not added to STEP 7's project list: no .s7p"
        );
        let missing = project_add_error(
            r"C:\P\P.s7p",
            "The name you want for the project or the library is not valid",
            Err("no file".into()),
        );
        assert!(
            missing.contains("Global\\Language could not be read (no file)"),
            "{missing}"
        );
    }

    #[test]
    fn unique_program_distinguishes_zero_one_and_many() {
        type Case<'a> = (&'a [(&'a str, bool)], &'a str, bool, UniqueProgram);
        let table: &[Case<'_>] = &[
            (&[], "Alpha", false, UniqueProgram::None),
            (&[("Alpha", true)], "Gamma", false, UniqueProgram::None),
            (
                &[("Alpha", true), ("Beta", true)],
                "Beta",
                false,
                UniqueProgram::One(1),
            ),
            (
                &[("Alpha", true), ("Beta", true), ("Alpha", true)],
                "Alpha",
                false,
                UniqueProgram::Many(2),
            ),
            (&[("Beta", true)], "beta", false, UniqueProgram::None),
            (&[("Beta", true)], "beta", true, UniqueProgram::One(0)),
            (
                &[("Alpha", true), ("alpha", true)],
                "alpha",
                true,
                UniqueProgram::Many(2),
            ),
            // Empty duplicate (no Blocks folder) does not interfere with the one that has Blocks.
            (
                &[("Alpha", false), ("Alpha", true)],
                "Alpha",
                false,
                UniqueProgram::One(1),
            ),
            (
                &[("Alpha", true), ("Alpha", false)],
                "Alpha",
                false,
                UniqueProgram::One(0),
            ),
            // Only the ones with Blocks count toward ambiguity.
            (
                &[("Alpha", true), ("Alpha", false), ("Alpha", true)],
                "Alpha",
                false,
                UniqueProgram::Many(2),
            ),
            // None with Blocks: single or multiple both return One(first).
            (&[("Alpha", false)], "Alpha", false, UniqueProgram::One(0)),
            (
                &[("Beta", true), ("Alpha", false), ("Alpha", false)],
                "Alpha",
                false,
                UniqueProgram::One(1),
            ),
        ];
        for (i, (programs, want, ignore_case, expected)) in table.iter().enumerate() {
            assert_eq!(
                unique_program(programs.iter().copied(), want, *ignore_case),
                *expected,
                "case {i}: want={want} ignore_case={ignore_case}"
            );
        }
        let err = ambiguous_program_error(r"C:\proj\copy", "Alpha", 2);
        assert!(err.contains(r"C:\proj\copy"), "{err}");
        assert!(err.contains("2 S7 programs named Alpha"), "{err}");
        assert!(err.contains("rename one of them"), "{err}");
    }

    #[test]
    fn log_path_parts_and_select_by_location() {
        assert_eq!(
            log_path_parts(r"PlantA\Station 1\CPU 315-2 DP\S7 Program(1)"),
            Some(("Station 1", "CPU 315-2 DP", "S7 Program(1)"))
        );
        assert_eq!(log_path_parts(""), None);
        assert_eq!(log_path_parts(r"PlantA\S7 Program(1)"), None);
        assert_eq!(log_path_parts(r"PlantA\Station 1\S7 Program(1)"), None);
        assert_eq!(
            log_path_parts(r"PlantA\Station 1\CPU\Sub\S7 Program(1)"),
            None
        );

        // Two CPUs sharing a program name, in both orders, ignoring project name.
        let entries = [
            ("S7 Program(1)", r"Orig\Station 1\CPU1\S7 Program(1)"),
            ("S7 Program(1)", r"Orig\Station 1\CPU2\S7 Program(1)"),
        ];
        assert_eq!(
            select_by_location(entries, "orig", "S7 Program(1)", "Station 1", "CPU1"),
            Ok(0)
        );
        assert_eq!(
            select_by_location(entries, "orig", "S7 Program(1)", "Station 1", "CPU2"),
            Ok(1)
        );
        let reversed = [entries[1], entries[0]];
        assert_eq!(
            select_by_location(reversed, "orig", "S7 Program(1)", "Station 1", "CPU1"),
            Ok(1)
        );

        // Two stations with identical CPU and program name.
        let two_stations = [
            ("S7 Program(1)", r"Orig\Station A\CPU1\S7 Program(1)"),
            ("S7 Program(1)", r"Orig\Station B\CPU1\S7 Program(1)"),
        ];
        assert_eq!(
            select_by_location(two_stations, "orig", "S7 Program(1)", "Station B", "CPU1"),
            Ok(1)
        );
        let amb =
            select_by_location(two_stations, "orig", "S7 Program(1)", "", "CPU1").unwrap_err();
        assert!(
            amb.contains("Station A") && amb.contains("Station B"),
            "{amb}"
        );
        assert!(amb.contains("--program-folder"), "{amb}");

        // Invalid / empty CPU name or CPU containing backslash refused.
        assert!(select_by_location(entries, "orig", "S7 Program(1)", "Station 1", "").is_err());
        assert!(select_by_location(entries, "orig", "S7 Program(1)", "Station 1", r"A\B").is_err());

        // Program without CPU (short LogPath) is never matched when CPU is required.
        let no_cpu = [("S7 Program(1)", r"Orig\S7 Program(1)")];
        assert!(select_by_location(no_cpu, "orig", "S7 Program(1)", "Station 1", "CPU1").is_err());
    }
}
