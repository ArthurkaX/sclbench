//! SimaticML (TIA Portal XML) of a card FB or OB whose networks are all
//! `LAD_CLASSIC`, SCL or empty. The decoded card documents go in, the XML text
//! comes out: no file system access and no guessing. Anything the rules do not
//! know refuses the whole block with a short reason.

mod interface;
mod ladder;
mod scl;
mod xml;

use crate::block::BlockKind;
use std::collections::BTreeMap;
use std::fmt;
use xml::{NodeOut, add, attr, check, child_elements, fail, fields, index, shape, text, with_doc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LadXmlError {
    pub network: Option<usize>,
    pub message: String,
}

impl LadXmlError {
    fn block(message: impl Into<String>) -> Self {
        Self {
            network: None,
            message: message.into(),
        }
    }

    fn network(mut self, network: usize) -> Self {
        if self.network.is_none() {
            self.network = Some(network);
        }
        self
    }
}

impl fmt::Display for LadXmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.network {
            Some(network) => write!(f, "network {network}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for LadXmlError {}

/// One decoded FB or OB of the card.
pub struct LadBlockInput<'a> {
    pub kind: BlockKind,
    pub number: u32,
    pub name: &'a str,
    /// `9311.xml`
    pub ident_es: &'a [u8],
    /// `9370.xml`
    pub block_interface: &'a [u8],
    /// `9417_*.xml`
    pub ident_container: &'a [u8],
    /// `9419_*.xml` documents
    pub titles: Vec<&'a [u8]>,
    /// `9365_*.xml` documents
    pub networks: Vec<&'a [u8]>,
}

/// A card FB whose interface a static R_TRIG member resolves against.
#[derive(Clone, Copy)]
pub struct LadTrigger<'a> {
    pub number: u32,
    pub interface: &'a [u8],
}

struct TitleEntry {
    language: String,
    text: String,
}

fn read_titles(titles: &[&[u8]]) -> Result<BTreeMap<String, Vec<TitleEntry>>, LadXmlError> {
    let mut result = BTreeMap::new();
    for bytes in titles {
        let (id, entries) = with_doc(bytes, "9419", |root| {
            check(root.tag_name().name() == "Comment", "unknown title")?;
            let id = attr(root, "RefID")?.to_owned();
            let mut entries = Vec::new();
            for entry in child_elements(root) {
                check(
                    entry.tag_name().name() == "DictEntry"
                        && child_elements(entry).next().is_none(),
                    "unknown localized text",
                )?;
                let language = attr(entry, "Language")?.to_owned();
                let text = entry
                    .children()
                    .filter(|c| c.is_text())
                    .filter_map(|c| c.text())
                    .collect::<String>();
                entries.push(TitleEntry { language, text });
            }
            Ok((id, entries))
        })?;
        check(!result.contains_key(&id), format!("duplicate RefID {id}"))?;
        result.insert(id, entries);
    }
    Ok(result)
}

/// The SimaticML of one card FB or OB whose networks are all `LAD_CLASSIC`,
/// SCL or empty. Refuses the block otherwise; writes no partial result.
pub fn render_lad_xml(
    input: &LadBlockInput<'_>,
    triggers: &[LadTrigger<'_>],
) -> Result<String, LadXmlError> {
    let family = match input.kind {
        BlockKind::Fb => "FB",
        BlockKind::Ob => "OB",
        _ => return fail("expected FB or OB directory"),
    };
    check(
        input.number > 0 && !input.name.is_empty(),
        "expected FB or OB directory",
    )?;
    let number = input.number.to_string();

    let (header_version, iec_check, secondary_type) = with_doc(input.ident_es, "9311", |meta| {
        let header = child_elements(meta)
            .find(|c| c.tag_name().name() == "HeaderData")
            .ok_or_else(|| LadXmlError::block("missing HeaderData"))?;
        shape(header, &[])?;
        fields(header, "Version")?;
        let header_version = attr(header, "Version")?.to_owned();
        let text_of = |name: &str| -> Result<&str, LadXmlError> {
            child_elements(meta)
                .find(|c| c.tag_name().name() == name)
                .and_then(|c| c.text())
                .map(str::trim)
                .ok_or_else(|| LadXmlError::block(format!("missing {name}")))
        };
        check(
            text_of("OnlySymbolicAccess")? == "True" && text_of("IsSystem")? == "False",
            "expected optimized user block",
        )?;
        let ob_type = if family == "OB" {
            let name = child_elements(meta)
                .find(|c| c.tag_name().name() == "OB_Constant")
                .and_then(|c| c.attribute("Name"))
                .ok_or_else(|| LadXmlError::block("missing OB type"))?;
            let secondary = match name {
                "OB_PostServo" => "PostServo",
                "OB_Main" => "ProgramCycle",
                "OB_Cyclic interrupt" => "CyclicInterrupt",
                _ => return fail("unsupported OB type"),
            };
            Some(secondary)
        } else {
            None
        };
        let iec = text_of("IecCheck")?.to_ascii_lowercase();
        Ok((header_version, iec, ob_type))
    })?;

    let mut document = NodeOut::new("Document");
    add(&mut document, "Engineering", &[("version", "V18")]);
    let block_tag = format!("SW.Blocks.{family}");
    let block = add(&mut document, &block_tag, &[("ID", "0")]);
    let attrs = add(block, "AttributeList", &[]);
    text(attrs, "HeaderVersion", header_version, &[]);
    with_doc(input.block_interface, "9370", |root| {
        interface::interface(attrs, root, family, triggers)
    })?;
    text(attrs, "IsIECCheckEnabled", iec_check, &[]);
    text(attrs, "MemoryLayout", "Optimized", &[]);
    text(attrs, "Name", input.name, &[]);
    add(attrs, "Namespace", &[]);
    text(attrs, "Number", number, &[]);
    text(attrs, "ProgrammingLanguage", "LAD", &[]);
    if let Some(secondary) = secondary_type {
        text(attrs, "SecondaryType", secondary, &[]);
    }
    text(attrs, "SetENOAutomatically", "false", &[]);
    let objects = add(block, "ObjectList", &[]);

    let mut titles = read_titles(&input.titles)?;
    struct NetMeta<'a> {
        bytes: &'a [u8],
        pos: usize,
        lang: String,
        refid: String,
    }
    let mut networks: Vec<NetMeta<'_>> = Vec::new();
    for bytes in &input.networks {
        let (pos, lang, refid) = with_doc(bytes, "9365", |net| {
            let pos_text = attr(net, "NetPos")?;
            let pos: usize = pos_text
                .parse()
                .map_err(|_| LadXmlError::block("unsupported network position"))?;
            Ok((
                pos,
                attr(net, "Lang")?.to_owned(),
                attr(net, "RefID")?.to_owned(),
            ))
        })?;
        networks.push(NetMeta {
            bytes,
            pos,
            lang,
            refid,
        });
    }
    networks.sort_by_key(|net| net.pos);
    check(
        networks.iter().any(|net| net.lang == "LAD_CLASSIC"),
        "missing LAD networks",
    )?;

    let mut next_id = 1u64;
    let mut oid = || {
        let value = format!("{next_id:X}");
        next_id += 1;
        value
    };
    with_doc(input.ident_container, "9417", |container| {
        let ids = index(child_elements(container), "RefId")?;
        for (index, meta) in networks.iter().enumerate() {
            let pos = index + 1;
            let result = with_doc(meta.bytes, "9365", |net| {
                fields(net, "Lang Mnemonic NetPos ProgrammingContext RefID")?;
                check(net.tag_name().name() == "Network", "unsupported network")?;
                check(
                    attr(net, "NetPos")? == pos.to_string()
                        && net.attribute("ProgrammingContext") == Some("Plain")
                        && net.attribute("Mnemonic") == Some("International"),
                    "unsupported network context or missing position",
                )?;
                let unit = add(
                    objects,
                    "SW.Blocks.CompileUnit",
                    &[("ID", &oid()), ("CompositionName", "CompileUnits")],
                );
                let attributes = add(unit, "AttributeList", &[]);
                let source = add(attributes, "NetworkSource", &[]);
                let language = match meta.lang.as_str() {
                    "LAD_CLASSIC" => {
                        ladder::ladder(source, net, &ids, &meta.refid)?;
                        "LAD"
                    }
                    "SCL" => {
                        scl::structured(source, net)?;
                        "SCL"
                    }
                    other => return fail(format!("unsupported language {other}")),
                };
                text(attributes, "ProgrammingLanguage", language, &[]);
                if let Some(entries) = titles.remove(&meta.refid) {
                    let group = add(
                        add(unit, "ObjectList", &[]),
                        "MultilingualText",
                        &[("ID", &oid()), ("CompositionName", "Title")],
                    );
                    let items = add(group, "ObjectList", &[]);
                    for entry in entries {
                        let obj = add(
                            items,
                            "MultilingualTextItem",
                            &[("ID", &oid()), ("CompositionName", "Items")],
                        );
                        let values = add(obj, "AttributeList", &[]);
                        text(values, "Culture", entry.language, &[]);
                        text(values, "Text", entry.text, &[]);
                    }
                }
                Ok(())
            });
            result.map_err(|error| error.network(pos))?;
        }
        Ok(())
    })?;
    check(titles.is_empty(), "unmatched title")?;

    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    document.write("", &mut out);
    out.push('\n');
    Ok(out)
}
