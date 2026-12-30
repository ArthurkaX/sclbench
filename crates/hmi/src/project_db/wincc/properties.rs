//! A deliberately small subset of the WinCC property stream. The declared
//! property count and end offset must agree, even after a wanted property.
//! Length-delimited opaque values are skipped, never deserialized.
use super::{Value, mdf};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

type Id = [u8; 16];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AppearanceDescription {
    pub range: bool,
    pub range_from: i32,
    pub range_to: i32,
    /// RGB, alpha dropped.
    pub foreground: u32,
    pub background: u32,
    pub flashing: i32,
}

#[derive(Default, Debug)]
pub(super) struct Properties {
    pub size: Option<Size>,
    pub text: Option<Id>,
    pub text_off: Option<Id>,
    pub trigger: Option<Id>,
    pub subtype: Option<String>,
    pub parent_properties: Vec<String>,
    pub dynamic_type: Option<u32>,
    pub visibility_state: Option<std::result::Result<u32, String>>,
    pub control_enable_state: Option<std::result::Result<u32, String>>,
    pub dynamic_state: Option<String>,
    pub detail_data_type: Option<String>,
    pub detail_bit_position: Option<u32>,
    pub start_value: Option<std::result::Result<i64, String>>,
    pub end_value: Option<std::result::Result<i64, String>>,
    pub movement_type: Option<std::result::Result<i32, String>>,
    pub x_position_difference: Option<std::result::Result<i64, String>>,
    pub y_position_difference: Option<std::result::Result<i64, String>>,
    pub appearance_type: Option<String>,
    pub appearance_bit_position: Option<u32>,
    pub appearance_descriptions: Option<std::result::Result<Vec<AppearanceDescription>, String>>,
    process_value: bool,
    enabled: bool,
}

impl Properties {
    pub fn is_process_value(&self) -> bool {
        self.process_value
    }
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    pub fn process_tag(&self) -> Option<Id> {
        self.trigger.filter(|_| self.process_value && self.enabled)
    }
}

