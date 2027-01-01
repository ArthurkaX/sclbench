//! `sclbench card`: invented OMSSTORE bytes, an invented dictionary and
//! invented XML documents. No real card data is used.

#[path = "../common/mod.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};

const DICT: &[u8] = b"<InventedDict><Entry>Alpha</Entry></InventedDict>";
const DICT_ID: &str = "be9711d3";

const DOC_IDENT: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0xf1, 0x4c, 0x01, 0x72, 0x5c,
    0x83, 0xf5, 0xed, 0x00, 0x12, 0x57, 0x03, 0x36,
];
const DOC_NET_A: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0xf1, 0x4b, 0x2d, 0x29, 0xcf,
    0x2f, 0xca, 0x56, 0xf0, 0x4b, 0xcc, 0x4d, 0xb5, 0x55, 0x72, 0x54, 0xd2, 0xb7, 0x03, 0x00, 0x41,
    0xef, 0x05, 0xf7,
];
const DOC_NET_B: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0xf1, 0x4b, 0x2d, 0x29, 0xcf,
    0x2f, 0xca, 0x56, 0xf0, 0x4b, 0xcc, 0x4d, 0xb5, 0x55, 0x72, 0x52, 0xd2, 0xb7, 0x03, 0x00, 0x41,
    0xf3, 0x05, 0xf8,
];

fn footer() -> Vec<u8> {
    let mut out = vec![0xaf, 0x20];
    out.extend_from_slice(&[0x5c; 32]);
    out
}

fn attr(id: u16, flags: u8, kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0xa3];
    out.extend_from_slice(&id.to_be_bytes());
    out.push(flags);
    out.push(kind);
    out.extend_from_slice(payload);
    out
}

fn text_attr(id: u16, text: &str) -> Vec<u8> {
    let mut payload = vec![text.len() as u8];
    payload.extend_from_slice(text.as_bytes());
    attr(id, 0, 0x15, &payload)
}

fn metadata_file(name: &str, number: u16, language: u16) -> Vec<u8> {
    let id = [0x00, 0x00, 0x00, number as u8];
    let mut object = vec![0xa6];
    object.extend_from_slice(&id);
    object.push(0x20);
    object.extend_from_slice(&text_attr(0x8169, name));
    object.extend_from_slice(&attr(0x9359, 0, 0x03, &number.to_be_bytes()));
    object.extend_from_slice(&attr(0x935b, 0, 0x03, &language.to_be_bytes()));
    object.extend(footer());
    object
}

fn body_file(number: u8) -> Vec<u8> {
    let mut object = vec![0xa6, 0x00, 0x00, 0x00, number, 0x00];
    let mut single = vec![0x00, DOC_IDENT.len() as u8];
    single.extend_from_slice(DOC_IDENT);
    object.extend_from_slice(&attr(0x9311, 0, 0x14, &single));

    let mut array = Vec::new();
    for (key, doc) in [(1u8, DOC_NET_A), (2u8, DOC_NET_B)] {
        array.push(key);
        array.push(0);
        array.push(doc.len() as u8);
        array.extend_from_slice(doc);
    }
    array.push(0);
    object.extend_from_slice(&attr(0x9365, 0x40, 0x14, &array));
    object.extend(footer());
    object
}

fn card_root() -> (PathBuf, PathBuf) {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = common::scratch(&format!("card-store-{number}"));
    let card = dir.join("Card");
    let store = card
        .join("SIMATIC_MC")
        .join("SIMATIC.S7S")
        .join("OMSSTORE")
        .join("00000A13");
    fs::create_dir_all(store.join("0")).unwrap();
    fs::create_dir_all(store.join("1")).unwrap();
    fs::write(
        store.join("0").join("00000001"),
        metadata_file("Demo", 7, 1),
    )
    .unwrap();
    fs::write(store.join("1").join("00000002"), body_file(7)).unwrap();
    (card, dir)
}

fn dict_dir(dir: &Path) -> PathBuf {
    let path = dir.join("dicts");
    fs::create_dir_all(&path).unwrap();
    let mut bytes = DICT.to_vec();
    bytes.push(b'\n');
    fs::write(path.join(format!("{DICT_ID}_Invented.xml")), bytes).unwrap();
    path
}

fn run(args: &[&str]) -> common::Ran {
    common::sclbench(args)
}

#[test]
fn list_without_dictionaries_names_blocks_and_says_where_they_go() {
    let (card, _) = card_root();
    let result = run(&["card", "list", card.to_str().unwrap()]);
    assert_eq!(result.code, 0, "{}{}", result.out, result.err);
    assert!(
        result.out.contains("FC 7 Demo STL 2 networks"),
        "{}",
        result.out
    );
    assert!(
        result
            .out
            .contains("1 blocks: OB 0, FB 0, FC 1, DB 0, UDT 0"),
        "{}",
        result.out
    );
    assert!(result.out.contains("no dictionaries"), "{}", result.out);
    assert!(result.out.contains("card-dicts"), "{}", result.out);
}

