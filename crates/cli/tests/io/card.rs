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