struct Reader<'a>(&'a [u8]);
type Result<T> = std::result::Result<T, &'static str>;
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n).ok_or("truncated property")?;
        self.0 = tail;
        Ok(head)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| "short property")
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }
    fn word(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn wide_int(&mut self) -> Result<i64> {
        let bytes = self.array::<16>()?;
        let wide = i128::from_le_bytes(bytes);
        i64::try_from(wide).map_err(|_| "16-byte integer out of range")
    }
    fn string(&mut self) -> Result<&'a str> {
        let n = self.byte()?;
        if n >= 128 {
            return Err("unsupported string length");
        }
        std::str::from_utf8(self.take(n.into())?).map_err(|_| "invalid property text")
    }
    fn expect(&mut self, bytes: &[u8]) -> Result<()> {
        if self.take(bytes.len())? != bytes {
            return Err("unexpected property format");
        }
        Ok(())
    }
    fn property(&mut self, name: &str, p: &mut Properties) -> Result<()> {
        let code = self.byte()?;
        match (name, code) {
            ("Size", 0x14) => {
                let width = i32::from_le_bytes(self.array()?);
                let height = i32::from_le_bytes(self.array()?);
                if width <= 0 || height <= 0 {
                    return Err("invalid screen size");
                }
                p.size = Some(Size { width, height });
            }
            ("Text" | "TextOff", 0x13) => {
                self.expect(&[0xc1, 0x4b, 0x54, 0xa6])?;
                let id = self.array()?;
                if name == "Text" {
                    p.text = Some(id)
                } else {
                    p.text_off = Some(id)
                }
            }
            ("ParentProperties", 0x12) => {
                let count = self.word()?;
                if count > 64 {
                    return Err("unsupported property format");
                }
                let mut names = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    self.expect(&[14])?;
                    names.push(self.string()?.to_owned());
                }
                p.process_value = names.iter().any(|name| name == "ProcessValue");
                p.parent_properties = names;
            }
            ("DynamicState", 14) => {
                let state = self.string()?;
                p.enabled = state == "Enabled";
                p.dynamic_state = Some(state.to_owned());
            }
            ("HmiSubType", 14) => {
                p.subtype = Some(self.string()?.to_owned());
            }
            ("DynamicType", 0xff) => {
                let _kind = self.byte()?;
                p.dynamic_type = Some(self.word()?);
            }
            ("DataType", 0x0e) => {
                p.detail_data_type = Some(self.string()?.to_owned());
            }
            ("BitPosition", 0x05) => {
                p.detail_bit_position = Some(self.word()?);
            }
            ("Startvalue" | "Endvalue" | "XPositionDifference" | "YPositionDifference", 0x0b) => {
                let value = self.wide_int().map_err(str::to_owned);
                match name {
                    "Startvalue" => p.start_value = Some(value),
                    "Endvalue" => p.end_value = Some(value),
                    "XPositionDifference" => p.x_position_difference = Some(value),
                    _ => p.y_position_difference = Some(value),
                }
            }
            ("MovementType", 0xfe) => {
                let n = self.word()? as usize;
                let raw = self.take(n)?;
                p.movement_type = Some(parse_movement_type(raw));
            }
            ("AppearanceDataType", 14) => {
                p.appearance_type = Some(self.string()?.to_owned());
            }
            ("AppearanceBitPosition", 0x05) => {
                p.appearance_bit_position = Some(self.word()?);
            }
            ("AppearanceDescriptions", 0x12) => {
                let count = self.word()?;
                if count > 1_000 {
                    return Err("unsupported property format");
                }
                let mut rows = Vec::new();
                let mut failure = None;
                for _ in 0..count {
                    if self.byte()? != 0xfe {
                        return Err("unsupported property type");
                    }
                    let len = self.word()? as usize;
                    let raw = self.take(len)?;
                    if failure.is_none() {
                        match parse_appearance_description(raw) {
                            Ok(row) => rows.push(row),
                            Err(reason) => failure = Some(reason),
                        }
                    }
                }
                p.appearance_descriptions = Some(match failure {
                    Some(reason) => Err(reason),
                    None => Ok(rows),
                });
            }
            ("VisibilityState", 0xff) => {
                let kind = self.byte()?;
                let value = self.word()?;
                p.visibility_state = Some(if kind == 2 {
                    Ok(value)
                } else {
                    Err(format!("visibility state kind {kind}"))
                });
            }
            ("ControlEnableState", 0xff) => {
                let kind = self.byte()?;
                let value = self.word()?;
                p.control_enable_state = Some(if kind == 5 {
                    Ok(value)
                } else {
                    Err(format!("enable state kind {kind}"))
                });
            }
            ("Triggers", 0x12) => {
                // One trigger with a tag reference. Other target kinds or a second
                // reference require their own interpretation.
                self.expect(&[1, 0, 0, 0, 0xff, 6])?;
                let source = self.take(20)?;
                let zero_source = source == [0; 20];
                if !zero_source && !source.starts_with(&[0x72, 0x1c, 0x57, 0xa4]) {
                    return Err("unexpected property format");
                }
                let marker = self.array::<4>()?;
                if marker == [1, 0x9f, 0x4b, 0x46] {
                    p.trigger = Some(self.array()?);
                    if zero_source {
                        // Seen with an all-zero source ID and an optional trailing GUID.
                        self.take(16)?;
                    } else {
                        self.expect(&[0; 16])?;
                    }
                } else if marker == [0; 4] && zero_source {
                    // A switched-off animation keeps the trigger envelope without
                    // a tag marker; the surrounding DynamicState decides whether
                    // it is used.
                    self.take(32)?;
                } else {
                    return Err("unexpected property format");
                }
            }
            (_, 14 | 0x18) => {
                self.string()?;
            }
            (_, 0xfe) => {
                let n = self.word()?;
                self.take(n as usize)?;
            }
            (_, 0x12) => {
                // A typed array: strings (0x0e), or length-prefixed serialized
                // values (0xfe). Their contents are not read here.
                let count = self.word()?;
                if count > 1_000_000 {
                    return Err("unsupported property format");
                }
                for _ in 0..count {
                    match self.byte()? {
                        14 | 0x18 => {
                            self.string()?;
                        }
                        0xfe => {
                            let n = self.word()?;
                            self.take(n as usize)?;
                        }
                        _ => return Err("unsupported property type"),
                    }
                }
            }
            (_, other) => {
                let n = match other {
                    0 => 0,
                    12 => 1,
                    5 | 9 | 0x15 => 4,
                    0xff => 5,
                    0x14 | 0x1a => 8,
                    0x0b => 16,
                    0x13 => 20,
                    _ => return Err("unsupported property type"),
                };
                self.take(n)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
struct ClassMeta {
    members: Vec<(String, MemberType)>,
}

#[derive(Clone, Copy, Debug)]
enum MemberType {
    Primitive(u8),
    String,
    Class,
}

#[derive(Clone, Debug)]
enum Scalar {
    Null,
    Bool(bool),
    I16,
    I32(i32),
    I64(i64),
    Text,
    Class(BTreeMap<String, Scalar>),
}

const MAX_DESCRIPTION_DEPTH: usize = 8;
const MAX_DESCRIPTION_VALUES: usize = 1000;

fn scalar_values(value: &Scalar) -> usize {
    let mut total = 1usize;
    if let Scalar::Class(fields) = value {
        for value in fields.values() {
            total = total.saturating_add(scalar_values(value));
        }
    }
    total
}

struct Nrbf<'a> {
    data: &'a [u8],
    pos: usize,
    classes: HashMap<i32, ClassMeta>,
    objects: HashMap<i32, Scalar>,
    depth: usize,
    values: usize,
}

impl<'a> Nrbf<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            classes: HashMap::new(),
            objects: HashMap::new(),
            depth: 0,
            values: 0,
        }
    }
    fn parse_root(&mut self) -> std::result::Result<Scalar, String> {
        if self.u8()? != 0 {
            return Err("serialized value has no stream header".into());
        }
        let _root = self.i32()?;
        let _header = self.i32()?;
        let _major = self.i32()?;
        let _minor = self.i32()?;
        loop {
            let record = self.u8()?;
            if record == 12 {
                let _library = self.i32()?;
                let _name = self.string()?;
                continue;
            }
            return self.record_with_type(record);
        }
    }
    fn charge(&mut self, count: usize) -> std::result::Result<(), String> {
        self.values = self.values.saturating_add(count);
        if self.values > MAX_DESCRIPTION_VALUES {
            return Err("too many values (more than 1000)".into());
        }
        Ok(())
    }
    fn take(&mut self, n: usize) -> std::result::Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "serialized value offset overflow".to_owned())?;
        let out = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| "serialized value is truncated".to_owned())?;
        self.pos = end;
        Ok(out)
    }
    fn u8(&mut self) -> std::result::Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn trailing_is_end(&self) -> bool {
        self.pos == self.data.len() || self.data[self.pos..] == [11]
    }
    fn i16(&mut self) -> std::result::Result<i16, String> {
        Ok(i16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> std::result::Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i64(&mut self) -> std::result::Result<i64, String> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn length(&mut self) -> std::result::Result<usize, String> {
        let mut value = 0usize;
        let mut shift = 0u32;
        loop {
            let byte = self.u8()?;
            value |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
            shift += 7;
            if shift > 28 {
                return Err("serialized string length is too long".into());
            }
        }
    }
    fn string(&mut self) -> std::result::Result<String, String> {
        let n = self.length()?;
        let bytes = self.take(n)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| "serialized string is not UTF-8".to_owned())
    }
    fn primitive(&mut self, primitive: u8) -> std::result::Result<Scalar, String> {
        let value = match primitive {
            1 => Scalar::Bool(self.u8()? != 0),
            7 => {
                self.i16()?;
                Scalar::I16
            }
            8 => Scalar::I32(self.i32()?),
            9 => Scalar::I64(self.i64()?),
            other => {
                return Err(format!("unsupported serialized primitive type {other}"));
            }
        };
        self.charge(1)?;
        Ok(value)
    }
    fn class_values(
        &mut self,
        meta: &ClassMeta,
    ) -> std::result::Result<BTreeMap<String, Scalar>, String> {
        let mut values = BTreeMap::new();
        for (name, kind) in &meta.members {
            let value = match kind {
                MemberType::Primitive(p) => self.primitive(*p)?,
                MemberType::String | MemberType::Class => self.record()?,
            };
            values.insert(name.clone(), value);
        }
        Ok(values)
    }
    fn record_with_type(&mut self, record: u8) -> std::result::Result<Scalar, String> {
        if self.depth >= MAX_DESCRIPTION_DEPTH {
            return Err("nesting depth exceeds 8".into());
        }
        self.depth += 1;
        let result = self.record_inner(record);
        self.depth -= 1;
        result
    }
    fn record_inner(&mut self, record: u8) -> std::result::Result<Scalar, String> {
        match record {
            1 => {
                self.charge(1)?;
                let id = self.i32()?;
                let metadata = self.i32()?;
                let meta = self
                    .classes
                    .get(&metadata)
                    .cloned()
                    .ok_or_else(|| "serialized class metadata is missing".to_owned())?;
                let value = Scalar::Class(self.class_values(&meta)?);
                self.objects.insert(id, value.clone());
                Ok(value)
            }
            5 => {
                self.charge(1)?;
                let id = self.i32()?;
                let _type_name = self.string()?;
                let count = self.i32()?;
                if !(0..=64).contains(&count) {
                    return Err("serialized class member count is invalid".into());
                }
                let count = count as usize;
                let mut names = Vec::with_capacity(count);
                for _ in 0..count {
                    names.push(self.string()?);
                }
                let mut type_bytes = Vec::with_capacity(count);
                for _ in 0..count {
                    type_bytes.push(self.u8()?);
                }
                let mut kinds = Vec::with_capacity(count);
                for kind in type_bytes {
                    kinds.push(match kind {
                        0 => MemberType::Primitive(self.u8()?),
                        1 => MemberType::String,
                        2 => MemberType::Class,
                        3 => {
                            let _name = self.string()?;
                            MemberType::Class
                        }
                        4 => {
                            let _name = self.string()?;
                            let _library = self.i32()?;
                            MemberType::Class
                        }
                        other => {
                            return Err(format!("unsupported serialized member type {other}"));
                        }
                    });
                }
                let _library = self.i32()?;
                let meta = ClassMeta {
                    members: names.into_iter().zip(kinds).collect(),
                };
                self.classes.insert(id, meta.clone());
                let value = Scalar::Class(self.class_values(&meta)?);
                self.objects.insert(id, value.clone());
                Ok(value)
            }
            6 => {
                self.charge(1)?;
                let id = self.i32()?;
                let text = self.string()?;
                let _ = text;
                let value = Scalar::Text;
                self.objects.insert(id, value.clone());
                Ok(value)
            }
            8 => {
                let primitive = self.u8()?;
                self.primitive(primitive)
            }
            9 => {
                let id = self.i32()?;
                let count = self
                    .objects
                    .get(&id)
                    .map(scalar_values)
                    .ok_or_else(|| "serialized object reference is missing".to_owned())?;
                self.charge(count)?;
                self.objects
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| "serialized object reference is missing".to_owned())
            }
            10 => {
                self.charge(1)?;
                Ok(Scalar::Null)
            }
            other => Err(format!("unsupported serialized record 0x{other:02x}")),
        }
    }
    fn record(&mut self) -> std::result::Result<Scalar, String> {
        let record = self.u8()?;
        self.record_with_type(record)
    }
}