#[test]
fn list_with_dictionaries_checks_documents_and_json_has_the_fields() {
    let (card, dir) = card_root();
    let dicts = dict_dir(&dir);
    let result = run(&[
        "card",
        "list",
        card.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 0, "{}{}", result.out, result.err);
    assert!(
        result.out.contains("3 documents, 0 failed"),
        "{}",
        result.out
    );

    let json = run(&[
        "card",
        "list",
        card.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(json.code, 0, "{}{}", json.out, json.err);
    let value: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(value["blocks"][0]["kind"], "FC");
    assert_eq!(value["blocks"][0]["number"], 7);
    assert_eq!(value["blocks"][0]["name"], "Demo");
    assert_eq!(value["blocks"][0]["language"], "STL");
    assert_eq!(value["blocks"][0]["networks"], 2);
    assert_eq!(value["totals"]["documents"], 3);
}

#[test]
fn xml_writes_block_documents_and_never_writes_the_card() {
    let (card, dir) = card_root();
    let dicts = dict_dir(&dir);
    let out = dir.join("out");
    let store_file = card
        .join("SIMATIC_MC")
        .join("SIMATIC.S7S")
        .join("OMSSTORE")
        .join("00000A13")
        .join("1")
        .join("00000002");
    let before = fs::read(&store_file).unwrap();
    let result = run(&[
        "card",
        "xml",
        card.to_str().unwrap(),
        out.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 0, "{}{}", result.out, result.err);
    let block_dir = out.join("FC").join("7_Demo");
    assert_eq!(fs::read(block_dir.join("9311.xml")).unwrap(), b"<IdentES/>");
    assert_eq!(
        fs::read(block_dir.join("9365_1.xml")).unwrap(),
        b"<Network Name=\"A\"/>"
    );
    assert_eq!(
        fs::read(block_dir.join("9365_2.xml")).unwrap(),
        b"<Network Name=\"B\"/>"
    );
    assert_eq!(fs::read(&store_file).unwrap(), before);

    let nonempty = run(&[
        "card",
        "xml",
        card.to_str().unwrap(),
        out.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(nonempty.code, 1);
    assert!(nonempty.err.contains("new or empty"), "{}", nonempty.err);
}

#[test]
fn an_unknown_dictionary_error_names_block_and_document() {
    let (card, dir) = card_root();
    let dicts = dir.join("other-dicts");
    fs::create_dir_all(&dicts).unwrap();
    let other = b"<AnotherInventedDictionary/>";
    let id = sclbench_s7card::adler32(other);
    fs::write(dicts.join(format!("{id:08x}_Other.xml")), other).unwrap();
    let result = run(&[
        "card",
        "list",
        card.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 1);
    assert!(result.err.contains("FC 7 Demo"), "{}", result.err);
    assert!(result.err.contains("attribute 0x9311"), "{}", result.err);
    assert!(result.err.contains("0xbe9711d3"), "{}", result.err);
}

#[test]
fn xml_without_dictionaries_is_an_error() {
    let (card, dir) = card_root();
    let result = run(&[
        "card",
        "xml",
        card.to_str().unwrap(),
        dir.join("empty-out").to_str().unwrap(),
    ]);
    assert_eq!(result.code, 1);
    assert!(result.err.contains("no dictionaries"), "{}", result.err);
}

#[test]
fn block_names_cannot_escape_the_output_folder() {
    let dir = common::scratch("card-safe-name");
    let card = dir.join("Card");
    let store = card.join("OMSSTORE").join("00000A12");
    fs::create_dir_all(store.join("0")).unwrap();
    fs::create_dir_all(store.join("1")).unwrap();
    fs::write(
        store.join("0").join("00000001"),
        metadata_file("../Evil:Name?", 9, 4),
    )
    .unwrap();
    fs::write(store.join("1").join("00000002"), body_file(9)).unwrap();
    let dicts = dict_dir(&dir);
    let out = dir.join("out");
    let result = run(&[
        "card",
        "xml",
        card.to_str().unwrap(),
        out.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 0, "{}{}", result.out, result.err);
    let file = out.join("FB").join("9_.._Evil_Name_").join("9311.xml");
    assert!(file.is_file(), "{}", file.display());
    assert!(!dir.join("Evil_Name_").exists());
}

fn bad_net_b() -> Vec<u8> {
    let mut doc = DOC_NET_B.to_vec();
    doc[6..10].fill(0);
    doc
}

fn body_file_with_bad_doc(number: u8) -> Vec<u8> {
    let mut object = vec![0xa6, 0x00, 0x00, 0x00, number, 0x00];
    let mut single = vec![0x00, DOC_IDENT.len() as u8];
    single.extend_from_slice(DOC_IDENT);
    object.extend_from_slice(&attr(0x9311, 0, 0x14, &single));

    let mut array = Vec::new();
    let bad = bad_net_b();
    for (key, doc) in [(1u8, DOC_NET_A), (2u8, bad.as_slice())] {
        array.push(key);
        array.push(0);
        array.push(doc.len() as u8);
        array.extend_from_slice(doc);
    }
    array.push(0);
    object.extend_from_slice(&attr(0x9365, 0x40, 0x14, &array));
    object.extend(footer());
    object
}

#[test]
fn list_continues_naming_a_failed_document_and_exits_one() {
    let (card, dir) = card_root();
    let body = card
        .join("SIMATIC_MC")
        .join("SIMATIC.S7S")
        .join("OMSSTORE")
        .join("00000A13")
        .join("1")
        .join("00000002");
    fs::write(&body, body_file_with_bad_doc(7)).unwrap();
    let dicts = dict_dir(&dir);
    let result = run(&[
        "card",
        "list",
        card.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 1, "{}{}", result.out, result.err);
    assert!(
        result.out.contains("FC 7 Demo STL 2 networks"),
        "{}",
        result.out
    );
    assert!(
        result
            .out
            .contains("1 blocks: OB 0, FB 0, FC 1, DB 0, UDT 0"),
        "{}",
        result.out
    );
    assert!(
        result.out.contains("3 documents, 1 failed"),
        "{}",
        result.out
    );
    assert!(result.err.contains("FC 7 Demo"), "{}", result.err);
    assert!(
        result.err.contains("attribute 0x9365 key 2"),
        "{}",
        result.err
    );

    let json = run(&[
        "card",
        "list",
        card.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(json.code, 1);
    let value: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(value["totals"]["failed"], 1);
    assert_eq!(value["blocks"].as_array().unwrap().len(), 1);
    assert_eq!(value["failures"].as_array().unwrap().len(), 1);

    let out = dir.join("out");
    let xml = run(&[
        "card",
        "xml",
        card.to_str().unwrap(),
        out.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(xml.code, 1, "{}{}", xml.out, xml.err);
    let block_dir = out.join("FC").join("7_Demo");
    assert!(block_dir.join("9311.xml").is_file());
    assert!(block_dir.join("9365_1.xml").is_file());
    assert!(!block_dir.join("9365_2.xml").exists());
    assert!(xml.err.contains("FC 7 Demo"), "{}", xml.err);
    assert!(
        xml.out.contains("wrote 2 documents of 1 blocks"),
        "{}",
        xml.out
    );
}

#[test]
fn a_non_block_file_that_does_not_parse_is_counted_and_named() {
    let (card, dir) = card_root();
    let other = card
        .join("SIMATIC_MC")
        .join("SIMATIC.S7S")
        .join("OMSSTORE")
        .join("00000003")
        .join("0");
    fs::create_dir_all(&other).unwrap();
    fs::write(
        other.join("00000001"),
        [0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0x00],
    )
    .unwrap();
    let dicts = dict_dir(&dir);
    let result = run(&[
        "card",
        "list",
        card.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 1, "{}{}", result.out, result.err);
    assert!(
        result.out.contains("3 documents, 1 failed"),
        "{}",
        result.out
    );
    assert!(result.out.contains("FC 7 Demo"), "{}", result.out);
    assert!(result.err.contains("00000003/0/00000001"), "{}", result.err);
}

const IMG_BPS: usize = 512;
const IMG_TOTAL_SECTORS: usize = 200;
const IMG_RSVD: usize = 1;
const IMG_FATSZ: usize = 8;
const IMG_FIRST_DATA: usize = 9;
const IMG_LBA: usize = 1;
const IMG_PART_OFF: usize = IMG_LBA * IMG_BPS;
const IMG_FAT_OFF: usize = IMG_PART_OFF + IMG_RSVD * IMG_BPS;
const IMG_DATA_OFF: usize = IMG_PART_OFF + IMG_FIRST_DATA * IMG_BPS;
const IMG_CLUSTER_SIZE: usize = IMG_BPS;

#[derive(Clone)]
struct TestImage {
    bytes: Vec<u8>,
    file_clusters: std::collections::BTreeMap<String, u32>,
}

impl TestImage {
    fn build(files: &[(String, Vec<u8>)]) -> Self {
        let mut root: std::collections::BTreeMap<String, Node> = std::collections::BTreeMap::new();
        for (path, data) in files {
            let parts: Vec<&str> = path.split('/').collect();
            let mut node = &mut root;
            for part in &parts[..parts.len() - 1] {
                let next = node
                    .entry((*part).to_owned())
                    .or_insert_with(|| Node::Dir(Default::default()));
                let Node::Dir(children) = next else {
                    panic!("path component is both file and folder");
                };
                node = children;
            }
            node.insert(parts[parts.len() - 1].to_owned(), Node::File(data.clone()));
        }

        let mut builder = ImageBuilder {
            fat: vec![0u32; (IMG_FATSZ * IMG_BPS) / 4],
            clusters: vec![vec![0u8; IMG_CLUSTER_SIZE]],
            next_cluster: 3,
            file_clusters: std::collections::BTreeMap::new(),
            short_index: 1,
        };
        builder.fat[0] = 0x0fff_fff8;
        builder.fat[1] = 0x0fff_ffff;
        let root_bytes = builder.build_dir("", &root);
        builder.set_cluster(2, &root_bytes);
        builder.fat[2] = 0x0fff_ffff;

        let mut bytes = vec![0u8; (IMG_LBA + IMG_TOTAL_SECTORS) * IMG_BPS];
        bytes[510] = 0x55;
        bytes[511] = 0xaa;
        let pe = &mut bytes[446..462];
        pe[4] = 0x0b;
        pe[8..12].copy_from_slice(&(IMG_LBA as u32).to_le_bytes());
        pe[12..16].copy_from_slice(&(IMG_TOTAL_SECTORS as u32).to_le_bytes());

        let bpb = &mut bytes[IMG_PART_OFF..IMG_PART_OFF + IMG_BPS];
        bpb[0] = 0xeb;
        bpb[1] = 0x58;
        bpb[2] = 0x90;
        bpb[3..11].copy_from_slice(b"MSDOS5.0");
        bpb[11..13].copy_from_slice(&(IMG_BPS as u16).to_le_bytes());
        bpb[13] = 1;
        bpb[14..16].copy_from_slice(&(IMG_RSVD as u16).to_le_bytes());
        bpb[16] = 1;
        bpb[17..19].copy_from_slice(&0u16.to_le_bytes());
        bpb[19..21].copy_from_slice(&0u16.to_le_bytes());
        bpb[21] = 0xf8;
        bpb[22..24].copy_from_slice(&0u16.to_le_bytes());
        bpb[24..26].copy_from_slice(&63u16.to_le_bytes());
        bpb[26..28].copy_from_slice(&255u16.to_le_bytes());
        bpb[28..32].copy_from_slice(&0u32.to_le_bytes());
        bpb[32..36].copy_from_slice(&(IMG_TOTAL_SECTORS as u32).to_le_bytes());
        bpb[36..40].copy_from_slice(&(IMG_FATSZ as u32).to_le_bytes());
        bpb[44..48].copy_from_slice(&2u32.to_le_bytes());
        bpb[48..50].copy_from_slice(&1u16.to_le_bytes());
        bpb[50..52].copy_from_slice(&6u16.to_le_bytes());
        bpb[64] = 0x80;
        bpb[66] = 0x29;
        bpb[67..71].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        bpb[71..82].copy_from_slice(b"INVENTED   ");
        bpb[82..90].copy_from_slice(b"FAT32   ");
        bpb[510] = 0x55;
        bpb[511] = 0xaa;

        for (index, value) in builder.fat.iter().enumerate() {
            let offset = IMG_FAT_OFF + index * 4;
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (index, cluster) in builder.clusters.iter().enumerate() {
            let offset = IMG_DATA_OFF + index * IMG_CLUSTER_SIZE;
            bytes[offset..offset + IMG_CLUSTER_SIZE].copy_from_slice(cluster);
        }
        Self {
            bytes,
            file_clusters: builder.file_clusters,
        }
    }

    fn write(&self, dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, &self.bytes).unwrap();
        path
    }

    fn file_cluster(&self, path: &str) -> u32 {
        *self.file_clusters.get(path).unwrap()
    }

    fn set_fat(&mut self, cluster: u32, value: u32) {
        let offset = IMG_FAT_OFF + cluster as usize * 4;
        self.bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
}

enum Node {
    Dir(std::collections::BTreeMap<String, Node>),
    File(Vec<u8>),
}

struct ImageBuilder {
    fat: Vec<u32>,
    clusters: Vec<Vec<u8>>,
    next_cluster: u32,
    file_clusters: std::collections::BTreeMap<String, u32>,
    short_index: usize,
}

impl ImageBuilder {
    fn alloc_cluster(&mut self) -> u32 {
        let cluster = self.next_cluster;
        self.next_cluster += 1;
        assert!(
            cluster < 2 + ((IMG_TOTAL_SECTORS - IMG_FIRST_DATA) as u32),
            "test image is full"
        );
        self.clusters.push(vec![0u8; IMG_CLUSTER_SIZE]);
        cluster
    }

    fn set_cluster(&mut self, cluster: u32, data: &[u8]) {
        let index = cluster as usize - 2;
        self.clusters[index][..data.len()].copy_from_slice(data);
    }

    fn build_dir(
        &mut self,
        prefix: &str,
        children: &std::collections::BTreeMap<String, Node>,
    ) -> Vec<u8> {
        let mut raw = Vec::new();
        for (name, node) in children {
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let (is_dir, cluster, size) = match node {
                Node::Dir(children) => {
                    let cluster = self.alloc_cluster();
                    let data = self.build_dir(&path, children);
                    self.set_cluster(cluster, &data);
                    self.fat[cluster as usize] = 0x0fff_ffff;
                    (true, cluster, 0)
                }
                Node::File(data) => {
                    if data.is_empty() {
                        (false, 0, 0)
                    } else {
                        let count = data.len().div_ceil(IMG_CLUSTER_SIZE);
                        let first = self.alloc_cluster();
                        let mut current = first;
                        for index in 0..count {
                            if index > 0 {
                                let next = self.alloc_cluster();
                                self.fat[current as usize] = next;
                                current = next;
                            }
                            let start = index * IMG_CLUSTER_SIZE;
                            let end = (start + IMG_CLUSTER_SIZE).min(data.len());
                            let mut cluster = vec![0u8; IMG_CLUSTER_SIZE];
                            cluster[..end - start].copy_from_slice(&data[start..end]);
                            self.set_cluster(current, &cluster);
                        }
                        self.fat[current as usize] = 0x0fff_ffff;
                        self.file_clusters.insert(path, first);
                        (false, first, data.len() as u32)
                    }
                }
            };
            let short = format!("S{:07}", self.short_index);
            self.short_index += 1;
            raw.extend(lfn_entries(name, short.as_bytes(), is_dir, cluster, size));
        }
        raw.resize(IMG_CLUSTER_SIZE, 0);
        raw
    }
}

fn lfn_entries(name: &str, short8: &[u8], is_dir: bool, cluster: u32, size: u32) -> Vec<u8> {
    let mut short = [b' '; 11];
    short[..8].copy_from_slice(short8);
    let mut checksum = 0u8;
    for byte in short {
        checksum = ((checksum & 1) << 7)
            .wrapping_add(checksum >> 1)
            .wrapping_add(byte);
    }
    let units: Vec<u16> = name.encode_utf16().collect();
    let count = units.len().div_ceil(13).max(1);
    let mut raw = Vec::new();
    for seq in (1..=count).rev() {
        let mut entry = [0u8; 32];
        entry[0] = seq as u8 | if seq == count { 0x40 } else { 0 };
        let mut chunk = [0xffffu16; 13];
        let start = (seq - 1) * 13;
        let end = (start + 13).min(units.len());
        for (slot, unit) in units[start..end].iter().enumerate() {
            chunk[slot] = *unit;
        }
        if seq == count && end - start < 13 {
            chunk[end - start] = 0;
        }
        let mut put = |offset: usize, values: &[u16]| {
            for (i, value) in values.iter().enumerate() {
                entry[offset + i * 2..offset + i * 2 + 2].copy_from_slice(&value.to_le_bytes());
            }
        };
        put(1, &chunk[..5]);
        put(14, &chunk[5..11]);
        put(28, &chunk[11..13]);
        entry[11] = 0x0f;
        entry[13] = checksum;
        raw.extend_from_slice(&entry);
    }
    let mut entry = [0u8; 32];
    entry[..8].copy_from_slice(short8);
    entry[8..11].copy_from_slice(b"   ");
    entry[11] = if is_dir { 0x10 } else { 0x20 };
    entry[13] = checksum;
    entry[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
    entry[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
    entry[28..32].copy_from_slice(&size.to_le_bytes());
    raw.extend_from_slice(&entry);
    raw
}

fn image_files() -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "SIMATIC_MC/SIMATIC.S7S/OMSSTORE/00000A13/0/00000001".into(),
            metadata_file("Demo", 7, 1),
        ),
        (
            "SIMATIC_MC/SIMATIC.S7S/OMSSTORE/00000A13/1/00000002".into(),
            body_file(7),
        ),
    ]
}

#[test]
fn an_invented_fat32_image_lists_and_writes_the_same_card_as_the_folder() {
    let (card, dir) = card_root();
    let dicts = dict_dir(&dir);
    let image = TestImage::build(&image_files());
    let image_path = image.write(&dir, "card.img");

    let folder_json = run(&[
        "card",
        "list",
        card.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
        "--json",
    ]);
    let image_json = run(&[
        "card",
        "list",
        image_path.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(
        folder_json.code, 0,
        "{}{}",
        folder_json.out, folder_json.err
    );
    assert_eq!(image_json.code, 0, "{}{}", image_json.out, image_json.err);
    let folder_value: serde_json::Value = serde_json::from_str(&folder_json.out).unwrap();
    let image_value: serde_json::Value = serde_json::from_str(&image_json.out).unwrap();
    assert_eq!(folder_value["blocks"], image_value["blocks"]);
    assert_eq!(folder_value["totals"], image_value["totals"]);

    let out = dir.join("image-out");
    let xml = run(&[
        "card",
        "xml",
        image_path.to_str().unwrap(),
        out.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(xml.code, 0, "{}{}", xml.out, xml.err);
    let block_dir = out.join("FC").join("7_Demo");
    assert_eq!(fs::read(block_dir.join("9311.xml")).unwrap(), b"<IdentES/>");
    assert_eq!(
        fs::read(block_dir.join("9365_1.xml")).unwrap(),
        b"<Network Name=\"A\"/>"
    );
}

#[test]
fn a_card_over_the_import_budget_is_refused_before_reading() {
    let (card, _) = card_root();
    let huge = card
        .join("SIMATIC_MC")
        .join("SIMATIC.S7S")
        .join("OMSSTORE")
        .join("00000A13")
        .join("0")
        .join("00000002");
    fs::File::create(&huge)
        .unwrap()
        .set_len(300 * 1024 * 1024)
        .unwrap();
    let result = run(&["card", "list", card.to_str().unwrap()]);
    assert_eq!(result.code, 1, "{}{}", result.out, result.err);
    assert!(result.err.contains("card import budget"), "{}", result.err);
}

#[test]
fn damaged_fat_tables_are_typed_errors_not_hangs() {
    let dir = common::scratch("card-image-damage");
    let dicts = dict_dir(&dir);
    let files = image_files();
    let body_path = "SIMATIC_MC/SIMATIC.S7S/OMSSTORE/00000A13/1/00000002";
    let body = vec![0x41u8; 1024];
    let mut damaged_files = files;
    damaged_files[1].1 = body;
    let base = TestImage::build(&damaged_files);
    let cluster = base.file_cluster(body_path);

    let mut cluster_loop = base.clone();
    cluster_loop.set_fat(cluster, cluster);
    let loop_path = cluster_loop.write(&dir, "loop.img");
    let result = run(&[
        "card",
        "list",
        loop_path.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 1);
    assert!(result.err.contains("cluster loop"), "{}", result.err);

    let mut out_of_range = base.clone();
    out_of_range.set_fat(cluster, 500);
    let range_path = out_of_range.write(&dir, "range.img");
    let result = run(&[
        "card",
        "list",
        range_path.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 1);
    assert!(result.err.contains("out of range"), "{}", result.err);

    let mut truncated = base.clone();
    truncated.set_fat(cluster, 0x0fff_ffff);
    let trunc_path = truncated.write(&dir, "trunc.img");
    let result = run(&[
        "card",
        "list",
        trunc_path.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 1);
    assert!(result.err.contains("truncated file"), "{}", result.err);

    let mut dir_loop = base;
    dir_loop.set_fat(2, 2);
    let dir_path = dir_loop.write(&dir, "dir-loop.img");
    let result = run(&[
        "card",
        "list",
        dir_path.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 1);
    assert!(result.err.contains("cluster loop"), "{}", result.err);
}

const DOC_BI_FC: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0x71, 0xca, 0xc9, 0x4f, 0xce,
    0xf6, 0x04, 0xf2, 0x8b, 0xd2, 0x12, 0x93, 0x53, 0xed, 0x6c, 0x02, 0x12, 0x8b, 0x4a, 0x14, 0xbc,
    0x33, 0xf3, 0x52, 0x6c, 0x95, 0xc0, 0x52, 0xc1, 0xf9, 0xa5, 0x45, 0xc9, 0xa9, 0x4a, 0x20, 0x89,
    0xca, 0x9c, 0xfc, 0xc4, 0x14, 0x3b, 0x9b, 0xa0, 0xfc, 0xfc, 0x12, 0x05, 0x7d, 0xa0, 0x41, 0x70,
    0x91, 0xe0, 0xd2, 0x24, 0x90, 0xb6, 0x62, 0x14, 0xdd, 0x41, 0xa9, 0x25, 0xa5, 0x45, 0x79, 0xc1,
    0xa9, 0xc9, 0x25, 0x99, 0xf9, 0x79, 0xc8, 0xfa, 0x7d, 0x53, 0x73, 0x93, 0x52, 0x8b, 0x60, 0xb4,
    0x82, 0xa7, 0x8b, 0xad, 0x92, 0xa9, 0xa1, 0x92, 0x82, 0x5f, 0x62, 0x6e, 0x2a, 0x58, 0x57, 0x7c,
    0x58, 0x62, 0x8e, 0x92, 0x42, 0x48, 0x65, 0x01, 0x90, 0x1b, 0x96, 0x9f, 0x99, 0xa2, 0x04, 0xb6,
    0x0c, 0xa6, 0x0b, 0x61, 0xab, 0x3e, 0xc8, 0x32, 0x20, 0x85, 0xb0, 0x1d, 0x26, 0x82, 0xe6, 0x27,
    0x00, 0xfd, 0x89, 0x4d, 0x4f,
];
const DOC_BI_FB: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0x71, 0xca, 0xc9, 0x4f, 0xce,
    0xf6, 0x04, 0xf2, 0x8b, 0xd2, 0x12, 0x93, 0x53, 0xed, 0x6c, 0x02, 0x12, 0x8b, 0x4a, 0x14, 0xbc,
    0x33, 0xf3, 0x52, 0x6c, 0x95, 0xc0, 0x52, 0xc1, 0xf9, 0xa5, 0x45, 0xc9, 0xa9, 0x4a, 0x20, 0x89,
    0xca, 0x9c, 0xfc, 0xc4, 0x14, 0x3b, 0x9b, 0xa0, 0xfc, 0xfc, 0x12, 0x05, 0x7d, 0xa0, 0x41, 0x70,
    0x91, 0xe0, 0xd2, 0x24, 0x90, 0xb6, 0x62, 0x14, 0xdd, 0xc1, 0x25, 0x89, 0x25, 0x99, 0xc9, 0xc1,
    0xa9, 0xc9, 0x25, 0x99, 0xf9, 0x79, 0xe8, 0xfa, 0xed, 0x6c, 0x7c, 0x53, 0x73, 0x93, 0x52, 0x8b,
    0x14, 0x3c, 0x5d, 0x6c, 0x95, 0x4c, 0x0d, 0x95, 0x14, 0xfc, 0x12, 0x73, 0x53, 0x21, 0x7a, 0x52,
    0x95, 0x14, 0x42, 0x2a, 0x0b, 0x80, 0x1c, 0x35, 0x65, 0x63, 0x13, 0x6b, 0xdf, 0xca, 0xd0, 0x94,
    0x12, 0x30, 0x4b, 0x09, 0x6c, 0x27, 0x44, 0x33, 0xc2, 0x6a, 0x7d, 0x90, 0x8d, 0x40, 0x0a, 0xe1,
    0x04, 0x98, 0x08, 0x9a, 0xc7, 0x00, 0x08, 0x8a, 0x4d, 0x5a,
];
const DOC_BI_UDT: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0x71, 0xca, 0xc9, 0x4f, 0xce,
    0xf6, 0x04, 0xf2, 0x8b, 0xd2, 0x12, 0x93, 0x53, 0xed, 0x6c, 0x02, 0x12, 0x8b, 0x4a, 0x14, 0xbc,
    0x33, 0xf3, 0x52, 0x6c, 0x95, 0x5c, 0x12, 0x4b, 0x12, 0x43, 0x2a, 0x0b, 0x52, 0x83, 0xf3, 0x4b,
    0x8b, 0x92, 0x53, 0x95, 0x40, 0x72, 0x95, 0x39, 0xf9, 0x89, 0x29, 0x76, 0x36, 0x41, 0xf9, 0xf9,
    0x40, 0xad, 0xbe, 0xa9, 0xb9, 0x49, 0xa9, 0x45, 0x0a, 0x9e, 0x2e, 0xb6, 0x4a, 0xa6, 0x86, 0x4a,
    0x0a, 0x7e, 0x89, 0xb9, 0xa9, 0xb6, 0x4a, 0x61, 0x89, 0x39, 0xa5, 0xa9, 0x4a, 0x0a, 0x41, 0x20,
    0x51, 0x83, 0x0a, 0x03, 0x23, 0x03, 0x10, 0x30, 0x55, 0x52, 0xd0, 0x07, 0xda, 0x0c, 0xd1, 0xa6,
    0x0f, 0x37, 0x46, 0x1f, 0x64, 0x19, 0x90, 0x42, 0x73, 0x03, 0x00, 0x40, 0x04, 0x2f, 0xc6,
];
const DOC_BI_DB: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0x71, 0xca, 0xc9, 0x4f, 0xce,
    0xf6, 0x04, 0xf2, 0x8b, 0xd2, 0x12, 0x93, 0x53, 0xed, 0x6c, 0x02, 0x12, 0x8b, 0x4a, 0x14, 0xbc,
    0x33, 0xf3, 0x52, 0x6c, 0x95, 0xc2, 0x12, 0x73, 0x4a, 0x53, 0x8b, 0x95, 0x40, 0x62, 0x95, 0x39,
    0xf9, 0x89, 0x29, 0x76, 0x36, 0x10, 0x11, 0x20, 0xad, 0x50, 0x60, 0xab, 0x64, 0x6a, 0xa8, 0xa4,
    0x50, 0x66, 0xab, 0x14, 0x12, 0x14, 0xea, 0xaa, 0xa4, 0xa0, 0x0f, 0x34, 0x18, 0x26, 0xab, 0x0f,
    0x57, 0xaf, 0x0f, 0x32, 0x0d, 0x48, 0xa1, 0x59, 0x02, 0x00, 0xfc, 0x1c, 0x26, 0xab,
];
const DOC_IDENT_DB: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0xf1, 0x4c, 0x01, 0x72, 0x5c,
    0x83, 0xed, 0x6c, 0x5c, 0x12, 0x4b, 0x12, 0x93, 0x72, 0xf2, 0x93, 0xb3, 0x43, 0x2a, 0x0b, 0x52,
    0x15, 0x4a, 0x80, 0x84, 0xad, 0x92, 0xa7, 0x8b, 0x53, 0x7e, 0x9a, 0x9b, 0x93, 0x92, 0x42, 0x7e,
    0x1a, 0x44, 0x00, 0xc2, 0xce, 0x2b, 0xcd, 0x4d, 0x4a, 0x2d, 0xb2, 0x55, 0x32, 0x02, 0x73, 0x12,
    0x73, 0x81, 0x12, 0xce, 0x89, 0x39, 0x39, 0xa9, 0x45, 0x4a, 0x0a, 0xfa, 0x20, 0x0b, 0xa0, 0x46,
    0x02, 0x00, 0x9f, 0x67, 0x1e, 0x16,
];
const DOC_IDENT_KHP: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0xf1, 0x4c, 0x01, 0x72, 0x5c,
    0x83, 0xed, 0x6c, 0xbc, 0x3d, 0x02, 0xe2, 0x9d, 0x7c, 0xfc, 0x9d, 0xbd, 0xe3, 0x7d, 0xfd, 0x5d,
    0x5c, 0x7d, 0xe2, 0xc3, 0x5c, 0x83, 0x82, 0x3d, 0xfd, 0xfd, 0xec, 0x8c, 0xf4, 0x0c, 0x80, 0xd0,
    0xcc, 0x46, 0x1f, 0x97, 0x02, 0xa0, 0x89, 0x50, 0x33, 0x00, 0x77, 0xf6, 0x16, 0xb5,
];
const DOC_IDENT_LIB: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0xf1, 0x4c, 0x01, 0x72, 0x5c,
    0x83, 0x81, 0x8c, 0xe2, 0xe0, 0xca, 0xe2, 0x92, 0xd4, 0x5c, 0x9f, 0xcc, 0xa4, 0xa2, 0xc4, 0xa2,
    0x4a, 0xd7, 0x9c, 0xd4, 0x5c, 0xa0, 0x8c, 0x42, 0x48, 0x65, 0x41, 0xaa, 0x7b, 0x69, 0x66, 0x8a,
    0xad, 0x92, 0x01, 0x14, 0xe8, 0x62, 0x21, 0x60, 0x40, 0x49, 0x41, 0x1f, 0x64, 0x03, 0xd4, 0x4c,
    0x00, 0x64, 0x8b, 0x1a, 0x65,
];
const DOC_NW_LAD: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0x45, 0x8e, 0xc1, 0x0a, 0xc3, 0x20,
    0x10, 0x44, 0x7f, 0x45, 0xf6, 0x07, 0x24, 0x39, 0xaf, 0x0b, 0xc1, 0x52, 0x08, 0x04, 0x11, 0x42,
    0xe9, 0xb1, 0x48, 0x2b, 0x41, 0x9a, 0x2a, 0xe8, 0x42, 0x7e, 0xbf, 0x18, 0x2d, 0x3d, 0xbd, 0xc3,
    0xcc, 0x3c, 0x06, 0x8d, 0xe7, 0x23, 0xe5, 0xb7, 0x58, 0x5c, 0xdc, 0x14, 0x2c, 0xd3, 0xe5, 0xa1,
    0x97, 0x69, 0x5d, 0x67, 0x0d, 0xc2, 0x78, 0xb6, 0xa9, 0x28, 0x18, 0x80, 0xf0, 0xba, 0x6f, 0xc6,
    0x33, 0xa1, 0x75, 0x99, 0x4b, 0x83, 0x30, 0xee, 0xe3, 0x15, 0xe8, 0x14, 0xd9, 0x3d, 0x19, 0xc4,
    0x6d, 0x7e, 0x29, 0x18, 0x07, 0x10, 0x92, 0x50, 0xf6, 0xde, 0x3d, 0x64, 0x5f, 0xe8, 0x44, 0xcf,
    0x47, 0x20, 0xb4, 0xe9, 0xf0, 0x39, 0xbb, 0xb0, 0xd7, 0x6a, 0xb5, 0xe8, 0x14, 0xff, 0xf3, 0xa6,
    0x0d, 0xb1, 0x89, 0xaa, 0x81, 0xf0, 0x44, 0x21, 0x94, 0xbf, 0x1f, 0xb2, 0xff, 0xa6, 0x2f, 0xc8,
    0xb6, 0x3c, 0x1c,
];
const DOC_NW_LAD_EMPTY: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0xf1, 0x4b, 0x2d, 0x29, 0xcf,
    0x2f, 0xca, 0x56, 0xf0, 0x49, 0xcc, 0x4b, 0xb7, 0x55, 0xf2, 0x71, 0x74, 0x89, 0x77, 0xf6, 0x71,
    0x0c, 0x0e, 0xf6, 0x74, 0x56, 0x52, 0x00, 0x4a, 0x05, 0xe4, 0x17, 0xdb, 0x2a, 0x19, 0x2a, 0x29,
    0xe8, 0xdb, 0x01, 0x00, 0x15, 0x79, 0x0c, 0x34,
];
const DOC_CS: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0x75, 0x8e, 0xc1, 0x0e, 0x82, 0x30,
    0x10, 0x44, 0x7f, 0xa5, 0xd9, 0x3b, 0xb0, 0x60, 0x54, 0x0e, 0x14, 0x82, 0xa2, 0x07, 0x8d, 0x27,
    0x0c, 0x57, 0x22, 0x58, 0x48, 0x93, 0x42, 0x4d, 0x69, 0x15, 0xff, 0xde, 0x62, 0x94, 0x83, 0x89,
    0xb7, 0x4d, 0xe6, 0xbd, 0x99, 0x8d, 0x92, 0xb1, 0x13, 0xe4, 0xce, 0xd4, 0xc0, 0x65, 0x4f, 0xc1,
    0x77, 0x11, 0x08, 0xeb, 0x6b, 0x79, 0xe5, 0x7d, 0x4b, 0xc1, 0xe8, 0xc6, 0x09, 0x21, 0x89, 0xa3,
    0xad, 0xec, 0x6e, 0x5c, 0x30, 0x95, 0x33, 0xad, 0x6d, 0x32, 0x64, 0xb2, 0x36, 0x9d, 0x6d, 0x21,
    0xc5, 0x6c, 0x5a, 0xd5, 0x9d, 0xf4, 0x38, 0x3a, 0x5f, 0x54, 0xcb, 0x6c, 0x75, 0xaa, 0xb5, 0xe2,
    0x95, 0xd1, 0xe4, 0xc8, 0x9e, 0x14, 0xf6, 0x8f, 0x0f, 0x0b, 0xa4, 0xb8, 0x08, 0xc3, 0x28, 0x14,
    0x81, 0x1b, 0x02, 0xf1, 0x7e, 0xc1, 0x93, 0x68, 0xaa, 0x99, 0x29, 0x47, 0xc4, 0xc5, 0xaa, 0xdc,
    0xe5, 0xeb, 0xe9, 0x0a, 0xb0, 0x5c, 0xfa, 0xe8, 0xf8, 0xd9, 0x01, 0x7d, 0x07, 0xd3, 0x0d, 0xbe,
    0x75, 0xef, 0x3b, 0xe8, 0xfd, 0x7b, 0x33, 0x7e, 0x01, 0x32, 0xec, 0x4a, 0x95,
];
const DOC_NW_STL: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0xb3, 0xf1, 0x4b, 0x2d, 0x29, 0xcf,
    0x2f, 0xca, 0x56, 0xf0, 0x49, 0xcc, 0x4b, 0xb7, 0x55, 0x0a, 0x0e, 0xf1, 0x51, 0x52, 0x00, 0x0a,
    0x05, 0xe4, 0x17, 0xdb, 0x2a, 0x19, 0x2a, 0xd9, 0xd9, 0x04, 0x97, 0x24, 0x96, 0xa4, 0xe6, 0x02,
    0xd5, 0x17, 0x2b, 0xe8, 0x03, 0xf5, 0x42, 0x55, 0xdb, 0x01, 0x00, 0xf8, 0x18, 0x12, 0x2a,
];
const DOC_TAGS: &[u8] = &[
    0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xbe, 0x97, 0x11, 0xd3, 0x5d, 0x90, 0x4f, 0x4f, 0xc3, 0x30,
    0x0c, 0xc5, 0xbf, 0x4a, 0xe4, 0x3b, 0x14, 0x90, 0x90, 0x38, 0x24, 0x9d, 0xe8, 0x90, 0x50, 0xa5,
    0x69, 0x07, 0xca, 0x9f, 0x73, 0xda, 0x9a, 0x11, 0x29, 0x71, 0xaa, 0xc4, 0x41, 0xec, 0xdb, 0xe3,
    0xd1, 0x31, 0x56, 0x6e, 0x7e, 0x8e, 0x9f, 0xf3, 0x7b, 0xd6, 0xab, 0xaf, 0xe0, 0xd5, 0x27, 0xa6,
    0xec, 0x22, 0x19, 0xb8, 0xbe, 0xbc, 0x02, 0x85, 0x34, 0xc4, 0xd1, 0xd1, 0xce, 0x40, 0xe1, 0xf7,
    0x8b, 0x3b, 0x58, 0xd5, 0xba, 0x1d, 0xc5, 0xb2, 0x8e, 0xc4, 0xd6, 0x11, 0xa6, 0xa3, 0x56, 0x9b,
    0xf6, 0x41, 0x2c, 0xa0, 0xb6, 0x36, 0xa0, 0x81, 0x8e, 0x6d, 0x62, 0x50, 0xdd, 0x10, 0x27, 0x51,
    0x8f, 0x3e, 0xf6, 0xd6, 0x43, 0xad, 0x3b, 0x17, 0x26, 0x8f, 0xcf, 0xfb, 0x09, 0xeb, 0x26, 0x46,
    0xaf, 0xab, 0xb3, 0x86, 0xbe, 0x1f, 0x06, 0xcc, 0x59, 0x75, 0xa5, 0x5f, 0x7b, 0x9b, 0xb3, 0x2c,
    0xf9, 0x79, 0x9c, 0xdb, 0x27, 0xf3, 0x71, 0xaa, 0x71, 0xbc, 0x2d, 0xa1, 0xc7, 0x64, 0x40, 0x28,
    0x9b, 0x3d, 0xe3, 0x99, 0x7c, 0x73, 0x23, 0x7f, 0x18, 0x90, 0x19, 0x50, 0x4f, 0x96, 0x76, 0x82,
    0xd0, 0xd2, 0x54, 0x44, 0x55, 0x92, 0x79, 0xde, 0x70, 0x08, 0x7f, 0x00, 0x5f, 0xf0, 0xdf, 0xfc,
    0xf2, 0x6f, 0x5c, 0x70, 0x7f, 0xfc, 0x2f, 0x19, 0x93, 0x04, 0xce, 0x6c, 0x89, 0x97, 0x29, 0x5a,
    0xe2, 0x65, 0x88, 0x57, 0xeb, 0x0b, 0xd6, 0xb7, 0xba, 0x9a, 0x8b, 0xd3, 0x27, 0xd5, 0xbf, 0xab,
    0x7d, 0x03, 0xa6, 0x49, 0x7a, 0x68,
];

fn put_len(out: &mut Vec<u8>, mut value: usize) {
    let mut groups = vec![(value & 0x7f) as u8];
    value >>= 7;
    while value > 0 {
        groups.push((value & 0x7f) as u8);
        value >>= 7;
    }
    for (index, byte) in groups.iter().rev().enumerate() {
        out.push(if index + 1 < groups.len() {
            *byte | 0x80
        } else {
            *byte
        });
    }
}

fn doc_attr(id: u16, doc: &[u8]) -> Vec<u8> {
    let mut payload = vec![0];
    put_len(&mut payload, doc.len());
    payload.extend_from_slice(doc);
    attr(id, 0, 0x14, &payload)
}

fn doc_array_attr(id: u16, entries: &[(u64, &[u8])]) -> Vec<u8> {
    let mut payload = Vec::new();
    for (key, doc) in entries {
        put_len(&mut payload, *key as usize);
        payload.push(0);
        put_len(&mut payload, doc.len());
        payload.extend_from_slice(doc);
    }
    payload.push(0);
    attr(id, 0x40, 0x14, &payload)
}

fn metadata_with_language(name: &str, number: u16, language: Option<u16>) -> Vec<u8> {
    let id = [0, 0, 0, number as u8];
    let mut object = vec![0xa6];
    object.extend_from_slice(&id);
    object.push(0x20);
    object.extend_from_slice(&text_attr(0x8169, name));
    object.extend_from_slice(&attr(0x9359, 0, 0x03, &number.to_be_bytes()));
    if let Some(lang) = language {
        object.extend_from_slice(&attr(0x935b, 0, 0x03, &lang.to_be_bytes()));
    }
    object.extend(footer());
    object
}

fn build_body(number: u8, attrs: &[Vec<u8>]) -> Vec<u8> {
    let mut object = vec![0xa6, 0, 0, 0, number, 0];
    for a in attrs {
        object.extend_from_slice(a);
    }
    object.extend(footer());
    object
}

fn add_card_block(
    card: &Path,
    class: &str,
    number: u8,
    name: &str,
    language: Option<u16>,
    attrs: &[Vec<u8>],
) {
    let store = card.join("SIMATIC_MC/SIMATIC.S7S/OMSSTORE").join(class);
    fs::create_dir_all(store.join("0")).unwrap();
    fs::create_dir_all(store.join("1")).unwrap();
    let file = format!("{number:08}");
    fs::write(
        store.join("0").join(&file),
        metadata_with_language(name, u16::from(number), language),
    )
    .unwrap();
    fs::write(store.join("1").join(&file), build_body(number, attrs)).unwrap();
}

fn build_fixture(dir: &Path) -> PathBuf {
    let card = dir.join("Card");
    let cs = || doc_attr(0x9371, DOC_CS);
    let ident = || doc_attr(0x9311, DOC_IDENT);

    add_card_block(
        &card,
        "000009FA",
        1,
        "MyUdt",
        None,
        &[
            doc_attr(0x9311, DOC_IDENT),
            doc_attr(0x9370, DOC_BI_UDT),
            cs(),
        ],
    );
    add_card_block(
        &card,
        "00000A12",
        2,
        "Caller",
        Some(4),
        &[
            ident(),
            doc_attr(0x9370, DOC_BI_FB),
            doc_array_attr(0x9365, &[(1, DOC_NW_STL)]),
            cs(),
        ],
    );
    add_card_block(
        &card,
        "00000A0E",
        5,
        "Caller_DB",
        Some(5),
        &[
            doc_attr(0x9311, DOC_IDENT_DB),
            doc_attr(0x9370, DOC_BI_DB),
            cs(),
        ],
    );
    add_card_block(
        &card,
        "00000A13",
        10,
        "Callee",
        Some(1),
        &[
            ident(),
            doc_attr(0x9370, DOC_BI_FC),
            doc_array_attr(0x9365, &[(1, DOC_NW_STL)]),
            cs(),
        ],
    );
    add_card_block(
        &card,
        "00000A12",
        3,
        "Secret",
        Some(4),
        &[
            doc_attr(0x9311, DOC_IDENT_KHP),
            doc_attr(0x9370, DOC_BI_FB),
            cs(),
        ],
    );
    add_card_block(
        &card,
        "00000A13",
        4,
        "Ladder",
        Some(2),
        &[
            ident(),
            doc_attr(0x9370, DOC_BI_FC),
            doc_array_attr(0x9365, &[(1, DOC_NW_LAD)]),
            cs(),
        ],
    );
    add_card_block(
        &card,
        "00000A13",
        5,
        "Missing",
        Some(1),
        &[doc_attr(0x9370, DOC_BI_FC), cs()],
    );
    add_card_block(
        &card,
        "00000A12",
        6,
        "LibBlock",
        Some(4),
        &[
            doc_attr(0x9311, DOC_IDENT_LIB),
            doc_attr(0x9370, DOC_BI_FB),
            cs(),
        ],
    );

    let tag_store = card.join("SIMATIC_MC/SIMATIC.S7S/OMSSTORE/00000003/1");
    fs::create_dir_all(&tag_store).unwrap();
    fs::write(
        tag_store.join("00000001"),
        build_body(0x51, &[doc_attr(0x9370, DOC_TAGS)]),
    )
    .unwrap();
    let device_store = card.join("SIMATIC_MC/SIMATIC.S7S/OMSSTORE/00000072/1");
    fs::create_dir_all(&device_store).unwrap();
    fs::write(
        device_store.join("00000001"),
        b"\x13\x006ES7 510-1DJ01-0AB0",
    )
    .unwrap();

    card
}

#[test]
fn card_build_writes_flat_tia_sources_order_tags_device_notes_and_left_outs() {
    let dir = common::scratch("card-build-invented");
    let card = build_fixture(&dir);
    let dicts = dict_dir(&dir);
    let out = dir.join("out");
    let result = run(&[
        "card",
        "build",
        card.to_str().unwrap(),
        out.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 0, "{}{}", result.out, result.err);
    for text in [
        "blocks: 8 in card list, 4 written, 4 left out",
        "left out by reason: lad_xml: 1",
        "left out by reason: protected: 1",
        "left out by reason: siemens_library: 1",
        "left out by reason: unknown: 1",
        "tia-tags: 1 tags, 1 user constants (not written)",
        "tia-device: 6ES7 510-1DJ01-0AB0/V2.8",
    ] {
        assert!(result.out.contains(text), "{text}: {}", result.out);
    }

    for file in ["MyUdt.udt", "Caller.scl", "Caller_DB.db", "Callee.awl"] {
        assert!(out.join(file).is_file(), "missing {file}");
    }
    let order = fs::read_to_string(out.join("tia-order.txt")).unwrap();
    let names: Vec<&str> = order
        .lines()
        .map(|l| l.split('\t').next().unwrap())
        .collect();
    assert_eq!(order.lines().count(), 4, "{order}");
    let at = |name: &str| names.iter().position(|n| *n == name).unwrap();
    assert!(at("MyUdt") < at("Caller"), "{order}");
    assert!(at("Caller") < at("Caller_DB"), "{order}");

    let left = fs::read_to_string(out.join("tia-left-out.txt")).unwrap();
    for text in [
        "FB3\tknow-how protected",
        "FC4\texpected FB or OB directory",
        "FC5\ttext has ??",
        "FB6\tSiemens library block which TIA has itself",
    ] {
        assert!(left.contains(text), "{text}: {left}");
    }
    let tags = fs::read_to_string(out.join("tia-tags.txt")).unwrap();
    assert!(tags.contains("Start"), "{tags}");
    assert!(!tags.contains("Limit"), "{tags}");
    let notes = fs::read_to_string(out.join("tia-notes.txt")).unwrap();
    assert!(notes.contains("1 user constants not written"), "{notes}");

    let plan = s7daemon::step7::tia::create::inspect_build(&out).unwrap();
    assert_eq!(plan.files.len(), 4, "{:?}", plan.files);
    assert_eq!(plan.tags.len(), 1, "{:?}", plan.tags);
    assert_eq!(plan.device.as_deref(), Some("6ES7 510-1DJ01-0AB0/V2.8"));
}

#[test]
fn card_projects_survive_removal_of_folder_or_image_and_refuse_classic_commands() {
    for image in [false, true] {
        let (card, dir) = card_root();
        let dicts = dict_dir(&dir);
        let source = if image {
            let mut disk = TestImage::build(&image_files());
            // Preserve even unused sectors across a chunk boundary.
            disk.bytes.extend(vec![0x5a; 1_100_000]);
            disk.write(&dir, "input.img")
        } else {
            fs::write(card.join("extra.bin"), vec![9; 1_100_000]).unwrap();
            card
        };
        let project = dir.join("saved.sclb");
        let p = project.to_str().unwrap();
        let args = ["import", "--card", source.to_str().unwrap(), p];
        let result = run(&args);
        assert_eq!(result.code, 0, "{}", result.err);
        assert_eq!(run(&args).code, 1);
        let store = sclbench_db::card::CardStore::open(&project)
            .unwrap()
            .unwrap();
        if image {
            use std::io::Read;
            let mut data = Vec::new();
            store.image().unwrap().read_to_end(&mut data).unwrap();
            assert_eq!(data, fs::read(&source).unwrap());
        } else {
            assert_eq!(
                store.file("extra.bin", 1_100_000).unwrap(),
                vec![9; 1_100_000]
            );
        }
        fs::rename(&source, dir.join("moved")).unwrap();
        let text = run(&["status", p, "--paths"]);
        assert_eq!(text.code, 0, "{}", text.err);
        assert!(text.out.contains("Demo") && text.out.contains(source.to_str().unwrap()));
        let status = run(&["status", p, "--json"]);
        assert_eq!(status.code, 0, "{}", status.err);
        let value: serde_json::Value = serde_json::from_str(&status.out).unwrap();
        assert_eq!(value["blocks"][0]["name"], "Demo");
        assert_eq!(value["totals"]["blocks"], 1);
        assert!(value.get("imported_from").is_none());
        let out = dir.join("texts");
        let result = run(&[
            "export",
            p,
            out.to_str().unwrap(),
            "--dicts",
            dicts.to_str().unwrap(),
        ]);
        assert_eq!(result.code, 0, "{}{}", result.err, result.out);
        assert!(
            fs::read_to_string(out.join("INDEX.md"))
                .unwrap()
                .contains("Demo")
        );
        assert!(out.join("FC/7_Demo.awl").is_file());
        let before = fs::read(&project).unwrap();
        assert!(matches!(
            sclbench_db::Store::open_read_only(&project),
            Err(sclbench_db::Error::CardProject(_))
        ));
        assert!(matches!(
            sclbench_db::Store::open(&project),
            Err(sclbench_db::Error::CardProject(_))
        ));
        for args in [
            vec!["compare", p, p],
            vec!["card", "list", p],
            vec!["verify", p, p],
            vec!["evidence", p],
            vec!["build", p, dir.join("built").to_str().unwrap()],
            vec!["names", p],
        ] {
            let result = run(&args);
            assert_eq!(result.code, 1, "{args:?}: {}{}", result.err, result.out);
            assert!(
                result.err.contains("S7-1500 card project"),
                "{args:?}: {}",
                result.err
            );
        }
        assert_eq!(fs::read(&project).unwrap(), before);
    }
}

#[test]
fn broken_card_does_not_publish_a_project() {
    let (card, dir) = card_root();
    fs::write(card.join(&image_files()[0].0), b"broken").unwrap();
    let project = dir.join("broken.sclb");
    let result = run(&[
        "import",
        "--card",
        card.to_str().unwrap(),
        project.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 1, "{}", result.err);
    assert!(!project.exists());
}

#[test]
fn tia_build_from_kept_folder_and_image_matches_every_direct_output_byte() {
    use sclbench_s7p::read_tree;
    let dir = common::scratch("card-project-tia");
    let dicts = dict_dir(&dir);
    let card = build_fixture(&dir);
    let files: Vec<_> = read_tree(&card).unwrap().into_iter().collect();
    let image = TestImage::build(&files).write(&dir, "input.img");
    for (kind, source) in [("folder", card), ("image", image)] {
        let project = dir.join(format!("{kind}.sclb"));
        let direct = dir.join(format!("{kind}-direct"));
        let built = dir.join(format!("{kind}-built"));
        let src = source.to_str().unwrap();
        let dicts = dicts.to_str().unwrap();
        let p = project.to_str().unwrap();
        let result = run(&[
            "card",
            "build",
            src,
            direct.to_str().unwrap(),
            "--dicts",
            dicts,
        ]);
        assert_eq!(result.code, 0, "{}", result.err);
        let result = run(&["import", "--card", src, p]);
        assert_eq!(result.code, 0, "{}", result.err);
        fs::rename(&source, dir.join(format!("{kind}-moved"))).unwrap();
        let before = fs::read(&project).unwrap();
        let result = run(&[
            "build",
            p,
            built.to_str().unwrap(),
            "--target",
            "tia",
            "--dicts",
            dicts,
        ]);
        assert_eq!(result.code, 0, "{}", result.err);
        assert!(result.out.contains("4 written, 4 left out"));
        let expected = read_tree(&direct).unwrap();
        assert!(expected.contains_key("tia-left-out.txt"));
        assert_eq!(expected, read_tree(&built).unwrap(), "{kind}");
        assert_eq!(before, fs::read(&project).unwrap());
    }
}

#[test]
fn card_build_writes_block_with_empty_lad_network() {
    let dir = common::scratch("card-build-empty-lad");
    let card = build_fixture(&dir);
    let cs = || doc_attr(0x937e, DOC_CS);
    add_card_block(
        &card,
        "00000A13",
        7,
        "EmptyLadder",
        Some(2),
        &[
            doc_attr(0x9311, DOC_IDENT),
            doc_attr(0x9370, DOC_BI_FC),
            doc_array_attr(0x9365, &[(1, DOC_NW_LAD_EMPTY)]),
            cs(),
        ],
    );
    let dicts = dict_dir(&dir);
    let out = dir.join("out");
    let result = run(&[
        "card",
        "build",
        card.to_str().unwrap(),
        out.to_str().unwrap(),
        "--dicts",
        dicts.to_str().unwrap(),
    ]);
    assert_eq!(result.code, 0, "{}{}", result.out, result.err);
    assert!(
        result
            .out
            .contains("blocks: 9 in card list, 5 written, 4 left out"),
        "{}",
        result.out
    );
    let text = fs::read_to_string(out.join("EmptyLadder.awl")).unwrap();
    assert!(
        text.contains("BEGIN\r\nNETWORK\r\nEND_FUNCTION")
            || text.contains("BEGIN\nNETWORK\nEND_FUNCTION"),
        "{text}"
    );
    let order = fs::read_to_string(out.join("tia-order.txt")).unwrap();
    assert!(order.contains("EmptyLadder\tEmptyLadder.awl"), "{order}");
    let left = fs::read_to_string(out.join("tia-left-out.txt")).unwrap();
    assert!(!left.contains("EmptyLadder"), "{left}");
}

#[test]
fn card_project_docs_add_replace_export_and_keep_build_unchanged() {
    use sclbench_s7p::read_tree;
    let dir = common::scratch("card-project-docs");
    let card = build_fixture(&dir);
    let dicts = dict_dir(&dir);
    let project = dir.join("card.sclb");
    let p = project.to_str().unwrap();
    let d = dicts.to_str().unwrap();
    let result = run(&["import", "--card", card.to_str().unwrap(), p]);
    assert_eq!(result.code, 0, "{}{}", result.out, result.err);

    // Capture the kept card bytes before any docs command.
    let card_files_before = {
        let store = sclbench_db::card::CardStore::open(&project)
            .unwrap()
            .unwrap();
        let list = store.files().unwrap();
        list.into_iter()
            .map(|(path, size)| {
                let bytes = store.file(&path, size).unwrap();
                (path, bytes)
            })
            .collect::<Vec<_>>()
    };

    // Build before adding docs.
    let build_before = dir.join("build-before");
    let res = run(&[
        "build",
        p,
        build_before.to_str().unwrap(),
        "--target",
        "tia",
        "--dicts",
        d,
    ]);
    assert_eq!(res.code, 0, "{}{}", res.out, res.err);

    // Empty docs list works.
    let res = run(&["docs", p]);
    assert_eq!(res.code, 0, "{}{}", res.out, res.err);
    assert!(res.out.contains("no documents;"), "{}", res.out);

    // Refused non-text file (PDF).
    let pdf = dir.join("manual.pdf");
    fs::write(&pdf, b"%PDF-1.4\n").unwrap();
    let res = run(&["docs", p, "add", pdf.to_str().unwrap()]);
    assert_eq!(res.code, 1, "{}{}", res.out, res.err);
    assert!(res.out.contains("refused"), "{}", res.out);
    assert!(res.out.contains("not a text file"), "{}", res.out);

    // Add an invented text document and list it.
    let doc_dir_a = dir.join("a");
    let doc_dir_b = dir.join("b");
    fs::create_dir_all(&doc_dir_a).unwrap();
    fs::create_dir_all(&doc_dir_b).unwrap();
    let notes_a = doc_dir_a.join("notes.txt");
    let notes_b = doc_dir_b.join("notes.txt");
    fs::write(&notes_a, "Line one\r\nPump A starts\r\n").unwrap();
    fs::write(&notes_b, "Line one\nPump B stops\n").unwrap();

    let res = run(&["docs", p, "add", notes_a.to_str().unwrap()]);
    assert_eq!(res.code, 0, "{}{}", res.out, res.err);
    assert!(res.out.contains("1 kept"), "{}", res.out);

    let res = run(&["docs", p]);
    assert_eq!(res.code, 0, "{}{}", res.out, res.err);
    assert!(res.out.contains("notes.txt"), "{}", res.out);
    assert!(res.out.contains("1 document"), "{}", res.out);

    // Second add with same name and different bytes is refused without --replace.
    let res = run(&["docs", p, "add", notes_b.to_str().unwrap()]);
    assert_eq!(res.code, 1, "{}{}", res.out, res.err);
    assert!(res.out.contains("refused"), "{}", res.out);
    assert!(res.out.contains("--replace"), "{}", res.out);

    // --replace replaces it.
    let res = run(&["docs", p, "add", "--replace", notes_b.to_str().unwrap()]);
    assert_eq!(res.code, 0, "{}{}", res.out, res.err);
    assert!(res.out.contains("1 replaced"), "{}", res.out);

    // JSON list reflects the single replaced document.
    let res = run(&["docs", p, "--json"]);
    assert_eq!(res.code, 0, "{}{}", res.out, res.err);
    let parsed: serde_json::Value = serde_json::from_str(&res.out).unwrap();
    assert_eq!(parsed["count"], 1);
    assert_eq!(parsed["documents"][0]["name"], "notes.txt");

    // Export writes docs/notes.txt (UTF-8 LF) and lists it in INDEX.md.
    let exported = dir.join("export");
    let res = run(&["export", p, exported.to_str().unwrap(), "--dicts", d]);
    assert_eq!(res.code, 0, "{}{}", res.out, res.err);
    let doc_text = fs::read_to_string(exported.join("docs/notes.txt")).unwrap();
    assert_eq!(doc_text, "Line one\nPump B stops\n");
    let index = fs::read_to_string(exported.join("INDEX.md")).unwrap();
    assert!(index.contains("## Documents"), "{index}");
    assert!(
        index.contains("| `docs/notes.txt` | notes.txt | 2 |"),
        "{index}"
    );

    // Build after docs add is byte for byte identical to build before.
    let build_after = dir.join("build-after");
    let res = run(&[
        "build",
        p,
        build_after.to_str().unwrap(),
        "--target",
        "tia",
        "--dicts",
        d,
    ]);
    assert_eq!(res.code, 0, "{}{}", res.out, res.err);
    assert_eq!(
        read_tree(&build_before).unwrap(),
        read_tree(&build_after).unwrap()
    );

    // Kept card bytes are unchanged.
    let card_files_after = {
        let store = sclbench_db::card::CardStore::open(&project)
            .unwrap()
            .unwrap();
        let list = store.files().unwrap();
        list.into_iter()
            .map(|(path, size)| {
                let bytes = store.file(&path, size).unwrap();
                (path, bytes)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(card_files_before, card_files_after);

    // Classic-only commands still refuse and name docs among supported ones.
    let res = run(&["evidence", p]);
    assert_eq!(res.code, 1);
    assert!(
        res.err.contains(
            "S7-1500 card project: only status, export, docs and build --target tia are supported"
        ),
        "{}",
        res.err
    );
}

#[test]
fn card_build_refuses_classic_options_before_writing() {
    let (card, dir) = card_root();
    let project = dir.join("card.sclb");
    let p = project.to_str().unwrap();
    let result = run(&["import", "--card", card.to_str().unwrap(), p]);
    assert_eq!(result.code, 0, "{}", result.err);
    let out = dir.join("refused");
    for extra in [
        &[][..],
        &["--target", "step7"],
        &["--target", "tia", "--folder", "1"],
        &["--target", "tia", "--proposed"],
        &["--target", "tia", "--stl-sources"],
        &["--target", "tia", "--retry-stl-sources"],
        &["--target", "tia", "--patch", "base"],
        &["--target", "tia", "--allow-stale-callers"],
    ] {
        let mut args = vec!["build", p, out.to_str().unwrap()];
        args.extend_from_slice(extra);
        let result = run(&args);
        assert_eq!(result.code, 1, "{args:?}: {}", result.err);
        assert!(
            result.err.contains(
                "S7-1500 card project: use build PLANT.sclb OUT --target tia [--dicts DIR] only"
            ),
            "{}",
            result.err
        );
        assert!(!out.exists());
    }
}
