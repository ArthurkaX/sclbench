//! A small builder of synthetic PDATA.FWX bytes for the unit tests: nothing
//! here comes from a real panel.

pub struct Builder {
    device: String,
    sections: Vec<Section>,
}

struct Section {
    name: &'static str,
    id: u16,
    records: Vec<Vec<u8>>,
}

impl Builder {
    pub fn new() -> Self {
        Self {
            device: "TestPanel".into(),
            sections: Vec::new(),
        }
    }

    pub fn device(mut self, name: &str) -> Self {
        self.device = name.into();
        self
    }

    pub fn section(mut self, name: &'static str, id: u16, records: Vec<Vec<u8>>) -> Self {
        self.sections.push(Section { name, id, records });
        self
    }

    pub fn build(self) -> Vec<u8> {
        let mut data = vec![0u8; 0x5c];
        data[..4].copy_from_slice(&[0xef, 0xbe, 0x0c, 0x00]);
        let mut pos = 0x5cusize;
        let device = utf16z(&self.device);
        data.extend_from_slice(&device);
        pos += device.len();
        let mut slots = Vec::new();
        for section in &self.sections {
            slots.push(pos as u32);
            let name_units: Vec<u16> = section.name.encode_utf16().collect();
            let mut header = Vec::with_capacity(0x34);
            header.extend_from_slice(&(section.records.len() as u16).to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&section.id.to_le_bytes());
            header.extend_from_slice(&(name_units.len() as u16).to_le_bytes());
            for unit in &name_units {
                header.extend_from_slice(&unit.to_le_bytes());
            }
            header.resize(0x34, 0);
            let mut body = Vec::new();
            let mut offsets = Vec::new();
            for record in &section.records {
                offsets.push(body.len() as u32);
                body.extend_from_slice(record);
            }
            for offset in offsets {
                header.extend_from_slice(&offset.to_le_bytes());
            }
            header.extend_from_slice(&body);
            pos += header.len();
            data.extend_from_slice(&header);
        }
        let table_at = data.len();
        for slot in slots {
            data.extend_from_slice(&slot.to_le_bytes());
        }
        let table_at = table_at as u32;
        data[0x1c..0x20].copy_from_slice(&table_at.to_le_bytes());
        data
    }
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn utf16z(s: &str) -> Vec<u8> {
    let mut bytes = utf16(s);
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes
}

fn name_header(name: &str) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(units.len() as u16).to_le_bytes());
    for unit in &units {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

fn put_u16(data: &mut [u8], offset: usize, value: u16) {
    data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// A STRINGSTORE with one string list per language; ids are 1-based.
pub fn string_store(languages: &[u16], strings: &[Vec<&str>]) -> Vec<u8> {
    assert!(!languages.is_empty());
    assert_eq!(languages.len(), strings.len());
    let count = strings[0].len();
    let languages_count = languages.len();
    let table_end = 0x24 + languages_count * count * 4;
    let text_base = table_end + align4(2 + 2 * languages_count);
    let mut pool = Vec::new();
    let mut offsets = vec![0u32; languages_count * count];
    for (lang, list) in strings.iter().enumerate() {
        assert_eq!(list.len(), count);
        for (i, text) in list.iter().enumerate() {
            offsets[lang * count + i] = pool.len() as u32;
            pool.extend_from_slice(&utf16(text));
            pool.extend_from_slice(&0u16.to_le_bytes());
        }
    }
    let total = text_base + pool.len();
    let mut out = vec![0u8; total];
    put_u32(&mut out, 0x00, 1);
    put_u32(&mut out, 0x08, (total - 8) as u32);
    put_u16(&mut out, 0x0c, 2);
    put_u16(&mut out, 0x0e, 1);
    put_u32(&mut out, 0x14, (table_end - 8) as u32);
    put_u32(&mut out, 0x18, 24);
    let field1c = if languages_count == 1 {
        table_end - 4
    } else {
        table_end
    };
    put_u32(&mut out, 0x1c, field1c as u32);
    put_u32(&mut out, 0x20, count as u32);
    for (i, offset) in offsets.iter().enumerate() {
        put_u32(&mut out, 0x24 + i * 4, *offset);
    }
    put_u16(&mut out, table_end, languages_count as u16);
    for (i, lcid) in languages.iter().enumerate() {
        put_u16(&mut out, table_end + 2 + i * 2, *lcid);
    }
    out[text_base..].copy_from_slice(&pool);
    out
}

#[allow(clippy::too_many_arguments)]
pub fn datalink(
    area: u16,
    sub_type: u8,
    db_number: u16,
    byte: u16,
    bit: u16,
    vt_type: u16,
    width_bits: u16,
    elements: u16,
    cycle_ms: u32,
    connection: u8,
) -> Vec<u8> {
    let mut out = vec![0u8; 48];
    put_u32(&mut out, 16, cycle_ms);
    out[23] = connection;
    put_u16(&mut out, 28, area);
    out[30] = sub_type;
    put_u16(&mut out, 31, db_number);
    put_u16(&mut out, 33, byte);
    put_u16(&mut out, 35, bit);
    put_u16(&mut out, 38, vt_type);
    put_u16(&mut out, 40, width_bits);
    put_u16(&mut out, 42, elements);
    out
}

pub fn var(name: &str, refs: &[(u16, u16)], internal_vt: u16) -> Vec<u8> {
    let mut out = name_header(name);
    out.resize(align4(out.len()), 0);
    out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    for &(section, index) in refs {
        out.extend_from_slice(&section.to_le_bytes());
        out.extend_from_slice(&index.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(&internal_vt.to_le_bytes());
    out.resize(out.len() + 10, 0);
    out
}

pub fn linear_scale(sec_id: u16, dl_index: u16, low: f32, high: f32) -> Vec<u8> {
    let mut out = vec![0u8; 56];
    put_u16(&mut out, 8, sec_id);
    put_u16(&mut out, 10, dl_index);
    out[28..32].copy_from_slice(&low.to_le_bytes());
    out[44..48].copy_from_slice(&high.to_le_bytes());
    out
}

/// An AREAPTR record with the name-aware layout confirmed on the checked
/// panels: header, `name_len` UTF-16 units aligned to 4, one reference
/// (`sec_id`, `idx`, `attr`; the role code 0x4e/0x4f sits in the low half
/// of `attr`), then the body. The body's first value is 0x40 for LED
/// assignments and 0x10 for alarm pointers.
pub fn area_ptr(
    name: &str,
    ref_sec: u16,
    ref_idx: u16,
    ref_attr: u32,
    body_kind: u16,
    pairs: &[(u16, u16)],
) -> Vec<u8> {
    area_ptr_with_flags(name, ref_sec, ref_idx, ref_attr, body_kind, pairs, 0)
}

pub fn area_ptr_with_flags(
    name: &str,
    ref_sec: u16,
    ref_idx: u16,
    ref_attr: u32,
    body_kind: u16,
    pairs: &[(u16, u16)],
    ref_flags: u16,
) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut out = Vec::new();
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(units.len() as u16).to_le_bytes());
    for unit in &units {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out.resize(align4(out.len()), 0);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&ref_flags.to_le_bytes());
    out.extend_from_slice(&ref_sec.to_le_bytes());
    out.extend_from_slice(&ref_idx.to_le_bytes());
    out.extend_from_slice(&ref_attr.to_le_bytes());
    if ref_flags & 4 != 0 {
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    if body_kind == 0x40 {
        for word in [0x40u16, 2, 0, 1, 0, 5] {
            out.extend_from_slice(&word.to_le_bytes());
        }
    } else {
        for word in [body_kind, 1, pairs.len() as u16, 10, 1, 9] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        for &(message, bit) in pairs {
            out.extend_from_slice(&message.to_le_bytes());
            out.extend_from_slice(&bit.to_le_bytes());
        }
    }
    out
}

pub fn msg_handler(pairs: &[(u16, u16)]) -> Vec<u8> {
    let count = pairs.len();
    let mut out = vec![0u8; 0x2c + 2 + count * 4];
    put_u16(&mut out, 6, 0);
    put_u16(&mut out, 0x2c, count as u16);
    for (i, &(message, event)) in pairs.iter().enumerate() {
        put_u16(&mut out, 0x2e + i * 2, message);
        put_u16(&mut out, 0x2e + count * 2 + i * 2, event);
    }
    out
}

pub fn msg_event(text_id: u32, alarm_number: u16) -> Vec<u8> {
    let mut out = vec![0u8; 20];
    put_u16(&mut out, 6, 0);
    put_u32(&mut out, 8, text_id);
    put_u32(&mut out, 12, 0);
    put_u32(&mut out, 16, u32::from(alarm_number));
    out
}

pub enum SymbValues {
    Range(Vec<(i32, i32)>),
    Value(Vec<u32>),
    Boolean(usize),
}

impl SymbValues {
    fn list_type_and_count(&self) -> (u16, u16) {
        match self {
            Self::Range(values) => (1, values.len() as u16),
            Self::Value(values) => (2, values.len() as u16),
            Self::Boolean(count) => (4, *count as u16),
        }
    }
}

/// A text-list SYMB record: references `tag_var_index` through SEC_ID 0x01,
/// then typed entries and one STRINGSTORE id per entry (the default entry,
/// when present, is last).
pub fn symb(
    tag_var_index: Option<u16>,
    values: SymbValues,
    has_default: bool,
    text_ids: &[u32],
) -> Vec<u8> {
    symb_with_flags(tag_var_index, values, has_default, text_ids, 0)
}

pub fn symb_with_flags(
    tag_var_index: Option<u16>,
    values: SymbValues,
    has_default: bool,
    text_ids: &[u32],
    ref_flags: u16,
) -> Vec<u8> {
    let (list_type, count) = values.list_type_and_count();
    assert_eq!(
        text_ids.len(),
        usize::from(count) + usize::from(has_default)
    );
    let mut out = vec![0u8; 8];
    put_u16(&mut out, 0, 1);
    if let Some(idx) = tag_var_index {
        put_u16(&mut out, 4, 1);
        put_u16(&mut out, 6, ref_flags);
        out.resize(16, 0);
        put_u16(&mut out, 8, 0x01);
        put_u16(&mut out, 10, idx);
        if ref_flags & 4 != 0 {
            out.extend_from_slice(&0u32.to_le_bytes());
        }
    }
    out.extend_from_slice(&count.to_le_bytes());
    let raw_type = list_type | if has_default { 0x8000 } else { 0 };
    out.extend_from_slice(&raw_type.to_le_bytes());
    match values {
        SymbValues::Range(ranges) => {
            for (min, max) in ranges {
                out.extend_from_slice(&min.to_le_bytes());
                out.extend_from_slice(&max.to_le_bytes());
            }
        }
        SymbValues::Value(values) => {
            for value in values {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        SymbValues::Boolean(_) => {}
    }
    out.push(u8::from(has_default));
    out.push(1);
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for id in text_ids {
        out.extend_from_slice(&id.to_le_bytes());
    }
    out
}

/// A SYMB record whose payload kind is not 1; no text is present.
pub fn symb_unknown(
    tag_var_index: Option<u16>,
    list_type: u16,
    count: u16,
    payload_kind: u8,
) -> Vec<u8> {
    let mut out = vec![0u8; 8];
    put_u16(&mut out, 0, 1);
    if let Some(idx) = tag_var_index {
        put_u16(&mut out, 4, 1);
        out.resize(16, 0);
        put_u16(&mut out, 8, 0x01);
        put_u16(&mut out, 10, idx);
    }
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&list_type.to_le_bytes());
    let value_bytes = match list_type {
        1 => usize::from(count) * 8,
        2 => usize::from(count) * 4,
        _ => 0,
    };
    out.resize(out.len() + value_bytes, 0);
    out.extend_from_slice(&[0, payload_kind, 0, 0]);
    if payload_kind == 2 {
        // An image list's entry table: count entries of (picture, section).
        out.resize(out.len() + usize::from(count) * 4, 0);
    }
    out
}

pub fn recipe(tag_var_index: Option<u16>, element: &str) -> Vec<u8> {
    let path = utf16(element);
    let mut out = vec![0u8; 4];
    let count = u16::from(tag_var_index.is_some());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    if let Some(idx) = tag_var_index {
        out.extend_from_slice(&0x01u16.to_le_bytes());
        out.extend_from_slice(&idx.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(&(path.len() as u32).to_le_bytes());
    out.extend_from_slice(&path);
    out
}

#[allow(clippy::too_many_arguments)]
pub fn widget(
    caption_id: Option<u32>,
    bound: Option<(u16, u16)>,
    rect: Option<(u16, u16, u16, u16)>,
    with_name_prefix: bool,
) -> Vec<u8> {
    widget_with_flags(caption_id, bound, rect, with_name_prefix, 0)
}

#[allow(clippy::too_many_arguments)]
pub fn widget_with_flags(
    caption_id: Option<u32>,
    bound: Option<(u16, u16)>,
    rect: Option<(u16, u16, u16, u16)>,
    with_name_prefix: bool,
    ref_flags: u16,
) -> Vec<u8> {
    widget_with_refs(
        caption_id,
        &bound.into_iter().collect::<Vec<_>>(),
        rect,
        with_name_prefix,
        ref_flags,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn widget_with_refs(
    caption_id: Option<u32>,
    refs: &[(u16, u16)],
    rect: Option<(u16, u16, u16, u16)>,
    with_name_prefix: bool,
    ref_flags: u16,
) -> Vec<u8> {
    let refs: Vec<_> = refs
        .iter()
        .map(|&(section, index)| (section, index, 0))
        .collect();
    widget_with_event_refs(caption_id, &refs, rect, with_name_prefix, ref_flags)
}

#[allow(clippy::too_many_arguments)]
pub fn widget_with_event_refs(
    caption_id: Option<u32>,
    refs: &[(u16, u16, u32)],
    rect: Option<(u16, u16, u16, u16)>,
    with_name_prefix: bool,
    ref_flags: u16,
) -> Vec<u8> {
    let mut out = Vec::new();
    if with_name_prefix {
        out.extend_from_slice(&3u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&utf16("W"));
        out.resize(align4(out.len()), 0);
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&ref_flags.to_le_bytes());
    } else {
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&ref_flags.to_le_bytes());
    }
    for &(section, index, field3) in refs {
        out.extend_from_slice(&section.to_le_bytes());
        out.extend_from_slice(&index.to_le_bytes());
        out.extend_from_slice(&field3.to_le_bytes());
    }
    if ref_flags & 4 != 0 && !refs.is_empty() {
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    if let Some((x1, y1, x2, y2)) = rect {
        out.extend_from_slice(&[0x00, 0x00, 0x00, 0x50]);
        out.extend_from_slice(&x1.to_le_bytes());
        out.extend_from_slice(&y1.to_le_bytes());
        out.extend_from_slice(&x2.to_le_bytes());
        out.extend_from_slice(&y2.to_le_bytes());
    } else {
        out.extend_from_slice(&[0x00, 0x00, 0x00, 0x40]);
        for value in [1u16, 0, 1, 0] {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    if let Some(id) = caption_id {
        out.extend_from_slice(&[0xfa, 0xfd, 0xff, 0x0f]);
        out.extend_from_slice(&id.to_le_bytes());
        out.resize(out.len() + 16, 0);
    }
    out
}

fn compress_literals(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in raw.chunks(8) {
        out.push(0x00);
        out.extend_from_slice(chunk);
    }
    out
}

pub fn screen(
    name: &str,
    width: u16,
    height: u16,
    objects: &[(u16, u16)],
    compressed: bool,
) -> Vec<u8> {
    let mut out = name_header(name);
    out.resize(align4(out.len()), 0);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    let mut body = vec![0u8; 20 + objects.len() * 4];
    if !compressed {
        body[..4].copy_from_slice(&[0x40, 0x00, 0x00, 0x40]);
    }
    put_u16(&mut body, 8, width);
    put_u16(&mut body, 10, height);
    put_u16(&mut body, 18, objects.len() as u16);
    for (i, &(oid, section)) in objects.iter().enumerate() {
        put_u16(&mut body, 20 + i * 4, oid);
        put_u16(&mut body, 20 + i * 4 + 2, section);
    }
    if compressed {
        let raw = compress_literals(&body);
        let checksum: u32 = body.iter().map(|&b| u32::from(b)).sum();
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&(raw.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&raw);
    } else {
        out.extend_from_slice(&body);
    }
    out
}

pub fn device_s7(hmi_address: u8, highest_station: u8, speed_code: u32) -> Vec<u8> {
    let mut out = vec![0u8; 84];
    out[34..42].copy_from_slice(b"S7ONLINE");
    out[12] = hmi_address;
    out[13] = 3;
    out[30] = highest_station;
    put_u32(&mut out, 70, speed_code);
    out
}

pub fn connection_s7(
    name: &str,
    device_index: u16,
    network_type: u16,
    plc_address: u16,
    rack: u8,
    slot: u8,
) -> Vec<u8> {
    let mut out = name_header(name);
    out.resize(align4(out.len()), 0);
    let m = out.len();
    out.resize(m + 44, 0);
    put_u32(&mut out, m, 1);
    put_u16(&mut out, m + 6, device_index);
    put_u16(&mut out, m + 16, network_type);
    put_u16(&mut out, m + 18, plc_address);
    out[m + 38] = rack;
    out[m + 39] = slot;
    out
}