fn class<'a>(
    value: Option<&'a Scalar>,
    what: &str,
) -> std::result::Result<&'a BTreeMap<String, Scalar>, String> {
    match value {
        Some(Scalar::Class(fields)) => Ok(fields),
        _ => Err(format!("{what} is not a class")),
    }
}

fn color(value: Option<&Scalar>, what: &str) -> std::result::Result<u32, String> {
    let fields = class(value, what)?;
    let Some(Scalar::I64(raw)) = fields.get("value") else {
        return Err(format!("{what} value is not read"));
    };
    let raw = u64::try_from(*raw).map_err(|_| format!("{what} is negative"))?;
    if raw >> 32 != 0 {
        return Err(format!("{what} has unknown high bits"));
    }
    let raw = raw as u32;
    Ok(((raw >> 16) & 0xff) << 16 | ((raw >> 8) & 0xff) << 8 | (raw & 0xff))
}

fn parse_movement_type(bytes: &[u8]) -> std::result::Result<i32, String> {
    let mut r = Nrbf::new(bytes);
    let root = r.parse_root()?;
    let fields = class(Some(&root), "movement type")?;
    let value = match fields.get("value__") {
        Some(Scalar::I32(value)) => *value,
        _ => return Err("movement type value is not read".into()),
    };
    if !r.trailing_is_end() {
        return Err("movement type has unread trailing bytes".into());
    }
    Ok(value)
}

