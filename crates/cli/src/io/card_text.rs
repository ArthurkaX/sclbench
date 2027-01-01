//! `sclbench card text`: write DB, UDT, FB, FC and OB blocks of an S7-1500 /
//! PLCSIM Advanced OMSSTORE card (or `.img` file) as source text files.
//! The card is read only.

use crate::exit::Failure;
use crate::io::card::{CardSource, load_card, load_dictionaries, prepare_output, safe_name};
use sclbench_s7card::{
    AttributeValue, Block, BlockKind, BlockTextInput, Dictionaries, Language, render_block,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const ATTR_IDENT_ES: u16 = 0x9311;
const ATTR_NETWORKS: u16 = 0x9365;
const ATTR_BLOCK_INTERFACE: u16 = 0x9370;
const ATTR_COMPILER_SETTINGS: u16 = 0x9371;
const ATTR_LINE_COMMENTS: u16 = 0x9372;
const ATTR_IDENT_CONTAINER: u16 = 0x9417;
const ATTR_NW_COMMENTS: u16 = 0x9418;
const ATTR_NW_TITLES: u16 = 0x9419;
const ATTR_TITLE: u16 = 0xA13F;
const ATTR_BLOCK_COMMENT: u16 = 0xA140;

fn doc_limit(remaining: u64) -> usize {
    usize::try_from(remaining).unwrap_or(usize::MAX)
}

fn decompress_doc(
    block: &Block,
    doc: &sclbench_s7card::Document<'_>,
    dictionaries: &Dictionaries,
    remaining_budget: &mut u64,
) -> Result<Vec<u8>, String> {
    if *remaining_budget == 0 {
        return Err(format!(
            "card import budget exceeded: 0 bytes left before {}",
            doc.label()
        ));
    }
    let limit = doc_limit(*remaining_budget).min(dictionaries.limit());
    let bytes = block
        .decompress_with_limit(doc, dictionaries, limit)
        .map_err(|error| error.to_string())?;
    *remaining_budget = remaining_budget.saturating_sub(bytes.len() as u64);
    Ok(bytes)
}

pub(crate) struct DecompressedBlock {
    pub(crate) kind: BlockKind,
    pub(crate) number: u32,
    pub(crate) name: String,
    pub(crate) language: Language,
    pub(crate) title: Option<String>,
    pub(crate) comment: Option<String>,
    pub(crate) non_retain: bool,
    pub(crate) ident_es: Option<Vec<u8>>,
    pub(crate) block_interface: Option<Vec<u8>>,
    pub(crate) compiler_settings: Option<Vec<u8>>,
    pub(crate) line_comments: Vec<Vec<u8>>,
    pub(crate) ident_container: Option<Vec<u8>>,
    pub(crate) networks: Vec<(u64, Vec<u8>)>,
    pub(crate) nw_titles: Vec<(u64, Vec<u8>)>,
    pub(crate) nw_comments: Vec<(u64, Vec<u8>)>,
}

pub(crate) fn decompress_block_docs(
    block: &Block,
    dictionaries: &Dictionaries,
    remaining_budget: &mut u64,
) -> Result<DecompressedBlock, String> {
    let mut ident_es = None;
    let mut block_interface = None;
    let mut compiler_settings = None;
    let mut line_comments = Vec::new();
    let mut ident_container = None;
    let mut networks = Vec::new();
    let mut nw_titles = Vec::new();
    let mut nw_comments = Vec::new();
    let title = match block
        .body
        .attribute(ATTR_TITLE)
        .or_else(|| block.meta.attributes.iter().find(|a| a.id == ATTR_TITLE))
    {
        Some(attr) => match &attr.value {
            AttributeValue::TextArray(entries) => entries.first().map(|(_, s)| s.clone()),
            _ => None,
        },
        None => None,
    };
    let comment = block
        .body
        .attribute(ATTR_BLOCK_COMMENT)
        .or_else(|| {
            block
                .meta
                .attributes
                .iter()
                .find(|a| a.id == ATTR_BLOCK_COMMENT)
        })
        .and_then(|attr| match &attr.value {
            AttributeValue::TextArray(entries) => entries.first().map(|(_, s)| s.clone()),
            AttributeValue::Text(s) => Some(s.clone()),
            _ => None,
        });

    for doc in block.documents() {
        let key = doc.key.unwrap_or(0);
        match doc.attribute_id {
            ATTR_IDENT_ES => {
                ident_es = Some(decompress_doc(block, &doc, dictionaries, remaining_budget)?);
            }
            ATTR_BLOCK_INTERFACE => {
                block_interface =
                    Some(decompress_doc(block, &doc, dictionaries, remaining_budget)?);
            }
            ATTR_COMPILER_SETTINGS => {
                compiler_settings =
                    Some(decompress_doc(block, &doc, dictionaries, remaining_budget)?);
            }
            ATTR_LINE_COMMENTS => {
                line_comments.push(decompress_doc(block, &doc, dictionaries, remaining_budget)?);
            }
            ATTR_IDENT_CONTAINER => {
                ident_container =
                    Some(decompress_doc(block, &doc, dictionaries, remaining_budget)?);
            }
            ATTR_NETWORKS => {
                networks.push((
                    key,
                    decompress_doc(block, &doc, dictionaries, remaining_budget)?,
                ));
            }
            ATTR_NW_TITLES => {
                nw_titles.push((
                    key,
                    decompress_doc(block, &doc, dictionaries, remaining_budget)?,
                ));
            }
            ATTR_NW_COMMENTS => {
                nw_comments.push((
                    key,
                    decompress_doc(block, &doc, dictionaries, remaining_budget)?,
                ));
            }
            _ => {}
        }
    }

    Ok(DecompressedBlock {
        kind: block.meta.kind,
        number: block.meta.number,
        name: block.meta.name.clone(),
        language: block.meta.language,
        title,
        comment,
        non_retain: block.meta.non_retain(),
        ident_es,
        block_interface,
        compiler_settings,
        line_comments,
        ident_container,
        networks,
        nw_titles,
        nw_comments,
    })
}

/// Folder and file ending of a block's text; `scl`: the text is SCL though the block names another language.
pub(crate) fn extension_for(
    kind: BlockKind,
    language: Language,
    scl: bool,
) -> (&'static str, &'static str) {
    let scl = scl || language == Language::Scl;
    match kind {
        BlockKind::Db => ("DB", "db"),
        BlockKind::Udt => ("UDT", "udt"),
        BlockKind::Fb => ("FB", if scl { "scl" } else { "awl" }),
        BlockKind::Fc => ("FC", if scl { "scl" } else { "awl" }),
        BlockKind::Ob => ("OB", if scl { "scl" } else { "awl" }),
    }
}

/// `sclbench card text FOLDER|IMAGE OUT [--dicts DIR]`
pub fn text(folder: &Path, out: &Path, explicit_dicts: Option<&Path>) -> Result<(), Failure> {
    write_text(CardSource::open(folder)?, out, explicit_dicts, false, &[])
}

pub fn export(
    store: sclbench_db::card::CardStore,
    project: &Path,
    dir: Option<std::path::PathBuf>,
    dicts: Option<&Path>,
) -> Result<(), Failure> {
    let out = dir.unwrap_or_else(|| project.with_file_name("export"));
    let docs = store
        .documents()
        .map_err(|e| Failure::input(e.to_string()))?;
    write_text(
        crate::io::card::project::stored(store)?,
        &out,
        dicts,
        true,
        &docs,
    )
}

fn write_text(
    mut source: CardSource,
    out: &Path,
    explicit_dicts: Option<&Path>,
    index: bool,
    docs: &[sclbench_db::Document],
) -> Result<(), Failure> {
    let card = load_card(&mut source)?;
    if index && card.blocks.is_empty() {
        return Err(Failure::input(
            "S7-1500 card project: no supported blocks found",
        ));
    }
    let loaded = load_dictionaries(explicit_dicts)?;
    if loaded.dictionaries.is_empty() {
        return Err(Failure::input(format!(
            "no dictionaries in {}: put the XML dictionary files there (default is the card-dicts folder in the cache folder, beside sysif.txt)",
            loaded.dir.display()
        )));
    }
    prepare_output(out)?;

    let mut remaining_budget = source.remaining_budget();
    let mut decompressed = Vec::with_capacity(card.blocks.len());
    let mut failed = 0usize;
    for block in &card.blocks {
        match decompress_block_docs(block, &loaded.dictionaries, &mut remaining_budget) {
            Ok(b) => decompressed.push(b),
            Err(reason) => {
                failed += 1;
                eprintln!("{}: {reason}", block.label());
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
    let mut lookup: BTreeMap<&str, BlockTextInput<'_>> = BTreeMap::new();
    for input in &inputs {
        lookup.insert(input.name, input.clone());
    }

    let mut by_kind: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut total_unknowns = 0usize;
    let mut total_protected = 0usize;
    let mut total_multilingual = 0usize;
    let mut unrendered: BTreeMap<String, usize> = BTreeMap::new();
    let mut listing = String::from(
        "# S7-1500 card\n\nRecovered text for review. Protected content is unavailable. Check ?? markers and unrendered networks before use.\n\n",
    );
    let mut used_paths = BTreeSet::new();

    for (block, input) in decompressed.iter().zip(inputs.iter()) {
        let rendered = match render_block(input, &lookup) {
            Ok(r) => r,
            Err(error) => {
                failed += 1;
                eprintln!("{error}");
                continue;
            }
        };
        total_unknowns += rendered.unknowns;
        total_multilingual += rendered.multilingual_comments;
        if rendered.protected {
            total_protected += 1;
        }
        for (lang, count) in rendered.unrendered_networks {
            *unrendered.entry(lang).or_default() += count;
        }

        let (sub_dir, ext) = extension_for(block.kind, block.language, rendered.scl);
        let dir = out.join(sub_dir);
        fs::create_dir_all(&dir)
            .map_err(|error| Failure::input(format!("{}: {error}", dir.display())))?;
        let base = format!("{}_{}", input.number, safe_name(input.name));
        let mut file_name = format!("{base}.{ext}");
        let mut suffix = 2usize;
        while !used_paths.insert((sub_dir, file_name.clone())) {
            file_name = format!("{base}_{suffix}.{ext}");
            suffix += 1;
        }
        if index {
            listing.push_str(&format!(
                "- {} {} {:?} ({}) — `{sub_dir}/{file_name}`{}\n",
                input.kind,
                input.number,
                input.name,
                block.language,
                if rendered.protected {
                    " (protected)"
                } else {
                    ""
                }
            ));
        }
        let path = dir.join(file_name);
        fs::write(&path, rendered.text.as_bytes())
            .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
        *by_kind.entry(sub_dir).or_default() += 1;
    }

    if index {
        listing.push_str(&format!(
            "\n{total_unknowns} unknown lines, {total_protected} protected, {failed} failed.\n"
        ));
        if !docs.is_empty() {
            let placed = crate::project::export::place_documents(docs.to_vec());
            let docs_dir = out.join("docs");
            fs::create_dir_all(&docs_dir)
                .map_err(|error| Failure::input(format!("{}: {error}", docs_dir.display())))?;
            for item in &placed {
                let path = docs_dir.join(&item.document.file);
                fs::write(&path, item.text.as_bytes())
                    .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
            }
            let doc_entries: Vec<_> = placed.into_iter().map(|p| p.document).collect();
            listing.push_str(&crate::project::export::documents_md(&doc_entries));
        }
        fs::write(out.join("INDEX.md"), listing).map_err(|e| Failure::input(e.to_string()))?;
    }
    outln!(
        "wrote {} blocks (OB {}, FB {}, FC {}, DB {}, UDT {}) to {} ({} unknown lines, {} comments with more languages, {} protected, {} failed)",
        by_kind.values().sum::<usize>(),
        by_kind.get("OB").copied().unwrap_or(0),
        by_kind.get("FB").copied().unwrap_or(0),
        by_kind.get("FC").copied().unwrap_or(0),
        by_kind.get("DB").copied().unwrap_or(0),
        by_kind.get("UDT").copied().unwrap_or(0),
        out.display(),
        total_unknowns,
        total_multilingual,
        total_protected,
        failed
    )?;
    if !unrendered.is_empty() {
        let parts: Vec<String> = unrendered
            .iter()
            .map(|(lang, n)| format!("{lang} {n}"))
            .collect();
        outln!("unrendered networks: {}", parts.join(", "))?;
    }
    if failed > 0 {
        return Err(Failure::input(format!("{failed} blocks failed")));
    }
    Ok(())
}
