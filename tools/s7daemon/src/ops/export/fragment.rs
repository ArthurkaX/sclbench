//! Source fragment utilities shared by the source update and the sync export: unit lookup,
//! byte-faithful fragment fitting and verification, and the SCL compiler option line in effect.

use crate::blocks::encode_cp1252;
use sclbench_awl::{Comments, Kind, lexemes, split_source};
use std::collections::BTreeMap;

const OPTIMIZE: u8 = 1 << 0;
const OK_FLAG: u8 = 1 << 1;
const ARRAY_LIMITS: u8 = 1 << 2;
const DEBUG_INFO: u8 = 1 << 3;
const ALL_OPTIONS: u8 = OPTIMIZE | OK_FLAG | ARRAY_LIMITS | DEBUG_INFO;

/// The block of `raw` matching `block`, if one does.
pub(crate) fn unit_of(
    raw: &[u8],
    block: &str,
    symbols: &BTreeMap<String, String>,
) -> Option<sclbench_awl::Unit> {
    split_source(raw)
        .units
        .into_iter()
        .find(|u| unit_is_block(&unit_text(&u.identifier), block, Some(symbols)))
}

/// The one unit of `block` in `split`, or why there is none or several.
pub(crate) fn only_unit<'a>(
    split: &'a sclbench_awl::SplitSource,
    block: &str,
    symbols: Option<&BTreeMap<String, String>>,
) -> Result<&'a sclbench_awl::Unit, String> {
    let hits: Vec<_> = split
        .units
        .iter()
        .filter(|u| unit_is_block(&unit_text(&u.identifier), block, symbols))
        .collect();
    match hits.as_slice() {
        [] => Err(format!("block {block} not found in source")),
        [one] => Ok(*one),
        _ => Err(format!(
            "block {block} appears more than once in the source"
        )),
    }
}

fn unit_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_string()
}

fn unit_is_block(ident: &str, block: &str, symbols: Option<&BTreeMap<String, String>>) -> bool {
    let want: String = block
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let empty = BTreeMap::new();
    sclbench_awl::unit_block_name(ident, symbols.unwrap_or(&empty))
        .is_some_and(|name| name.eq_ignore_ascii_case(&want))
}

/// The line ending of `unit` (what a replaced fragment keeps).
pub(crate) fn unit_eol(original: &[u8], unit: &sclbench_awl::Unit) -> &'static str {
    if unit.source.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else if original.contains(&b'\r') && !original.contains(&b'\n') {
        "\r"
    } else if original.windows(2).any(|w| w == b"\r\n") && !unit.source.contains(&b'\n') {
        "\r\n"
    } else if unit.source.contains(&b'\n') {
        "\n"
    } else if original.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// `new_text` in the line endings of `unit` and cp1252, with the unit's trailing newline.
pub(crate) fn fit_fragment(
    original: &[u8],
    unit: &sclbench_awl::Unit,
    new_text: &str,
) -> Result<Vec<u8>, String> {
    fit_fragment_with_encoding(original, unit, new_text, false)
}

fn fit_fragment_with_encoding(
    original: &[u8],
    unit: &sclbench_awl::Unit,
    new_text: &str,
    utf8: bool,
) -> Result<Vec<u8>, String> {
    let eol = unit_eol(original, unit);
    let trailing = unit.source.ends_with(b"\n");
    let mut text = new_text.replace("\r\n", "\n").replace('\r', "\n");
    while text.ends_with('\n') {
        text.pop();
    }
    let mut fragment = if text.is_empty() {
        String::new()
    } else {
        text.split('\n').collect::<Vec<_>>().join(eol)
    };
    if trailing {
        fragment.push_str(eol);
    }
    match utf8 {
        true => Ok(fragment.into_bytes()),
        false => encode_cp1252(&fragment)
            .map_err(|c| format!("character {c:?} cannot be encoded as cp1252")),
    }
}

fn encode_text(text: &str, utf8: bool) -> Result<Vec<u8>, String> {
    match utf8 {
        true => Ok(text.as_bytes().to_vec()),
        false => {
            encode_cp1252(text).map_err(|c| format!("character {c:?} cannot be encoded as cp1252"))
        }
    }
}

