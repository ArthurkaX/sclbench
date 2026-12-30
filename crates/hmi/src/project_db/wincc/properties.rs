//! A deliberately small subset of the WinCC property stream. The declared
//! property count and end offset must agree, even after a wanted property.
//! Length-delimited opaque values are skipped, never deserialized.
use super::{Value, mdf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

type Id = [u8; 16];

#[derive(Default, Debug)]
pub(super) struct Properties {
    pub size: Option<Size>,
    pub text: Option<Id>,
    pub text_off: Option<Id>,
    pub trigger: Option<Id>,
    process_value: bool,
    enabled: bool,
}

impl Properties {
    pub fn is_process_value(&self) -> bool {
        self.process_value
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
                self.expect(&[1, 0, 0, 0, 14])?;
                p.process_value = self.string()? == "ProcessValue";
            }
            ("DynamicState", 14) => p.enabled = self.string()? == "Enabled",
            ("Triggers", 0x12) => {
                // One trigger with a tag reference. Other target kinds or a second
                // reference require their own interpretation.
                self.expect(&[1, 0, 0, 0, 0xff, 6])?;
                let source = self.take(20)?;
                let zero_source = source == [0; 20];
                if !zero_source && !source.starts_with(&[0x72, 0x1c, 0x57, 0xa4]) {
                    return Err("unexpected property format");
                }
                self.expect(&[1, 0x9f, 0x4b, 0x46])?;
                p.trigger = Some(self.array()?);
                if zero_source {
                    // Seen with an all-zero source ID and an optional trailing GUID.
                    self.take(16)?;
                } else {
                    self.expect(&[0; 16])?;
                }
            }
            (_, 14 | 0x18) => {
                self.string()?;
            }
            (_, 0xfe) => {
                let n = self.word()?;
                self.take(n as usize)?;
            }
            (_, other) => {
                let n = match other {
                    0 => 0,
                    12 => 1,
                    5 | 9 | 0x15 => 4,
                    0xff => 5,
                    0x14 | 0x1a => 8,
                    0x13 => 20,
                    _ => return Err("unsupported property type"),
                };
                self.take(n)?;
            }
        }
        Ok(())
    }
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
            Some(Value::Bytes(b)) => b,
            Some(Value::LobPointer(pointer)) => self
                .lobs
                .as_ref()
                .map_err(ToString::to_string)?
                .read(pointer)
                .map_err(|e| e.to_string())?,
            _ => return Err("missing ByteBlob".into()),
        };
        decode(bytes).map_err(String::from)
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
}
