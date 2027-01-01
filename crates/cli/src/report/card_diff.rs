//! `sclbench card diff A B`: compare two S7-1500 / PLCSIM Advanced cards
//! (folder, `.img`, or card `.sclb`). Compares rendered block texts and
//! PLC tag tables; reuses `similar::TextDiff` for `--text BLOCK`.

use crate::exit::Failure;
use crate::io::card::{CardSource, load_card, load_dictionaries, project};
use crate::io::card_tags::read_tag_table;
use crate::io::card_text::{DecompressedBlock, decompress_block_docs};
use sclbench_s7card::{BlockKind, BlockTextInput, Dictionaries, TagRow, render_block};
use serde::Serialize;
use similar::TextDiff;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockClass {
    Equal,
    CodeDiffers,
    StartValuesOnly,
    CommentsOnly,
    NameOrNumberDiffers,
    OnlyInA,
    OnlyInB,
    NotComparable,
}

impl BlockClass {
    fn label(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::CodeDiffers => "code/text differs",
            Self::StartValuesOnly => "only start values differ",
            Self::CommentsOnly => "only comments differ",
            Self::NameOrNumberDiffers => "name or number differs",
            Self::OnlyInA => "only in A",
            Self::OnlyInB => "only in B",
            Self::NotComparable => "not comparable",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BlockDiff {
    pub class: BlockClass,
    pub block: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_b: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_b: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TagChange {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_b: Option<String>,
    pub fields: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct TagDiffReport {
    pub equal: usize,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<TagChange>,
    pub failed_a: usize,
    pub failed_b: usize,
}

impl TagDiffReport {
    fn differs(&self) -> bool {
        !self.added.is_empty() || !self.removed.is_empty() || !self.changed.is_empty()
    }
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Counts {
    pub equal: usize,
    pub code_differs: usize,
    pub start_values_only: usize,
    pub comments_only: usize,
    pub name_or_number_differs: usize,
    pub only_in_a: usize,
    pub only_in_b: usize,
    pub not_comparable: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub differs: bool,
    pub counts: Counts,
    pub blocks: Vec<BlockDiff>,
    pub tags: TagDiffReport,
}

#[derive(Debug, Clone)]
pub(crate) struct BlockSnapshot {
    pub(crate) key: String,
    pub(crate) kind: BlockKind,
    pub(crate) number: u32,
    pub(crate) name: String,
    pub(crate) text: Option<String>,
    pub(crate) gap_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Snapshot {
    pub(crate) blocks: Vec<BlockSnapshot>,
    pub(crate) tags: Vec<TagRow>,
    pub(crate) tags_failed: usize,
}

fn block_key(kind: BlockKind, number: u32) -> String {
    format!("{kind}{number}")
}

fn open_source(path: &Path) -> Result<CardSource, Failure> {
    if let Some(store) = project::open(path)? {
        project::stored(store)
    } else {
        CardSource::open(path)
    }
}

fn gap_reason_for(
    protected: bool,
    unrendered: &BTreeMap<String, usize>,
    unknowns: usize,
    text: &str,
) -> Option<String> {
    let mut parts = Vec::new();
    if protected {
        parts.push("know-how protected".to_owned());
    }
    if !unrendered.is_empty() {
        let langs: Vec<String> = unrendered.iter().map(|(k, v)| format!("{k} {v}")).collect();
        parts.push(format!("unrendered networks: {}", langs.join(", ")));
    }
    if unknowns > 0 {
        parts.push(format!("{unknowns} unknown line(s)"));
    } else if text.contains("??") {
        parts.push("text has ??".to_owned());
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

fn load_snapshot(path: &Path, dictionaries: &Dictionaries) -> Result<Snapshot, Failure> {
    let mut source = open_source(path)?;
    let card = load_card(&mut source)?;
    let mut remaining = source.remaining_budget();
    let mut decompressed: Vec<DecompressedBlock> = Vec::new();
    let mut failed: BTreeMap<String, String> = BTreeMap::new();
    for block in &card.blocks {
        let key = block_key(block.meta.kind, block.meta.number);
        match decompress_block_docs(block, dictionaries, &mut remaining) {
            Ok(doc) => decompressed.push(doc),
            Err(error) => {
                failed.insert(key, format!("unreadable: {error}"));
            }
        }
    }
    let inputs: Vec<BlockTextInput<'_>> = decompressed
        .iter()
        .map(|b| BlockTextInput {
            kind: b.kind,
            number: b.number,
            name: &b.name,
            title: b.title.as_deref(),
            comment: b.comment.as_deref(),
            non_retain: b.non_retain,
            ident_es: b.ident_es.as_deref(),
            block_interface: b.block_interface.as_deref(),
            line_comments: b.line_comments.iter().map(Vec::as_slice).collect(),
            ident_container: b.ident_container.as_deref(),
            networks: b.networks.iter().map(|(k, v)| (*k, v.as_slice())).collect(),
            nw_titles: b
                .nw_titles
                .iter()
                .map(|(k, v)| (*k, v.as_slice()))
                .collect(),
            nw_comments: b
                .nw_comments
                .iter()
                .map(|(k, v)| (*k, v.as_slice()))
                .collect(),
        })
        .collect();
    let lookup: BTreeMap<&str, BlockTextInput<'_>> = inputs
        .iter()
        .map(|input| (input.name, input.clone()))
        .collect();
    let mut by_key: BTreeMap<String, BlockSnapshot> = BTreeMap::new();
    for (b, input) in decompressed.iter().zip(inputs.iter()) {
        let key = block_key(b.kind, b.number);
        let (text, gap_reason) = match render_block(input, &lookup) {
            Ok(rendered) => {
                let gap = gap_reason_for(
                    rendered.protected,
                    &rendered.unrendered_networks,
                    rendered.unknowns,
                    &rendered.text,
                );
                (Some(rendered.text), gap)
            }
            Err(error) => (None, Some(format!("render failed: {error}"))),
        };
        by_key.insert(
            key.clone(),
            BlockSnapshot {
                key,
                kind: b.kind,
                number: b.number,
                name: b.name.clone(),
                text,
                gap_reason,
            },
        );
    }
    for block in &card.blocks {
        let key = block_key(block.meta.kind, block.meta.number);
        if let Some(reason) = failed.get(&key) {
            by_key.insert(
                key.clone(),
                BlockSnapshot {
                    key,
                    kind: block.meta.kind,
                    number: block.meta.number,
                    name: block.meta.name.clone(),
                    text: None,
                    gap_reason: Some(reason.clone()),
                },
            );
        }
    }
    let (table, tags_failed) = read_tag_table(&mut source, dictionaries)?;
    Ok(Snapshot {
        blocks: by_key.into_values().collect(),
        tags: table.rows,
        tags_failed,
    })
}

/// Remove `//...` and `(*...*)` comments while respecting `'...'` and `"..."` strings.
fn strip_comments(text: &str) -> String {
    let mut lines = Vec::new();
    let mut in_block = false;
    for line in text.lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut out = String::with_capacity(line.len());
        let mut quote: Option<char> = None;
        let mut i = 0;
        while i < chars.len() {
            let ch = chars[i];
            if in_block {
                if ch == '*' && chars.get(i + 1) == Some(&')') {
                    in_block = false;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if let Some(q) = quote {
                out.push(ch);
                if ch == q {
                    quote = None;
                }
                i += 1;
                continue;
            }
            if ch == '\'' || ch == '"' {
                quote = Some(ch);
                out.push(ch);
                i += 1;
            } else if ch == '/' && chars.get(i + 1) == Some(&'/') {
                break;
            } else if ch == '(' && chars.get(i + 1) == Some(&'*') {
                in_block = true;
                i += 2;
            } else {
                out.push(ch);
                i += 1;
            }
        }
        let trimmed = out.trim_end();
        if !trimmed.trim().is_empty() {
            lines.push(trimmed.to_owned());
        }
    }
    lines.join("\n")
}

/// Drop `:= ...;` start-value assignment lines inside a DB's `BEGIN..END_DATA_BLOCK` body.
fn strip_db_start_values(text: &str) -> String {
    let mut out = Vec::new();
    let mut in_begin = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "BEGIN" {
            in_begin = true;
            out.push(line);
            continue;
        }
        if trimmed == "END_DATA_BLOCK" {
            in_begin = false;
            out.push(line);
            continue;
        }
        if in_begin && trimmed.contains(" := ") && trimmed.ends_with(';') {
            continue;
        }
        out.push(line);
    }
    out.join("\n")
}

/// Replace the quoted block name on the header line so pure renames compare the body cleanly.
fn without_header_name(text: &str) -> String {
    let mut lines = text.lines();
    let Some(first) = lines.next() else {
        return String::new();
    };
    let rest: Vec<&str> = lines.collect();
    let normalized = if let Some(start) = first.find('"')
        && let Some(rel_end) = first[start + 1..].find('"')
    {
        let end = start + 1 + rel_end;
        format!("{}\"\"{}", &first[..start], &first[end + 1..])
    } else {
        first.to_owned()
    };
    if rest.is_empty() {
        normalized
    } else {
        format!("{normalized}\n{}", rest.join("\n"))
    }
}

fn classify_pair(a: &BlockSnapshot, b: &BlockSnapshot) -> (BlockClass, Option<String>) {
    if a.gap_reason.is_some() || b.gap_reason.is_some() {
        let mut parts = Vec::new();
        if let Some(r) = &a.gap_reason {
            parts.push(format!("A: {r}"));
        }
        if let Some(r) = &b.gap_reason {
            parts.push(format!("B: {r}"));
        }
        // The same gaps on both sides and another text around them: a proven difference.
        if a.gap_reason == b.gap_reason
            && let (Some(text_a), Some(text_b)) = (&a.text, &b.text)
            && without_header_name(text_a) != without_header_name(text_b)
        {
            parts.push("the readable part differs".to_owned());
            return (BlockClass::CodeDiffers, Some(parts.join("; ")));
        }
        return (BlockClass::NotComparable, Some(parts.join("; ")));
    }
    let text_a = a.text.as_deref().unwrap_or("");
    let text_b = b.text.as_deref().unwrap_or("");
    let mut meta_notes = Vec::new();
    if a.number != b.number {
        meta_notes.push(format!("number changed: {} -> {}", a.number, b.number));
    }
    if a.name != b.name {
        meta_notes.push(format!("name changed: {} -> {}", a.name, b.name));
    }
    let body_same = if a.name != b.name {
        without_header_name(text_a) == without_header_name(text_b)
    } else {
        text_a == text_b
    };
    if !meta_notes.is_empty() {
        let note = meta_notes.join("; ");
        return if body_same {
            (BlockClass::NameOrNumberDiffers, Some(note))
        } else {
            (
                BlockClass::CodeDiffers,
                Some(format!("{note}; text also differs")),
            )
        };
    }
    if text_a == text_b {
        return (BlockClass::Equal, None);
    }
    if a.kind == BlockKind::Db && strip_db_start_values(text_a) == strip_db_start_values(text_b) {
        return (BlockClass::StartValuesOnly, None);
    }
    if strip_comments(text_a) == strip_comments(text_b) {
        return (BlockClass::CommentsOnly, None);
    }
    (BlockClass::CodeDiffers, None)
}

fn match_blocks<'a>(
    a_blocks: &'a [BlockSnapshot],
    b_blocks: &'a [BlockSnapshot],
) -> Vec<(Option<&'a BlockSnapshot>, Option<&'a BlockSnapshot>)> {
    let mut a_by_id: BTreeMap<(BlockKind, u32), &'a BlockSnapshot> = BTreeMap::new();
    let mut b_by_id: BTreeMap<(BlockKind, u32), &'a BlockSnapshot> = BTreeMap::new();
    for b in a_blocks {
        a_by_id.insert((b.kind, b.number), b);
    }
    for b in b_blocks {
        b_by_id.insert((b.kind, b.number), b);
    }
    let mut pairs = Vec::new();
    let mut used_a = BTreeSet::new();
    let mut used_b = BTreeSet::new();
    for (id, a) in &a_by_id {
        if let Some(b) = b_by_id.get(id) {
            pairs.push((Some(*a), Some(*b)));
            used_a.insert(*id);
            used_b.insert(*id);
        }
    }
    // Second pass: pair unmatched blocks with a unique same-(kind, name) match as renumbered.
    let mut a_unmatched: BTreeMap<(BlockKind, &str), Vec<&'a BlockSnapshot>> = BTreeMap::new();
    let mut b_unmatched: BTreeMap<(BlockKind, &str), Vec<&'a BlockSnapshot>> = BTreeMap::new();
    for (id, a) in &a_by_id {
        if !used_a.contains(id) {
            a_unmatched
                .entry((a.kind, a.name.as_str()))
                .or_default()
                .push(*a);
        }
    }
    for (id, b) in &b_by_id {
        if !used_b.contains(id) {
            b_unmatched
                .entry((b.kind, b.name.as_str()))
                .or_default()
                .push(*b);
        }
    }
    for (key, list_a) in &a_unmatched {
        if list_a.len() == 1
            && let Some(list_b) = b_unmatched.get(key)
            && list_b.len() == 1
        {
            let a = list_a[0];
            let b = list_b[0];
            pairs.push((Some(a), Some(b)));
            used_a.insert((a.kind, a.number));
            used_b.insert((b.kind, b.number));
        }
    }
    for (id, a) in &a_by_id {
        if !used_a.contains(id) {
            pairs.push((Some(*a), None));
        }
    }
    for (id, b) in &b_by_id {
        if !used_b.contains(id) {
            pairs.push((None, Some(*b)));
        }
    }
    pairs.sort_by(|(a1, b1), (a2, b2)| {
        let k1 = a1.or(*b1).map(|x| (x.kind, x.number));
        let k2 = a2.or(*b2).map(|x| (x.kind, x.number));
        k1.cmp(&k2)
    });
    pairs
}

fn tag_fields_diff(a: &TagRow, b: &TagRow) -> Vec<String> {
    let mut fields = Vec::new();
    if a.name != b.name {
        fields.push("name".to_owned());
    }
    if a.effective_type() != b.effective_type() {
        fields.push("type".to_owned());
    }
    if a.address != b.address {
        fields.push("address".to_owned());
    }
    let mut ca = a.comments.clone();
    let mut cb = b.comments.clone();
    ca.sort();
    cb.sort();
    if ca != cb {
        fields.push("comment".to_owned());
    }
    fields
}

fn compare_tags(a: &[TagRow], b: &[TagRow], failed_a: usize, failed_b: usize) -> TagDiffReport {
    let mut report = TagDiffReport {
        failed_a,
        failed_b,
        ..Default::default()
    };
    let mut a_by_name: BTreeMap<&str, &TagRow> = BTreeMap::new();
    let mut b_by_name: BTreeMap<&str, &TagRow> = BTreeMap::new();
    for row in a {
        a_by_name.insert(&row.name, row);
    }
    for row in b {
        b_by_name.insert(&row.name, row);
    }
    let mut used_a = BTreeSet::new();
    let mut used_b = BTreeSet::new();
    for (name, ra) in &a_by_name {
        if let Some(rb) = b_by_name.get(name) {
            used_a.insert(*name);
            used_b.insert(*name);
            let fields = tag_fields_diff(ra, rb);
            if fields.is_empty() {
                report.equal += 1;
            } else {
                report.changed.push(TagChange {
                    name: (*name).to_owned(),
                    name_b: None,
                    fields,
                });
            }
        }
    }
    // Pair unmatched tags with a unique same-(address, type) match as renamed.
    let mut a_addr: BTreeMap<(&str, &str), Vec<&TagRow>> = BTreeMap::new();
    let mut b_addr: BTreeMap<(&str, &str), Vec<&TagRow>> = BTreeMap::new();
    for (name, ra) in &a_by_name {
        if !used_a.contains(name) && !ra.address.is_empty() {
            a_addr
                .entry((ra.address.as_str(), ra.effective_type()))
                .or_default()
                .push(*ra);
        }
    }
    for (name, rb) in &b_by_name {
        if !used_b.contains(name) && !rb.address.is_empty() {
            b_addr
                .entry((rb.address.as_str(), rb.effective_type()))
                .or_default()
                .push(*rb);
        }
    }
    for (key, la) in &a_addr {
        if la.len() == 1
            && let Some(lb) = b_addr.get(key)
            && lb.len() == 1
        {
            let (ra, rb) = (la[0], lb[0]);
            used_a.insert(ra.name.as_str());
            used_b.insert(rb.name.as_str());
            report.changed.push(TagChange {
                name: ra.name.clone(),
                name_b: Some(rb.name.clone()),
                fields: tag_fields_diff(ra, rb),
            });
        }
    }
    for name in a_by_name.keys() {
        if !used_a.contains(name) {
            report.removed.push((*name).to_owned());
        }
    }
    for name in b_by_name.keys() {
        if !used_b.contains(name) {
            report.added.push((*name).to_owned());
        }
    }
    report.changed.sort_by(|x, y| x.name.cmp(&y.name));
    report
}

pub(crate) fn compare_snapshots(a: &Snapshot, b: &Snapshot) -> Report {
    let mut counts = Counts::default();
    let mut blocks = Vec::new();
    for (ba, bb) in match_blocks(&a.blocks, &b.blocks) {
        match (ba, bb) {
            (Some(sa), Some(sb)) => {
                let (class, detail) = classify_pair(sa, sb);
                match class {
                    BlockClass::Equal => counts.equal += 1,
                    BlockClass::CodeDiffers => counts.code_differs += 1,
                    BlockClass::StartValuesOnly => counts.start_values_only += 1,
                    BlockClass::CommentsOnly => counts.comments_only += 1,
                    BlockClass::NameOrNumberDiffers => counts.name_or_number_differs += 1,
                    BlockClass::NotComparable => counts.not_comparable += 1,
                    BlockClass::OnlyInA | BlockClass::OnlyInB => {}
                }
                blocks.push(BlockDiff {
                    class,
                    block: sa.key.clone(),
                    block_b: (sa.key != sb.key).then(|| sb.key.clone()),
                    name: sa.name.clone(),
                    name_b: (sa.name != sb.name).then(|| sb.name.clone()),
                    detail,
                });
            }
            (Some(sa), None) => {
                counts.only_in_a += 1;
                blocks.push(BlockDiff {
                    class: BlockClass::OnlyInA,
                    block: sa.key.clone(),
                    block_b: None,
                    name: sa.name.clone(),
                    name_b: None,
                    detail: None,
                });
            }
            (None, Some(sb)) => {
                counts.only_in_b += 1;
                blocks.push(BlockDiff {
                    class: BlockClass::OnlyInB,
                    block: sb.key.clone(),
                    block_b: None,
                    name: sb.name.clone(),
                    name_b: None,
                    detail: None,
                });
            }
            (None, None) => {}
        }
    }
    let tags = compare_tags(&a.tags, &b.tags, a.tags_failed, b.tags_failed);
    let differs = counts.code_differs > 0
        || counts.start_values_only > 0
        || counts.comments_only > 0
        || counts.name_or_number_differs > 0
        || counts.only_in_a > 0
        || counts.only_in_b > 0
        || tags.differs();
    Report {
        differs,
        counts,
        blocks,
        tags,
    }
}

fn find_block_pair<'a>(
    a: &'a Snapshot,
    b: &'a Snapshot,
    selector: &str,
) -> Option<(Option<&'a BlockSnapshot>, Option<&'a BlockSnapshot>)> {
    let pairs = match_blocks(&a.blocks, &b.blocks);
    let needle = selector.trim();
    pairs.into_iter().find(|(ba, bb)| {
        let matches = |s: &BlockSnapshot| {
            s.key.eq_ignore_ascii_case(needle) || s.name.eq_ignore_ascii_case(needle)
        };
        ba.is_some_and(matches) || bb.is_some_and(matches)
    })
}

fn format_text_report(report: &Report) -> String {
    let mut out = String::new();
    let c = &report.counts;
    let _ = writeln!(
        out,
        "blocks: {} equal, {} code/text differs, {} only start values differ, {} only comments differ, {} name or number differs, {} only in A, {} only in B, {} not comparable",
        c.equal,
        c.code_differs,
        c.start_values_only,
        c.comments_only,
        c.name_or_number_differs,
        c.only_in_a,
        c.only_in_b,
        c.not_comparable
    );
    for b in &report.blocks {
        if b.class == BlockClass::Equal {
            continue;
        }
        let id = match &b.block_b {
            Some(bb) => format!("{} -> {bb}", b.block),
            None => b.block.clone(),
        };
        let nm = match &b.name_b {
            Some(nb) => format!("{} -> {nb}", b.name),
            None => b.name.clone(),
        };
        match &b.detail {
            Some(d) => {
                let _ = writeln!(out, "  {:<25} {id} {nm} ({d})", b.class.label());
            }
            None => {
                let _ = writeln!(out, "  {:<25} {id} {nm}", b.class.label());
            }
        }
    }
    let t = &report.tags;
    let _ = writeln!(
        out,
        "tags: {} equal, {} added, {} removed, {} changed",
        t.equal,
        t.added.len(),
        t.removed.len(),
        t.changed.len()
    );
    if t.failed_a > 0 || t.failed_b > 0 {
        let _ = writeln!(
            out,
            "  tag entries unreadable: A {}, B {}",
            t.failed_a, t.failed_b
        );
    }
    for name in &t.added {
        let _ = writeln!(out, "  added tag                 {name}");
    }
    for name in &t.removed {
        let _ = writeln!(out, "  removed tag               {name}");
    }
    for ch in &t.changed {
        let label = match &ch.name_b {
            Some(nb) => format!("{} -> {nb}", ch.name),
            None => ch.name.clone(),
        };
        let _ = writeln!(
            out,
            "  changed tag               {label} ({})",
            ch.fields.join(", ")
        );
    }
    if !report.differs {
        if c.not_comparable > 0 {
            let _ = writeln!(
                out,
                "no difference in what was compared; not comparable: {}",
                c.not_comparable
            );
        } else {
            let _ = writeln!(out, "no difference");
        }
    }
    out
}

/// Run `sclbench card diff A B [--json] [--text BLOCK] [--dicts DIR]`.
pub fn run(
    a: &Path,
    b: &Path,
    json: bool,
    text_block: Option<&str>,
    dicts: Option<&Path>,
) -> Result<(), Failure> {
    let dictionaries = load_dictionaries(dicts)?;
    let snap_a = load_snapshot(a, &dictionaries.dictionaries)?;
    let snap_b = load_snapshot(b, &dictionaries.dictionaries)?;
    if let Some(selector) = text_block {
        let Some((ba, bb)) = find_block_pair(&snap_a, &snap_b, selector) else {
            return Err(Failure::input(format!("{selector}: no such block")));
        };
        let label_a = ba.map_or("(absent)".to_owned(), |s| format!("A/{} {}", s.key, s.name));
        let label_b = bb.map_or("(absent)".to_owned(), |s| format!("B/{} {}", s.key, s.name));
        let text_a = ba.and_then(|s| s.text.as_deref()).unwrap_or("");
        let text_b = bb.and_then(|s| s.text.as_deref()).unwrap_or("");
        let differs = match (ba, bb) {
            (Some(sa), Some(sb)) => sa.text != sb.text || sa.gap_reason != sb.gap_reason,
            _ => true,
        };
        let diff = TextDiff::from_lines(text_a, text_b)
            .unified_diff()
            .context_radius(3)
            .header(&label_a, &label_b)
            .to_string();
        if diff.is_empty() {
            outln!("--- {label_a}")?;
            outln!("+++ {label_b}")?;
            outln!("(no text difference)")?;
        } else {
            out!("{diff}")?;
        }
        return if differs {
            Err(Failure::input_reported())
        } else {
            Ok(())
        };
    }
    let report = compare_snapshots(&snap_a, &snap_b);
    if json {
        let text = serde_json::to_string_pretty(&report)
            .map_err(|error| Failure::input(format!("cannot write JSON: {error}")))?;
        outln!("{text}")?;
    } else {
        out!("{}", format_text_report(&report))?;
    }
    if report.differs {
        Err(Failure::input_reported())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blk(kind: BlockKind, number: u32, name: &str, text: &str) -> BlockSnapshot {
        BlockSnapshot {
            key: block_key(kind, number),
            kind,
            number,
            name: name.to_owned(),
            text: Some(text.to_owned()),
            gap_reason: None,
        }
    }

    fn tag(name: &str, addr: &str, ty: &str, comment: &str) -> TagRow {
        TagRow {
            name: name.to_owned(),
            area: sclbench_s7card::TagArea::Input,
            byte: None,
            bit: None,
            address: addr.to_owned(),
            data_type: Some(ty.to_owned()),
            width: ty.to_ascii_uppercase(),
            comments: if comment.is_empty() {
                Vec::new()
            } else {
                vec![("en-US".to_owned(), comment.to_owned())]
            },
            malformed: false,
        }
    }

    fn snap(blocks: Vec<BlockSnapshot>, tags: Vec<TagRow>) -> Snapshot {
        Snapshot {
            blocks,
            tags,
            tags_failed: 0,
        }
    }

    #[test]
    fn classifies_all_block_classes_and_never_calls_gaps_equal() {
        let a = snap(
            vec![
                blk(
                    BlockKind::Fc,
                    1,
                    "Eq",
                    "FUNCTION \"Eq\" : Void\nBEGIN\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Fc,
                    2,
                    "Code",
                    "FUNCTION \"Code\" : Void\nBEGIN\n  a := 1;\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Db,
                    3,
                    "Cfg",
                    "DATA_BLOCK \"Cfg\"\nBEGIN\n  x := 1;\nEND_DATA_BLOCK",
                ),
                blk(
                    BlockKind::Fc,
                    4,
                    "Cmt",
                    "FUNCTION \"Cmt\" : Void\nBEGIN\n  a := 1; // old\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Fc,
                    5,
                    "OldName",
                    "FUNCTION \"OldName\" : Void\nBEGIN\n  a := 1;\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Fc,
                    6,
                    "Moved",
                    "FUNCTION \"Moved\" : Void\nBEGIN\n  a := 1;\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Fc,
                    7,
                    "Gone",
                    "FUNCTION \"Gone\" : Void\nBEGIN\nEND_FUNCTION",
                ),
                BlockSnapshot {
                    key: "FC9".to_owned(),
                    kind: BlockKind::Fc,
                    number: 9,
                    name: "Gap".to_owned(),
                    text: Some("??".to_owned()),
                    gap_reason: Some("1 unknown line(s)".to_owned()),
                },
            ],
            Vec::new(),
        );
        let b = snap(
            vec![
                blk(
                    BlockKind::Fc,
                    1,
                    "Eq",
                    "FUNCTION \"Eq\" : Void\nBEGIN\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Fc,
                    2,
                    "Code",
                    "FUNCTION \"Code\" : Void\nBEGIN\n  a := 2;\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Db,
                    3,
                    "Cfg",
                    "DATA_BLOCK \"Cfg\"\nBEGIN\n  x := 9;\nEND_DATA_BLOCK",
                ),
                blk(
                    BlockKind::Fc,
                    4,
                    "Cmt",
                    "FUNCTION \"Cmt\" : Void\nBEGIN\n  a := 1; // new\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Fc,
                    5,
                    "NewName",
                    "FUNCTION \"NewName\" : Void\nBEGIN\n  a := 1;\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Fc,
                    16,
                    "Moved",
                    "FUNCTION \"Moved\" : Void\nBEGIN\n  a := 1;\nEND_FUNCTION",
                ),
                blk(
                    BlockKind::Fc,
                    8,
                    "Added",
                    "FUNCTION \"Added\" : Void\nBEGIN\nEND_FUNCTION",
                ),
                BlockSnapshot {
                    key: "FC9".to_owned(),
                    kind: BlockKind::Fc,
                    number: 9,
                    name: "Gap".to_owned(),
                    text: Some("??".to_owned()),
                    gap_reason: Some("1 unknown line(s)".to_owned()),
                },
            ],
            Vec::new(),
        );
        let r = compare_snapshots(&a, &b);
        assert!(r.differs);
        assert_eq!(r.counts.equal, 1);
        assert_eq!(r.counts.code_differs, 1);
        assert_eq!(r.counts.start_values_only, 1);
        assert_eq!(r.counts.comments_only, 1);
        assert_eq!(r.counts.name_or_number_differs, 2);
        assert_eq!(r.counts.only_in_a, 1);
        assert_eq!(r.counts.only_in_b, 1);
        assert_eq!(r.counts.not_comparable, 1);
    }

    #[test]
    fn identical_with_only_gaps_does_not_report_differs() {
        let g = BlockSnapshot {
            key: "FB1".to_owned(),
            kind: BlockKind::Fb,
            number: 1,
            name: "Prot".to_owned(),
            text: Some("// protected".to_owned()),
            gap_reason: Some("know-how protected".to_owned()),
        };
        let r = compare_snapshots(
            &snap(vec![g.clone()], Vec::new()),
            &snap(vec![g], Vec::new()),
        );
        assert!(!r.differs);
        assert_eq!(r.counts.equal, 0);
        assert_eq!(r.counts.not_comparable, 1);
        assert!(format_text_report(&r).contains("not comparable: 1"));
    }

    #[test]
    fn compares_tags_by_name_and_detects_rename_at_same_address() {
        let a = snap(
            Vec::new(),
            vec![
                tag("Same", "%I0.0", "Bool", "ok"),
                tag("Removed", "%I0.1", "Bool", ""),
                tag("ChgAddr", "%I0.2", "Bool", "c"),
                tag("ChgType", "%MW10", "Int", "c"),
                tag("ChgCmt", "%M0.0", "Bool", "old"),
                tag("OldTag", "%Q0.0", "Bool", "out"),
            ],
        );
        let b = snap(
            Vec::new(),
            vec![
                tag("Same", "%I0.0", "Bool", "ok"),
                tag("Added", "%I0.9", "Bool", ""),
                tag("ChgAddr", "%I0.3", "Bool", "c"),
                tag("ChgType", "%MW10", "Word", "c"),
                tag("ChgCmt", "%M0.0", "Bool", "new"),
                tag("NewTag", "%Q0.0", "Bool", "out"),
            ],
        );
        let r = compare_snapshots(&a, &b);
        assert!(r.differs);
        assert_eq!(r.tags.equal, 1);
        assert_eq!(r.tags.added, vec!["Added"]);
        assert_eq!(r.tags.removed, vec!["Removed"]);
        assert_eq!(r.tags.changed.len(), 4);
        let by = |n: &str| r.tags.changed.iter().find(|c| c.name == n).unwrap();
        assert_eq!(by("ChgAddr").fields, vec!["address"]);
        assert_eq!(by("ChgType").fields, vec!["type"]);
        assert_eq!(by("ChgCmt").fields, vec!["comment"]);
        assert_eq!(by("OldTag").name_b.as_deref(), Some("NewTag"));
        assert_eq!(by("OldTag").fields, vec!["name"]);
    }

    #[test]
    fn same_gaps_with_another_readable_text_are_a_difference() {
        let gap = |text: &str| BlockSnapshot {
            gap_reason: Some("unrendered networks: LAD_CLASSIC 1".to_owned()),
            ..blk(BlockKind::Ob, 82, "Diag", text)
        };
        let class = |b: &BlockSnapshot| classify_pair(&gap("A\nL 1\n"), b).0;
        assert_eq!(class(&gap("A\nL 1\n")), BlockClass::NotComparable);
        assert_eq!(class(&gap("A\nL 2\n")), BlockClass::CodeDiffers);
        assert_eq!(
            class(&blk(BlockKind::Ob, 82, "Diag", "A\nL 2\n")),
            BlockClass::NotComparable
        );
    }
}