/// The replacement changed only the taken block (and the option lines around it): every other
/// block's source stays as it was.
pub(crate) fn verify_replacement(
    out: &[u8],
    before: &sclbench_awl::SplitSource,
    unit: &sclbench_awl::Unit,
    block: &str,
    symbols: Option<&BTreeMap<String, String>>,
) -> Result<(), String> {
    let after = split_source(out);
    if after.units.len() != before.units.len() {
        return Err(format!(
            "block count after replacement is {}, was {}",
            after.units.len(),
            before.units.len()
        )
        .replace("block count", &format!("{block}: block count")));
    }
    for (a, b) in before.units.iter().zip(&after.units) {
        if a.byte_start == unit.byte_start {
            if unit_is_block(&unit_text(&b.identifier), block, symbols) {
                continue;
            }
            return Err(format!("{block}: replaced block does not parse"));
        }
        if a.source != b.source {
            return Err(format!(
                "{block}: another block changed: {}",
                unit_text(&a.identifier)
            ));
        }
    }
    Ok(())
}

/// Compiler options a lifted block's pragma shows, with the defaults of the oracle rounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Options {
    pub optimize: bool,
    pub ok_flag: bool,
    pub array_limits: bool,
    pub debug_info: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            optimize: true,
            ok_flag: false,
            array_limits: false,
            debug_info: false,
        }
    }
}

/// The named options of one pragma line; keys it does not name stay unknown so earlier lines
/// or the editor's values are not replaced by our defaults.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct PartialOptions {
    known: u8,
    options: Options,
}

impl PartialOptions {
    fn full(options: Options) -> Self {
        Self {
            known: ALL_OPTIONS,
            options,
        }
    }

    fn apply_line(&mut self, line: &str) {
        let Some(inner) = line
            .trim()
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
        else {
            return;
        };
        for part in inner.split(';') {
            let Some((key, value)) = part.split_once(":=") else {
                continue;
            };
            let value = value.trim().trim_matches('\'').trim_matches('"').trim();
            let on = value.eq_ignore_ascii_case("y")
                || value.eq_ignore_ascii_case("true")
                || value == "1";
            match key.trim().to_ascii_lowercase().as_str() {
                "scl_optimizeobjectcode" => {
                    self.options.optimize = on;
                    self.known |= OPTIMIZE;
                }
                "scl_setokflag" => {
                    self.options.ok_flag = on;
                    self.known |= OK_FLAG;
                }
                "scl_monitorarraylimits" => {
                    self.options.array_limits = on;
                    self.known |= ARRAY_LIMITS;
                }
                "scl_createdebuginfo" => {
                    self.options.debug_info = on;
                    self.known |= DEBUG_INFO;
                }
                _ => {}
            }
        }
    }

    fn merge(&mut self, other: Self) {
        if other.known & OPTIMIZE != 0 {
            self.options.optimize = other.options.optimize;
        }
        if other.known & OK_FLAG != 0 {
            self.options.ok_flag = other.options.ok_flag;
        }
        if other.known & ARRAY_LIMITS != 0 {
            self.options.array_limits = other.options.array_limits;
        }
        if other.known & DEBUG_INFO != 0 {
            self.options.debug_info = other.options.debug_info;
        }
        self.known |= other.known;
    }

    fn knows_all(&self) -> bool {
        self.known == ALL_OPTIONS
    }

    fn known_line(&self) -> String {
        let flag = |on: bool| if on { 'y' } else { 'n' };
        let mut parts = Vec::new();
        if self.known & OPTIMIZE != 0 {
            parts.push(format!(
                "Scl_OptimizeObjectCode:='{}'",
                flag(self.options.optimize)
            ));
        }
        if self.known & OK_FLAG != 0 {
            parts.push(format!("Scl_SetOKFlag:='{}'", flag(self.options.ok_flag)));
        }
        if self.known & ARRAY_LIMITS != 0 {
            parts.push(format!(
                "Scl_MonitorArrayLimits:='{}'",
                flag(self.options.array_limits)
            ));
        }
        if self.known & DEBUG_INFO != 0 {
            parts.push(format!(
                "Scl_CreateDebugInfo:='{}'",
                flag(self.options.debug_info)
            ));
        }
        format!("{{{}}}", parts.join("; "))
    }
}