fn parse_appearance_description(
    bytes: &[u8],
) -> std::result::Result<AppearanceDescription, String> {
    let mut r = Nrbf::new(bytes);
    let root = r.parse_root()?;
    let fields = class(Some(&root), "description")?;
    let range = match fields.get("range") {
        Some(Scalar::Bool(value)) => *value,
        _ => return Err("appearance description range flag is not read".into()),
    };
    let range_from = match fields.get("rangeFrom") {
        Some(Scalar::I32(value)) => *value,
        _ => return Err("appearance description rangeFrom is not read".into()),
    };
    let range_to = match fields.get("rangeTo") {
        Some(Scalar::I32(value)) => *value,
        _ => return Err("appearance description rangeTo is not read".into()),
    };
    let foreground = color(fields.get("foreColor"), "foreground")?;
    let background = color(fields.get("backColor"), "background")?;
    let flash_fields = class(fields.get("flashingType"), "flashing")?;
    let flashing = match flash_fields.get("value__") {
        Some(Scalar::I32(value)) => *value,
        _ => return Err("appearance description flashing is not read".into()),
    };
    if !r.trailing_is_end() {
        return Err("appearance description has unread trailing bytes".into());
    }
    Ok(AppearanceDescription {
        range,
        range_from,
        range_to,
        foreground,
        background,
        flashing,
    })
}