fn parse_partial_pragma(line: &str) -> Option<PartialOptions> {
    let mut options = PartialOptions::default();
    options.apply_line(line);
    (options.known != 0).then_some(options)
}

pub(crate) fn parse_pragma(line: &str) -> Options {
    parse_partial_pragma(line).map_or_else(Options::default, |partial| partial.options)
}

/// Every option the code depends on, the form `sclbench build` writes.
pub(crate) fn option_line(options: Options) -> String {
    PartialOptions::full(options).known_line()
}

fn changed_bits(before: PartialOptions, after: PartialOptions) -> u8 {
    let mut bits = 0;
    if after.known & OPTIMIZE != 0
        && (before.known & OPTIMIZE == 0 || before.options.optimize != after.options.optimize)
    {
        bits |= OPTIMIZE;
    }
    if after.known & OK_FLAG != 0
        && (before.known & OK_FLAG == 0 || before.options.ok_flag != after.options.ok_flag)
    {
        bits |= OK_FLAG;
    }
    if after.known & ARRAY_LIMITS != 0
        && (before.known & ARRAY_LIMITS == 0
            || before.options.array_limits != after.options.array_limits)
    {
        bits |= ARRAY_LIMITS;
    }
    if after.known & DEBUG_INFO != 0
        && (before.known & DEBUG_INFO == 0 || before.options.debug_info != after.options.debug_info)
    {
        bits |= DEBUG_INFO;
    }
    bits
}

/// The option line in effect above `block` in `original`, if any. A full line above is
/// returned as written; partial lines are accumulated so a full effective line is passed on.
pub(crate) fn option_line_above(
    original: &[u8],
    block: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<Option<String>, String> {
    let split = split_source(original);
    let unit = only_unit(&split, block, Some(symbols))?;
    let options = option_lines(original);
    let nearest = options
        .iter()
        .rev()
        .find(|o| o.line_start < unit.byte_start);
    if let Some(nearest) = nearest
        && nearest.options.knows_all()
    {
        return Ok(Some(crate::blocks::decode_cp1252(
            &original[nearest.line_start..nearest.line_end],
        )));
    }
    let mut in_effect = PartialOptions::default();
    for line in options.iter().filter(|o| o.line_start < unit.byte_start) {
        in_effect.merge(line.options);
    }
    if in_effect.knows_all() {
        return Ok(Some(option_line(in_effect.options)));
    }
    Ok(nearest.map(|o| crate::blocks::decode_cp1252(&original[o.line_start..o.line_end])))
}

/// For the sync file's per-unit replacement, which passes the option line STEP 7 now has
/// above the block (or `None` for a DB, whose line is not changed).
pub(crate) fn replace_scl_fragment_for_export(
    original: &[u8],
    block: &str,
    options_line: Option<&str>,
    body: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    let utf8 = std::str::from_utf8(original).is_ok();
    let (bytes, _) = replace_unit_with_options(original, block, options_line, body, symbols, utf8)?;
    refuse_other_option_changes(original, &bytes, block, symbols)?;
    Ok(bytes)
}

fn option_names_changed(before: Options, after: Options) -> Vec<&'static str> {
    let mut names = Vec::new();
    if before.optimize != after.optimize {
        names.push("Scl_OptimizeObjectCode");
    }
    if before.ok_flag != after.ok_flag {
        names.push("Scl_SetOKFlag");
    }
    if before.array_limits != after.array_limits {
        names.push("Scl_MonitorArrayLimits");
    }
    if before.debug_info != after.debug_info {
        names.push("Scl_CreateDebugInfo");
    }
    names
}