fn decode(bytes: &[u8]) -> Result<Properties> {
    let mut stream = Reader(bytes);
    let end = stream.word()? as usize;
    stream.expect(&[0; 12])?;
    stream.expect(b"\x05Start\x05")?;
    let count = stream.word()?;
    let mut r = Reader(stream.take(end.checked_sub(27).ok_or("invalid property end")?)?);
    stream.expect(b"\x08TypeInfo")?;
    let mut names = std::collections::HashSet::new();
    let mut p = Properties::default();
    for _ in 0..count {
        r.expect(&[14])?;
        let key = r.string()?;
        if !names.insert(key) {
            return Err("duplicate property");
        }
        r.property(key, &mut p)?;
    }
    if !r.0.is_empty() {
        return Err("property count mismatch");
    }
    Ok(p)
}

pub(super) struct Blobs<'a> {
    lobs: std::result::Result<mdf::Lobs<'a>, mdf::Error>,
}
impl<'a> Blobs<'a> {
    pub fn new(db: &mdf::Database<'a>, name: &str) -> Self {
        Self {
            lobs: db.lobs(name),
        }
    }
    pub fn read(&self, v: Option<&Value>) -> std::result::Result<Properties, String> {
        let bytes = match v {
            Some(Value::Bytes(b)) => std::borrow::Cow::Borrowed(b.as_slice()),
            Some(Value::LobPointer(pointer)) => self
                .lobs
                .as_ref()
                .map_err(ToString::to_string)?
                .read(pointer)
                .map_err(|e| e.to_string())?,
            _ => return Err("missing ByteBlob".into()),
        };
        decode(&bytes).map_err(String::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stream(props: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = vec![0; 16];
        b.extend(b"\x05Start\x05");
        b.extend((props.len() as u32).to_le_bytes());
        for (name, bytes) in props {
            b.extend([14, name.len() as u8]);
            b.extend(name.as_bytes());
            b.extend(*bytes);
        }
        let end = b.len() as u32;
        b[..4].copy_from_slice(&end.to_le_bytes());
        b.extend(b"\x08TypeInfo");
        b
    }
    #[test]
    fn sizes_are_typed_and_opaque_values_are_skipped() {
        let mut text = vec![0x13, 0xc1, 0x4b, 0x54, 0xa6];
        text.extend([5; 16]);
        let size = &[20, 90, 0, 0, 0, 45, 0, 0, 0];
        let b = stream(&[
            ("Other", b"\xfe\x06\0\0\0\x0e\x04Size"),
            ("Size", size),
            ("TextOff", &text),
        ]);
        let p = decode(&b).unwrap();
        assert_eq!(p.size.unwrap().width, 90);
        assert_eq!(p.text_off, Some([5; 16]));
        for end in 0..b.len() {
            assert!(decode(&b[..end]).is_err())
        }
        for bad in [
            stream(&[("Size", size), ("Size", size)]),
            stream(&[("Size", size), ("Other", &[200])]),
            stream(&[("Other", &[254, 255, 255, 255, 255])]),
        ] {
            assert!(decode(&bad).is_err())
        }
    }
    #[test]
    fn only_single_enabled_process_value_triggers_bind() {
        let mut trigger = vec![18, 1, 0, 0, 0, 255, 6, 0x72, 0x1c, 0x57, 0xa4];
        trigger.extend([1; 16]);
        trigger.extend([1, 0x9f, 0x4b, 0x46]);
        trigger.extend([7; 16]);
        trigger.extend([0; 16]);
        let binding = |v: &[u8], state: &[u8]| {
            decode(&stream(&[
                ("Triggers", v),
                ("DynamicState", state),
                ("ParentProperties", b"\x12\x01\0\0\0\x0e\x0cProcessValue"),
            ]))
        };
        assert_eq!(
            binding(&trigger, b"\x0e\x07Enabled").unwrap().process_tag(),
            Some([7; 16])
        );
        assert_eq!(
            binding(&trigger, b"\x0e\x08Disabled")
                .unwrap()
                .process_tag(),
            None
        );
        trigger[1] = 2;
        assert!(binding(&trigger, b"\x0e\x07Enabled").is_err());
    }
    #[test]
    fn reads_animation_kind_tag_state_and_visibility() {
        let mut trigger = vec![18, 1, 0, 0, 0, 255, 6];
        trigger.extend([0; 20]);
        trigger.extend([1, 0x9f, 0x4b, 0x46]);
        trigger.extend([7; 16]);
        trigger.extend([0; 16]);
        let mut subtype = vec![14, length("Appearance")];
        subtype.extend(b"Appearance");
        let mut state = vec![14, length("Enabled")];
        state.extend(b"Enabled");
        let mut parents = vec![0x12, 2, 0, 0, 0];
        parents.extend([14, length("Flashing")]);
        parents.extend(b"Flashing");
        parents.extend([14, length("Background")]);
        parents.extend(b"Background");
        let descriptions = vec![0x12, 1, 0, 0, 0, 0xfe, 3, 0, 0, 0, 1, 2, 3];
        let mut visibility = vec![0xff, 2];
        visibility.extend(1u32.to_le_bytes());
        let b = stream(&[
            ("AppearanceDescriptions", &descriptions),
            ("HmiSubType", &subtype),
            ("DynamicType", &[0xff, 1, 1, 0, 0, 0]),
            ("ParentProperties", &parents),
            ("Triggers", &trigger),
            ("DynamicState", &state),
            ("VisibilityState", &visibility),
        ]);
        let p = decode(&b).unwrap();
        assert_eq!(p.subtype.as_deref(), Some("Appearance"));
        assert_eq!(p.dynamic_type, Some(1));
        assert_eq!(p.parent_properties, ["Flashing", "Background"]);
        assert!(!p.is_process_value());
        assert_eq!(p.trigger, Some([7; 16]));
        assert!(p.enabled());
        assert_eq!(p.dynamic_state.as_deref(), Some("Enabled"));
        assert_eq!(p.visibility_state, Some(Ok(1)));

        let mut off = trigger.clone();
        off[40..56].fill(0); // no longer relevant; state alone switches it off
        let b = stream(&[
            ("HmiSubType", &subtype),
            (
                "DynamicState",
                &[
                    14,
                    length("Disabled"),
                    b'D',
                    b'i',
                    b's',
                    b'a',
                    b'b',
                    b'l',
                    b'e',
                    b'd',
                ],
            ),
        ]);
        assert!(!decode(&b).unwrap().enabled());
    }

    fn length(text: &str) -> u8 {
        text.len() as u8
    }

    #[test]
    fn skips_type_0x18_length_prefixed_ascii_property() {
        let mut text = vec![0x13, 0xc1, 0x4b, 0x54, 0xa6];
        text.extend([9; 16]);
        let mut info = vec![0x18, 12];
        info.extend_from_slice(b"Sample.Class");
        let b = stream(&[("ComponentInfo", &info), ("Text", &text)]);
        let p = decode(&b).unwrap();
        assert_eq!(p.text, Some([9; 16]));
        assert!(decode(&stream(&[("ComponentInfo", &[0x18, 20, b'x'])])).is_err());
    }
    #[test]
    fn allows_zero_source_id_in_single_process_value_trigger() {
        let make = |src: &[u8], tail: &[u8]| {
            let mut trigger = vec![18, 1, 0, 0, 0, 255, 6];
            trigger.extend_from_slice(src);
            trigger.extend([1, 0x9f, 0x4b, 0x46]);
            trigger.extend([7; 16]);
            trigger.extend_from_slice(tail);
            decode(&stream(&[
                ("Triggers", &trigger),
                ("DynamicState", b"\x0e\x07Enabled"),
                ("ParentProperties", b"\x12\x01\0\0\0\x0e\x0cProcessValue"),
            ]))
        };
        assert_eq!(
            make(&[0; 20], &[0; 16]).unwrap().process_tag(),
            Some([7; 16])
        );
        assert_eq!(
            make(&[0; 20], &[3; 16]).unwrap().process_tag(),
            Some([7; 16])
        );
        assert!(make(&[1; 20], &[0; 16]).is_err());
    }

    fn description_header() -> Vec<u8> {
        let mut out = vec![0];
        out.extend_from_slice(&1i32.to_le_bytes());
        out.extend_from_slice(&(-1i32).to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out
    }

    fn nrbf_text(out: &mut Vec<u8>, text: &str) {
        out.push(text.len() as u8);
        out.extend_from_slice(text.as_bytes());
    }

    #[test]
    fn appearance_description_nested_records_are_limited_in_depth() {
        let mut out = description_header();
        out.push(5);
        out.extend_from_slice(&7i32.to_le_bytes());
        nrbf_text(&mut out, "Node");
        out.extend_from_slice(&1i32.to_le_bytes());
        nrbf_text(&mut out, "next");
        out.push(2);
        out.extend_from_slice(&0i32.to_le_bytes());
        for index in 0..12i32 {
            out.push(1);
            out.extend_from_slice(&(100 + index).to_le_bytes());
            out.extend_from_slice(&7i32.to_le_bytes());
        }
        out.push(10);
        let error = parse_appearance_description(&out).unwrap_err();
        assert!(error.contains("nesting depth exceeds 8"), "{error}");
    }

    #[test]
    fn appearance_description_object_references_are_limited_in_value_count() {
        let mut out = description_header();
        out.push(5);
        out.extend_from_slice(&1i32.to_le_bytes());
        nrbf_text(&mut out, "Root");
        let root_members = 24usize;
        out.extend_from_slice(&(root_members as i32).to_le_bytes());
        for index in 0..root_members {
            nrbf_text(&mut out, &format!("m{index}"));
        }
        out.extend(std::iter::repeat_n(2u8, root_members));
        out.extend_from_slice(&0i32.to_le_bytes());
        out.push(5);
        out.extend_from_slice(&2i32.to_le_bytes());
        nrbf_text(&mut out, "Base");
        let base_members = 60usize;
        out.extend_from_slice(&(base_members as i32).to_le_bytes());
        for index in 0..base_members {
            nrbf_text(&mut out, &format!("b{index}"));
        }
        out.extend(std::iter::repeat_n(0u8, base_members));
        out.extend(std::iter::repeat_n(1u8, base_members));
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend(std::iter::repeat_n(0u8, base_members));
        for _ in 1..root_members {
            out.push(9);
            out.extend_from_slice(&2i32.to_le_bytes());
        }
        let error = parse_appearance_description(&out).unwrap_err();
        assert!(error.contains("too many values"), "{error}");
    }
}