/// The compiler options in effect for `block` in `disk` that differ from those in `base`, named
/// (`Scl_OptimizeObjectCode, ...`), or `None` when they are alike.
pub(crate) fn options_changed_on_disk(
    disk: &[u8],
    base: &[u8],
    block: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<Option<String>, String> {
    let disk_split = split_source(disk);
    let base_split = split_source(base);
    let disk_unit = only_unit(&disk_split, block, Some(symbols))?;
    let base_unit = only_unit(&base_split, block, Some(symbols))?;
    let before = effective_options(&option_lines(base), base_unit.byte_start).options;
    let after = effective_options(&option_lines(disk), disk_unit.byte_start).options;
    let names = option_names_changed(before, after);
    Ok((!names.is_empty()).then(|| names.join(", ")))
}

/// A replacement may change the taken block's options only: any other unit whose options in
/// effect would change refuses the replacement.
fn refuse_other_option_changes(
    original: &[u8],
    out: &[u8],
    block: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<(), String> {
    let before_split = split_source(original);
    let after_split = split_source(out);
    let block_unit = only_unit(&before_split, block, Some(symbols))?;
    let block_index = before_split
        .units
        .iter()
        .position(|u| std::ptr::eq(u, block_unit));
    let before_lines = option_lines(original);
    let after_lines = option_lines(out);
    for (i, (b, a)) in before_split
        .units
        .iter()
        .zip(&after_split.units)
        .enumerate()
    {
        if Some(i) == block_index {
            continue;
        }
        let before = effective_options(&before_lines, b.byte_start).options;
        let after = effective_options(&after_lines, a.byte_start).options;
        let names = option_names_changed(before, after);
        if !names.is_empty() {
            let other = leaked_unit_name(b, symbols);
            return Err(format!(
                "replacing {block} would change the options {} in effect for {other}",
                names.join(", ")
            ));
        }
    }
    Ok(())
}

fn leaked_unit_name(unit: &sclbench_awl::Unit, symbols: &BTreeMap<String, String>) -> String {
    sclbench_awl::unit_block_name(&unit_text(&unit.identifier), symbols)
        .unwrap_or_else(|| unit_text(&unit.identifier))
}

/// Replaces the block's body and changes the compiler option line in effect at the block.
/// Options above are accumulated from the lines that name them; only when all four are known
/// and equal does nothing change. Otherwise the block's full line is written, and before the
/// next unit every known option is restored (the former line's own text when it names all
/// four, else a line with the known values only). Returns every later unit the block's line
/// still reaches without a full restore.
pub(crate) fn replace_unit_with_options(
    original: &[u8],
    block: &str,
    options_line: Option<&str>,
    body: &str,
    symbols: &BTreeMap<String, String>,
    utf8: bool,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let split = split_source(original);
    let unit = only_unit(&split, block, Some(symbols))?;
    let unit_index = split
        .units
        .iter()
        .position(|u| std::ptr::eq(u, unit))
        .ok_or_else(|| format!("block {block} not found in source"))?;
    let body_bytes = fit_fragment_with_encoding(original, unit, body, utf8)?;
    let eol = unit_eol(original, unit);
    let mut leaked_to = Vec::new();
    let mut before = Vec::new();
    let mut after = Vec::new();
    let options = option_lines(original);
    if let Some(options_line) = options_line {
        let mut in_effect = PartialOptions::default();
        for line in options.iter().filter(|o| o.line_start < unit.byte_start) {
            in_effect.merge(line.options);
        }
        let wanted = parse_partial_pragma(options_line)
            .unwrap_or_else(|| PartialOptions::full(parse_pragma(options_line)));
        let equal =
            in_effect.knows_all() && wanted.knows_all() && in_effect.options == wanted.options;
        if !equal {
            let option_bytes = encode_text(options_line, utf8)?;
            let next_unit = split.units.get(unit_index + 1);
            let next_option_before_next = next_unit.is_some_and(|next| {
                options
                    .iter()
                    .any(|o| o.line_start >= unit.byte_end && o.line_start < next.byte_start)
            });
            let former = options
                .iter()
                .rev()
                .find(|o| o.line_start < unit.byte_start);
            let own_line = former.filter(|o| {
                o.line_end <= unit.byte_start
                    && original[o.line_end..unit.byte_start]
                        .iter()
                        .all(|b| b.is_ascii_whitespace())
            });
            match own_line {
                Some(own) => {
                    before.extend_from_slice(&original[..own.line_start]);
                    before.extend_from_slice(&option_bytes);
                    before.extend_from_slice(&original[own.line_end..unit.byte_start]);
                }
                None => {
                    before.extend_from_slice(&original[..unit.byte_start]);
                    before.extend_from_slice(&option_bytes);
                    before.extend_from_slice(eol.as_bytes());
                }
            }
            let mut restore_mask = 0u8;
            if let Some(former) = former
                && let Some(next) = next_unit
                && !next_option_before_next
            {
                let restore_bytes = match former.options.known == ALL_OPTIONS {
                    true => original[former.line_start..former.line_end].to_vec(),
                    false => encode_text(&in_effect.known_line(), utf8)?,
                };
                let former_eol = line_eol_at(original, former.line_end).unwrap_or(eol);
                after.extend_from_slice(&original[unit.byte_end..next.byte_start]);
                after.extend_from_slice(&restore_bytes);
                after.extend_from_slice(former_eol.as_bytes());
                after.extend_from_slice(&original[next.byte_start..]);
                restore_mask = in_effect.known;
            } else {
                after.extend_from_slice(&original[unit.byte_end..]);
            }
            let mut leak = changed_bits(in_effect, wanted) & !restore_mask;
            if leak != 0 {
                let mut later = options
                    .iter()
                    .filter(|o| o.line_start >= unit.byte_end)
                    .peekable();
                for later_unit in split.units.iter().skip(unit_index + 1) {
                    while let Some(line) = later.peek() {
                        if line.line_start < later_unit.byte_start {
                            leak &= !line.options.known;
                            later.next();
                        } else {
                            break;
                        }
                    }
                    if leak == 0 {
                        break;
                    }
                    leaked_to.push(leaked_unit_name(later_unit, symbols));
                }
            }
        }
    }
    if before.is_empty() && after.is_empty() {
        before.extend_from_slice(&original[..unit.byte_start]);
        after.extend_from_slice(&original[unit.byte_end..]);
    }
    let mut out = Vec::with_capacity(before.len() + body_bytes.len() + after.len() + 80);
    out.extend_from_slice(&before);
    out.extend_from_slice(&body_bytes);
    out.extend_from_slice(&after);
    verify_replacement(&out, &split, unit, block, Some(symbols))?;
    Ok((out, leaked_to))
}

#[derive(Debug, Clone)]
struct OptionAt {
    line_start: usize,
    line_end: usize,
    options: PartialOptions,
}

/// Compiler option lines (a standalone `{...}` pragma with an option key) outside comments
/// and strings, in source order.
fn option_lines(original: &[u8]) -> Vec<OptionAt> {
    let mut out = Vec::new();
    for lexeme in lexemes(original, Comments::All) {
        if lexeme.kind != Kind::Pragma {
            continue;
        }
        let line_start = original[..lexeme.start]
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |i| i + 1);
        let line_end_full = original[lexeme.start..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(original.len(), |i| lexeme.start + i);
        let mut line_end = line_end_full;
        if line_end > line_start && original[line_end - 1] == b'\r' {
            line_end -= 1;
        }
        if lexeme.end > line_end
            || !original[line_start..lexeme.start]
                .iter()
                .all(|b| b.is_ascii_whitespace())
            || !original[lexeme.end..line_end]
                .iter()
                .all(|b| b.is_ascii_whitespace())
        {
            continue;
        }
        let text = crate::blocks::decode_cp1252(&original[lexeme.start..lexeme.end]);
        if let Some(options) = parse_partial_pragma(&text) {
            out.push(OptionAt {
                line_start,
                line_end,
                options,
            });
        }
    }
    out
}

fn line_eol_at(original: &[u8], line_end: usize) -> Option<&'static str> {
    let rest = original.get(line_end..)?;
    if rest.starts_with(b"\r\n") {
        Some("\r\n")
    } else if rest.starts_with(b"\r") {
        Some("\r")
    } else if rest.starts_with(b"\n") {
        Some("\n")
    } else {
        None
    }
}

/// Cuts every unit of `block` out of `original`, without compiling and without touching any
/// other unit's bytes. Compiler option lines above a removed unit are taken with it when the
/// next unit does not rely on them; otherwise they stay, so the next unit keeps the options it
/// had. Several units in one source are cut one by one from the bottom up, each under the same
/// safety check.
pub(crate) fn remove_unit_with_options(
    original: &[u8],
    block: &str,
    symbols: &BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    let mut out = original.to_vec();
    let mut removed = 0usize;
    loop {
        let split = split_source(&out);
        if !split.diagnostics.is_empty() {
            return Err(format!(
                "{block}: source has parse diagnostics; its unit cannot be cut out safely"
            ));
        }
        let Some(index) = split
            .units
            .iter()
            .enumerate()
            .rev()
            .find(|(_, u)| unit_is_block(&unit_text(&u.identifier), block, Some(symbols)))
            .map(|(i, _)| i)
        else {
            break;
        };
        let Some(next) = cut_one_at(&out, &split, index) else {
            return Err(format!(
                "{block}: its unit cannot be cut out safely without changing another unit"
            ));
        };
        out = next;
        removed += 1;
    }
    if removed == 0 {
        return Err(format!("block {block} not found in source"));
    }
    Ok(out)
}

fn cut_one_at(
    original: &[u8],
    split: &sclbench_awl::SplitSource,
    unit_index: usize,
) -> Option<Vec<u8>> {
    let unit = split.units.get(unit_index)?;
    let options = option_lines(original);
    let own_line = options
        .iter()
        .rev()
        .find(|o| o.line_start < unit.byte_start)
        .filter(|o| {
            o.line_end <= unit.byte_start
                && original[o.line_end..unit.byte_start]
                    .iter()
                    .all(|b| b.is_ascii_whitespace())
        });
    if let Some(own) = own_line {
        let mut own_end = own.line_end;
        if let Some(eol) = line_eol_at(original, own.line_end) {
            own_end += eol.len();
        }
        let mut out = Vec::with_capacity(original.len() - unit.source.len());
        out.extend_from_slice(&original[..own.line_start]);
        out.extend_from_slice(&original[own_end..unit.byte_start]);
        out.extend_from_slice(&original[unit.byte_end..]);
        if cut_is_safe(original, split, unit_index, &out) {
            return Some(out);
        }
    }
    let mut out = Vec::with_capacity(original.len() - unit.source.len());
    out.extend_from_slice(&original[..unit.byte_start]);
    out.extend_from_slice(&original[unit.byte_end..]);
    cut_is_safe(original, split, unit_index, &out).then_some(out)
}

fn cut_is_safe(
    original: &[u8],
    before: &sclbench_awl::SplitSource,
    unit_index: usize,
    out: &[u8],
) -> bool {
    let after = split_source(out);
    if !after.diagnostics.is_empty() || after.units.len() + 1 != before.units.len() {
        return false;
    }
    let old_options = option_lines(original);
    let new_options = option_lines(out);
    let mut new_index = 0usize;
    for (old_index, old_unit) in before.units.iter().enumerate() {
        if old_index == unit_index {
            continue;
        }
        let Some(new_unit) = after.units.get(new_index) else {
            return false;
        };
        new_index += 1;
        if old_unit.source != new_unit.source
            || old_unit.kind != new_unit.kind
            || old_unit.identifier != new_unit.identifier
        {
            return false;
        }
        let old_effective = effective_options(&old_options, old_unit.byte_start);
        let new_effective = effective_options(&new_options, new_unit.byte_start);
        if old_effective != new_effective {
            return false;
        }
    }
    new_index == after.units.len()
}

fn effective_options(lines: &[OptionAt], byte_start: usize) -> PartialOptions {
    let mut effective = PartialOptions::default();
    for line in lines.iter().filter(|o| o.line_start < byte_start) {
        effective.merge(line.options);
    }
    effective
}

#[cfg(test)]
mod cut_tests {
    use super::remove_unit_with_options;
    use std::collections::BTreeMap;

    fn symbols() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn cut(raw: &[u8], block: &str) -> Vec<u8> {
        remove_unit_with_options(raw, block, &symbols()).unwrap()
    }

    #[test]
    fn cuts_first_middle_last_and_only_units_in_scl_and_awl() {
        let scl = b"FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n\nFUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n\nFUNCTION FC3 : VOID\nBEGIN\nEND_FUNCTION\n";
        let first = cut(scl, "FC1");
        assert!(!first.windows(4).any(|w| w == b"FC1 "));
        assert!(String::from_utf8_lossy(&first).contains("FUNCTION FC2 : VOID"));
        let middle = cut(scl, "FC2");
        assert!(!middle.windows(4).any(|w| w == b"FC2 "));
        assert!(String::from_utf8_lossy(&middle).contains("FUNCTION FC1 : VOID"));
        assert!(String::from_utf8_lossy(&middle).contains("FUNCTION FC3 : VOID"));
        let last = cut(scl, "FC3");
        assert!(!last.windows(4).any(|w| w == b"FC3 "));
        assert!(String::from_utf8_lossy(&last).contains("FUNCTION FC2 : VOID"));
        let only = cut(b"FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n", "FC1");
        assert!(only.is_empty());

        let awl = b"FUNCTION FC1 : VOID\nBEGIN\n  SET\n  SAVE\nEND_FUNCTION\n\nFUNCTION FC2 : VOID\nBEGIN\n  SET\n  SAVE\nEND_FUNCTION\n";
        let only_awl = cut(awl, "FC1");
        assert!(!String::from_utf8_lossy(&only_awl).contains("FC1"));
        assert!(String::from_utf8_lossy(&only_awl).contains("FUNCTION FC2 : VOID"));
    }

    #[test]
    fn cuts_awl_first_middle_last_and_only_units() {
        let awl = b"FUNCTION FC 1 : VOID\nBEGIN\n  SET\n  SAVE\nEND_FUNCTION\n\nFUNCTION FC 2 : VOID\nBEGIN\n  NOP 0\nEND_FUNCTION\n\nFUNCTION FC 3 : VOID\nBEGIN\n  NOP 1\nEND_FUNCTION\n";
        for (block, gone, left) in [
            ("FC1", "FC 1", "FC 2"),
            ("FC2", "FC 2", "FC 1"),
            ("FC3", "FC 3", "FC 1"),
        ] {
            let out = cut(awl, block);
            let text = String::from_utf8_lossy(&out);
            assert!(
                !text.contains(&format!("FUNCTION {gone}\n")),
                "{block}: {text}"
            );
            assert!(
                text.contains(&format!("FUNCTION {left} ")),
                "{block}: {text}"
            );
        }
        let only = cut(b"FUNCTION FC 1 : VOID\nBEGIN\n  SET\nEND_FUNCTION\n", "FC1");
        assert!(only.is_empty());
    }

    #[test]
    fn utf8_crlf_keeps_its_character_and_line_ends() {
        let raw = "FUNCTION FC 1 : VOID\r\nBEGIN\r\n  // caf\u{e9}\r\nEND_FUNCTION\r\n\r\nFUNCTION FC 2 : VOID\r\nBEGIN\r\nEND_FUNCTION\r\n";
        let out = cut(raw.as_bytes(), "FC1");
        let text = String::from_utf8(out.clone()).unwrap();
        assert!(!text.contains("FC 1"), "{text:?}");
        assert!(text.contains("FUNCTION FC 2 : VOID\r\n"), "{text:?}");
        assert!(!text.replace("\r\n", "").contains('\n'), "{text:?}");
    }

    #[test]
    fn keeps_encoding_line_ends_and_comments_between_units() {
        let mut cp = Vec::new();
        for line in [
            "FUNCTION FC1 : VOID",
            "BEGIN",
            "  // caf\u{e9}",
            "END_FUNCTION",
            "// keep this comment",
            "FUNCTION FC2 : VOID",
            "BEGIN",
            "END_FUNCTION",
            "",
        ] {
            cp.extend(crate::blocks::encode_cp1252(line).unwrap());
            cp.extend_from_slice(b"\r\n");
        }
        let out = cut(&cp, "FC1");
        let text = crate::blocks::decode_cp1252(&out);
        assert!(text.contains("// keep this comment\r\n"), "{text:?}");
        assert!(text.contains("FUNCTION FC2 : VOID\r\n"), "{text:?}");
        assert!(!text.contains("caf\u{e9}"), "{text:?}");

        let utf8 = "FUNCTION FC1 : VOID\nBEGIN\n  // caf\u{e9}\nEND_FUNCTION\nFUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n";
        let out = cut(utf8.as_bytes(), "FC1");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("FUNCTION FC2 : VOID\n"));
        assert!(!text.contains("FC1"));
    }

    #[test]
    fn keeps_a_needed_option_line_and_drops_an_unneeded_one() {
        let needed = b"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}\nFUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n\nFUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n";
        let out = cut(needed, "FC1");
        assert!(String::from_utf8_lossy(&out).contains("Scl_OptimizeObjectCode:='n'"));
        assert!(String::from_utf8_lossy(&out).contains("FUNCTION FC2 : VOID"));

        let replaced = b"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}\nFUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n\n{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n'; Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}\nFUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n";
        let out = cut(replaced, "FC1");
        let text = String::from_utf8_lossy(&out);
        assert_eq!(text.matches("Scl_OptimizeObjectCode").count(), 1, "{text}");
        assert!(text.contains("Scl_OptimizeObjectCode:='y'"), "{text}");
        assert!(!text.contains("FUNCTION FC1"), "{text}");

        let next_line = b"FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n\n{Scl_OptimizeObjectCode:='n'}\nFUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n";
        let out = cut(next_line, "FC1");
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("{Scl_OptimizeObjectCode:='n'}"), "{text}");
        assert!(!text.contains("FUNCTION FC1"), "{text}");
    }

    #[test]
    fn a_comment_between_the_option_and_the_unit_keeps_the_option() {
        let raw = b"{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}\n// the next one\nFUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n\nFUNCTION FC2 : VOID\nBEGIN\nEND_FUNCTION\n";
        let out = cut(raw, "FC1");
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("// the next one"), "{text}");
        assert!(text.contains("Scl_OptimizeObjectCode:='n'"), "{text}");
    }
    #[test]
    fn two_units_of_the_same_block_in_one_source_are_both_cut() {
        let src = b"FUNCTION FC 1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n\nFUNCTION FC 2 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n\nFUNCTION FC 1 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
        let out = remove_unit_with_options(src, "FC1", &symbols()).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(!text.contains("FC 1"), "{text}");
        assert!(text.contains("FC 2"), "{text}");
        let split = sclbench_awl::split_source(&out);
        assert_eq!(split.units.len(), 1);
    }
}

#[cfg(test)]
mod replace_tests {
    use super::*;

    fn symbols() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    const OPT: &str = "{Scl_OptimizeObjectCode:='n'; Scl_SetOKFlag:='y'; Scl_MonitorArrayLimits:='y'; Scl_CreateDebugInfo:='y'}";

    #[test]
    fn an_option_changed_from_the_base_is_named_and_no_change_is_none() {
        let base = b"FUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n";
        let disk = format!("{OPT}\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n");
        let names = options_changed_on_disk(disk.as_bytes(), base, "FC20", &symbols())
            .unwrap()
            .unwrap();
        assert!(names.contains("Scl_OptimizeObjectCode"), "{names}");
        assert!(names.contains("Scl_SetOKFlag"), "{names}");
        assert!(
            options_changed_on_disk(base, base, "FC20", &symbols())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn an_export_replacement_changing_another_units_options_is_refused() {
        let raw = b"FUNCTION FC 10 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\nFUNCTION FC 20 : VOID\nBEGIN\n  NOP 0;\nEND_FUNCTION\n";
        let body = "FUNCTION FC 10 : VOID\nBEGIN\n  SET;\nEND_FUNCTION\n";
        let err =
            replace_scl_fragment_for_export(raw, "FC10", Some(OPT), body, &symbols()).unwrap_err();
        assert!(
            err.contains("FC20") && err.contains("Scl_OptimizeObjectCode"),
            "{err}"
        );
        assert!(
            err.contains("option") && err.contains("in effect"),
            "the refusal names the other unit and option: {err}"
        );
    }
}
