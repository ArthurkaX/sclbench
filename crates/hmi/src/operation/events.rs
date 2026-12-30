//! Panel key events and action chains from `SOFTKEY`, `ADAPTDEMULTIPLE`,
//! `ADAPTLOOPBREAKE`, `FUNC_SETSYSVAR`, `FUNC_BIT`, `FUNC_BITWORD`,
//! `FUNC_INCDECVAR`, `FUNC_ASSIGN`,
//! `FUNC_LIST`, `FUNC_MSGWIN`, `FUNC_CLEARMSG`, `FUNC_QUITMSG`,
//! `FUNC_UPDATEAREA`, `FUNC_RECIPE_TO_`, `FUNC_RECIPE_FRO`, and `FUNC_OFFLINE`.
//!
//! Layout inferred from the structure of several OP277 panels, one of which
//! names its tags after the physical keys. No source project confirms which
//! key runs which action, so callers show the actions as inferred:
//! - `SCREEN` records reference their `SOFTKEY` record (index 0 is the
//!   global template shared by screens referencing `SOFTKEY[0]`).
//! - `SOFTKEY` body starts with `u32 count` followed by `count` 8-byte
//!   entries: `(u16 slot_id, u16 modifier, u8 vk, u8 event, u16 flags)`.
//!   `modifier & 0x8000` marks key release; low bits `0x03`/`0x0c`/`0x30`
//!   mark Shift/Ctrl/Alt.
//! - Each `ADAPTDEMULTIPLE` referenced by `SOFTKEY` holds a 1-based entry
//!   index (`u32`) in its body and references one or more `FUNC_*` records.
//! - `FUNC_BIT`: 8-byte body with `0x40000000` at offset 4; `op` 0/1/2 is
//!   ResetBit/SetBit/InvertBit. `ADAPTLOOPBREAKE` links to `VAR`.
//! - `FUNC_BITWORD`: 24-byte body with `0x60000000` at offset 4; offset 8 is
//!   the value type: 3 is an `i32` at offset 16 and 5 is an `f64` there (an
//!   exact non-negative whole number is the bit). `op` 0/1/2 is
//!   ResetBitInTag/SetBitInTag/InvertBitInTag; a Bool target with bit 0 stays
//!   ResetBit/SetBit/InvertBit as it was before.
//! - `FUNC_INCDECVAR`: 24-byte body; offset 8 is the value type (3 is an
//!   `i32` at offset 16, 5 is an `f64` there; an exact `i32` is the step);
//!   `op` 0/1 is IncreaseValue/DecreaseValue.
//! - `FUNC_ASSIGN`: offset 8 is the value type: 3 is an `i32` at offset 16,
//!   5 is an IEEE-754 `f64` there; `ADAPTLOOPBREAKE` links to `VAR`.
//! - `FUNC_SETSYSVAR`: `op=2`, `sysvar=19` activates the screen number at
//!   body offset 16 (`u32`); `op=1`, selector `3` (24-byte body, fixed words
//!   at offsets 4, 12, 20) sets the language (`i32` at offset 16, `-1` = next
//!   language); `op=3` (8-byte body, `u32` at offset 4 = `0`) activates the
//!   previous screen.
//! - `FUNC_OFFLINE`: `op=0` (24-byte body, fixed words at offsets 4, 8, 12,
//!   20) sets the device mode (`u32` at offset 16).

use crate::address::{DataType, TagAddress, TagType};
use crate::container::Container;
use crate::record::SkippedRecord;
use crate::tags::Tag;
use std::collections::BTreeMap;
use std::fmt;

const MAX_LIST_DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEdge {
    Press,
    Release,
}

impl fmt::Display for KeyEdge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Press => write!(f, "press"),
            Self::Release => write!(f, "release"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeDirection {
    ToPlc,
    FromPlc,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    ActivateScreen {
        screen_number: u32,
    },
    ActivatePreviousScreen,
    SetLanguage {
        value: i32,
    },
    SetDeviceMode {
        mode: u32,
    },
    SetBit {
        tag: Option<usize>,
        tag_name: Option<String>,
        address: Option<TagAddress>,
    },
    ResetBit {
        tag: Option<usize>,
        tag_name: Option<String>,
        address: Option<TagAddress>,
    },
    InvertBit {
        tag: Option<usize>,
        tag_name: Option<String>,
        address: Option<TagAddress>,
    },
    SetBitInTag {
        tag: Option<usize>,
        tag_name: Option<String>,
        address: Option<TagAddress>,
        bit: u32,
    },
    ResetBitInTag {
        tag: Option<usize>,
        tag_name: Option<String>,
        address: Option<TagAddress>,
        bit: u32,
    },
    InvertBitInTag {
        tag: Option<usize>,
        tag_name: Option<String>,
        address: Option<TagAddress>,
        bit: u32,
    },
    IncreaseValue {
        tag: Option<usize>,
        tag_name: Option<String>,
        address: Option<TagAddress>,
        step: i32,
    },
    DecreaseValue {
        tag: Option<usize>,
        tag_name: Option<String>,
        address: Option<TagAddress>,
        step: i32,
    },
    SetTagValue {
        tag: Option<usize>,
        tag_name: Option<String>,
        address: Option<TagAddress>,
        value: f64,
    },
    QuitMessage,
    ClearMessages,
    MessageWindow {
        index: usize,
        op: u32,
    },
    UpdateArea {
        index: usize,
        mode: u16,
        id: u16,
    },
    RecipeTransfer {
        direction: RecipeDirection,
        index: usize,
    },
    List(Vec<Action>),
    /// `SECURITY_MONITO` wrapper: `level` is its access level and `inner` the
    /// action it guards. `SECURITY_UNIT` is never read.
    Protected {
        level: u32,
        inner: Box<Action>,
    },
    /// Action referencing a skipped password-bearing security section
    /// (`SECURITY_UNIT`, `FUNC_SETPASSWOR`). The target record is never read.
    SecuritySkipped {
        section: String,
        index: usize,
    },
    Other {
        section: String,
        index: usize,
    },
}

impl Action {
    /// The OP277 runtime pairs `FUNC_MSGWIN` ops 6 and 7 as showing and
    /// hiding the alarm window (Q27 runtime semantics); any other operation
    /// keeps its number.
    pub fn message_window_label(op: u32) -> String {
        match op {
            6 => "ShowAlarmWindow()".to_owned(),
            7 => "HideAlarmWindow()".to_owned(),
            _ => format!("MessageWindow(op={op})"),
        }
    }

    /// Returns the PLC/HMI tag index referenced directly by this action, if any.
    pub fn referenced_tags(&self, out: &mut Vec<usize>) {
        match self {
            Self::SetBit { tag: Some(i), .. }
            | Self::ResetBit { tag: Some(i), .. }
            | Self::InvertBit { tag: Some(i), .. }
            | Self::SetBitInTag { tag: Some(i), .. }
            | Self::ResetBitInTag { tag: Some(i), .. }
            | Self::InvertBitInTag { tag: Some(i), .. }
            | Self::IncreaseValue { tag: Some(i), .. }
            | Self::DecreaseValue { tag: Some(i), .. }
            | Self::SetTagValue { tag: Some(i), .. } => out.push(*i),
            Self::List(items) => {
                for item in items {
                    item.referenced_tags(out);
                }
            }
            Self::Protected { inner, .. } => inner.referenced_tags(out),
            _ => {}
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::ActivateScreen { screen_number } => format!("ActivateScreen({screen_number})"),
            Self::ActivatePreviousScreen => "ActivatePreviousScreen()".into(),
            Self::SetLanguage { value } => format!("SetLanguage({value})"),
            Self::SetDeviceMode { mode } => format!("SetDeviceMode({mode})"),
            Self::SetBit {
                tag_name, address, ..
            } => {
                format!(
                    "SetBit({})",
                    fmt_target(tag_name.as_deref(), address.as_ref())
                )
            }
            Self::ResetBit {
                tag_name, address, ..
            } => {
                format!(
                    "ResetBit({})",
                    fmt_target(tag_name.as_deref(), address.as_ref())
                )
            }
            Self::InvertBit {
                tag_name, address, ..
            } => {
                format!(
                    "InvertBit({})",
                    fmt_target(tag_name.as_deref(), address.as_ref())
                )
            }
            Self::SetBitInTag {
                tag_name,
                address,
                bit,
                ..
            } => format!(
                "SetBitInTag({}, {bit})",
                fmt_target(tag_name.as_deref(), address.as_ref())
            ),
            Self::ResetBitInTag {
                tag_name,
                address,
                bit,
                ..
            } => format!(
                "ResetBitInTag({}, {bit})",
                fmt_target(tag_name.as_deref(), address.as_ref())
            ),
            Self::InvertBitInTag {
                tag_name,
                address,
                bit,
                ..
            } => format!(
                "InvertBitInTag({}, {bit})",
                fmt_target(tag_name.as_deref(), address.as_ref())
            ),
            Self::IncreaseValue {
                tag_name,
                address,
                step,
                ..
            } => format!(
                "IncreaseValue({}, {step})",
                fmt_target(tag_name.as_deref(), address.as_ref())
            ),
            Self::DecreaseValue {
                tag_name,
                address,
                step,
                ..
            } => format!(
                "DecreaseValue({}, {step})",
                fmt_target(tag_name.as_deref(), address.as_ref())
            ),
            Self::SetTagValue {
                tag_name,
                address,
                value,
                ..
            } => format!(
                "SetValue({}, {value})",
                fmt_target(tag_name.as_deref(), address.as_ref())
            ),
            Self::QuitMessage => "AcknowledgeAlarm()".into(),
            Self::ClearMessages => "ClearMessages()".into(),
            Self::MessageWindow { op, .. } => Self::message_window_label(*op),
            Self::UpdateArea { mode, id, .. } => format!("UpdateArea(mode={mode}, id={id})"),
            Self::RecipeTransfer { direction, .. } => match direction {
                RecipeDirection::ToPlc => "RecipeToPlc()".into(),
                RecipeDirection::FromPlc => "RecipeFromPlc()".into(),
            },
            Self::List(items) => items
                .iter()
                .map(Self::summary)
                .collect::<Vec<_>>()
                .join("; "),
            Self::Protected { level, inner } => {
                format!("Protected(level={level}, {})", inner.summary())
            }
            Self::SecuritySkipped { section, .. } => format!("SecuritySkipped({section})"),
            Self::Other { section, index } => format!("{section}[{index}]"),
        }
    }
}

fn fmt_target(name: Option<&str>, address: Option<&TagAddress>) -> String {
    match (name, address) {
        (Some(n), Some(a)) => format!("{n} ({a})"),
        (Some(n), None) => n.to_owned(),
        (None, Some(a)) => a.to_string(),
        (None, None) => "?".into(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyBinding {
    /// 1-based entry index inside the `SOFTKEY` record.
    pub entry: usize,
    /// Human-readable OP277 key name (e.g. `F1`, `K3`, `ACK`, `ENTER`), when known.
    pub key_name: String,
    pub vk: u8,
    pub modifier: u16,
    pub event: u8,
    pub edge: KeyEdge,
    pub slot_id: Option<u16>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenEvents {
    pub screen_index: usize,
    pub softkey_index: usize,
    pub uses_global: bool,
    pub bindings: Vec<KeyBinding>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Events {
    /// Bindings from the global `SOFTKEY[0]` template, if present.
    pub global: Vec<KeyBinding>,
    /// Per-screen bindings resolved through `SCREEN` -> `SOFTKEY`.
    pub by_screen: Vec<ScreenEvents>,
}

/// Maps OP277 `(modifier & 0x7fff, vk)` to the physical key name, inferred
/// from a panel whose tags are named after its keys and from the global
/// ACK/ENTER bindings.
pub fn op277_key_name(modifier: u16, vk: u8) -> String {
    let m = modifier & 0x7fff;
    match (m, vk) {
        (0x00, 0x70..=0x7b) => format!("F{}", vk - 0x70 + 1),
        (0x03, 0x70) => "F13".into(),
        (0x03, 0x71) => "F14".into(),
        (0x03, 0x78..=0x7b) => format!("K{}", vk - 0x78 + 1),
        (0x0c, 0x70..=0x75) => format!("K{}", vk - 0x70 + 5),
        (0x30, 0x70) => "ACK".into(),
        (0x00, 0x0d) => "ENTER".into(),
        (0x00, _) => format!("VK_{vk:02X}"),
        _ => format!("mod{m:02X}+VK_{vk:02X}"),
    }
}

fn read_u8(data: &[u8], offset: usize) -> Option<u8> {
    data.get(offset).copied()
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let b = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let b = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_i32(data: &[u8], offset: usize) -> Option<i32> {
    let b = data.get(offset..offset.checked_add(4)?)?;
    Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_f64(data: &[u8], offset: usize) -> Option<f64> {
    let b = data.get(offset..offset.checked_add(8)?)?;
    Some(f64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

struct ParsedRecord<'a> {
    refs: Vec<(u16, u16)>,
    body: &'a [u8],
}

fn parse_generic(rec: &[u8], force_named: bool) -> Option<ParsedRecord<'_>> {
    if rec.len() < 8 {
        return None;
    }
    let u0 = read_u16(rec, 0)?;
    let u1 = read_u16(rec, 2)?;
    let hdr = if force_named || u0 == 3 {
        align4(4usize.checked_add(usize::from(u1).checked_mul(2)?)?)
    } else {
        4
    };
    let rc = usize::from(read_u16(rec, hdr)?);
    let rf = read_u16(rec, hdr + 2)?;
    let refs_end = hdr.checked_add(4)?.checked_add(rc.checked_mul(8)?)?;
    if refs_end > rec.len() {
        return None;
    }
    let mut refs = Vec::with_capacity(rc);
    for r in 0..rc {
        let at = hdr + 4 + r * 8;
        refs.push((read_u16(rec, at)?, read_u16(rec, at + 2)?));
    }
    let body_off = refs_end.checked_add(if rf & 4 != 0 { 4 } else { 0 })?;
    if body_off > rec.len() {
        return None;
    }
    Some(ParsedRecord {
        refs,
        body: &rec[body_off..],
    })
}

/// Access levels from `SECURITY_MONITO` records that point directly at a
/// `VAR` or `LIMIT` record. The `SECURITY_UNIT` reference is filtered out
/// before any record lookup; several wrappers on one record keep the highest
/// level.
pub(crate) fn collect_auth_levels(
    container: &Container<'_>,
) -> (BTreeMap<usize, u32>, BTreeMap<usize, u32>) {
    let mut var_auth = BTreeMap::new();
    let mut limit_auth = BTreeMap::new();
    for rec in container.records("SECURITY_MONITO").iter().flatten() {
        let Some(parsed) = parse_generic(rec, false) else {
            continue;
        };
        let level = read_u32(parsed.body, 0).unwrap_or(0);
        for &(sid, idx) in &parsed.refs {
            if sid == 0x2e || container.name_of(sid) == Some("SECURITY_UNIT") {
                continue;
            }
            let map = match container.name_of(sid) {
                Some("VAR") => &mut var_auth,
                Some("LIMIT") => &mut limit_auth,
                _ => continue,
            };
            let key = usize::from(idx);
            map.entry(key)
                .and_modify(|current: &mut u32| *current = (*current).max(level))
                .or_insert(level);
        }
    }
    (var_auth, limit_auth)
}

fn resolve_loopbreaker_tag(
    container: &Container<'_>,
    refs: &[(u16, u16)],
    tags: &[Tag],
    by_var: &[Option<usize>],
) -> (Option<usize>, Option<String>, Option<TagAddress>) {
    for &(sec_id, idx) in refs {
        if container.name_of(sec_id) != Some("ADAPTLOOPBREAKE") {
            continue;
        }
        let Some(lb_rec) = container.record("ADAPTLOOPBREAKE", usize::from(idx)) else {
            continue;
        };
        let Some(lb) = parse_generic(lb_rec, false) else {
            continue;
        };
        for &(s2, i2) in &lb.refs {
            if container.name_of(s2) == Some("VAR")
                && let Some(tag_idx) = by_var.get(usize::from(i2)).copied().flatten()
                && let Some(tag) = tags.get(tag_idx)
            {
                return (
                    Some(tag_idx),
                    Some(tag.name.clone()),
                    Some(tag.address.clone()),
                );
            }
        }
    }
    (None, None, None)
}

fn typed_i32(body: &[u8]) -> Option<i32> {
    match read_u32(body, 8)? {
        3 => read_i32(body, 16),
        5 => {
            let value = read_f64(body, 16)?;
            if value.is_finite()
                && value.fract() == 0.0
                && value >= f64::from(i32::MIN)
                && value <= f64::from(i32::MAX)
            {
                Some(value as i32)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn typed_bit(body: &[u8]) -> Option<u32> {
    match read_u32(body, 8)? {
        3 => u32::try_from(read_i32(body, 16)?).ok(),
        5 => {
            let value = read_f64(body, 16)?;
            if value.is_finite()
                && value.fract() == 0.0
                && value >= 0.0
                && value <= f64::from(u32::MAX)
            {
                Some(value as u32)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn tag_is_bool(tags: &[Tag], tag: Option<usize>) -> bool {
    tag.and_then(|index| tags.get(index))
        .is_some_and(|tag| tag.data_type == TagType::Plc(DataType::Bool))
}

fn resolve_func(
    container: &Container<'_>,
    sec_name: &str,
    index: usize,
    tags: &[Tag],
    by_var: &[Option<usize>],
    depth: usize,
) -> Action {
    let Some(rec) = container.record(sec_name, index) else {
        if matches!(
            sec_name,
            "0x2d" | "0xf7" | "SECURITY_MONITO" | "SECURITY_UNIT" | "FUNC_SETPASSWOR"
        ) {
            return Action::SecuritySkipped {
                section: match sec_name {
                    "0x2d" => "SECURITY_MONITO",
                    "0xf7" => "FUNC_SETPASSWOR",
                    other => other,
                }
                .to_owned(),
                index,
            };
        }
        return Action::Other {
            section: sec_name.to_owned(),
            index,
        };
    };
    let Some(parsed) = parse_generic(rec, false) else {
        if sec_name == "SECURITY_MONITO" {
            return Action::SecuritySkipped {
                section: "SECURITY_MONITO".into(),
                index,
            };
        }
        return Action::Other {
            section: sec_name.to_owned(),
            index,
        };
    };
    match sec_name {
        "FUNC_SETSYSVAR" => {
            if let (Some(op), Some(sysvar), Some(val)) = (
                read_u32(parsed.body, 0),
                read_u32(parsed.body, 8),
                read_u32(parsed.body, 16),
            ) && op == 2
                && sysvar == 19
            {
                return Action::ActivateScreen { screen_number: val };
            }
            if parsed.body.len() == 8
                && read_u32(parsed.body, 0) == Some(3)
                && read_u32(parsed.body, 4) == Some(0)
            {
                return Action::ActivatePreviousScreen;
            }
            if parsed.body.len() == 24
                && read_u32(parsed.body, 0) == Some(1)
                && read_u32(parsed.body, 4) == Some(0x8000_0000)
                && read_u32(parsed.body, 8) == Some(3)
                && read_u32(parsed.body, 12) == Some(0)
                && read_u32(parsed.body, 20) == Some(0xffff_ffff)
                && let Some(value) = read_i32(parsed.body, 16)
            {
                return Action::SetLanguage { value };
            }
            Action::Other {
                section: sec_name.to_owned(),
                index,
            }
        }
        "FUNC_OFFLINE" => {
            if parsed.body.len() == 24
                && read_u32(parsed.body, 0) == Some(0)
                && read_u32(parsed.body, 4) == Some(0x8000_0000)
                && read_u32(parsed.body, 8) == Some(3)
                && read_u32(parsed.body, 12) == Some(0)
                && read_u32(parsed.body, 20) == Some(0)
                && let Some(mode) = read_u32(parsed.body, 16)
            {
                return Action::SetDeviceMode { mode };
            }
            Action::Other {
                section: sec_name.to_owned(),
                index,
            }
        }
        "FUNC_BIT" => {
            let shape = parsed.body.len() == 8 && read_u32(parsed.body, 4) == Some(0x4000_0000);
            let (tag, tag_name, address) =
                resolve_loopbreaker_tag(container, &parsed.refs, tags, by_var);
            match (shape, read_u32(parsed.body, 0)) {
                (true, Some(0)) => Action::ResetBit {
                    tag,
                    tag_name,
                    address,
                },
                (true, Some(1)) => Action::SetBit {
                    tag,
                    tag_name,
                    address,
                },
                (true, Some(2)) => Action::InvertBit {
                    tag,
                    tag_name,
                    address,
                },
                _ => Action::Other {
                    section: sec_name.to_owned(),
                    index,
                },
            }
        }
        "FUNC_BITWORD" => {
            // Offset 8 is the value type: 3 means i32 at offset 16, 5 means
            // f64 there. The bit number is kept only when that value is an
            // exact non-negative whole number.
            let shape = parsed.body.len() == 24
                && read_u32(parsed.body, 4) == Some(0x6000_0000)
                && read_u32(parsed.body, 12) == Some(0)
                && (read_u32(parsed.body, 8) == Some(5) || read_u32(parsed.body, 20) == Some(0));
            let (tag, tag_name, address) =
                resolve_loopbreaker_tag(container, &parsed.refs, tags, by_var);
            let op = read_u32(parsed.body, 0);
            let bit = typed_bit(parsed.body);
            if !shape || op.is_none() || bit.is_none() {
                return Action::Other {
                    section: sec_name.to_owned(),
                    index,
                };
            }
            let op = op.unwrap_or_default();
            let bit = bit.unwrap_or_default();
            if bit == 0 && tag_is_bool(tags, tag) {
                return match op {
                    0 => Action::ResetBit {
                        tag,
                        tag_name,
                        address,
                    },
                    1 => Action::SetBit {
                        tag,
                        tag_name,
                        address,
                    },
                    2 => Action::InvertBit {
                        tag,
                        tag_name,
                        address,
                    },
                    _ => Action::Other {
                        section: sec_name.to_owned(),
                        index,
                    },
                };
            }
            match op {
                0 => Action::ResetBitInTag {
                    tag,
                    tag_name,
                    address,
                    bit,
                },
                1 => Action::SetBitInTag {
                    tag,
                    tag_name,
                    address,
                    bit,
                },
                2 => Action::InvertBitInTag {
                    tag,
                    tag_name,
                    address,
                    bit,
                },
                _ => Action::Other {
                    section: sec_name.to_owned(),
                    index,
                },
            }
        }
        "FUNC_INCDECVAR" => {
            let shape = parsed.body.len() == 24
                && read_u32(parsed.body, 4) == Some(0x6000_0000)
                && read_u32(parsed.body, 12) == Some(0)
                && (read_u32(parsed.body, 8) == Some(5) || read_u32(parsed.body, 20) == Some(0));
            let (tag, tag_name, address) =
                resolve_loopbreaker_tag(container, &parsed.refs, tags, by_var);
            match (shape, read_u32(parsed.body, 0), typed_i32(parsed.body)) {
                (true, Some(0), Some(step)) => Action::IncreaseValue {
                    tag,
                    tag_name,
                    address,
                    step,
                },
                (true, Some(1), Some(step)) => Action::DecreaseValue {
                    tag,
                    tag_name,
                    address,
                    step,
                },
                _ => Action::Other {
                    section: sec_name.to_owned(),
                    index,
                },
            }
        }
        "FUNC_ASSIGN" => {
            let (tag, tag_name, address) =
                resolve_loopbreaker_tag(container, &parsed.refs, tags, by_var);
            let value = match read_u32(parsed.body, 8) {
                Some(3) => read_i32(parsed.body, 16).map(f64::from),
                Some(5) => read_f64(parsed.body, 16),
                _ => None,
            };
            if let Some(value) = value {
                Action::SetTagValue {
                    tag,
                    tag_name,
                    address,
                    value,
                }
            } else {
                Action::Other {
                    section: sec_name.to_owned(),
                    index,
                }
            }
        }
        "FUNC_QUITMSG" => Action::QuitMessage,
        "FUNC_CLEARMSG" => Action::ClearMessages,
        "FUNC_MSGWIN" => Action::MessageWindow {
            index,
            op: read_u32(parsed.body, 0).unwrap_or(0),
        },
        "FUNC_UPDATEAREA" => Action::UpdateArea {
            index,
            mode: read_u16(parsed.body, 0).unwrap_or(0),
            id: read_u16(parsed.body, 2).unwrap_or(0),
        },
        "FUNC_RECIPE_TO_" => Action::RecipeTransfer {
            direction: RecipeDirection::ToPlc,
            index,
        },
        "FUNC_RECIPE_FRO" => Action::RecipeTransfer {
            direction: RecipeDirection::FromPlc,
            index,
        },
        "SECURITY_MONITO" if depth < MAX_LIST_DEPTH => {
            // Layout seen in the panels: refs = (SECURITY_UNIT, target) and
            // body u32[0] is the access level. The SECURITY_UNIT ref is
            // filtered out before any record lookup, so it is never read.
            let level = read_u32(parsed.body, 0).unwrap_or(0);
            let target = parsed
                .refs
                .iter()
                .find(|&&(sid, _)| container.name_of(sid) != Some("SECURITY_UNIT") && sid != 0x2e);
            let inner = match target {
                Some(&(sid, idx)) => {
                    let name = container
                        .name_of(sid)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("0x{sid:02x}"));
                    resolve_func(container, &name, usize::from(idx), tags, by_var, depth + 1)
                }
                None => Action::Other {
                    section: "SECURITY_MONITO".to_owned(),
                    index,
                },
            };
            Action::Protected {
                level,
                inner: Box::new(inner),
            }
        }
        "FUNC_LIST" if depth < MAX_LIST_DEPTH => {
            let count = usize::from(read_u16(parsed.body, 0).unwrap_or(0));
            let mut items = Vec::with_capacity(count);
            for i in 0..count {
                let at = 2 + i * 4;
                let (Some(sid), Some(idx)) =
                    (read_u16(parsed.body, at), read_u16(parsed.body, at + 2))
                else {
                    break;
                };
                let child = container
                    .name_of(sid)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("0x{sid:02x}"));
                items.push(resolve_func(
                    container,
                    &child,
                    usize::from(idx),
                    tags,
                    by_var,
                    depth + 1,
                ));
            }
            // Also follow any direct ADAPTDEMULTIPLE references attached to FUNC_LIST.
            for &(sid, idx) in &parsed.refs {
                if container.name_of(sid) == Some("ADAPTDEMULTIPLE")
                    && let Some(adapt_rec) = container.record("ADAPTDEMULTIPLE", usize::from(idx))
                    && let Some(adapt) = parse_generic(adapt_rec, false)
                {
                    for &(fsid, fidx) in &adapt.refs {
                        let fname = container
                            .name_of(fsid)
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("0x{fsid:02x}"));
                        items.push(resolve_func(
                            container,
                            &fname,
                            usize::from(fidx),
                            tags,
                            by_var,
                            depth + 1,
                        ));
                    }
                }
            }
            Action::List(items)
        }
        _ => Action::Other {
            section: sec_name.to_owned(),
            index,
        },
    }
}

/// Map a widget reference's third field to the same event name the project
/// uses for its item scripts. Unknown values stay unread.
pub(crate) fn widget_event_name(field3: u32) -> Option<&'static str> {
    match field3 {
        0x8000_0000 => Some("OnClick"),
        0x8019_0000 => Some("OnButtonDown"),
        0x801a_0000 => Some("OnButtonUp"),
        0x8039_0000 => Some("SelectField"),
        0x801b_0000 => Some("Changed"),
        0x8141_0000 => Some("OnFinishInput"),
        _ => None,
    }
}

/// Resolve one widget event's function reference through the same action
/// resolver as keys, expanding a direct ADAPTDEMULTIPLE reference.
pub(crate) fn resolve_widget_event(
    container: &Container<'_>,
    sec_id: u16,
    index: u16,
    tags: &[Tag],
    by_var: &[Option<usize>],
) -> Vec<Action> {
    let name = container
        .name_of(sec_id)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("0x{sec_id:02x}"));
    if name == "ADAPTDEMULTIPLE" {
        let Some(adapt_rec) = container.record("ADAPTDEMULTIPLE", usize::from(index)) else {
            return vec![Action::Other {
                section: "ADAPTDEMULTIPLE".into(),
                index: usize::from(index),
            }];
        };
        let Some(adapt) = parse_generic(adapt_rec, false) else {
            return vec![Action::Other {
                section: "ADAPTDEMULTIPLE".into(),
                index: usize::from(index),
            }];
        };
        return adapt
            .refs
            .iter()
            .map(|&(sid, idx)| {
                let child = container
                    .name_of(sid)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("0x{sid:02x}"));
                resolve_func(container, &child, usize::from(idx), tags, by_var, 1)
            })
            .collect();
    }
    vec![resolve_func(
        container,
        &name,
        usize::from(index),
        tags,
        by_var,
        0,
    )]
}

fn parse_softkey(
    container: &Container<'_>,
    softkey_index: usize,
    tags: &[Tag],
    by_var: &[Option<usize>],
    skipped: &mut Vec<SkippedRecord>,
) -> (bool, Vec<KeyBinding>) {
    let Some(rec) = container.record("SOFTKEY", softkey_index) else {
        return (false, Vec::new());
    };
    let Some(parsed) = parse_generic(rec, false) else {
        skipped.push(SkippedRecord {
            section: "SOFTKEY".into(),
            index: softkey_index,
            reason: "softkey header past the end of the record".into(),
        });
        return (false, Vec::new());
    };
    let Some(count) = read_u32(parsed.body, 0).map(|v| v as usize) else {
        return (false, Vec::new());
    };
    if parsed.body.len() < 4 + count * 8 {
        skipped.push(SkippedRecord {
            section: "SOFTKEY".into(),
            index: softkey_index,
            reason: "softkey entry table past the end of the record".into(),
        });
        return (false, Vec::new());
    }
    let mut uses_global = false;
    let mut actions_by_entry: BTreeMap<usize, Vec<Action>> = BTreeMap::new();
    for &(sec_id, idx) in &parsed.refs {
        match container.name_of(sec_id) {
            Some("SOFTKEY") if idx == 0 => uses_global = true,
            Some("ADAPTDEMULTIPLE") => {
                let Some(adapt_rec) = container.record("ADAPTDEMULTIPLE", usize::from(idx)) else {
                    continue;
                };
                let Some(adapt) = parse_generic(adapt_rec, false) else {
                    continue;
                };
                let Some(entry_1based) = read_u32(adapt.body, 0).map(|v| v as usize) else {
                    continue;
                };
                if entry_1based == 0 || entry_1based > count {
                    continue;
                }
                let list = actions_by_entry.entry(entry_1based).or_default();
                for &(fsid, fidx) in &adapt.refs {
                    let fname = container
                        .name_of(fsid)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("0x{fsid:02x}"));
                    list.push(resolve_func(
                        container,
                        &fname,
                        usize::from(fidx),
                        tags,
                        by_var,
                        0,
                    ));
                }
            }
            _ => {}
        }
    }
    let mut bindings = Vec::new();
    for e in 0..count {
        let entry = e + 1;
        let Some(actions) = actions_by_entry.remove(&entry) else {
            continue;
        };
        let at = 4 + e * 8;
        let (Some(slot_raw), Some(modifier), Some(vk), Some(event)) = (
            read_u16(parsed.body, at),
            read_u16(parsed.body, at + 2),
            read_u8(parsed.body, at + 4),
            read_u8(parsed.body, at + 5),
        ) else {
            continue;
        };
        let edge = if modifier & 0x8000 != 0 {
            KeyEdge::Release
        } else {
            KeyEdge::Press
        };
        bindings.push(KeyBinding {
            entry,
            key_name: op277_key_name(modifier, vk),
            vk,
            modifier,
            event,
            edge,
            slot_id: (slot_raw != 0xffff).then_some(slot_raw),
            actions,
        });
    }
    (uses_global, bindings)
}

pub(crate) fn parse_events(
    container: &Container<'_>,
    tags: &[Tag],
    by_var: &[Option<usize>],
    skipped: &mut Vec<SkippedRecord>,
) -> Events {
    if !container.has_section("SOFTKEY") {
        return Events::default();
    }
    let (_, global) = parse_softkey(container, 0, tags, by_var, skipped);
    let mut by_screen = Vec::new();
    for (screen_index, sr) in container.records("SCREEN").iter().enumerate() {
        let Some(sr) = sr else { continue };
        let Some(parsed) = parse_generic(sr, true) else {
            continue;
        };
        let Some(softkey_idx) = parsed
            .refs
            .iter()
            .find(|&&(sid, _)| container.name_of(sid) == Some("SOFTKEY"))
            .map(|&(_, idx)| usize::from(idx))
        else {
            continue;
        };
        let (uses_global, bindings) = parse_softkey(container, softkey_idx, tags, by_var, skipped);
        by_screen.push(ScreenEvents {
            screen_index,
            softkey_index: softkey_idx,
            uses_global,
            bindings,
        });
    }
    Events { global, by_screen }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::{Address, Area, DataType, TagAddress, TagType};
    use crate::testfile::Builder;

    #[test]
    fn widget_event_codes_name_their_project_events() {
        for (code, name) in [
            (0x8000_0000, "OnClick"),
            (0x8019_0000, "OnButtonDown"),
            (0x801a_0000, "OnButtonUp"),
            (0x8039_0000, "SelectField"),
            (0x801b_0000, "Changed"),
            (0x8141_0000, "OnFinishInput"),
        ] {
            assert_eq!(widget_event_name(code), Some(name));
        }
        for code in [0, 0x8000_0001, 0x8038_0000, 0x8141_0001] {
            assert_eq!(widget_event_name(code), None);
        }
    }

    fn rec_with_refs(refs: &[(u16, u16)], body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for &(sid, idx) in refs {
            out.extend_from_slice(&sid.to_le_bytes());
            out.extend_from_slice(&idx.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
        }
        out.extend_from_slice(body);
        out
    }

    fn named_screen_with_ref(name: &str, ref_pair: (u16, u16)) -> Vec<u8> {
        let mut out = Vec::new();
        let u16s: Vec<u16> = name.encode_utf16().collect();
        out.extend_from_slice(&3u16.to_le_bytes());
        out.extend_from_slice(&(u16s.len() as u16).to_le_bytes());
        for ch in u16s {
            out.extend_from_slice(&ch.to_le_bytes());
        }
        while out.len() % 4 != 0 {
            out.push(0);
        }
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&ref_pair.0.to_le_bytes());
        out.extend_from_slice(&ref_pair.1.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out
    }

    #[test]
    fn decodes_op277_key_names() {
        assert_eq!(op277_key_name(0x0000, 0x70), "F1");
        assert_eq!(op277_key_name(0x8000, 0x7b), "F12");
        assert_eq!(op277_key_name(0x0003, 0x70), "F13");
        assert_eq!(op277_key_name(0x0003, 0x78), "K1");
        assert_eq!(op277_key_name(0x000c, 0x75), "K10");
        assert_eq!(op277_key_name(0x0030, 0x70), "ACK");
        assert_eq!(op277_key_name(0x0000, 0x0d), "ENTER");
    }

    #[test]
    fn parses_softkey_bit_screen_and_assign_chains() {
        // FUNC_BITWORD: op=1 (SetBit), op=0 (ResetBit)
        let mut bw_set = vec![0u8; 24];
        bw_set[0..4].copy_from_slice(&1u32.to_le_bytes());
        bw_set[4..8].copy_from_slice(&0x6000_0000u32.to_le_bytes());
        bw_set[8..12].copy_from_slice(&3u32.to_le_bytes());
        let mut bw_rst = vec![0u8; 24];
        bw_rst[0..4].copy_from_slice(&0u32.to_le_bytes());
        bw_rst[4..8].copy_from_slice(&0x6000_0000u32.to_le_bytes());
        bw_rst[8..12].copy_from_slice(&3u32.to_le_bytes());
        // FUNC_SETSYSVAR: ActivateScreen(21)
        let mut sv = vec![0u8; 32];
        sv[0..4].copy_from_slice(&2u32.to_le_bytes());
        sv[8..12].copy_from_slice(&19u32.to_le_bytes());
        sv[16..20].copy_from_slice(&21u32.to_le_bytes());
        // FUNC_ASSIGN: SetValue(5.0)
        let mut fa = vec![0u8; 24];
        fa[4..8].copy_from_slice(&0x6000_0000u32.to_le_bytes());
        fa[8..12].copy_from_slice(&5u32.to_le_bytes());
        fa[16..24].copy_from_slice(&5.0f64.to_le_bytes());
        let sk_body = |entries: &[(u16, u16, u8, u8)]| {
            let mut body = (entries.len() as u32).to_le_bytes().to_vec();
            for &(slot, modf, vk, ev) in entries {
                body.extend_from_slice(&slot.to_le_bytes());
                body.extend_from_slice(&modf.to_le_bytes());
                body.push(vk);
                body.push(ev);
                body.extend_from_slice(&0u16.to_le_bytes());
            }
            body
        };
        let sk0 = rec_with_refs(
            &[(0x39, 0), (0x39, 1)],
            &sk_body(&[(0xffff, 0x0000, 0x70, 1), (0xffff, 0x8000, 0x70, 1)]),
        );
        let sk1 = rec_with_refs(
            &[(0x28, 0), (0x39, 2), (0x39, 3)],
            &sk_body(&[(24, 0x0000, 0x78, 1), (0xffff, 0x0000, 0x0d, 3)]),
        );
        let data = Builder::new()
            .device("OP277")
            .section("VAR", 0x01, vec![vec![]])
            .section(
                "ADAPTLOOPBREAKE",
                0x27,
                vec![rec_with_refs(&[(0x01, 0)], &[])],
            )
            .section(
                "FUNC_BITWORD",
                0x6a,
                vec![
                    rec_with_refs(&[(0x27, 0)], &bw_set),
                    rec_with_refs(&[(0x27, 0)], &bw_rst),
                ],
            )
            .section("FUNC_SETSYSVAR", 0x67, vec![rec_with_refs(&[], &sv)])
            .section("FUNC_ASSIGN", 0x0e, vec![rec_with_refs(&[(0x27, 0)], &fa)])
            .section(
                "ADAPTDEMULTIPLE",
                0x39,
                vec![
                    rec_with_refs(&[(0x6a, 0)], &1u32.to_le_bytes()),
                    rec_with_refs(&[(0x6a, 1)], &2u32.to_le_bytes()),
                    rec_with_refs(&[(0x67, 0)], &1u32.to_le_bytes()),
                    rec_with_refs(&[(0x0e, 0)], &2u32.to_le_bytes()),
                ],
            )
            .section("SOFTKEY", 0x28, vec![sk0, sk1])
            .section(
                "SCREEN",
                0x07,
                vec![named_screen_with_ref("001_Start", (0x28, 1))],
            )
            .build();
        let container = Container::parse(&data).unwrap();
        let tag = Tag {
            index: 0,
            name: "Start_Btn".into(),
            address: TagAddress::Plc(Address {
                area: Area::DataBlock(7),
                byte: 12,
                bit: 3,
                width_bits: 1,
                elements: 1,
                sub_type: 0,
            }),
            data_type: TagType::Plc(DataType::Bool),
            scaling: None,
            cycle_ms: 500,
            connection: Some(0),
            datalink: None,
            area_pointers: vec![],
            auth_level: None,
        };
        let mut skipped = Vec::new();
        let ev = parse_events(&container, &[tag], &[Some(0)], &mut skipped);
        assert!(skipped.is_empty());
        assert_eq!(ev.global.len(), 2);
        assert_eq!(ev.global[0].key_name, "F1");
        assert_eq!(ev.global[0].edge, KeyEdge::Press);
        assert_eq!(
            ev.global[0].actions[0].summary(),
            "SetBit(Start_Btn (DB7.DBX12.3))"
        );
        assert_eq!(ev.global[1].edge, KeyEdge::Release);
        assert_eq!(
            ev.global[1].actions[0].summary(),
            "ResetBit(Start_Btn (DB7.DBX12.3))"
        );
        assert_eq!(ev.by_screen.len(), 1);
        assert!(ev.by_screen[0].uses_global);
        assert_eq!(ev.by_screen[0].bindings[0].key_name, "F9");
        assert_eq!(
            ev.by_screen[0].bindings[0].actions[0].summary(),
            "ActivateScreen(21)"
        );
        assert_eq!(ev.by_screen[0].bindings[1].key_name, "ENTER");
        assert_eq!(
            ev.by_screen[0].bindings[1].actions[0].summary(),
            "SetValue(Start_Btn (DB7.DBX12.3), 5)"
        );
    }

    #[test]
    fn security_monito_wraps_target_with_access_level() {
        let mut sv = vec![0u8; 32];
        sv[0..4].copy_from_slice(&2u32.to_le_bytes());
        sv[8..12].copy_from_slice(&19u32.to_le_bytes());
        sv[16..20].copy_from_slice(&21u32.to_le_bytes());
        let monito = rec_with_refs(&[(0x2e, 0), (0x67, 0)], &2u32.to_le_bytes());
        let data = Builder::new()
            .device("OP277")
            .section("FUNC_SETSYSVAR", 0x67, vec![rec_with_refs(&[], &sv)])
            .section("SECURITY_MONITO", 0x2d, vec![monito])
            .build();
        let container = Container::parse(&data).unwrap();
        let action = resolve_func(&container, "SECURITY_MONITO", 0, &[], &[], 0);
        assert_eq!(
            action,
            Action::Protected {
                level: 2,
                inner: Box::new(Action::ActivateScreen { screen_number: 21 }),
            }
        );
        assert_eq!(action.summary(), "Protected(level=2, ActivateScreen(21))");
    }

    #[test]
    fn decodes_set_language_activate_previous_screen_and_set_device_mode() {
        let mut set_lang = vec![0u8; 24];
        set_lang[0..4].copy_from_slice(&1u32.to_le_bytes());
        set_lang[4..8].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        set_lang[8..12].copy_from_slice(&3u32.to_le_bytes());
        set_lang[16..20].copy_from_slice(&(-1i32).to_le_bytes());
        set_lang[20..24].copy_from_slice(&0xffff_ffffu32.to_le_bytes());

        let mut prev_scr = vec![0u8; 8];
        prev_scr[0..4].copy_from_slice(&3u32.to_le_bytes());

        let mut prev_scr_bad_word = prev_scr.clone();
        prev_scr_bad_word[4..8].copy_from_slice(&1u32.to_le_bytes());

        let mut prev_scr_bad_len = vec![0u8; 12];
        prev_scr_bad_len[0..4].copy_from_slice(&3u32.to_le_bytes());

        let mut set_lang_bad_word = set_lang.clone();
        set_lang_bad_word[20..24].copy_from_slice(&0x800eu32.to_le_bytes());

        let mut set_lang_bad_len = set_lang.clone();
        set_lang_bad_len.push(0);

        let mut dev_mode = vec![0u8; 24];
        dev_mode[4..8].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        dev_mode[8..12].copy_from_slice(&3u32.to_le_bytes());
        dev_mode[16..20].copy_from_slice(&2u32.to_le_bytes());

        let mut dev_mode_bad_word = dev_mode.clone();
        dev_mode_bad_word[20..24].copy_from_slice(&1u32.to_le_bytes());

        let mut dev_mode_bad_len = vec![0u8; 20];
        dev_mode_bad_len[4..8].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        dev_mode_bad_len[8..12].copy_from_slice(&3u32.to_le_bytes());

        let data = Builder::new()
            .device("OP277")
            .section(
                "FUNC_SETSYSVAR",
                0x67,
                vec![
                    rec_with_refs(&[], &set_lang),
                    rec_with_refs(&[], &prev_scr),
                    rec_with_refs(&[], &prev_scr_bad_word),
                    rec_with_refs(&[], &prev_scr_bad_len),
                    rec_with_refs(&[], &set_lang_bad_word),
                    rec_with_refs(&[], &set_lang_bad_len),
                ],
            )
            .section(
                "FUNC_OFFLINE",
                0x6b,
                vec![
                    rec_with_refs(&[], &dev_mode),
                    rec_with_refs(&[], &dev_mode_bad_word),
                    rec_with_refs(&[], &dev_mode_bad_len),
                ],
            )
            .build();
        let container = Container::parse(&data).unwrap();

        let lang = resolve_func(&container, "FUNC_SETSYSVAR", 0, &[], &[], 0);
        assert_eq!(lang, Action::SetLanguage { value: -1 });
        assert_eq!(lang.summary(), "SetLanguage(-1)");

        let prev = resolve_func(&container, "FUNC_SETSYSVAR", 1, &[], &[], 0);
        assert_eq!(prev, Action::ActivatePreviousScreen);
        assert_eq!(prev.summary(), "ActivatePreviousScreen()");

        for bad in 2..=5 {
            assert_eq!(
                resolve_func(&container, "FUNC_SETSYSVAR", bad, &[], &[], 0),
                Action::Other {
                    section: "FUNC_SETSYSVAR".into(),
                    index: bad,
                }
            );
        }

        let mode = resolve_func(&container, "FUNC_OFFLINE", 0, &[], &[], 0);
        assert_eq!(mode, Action::SetDeviceMode { mode: 2 });
        assert_eq!(mode.summary(), "SetDeviceMode(2)");

        for bad in 1..=2 {
            assert_eq!(
                resolve_func(&container, "FUNC_OFFLINE", bad, &[], &[], 0),
                Action::Other {
                    section: "FUNC_OFFLINE".into(),
                    index: bad,
                }
            );
        }
    }

    #[test]
    fn decodes_bit_bitword_and_counter_actions_with_their_numbers() {
        let tag = |name: &str, data_type: DataType, bit: u16, width: u16| Tag {
            index: 0,
            name: name.into(),
            address: TagAddress::Plc(Address {
                area: Area::DataBlock(1),
                byte: 0,
                bit,
                width_bits: width,
                elements: 1,
                sub_type: 0,
            }),
            data_type: TagType::Plc(data_type),
            scaling: None,
            cycle_ms: 500,
            connection: Some(0),
            datalink: None,
            area_pointers: vec![],
            auth_level: None,
        };
        let tags = vec![
            tag("Start", DataType::Bool, 0, 1),
            tag("Mode", DataType::Word, 0, 16),
        ];
        let by_var = vec![Some(0), Some(1)];
        let bit_body = |op: u32| {
            let mut body = vec![0u8; 8];
            body[0..4].copy_from_slice(&op.to_le_bytes());
            body[4..8].copy_from_slice(&0x4000_0000u32.to_le_bytes());
            body
        };
        let bitword_body = |op: u32, bit: u32, type_tag: u32| {
            let mut body = vec![0u8; 24];
            body[0..4].copy_from_slice(&op.to_le_bytes());
            body[4..8].copy_from_slice(&0x6000_0000u32.to_le_bytes());
            body[8..12].copy_from_slice(&type_tag.to_le_bytes());
            match type_tag {
                3 => body[16..20].copy_from_slice(&bit.to_le_bytes()),
                5 => body[16..24].copy_from_slice(&f64::from(bit).to_le_bytes()),
                _ => body[16..20].copy_from_slice(&bit.to_le_bytes()),
            }
            body
        };
        let incdec_body = |op: u32, step: i32| {
            let mut body = vec![0u8; 24];
            body[0..4].copy_from_slice(&op.to_le_bytes());
            body[4..8].copy_from_slice(&0x6000_0000u32.to_le_bytes());
            body[8..12].copy_from_slice(&3u32.to_le_bytes());
            body[16..20].copy_from_slice(&step.to_le_bytes());
            body
        };
        let typed_incdec_body = |op: u32, step: i32, type_tag: u32| {
            let mut body = incdec_body(op, step);
            body[8..12].copy_from_slice(&type_tag.to_le_bytes());
            if type_tag == 5 {
                body[16..24].copy_from_slice(&f64::from(step).to_le_bytes());
            }
            body
        };
        let mut bad_bw_f64_integer = bitword_body(1, 3, 5);
        bad_bw_f64_integer[16..24].copy_from_slice(&[3, 0, 0, 0, 0, 0, 0, 0]);
        let mut bad_inc_f64_integer = typed_incdec_body(0, 2, 5);
        bad_inc_f64_integer[16..24].copy_from_slice(&[2, 0, 0, 0, 0, 0, 0, 0]);
        let mut bad_bit = bit_body(1);
        bad_bit[4..8].copy_from_slice(&0x3000_0000u32.to_le_bytes());
        let mut bad_bit_len = bit_body(1);
        bad_bit_len.push(0);
        let mut bad_bw_type = bitword_body(1, 3, 3);
        bad_bw_type[8..12].copy_from_slice(&9u32.to_le_bytes());
        let mut bad_bw_field = bitword_body(1, 3, 3);
        bad_bw_field[20..24].copy_from_slice(&1u32.to_le_bytes());
        let mut bad_bw_len = bitword_body(1, 3, 3);
        bad_bw_len.push(0);
        let mut bad_inc_type = incdec_body(0, 2);
        bad_inc_type[8..12].copy_from_slice(&9u32.to_le_bytes());
        let mut bad_inc_len = incdec_body(0, 2);
        bad_inc_len.push(0);
        let mut bad_inc_field = incdec_body(0, 2);
        bad_inc_field[20..24].copy_from_slice(&1u32.to_le_bytes());
        let data = Builder::new()
            .device("OP277")
            .section("VAR", 0x01, vec![vec![]])
            .section(
                "ADAPTLOOPBREAKE",
                0x27,
                vec![
                    rec_with_refs(&[(0x01, 0)], &[]),
                    rec_with_refs(&[(0x01, 1)], &[]),
                ],
            )
            .section(
                "FUNC_BIT",
                0x69,
                vec![
                    rec_with_refs(&[(0x27, 0)], &bit_body(0)),
                    rec_with_refs(&[(0x27, 0)], &bit_body(1)),
                    rec_with_refs(&[(0x27, 0)], &bit_body(2)),
                    rec_with_refs(&[(0x27, 0)], &bit_body(3)),
                    rec_with_refs(&[(0x27, 0)], &bad_bit),
                    rec_with_refs(&[(0x27, 0)], &bad_bit_len),
                ],
            )
            .section(
                "FUNC_BITWORD",
                0x6a,
                vec![
                    rec_with_refs(&[(0x27, 1)], &bitword_body(0, 5, 3)),
                    rec_with_refs(&[(0x27, 1)], &bitword_body(1, 3, 3)),
                    rec_with_refs(&[(0x27, 1)], &bitword_body(2, 3, 5)),
                    rec_with_refs(&[(0x27, 0)], &bitword_body(1, 0, 3)),
                    rec_with_refs(&[(0x27, 0)], &bitword_body(0, 0, 5)),
                    rec_with_refs(&[(0x27, 0)], &bitword_body(2, 0, 3)),
                    rec_with_refs(&[(0x27, 1)], &bitword_body(1, 0, 3)),
                    rec_with_refs(&[(0x27, 1)], &bitword_body(3, 3, 3)),
                    rec_with_refs(&[(0x27, 1)], &bad_bw_type),
                    rec_with_refs(&[(0x27, 1)], &bad_bw_field),
                    rec_with_refs(&[(0x27, 1)], &bad_bw_len),
                    rec_with_refs(&[(0x27, 1)], &bitword_body(1, 3, 5)),
                    rec_with_refs(&[(0x27, 1)], &bad_bw_f64_integer),
                ],
            )
            .section(
                "FUNC_INCDECVAR",
                0x6c,
                vec![
                    rec_with_refs(&[(0x27, 1)], &incdec_body(0, 2)),
                    rec_with_refs(&[(0x27, 1)], &incdec_body(1, 3)),
                    rec_with_refs(&[(0x27, 1)], &incdec_body(2, 2)),
                    rec_with_refs(&[(0x27, 1)], &incdec_body(0, -1)),
                    rec_with_refs(&[(0x27, 1)], &bad_inc_type),
                    rec_with_refs(&[(0x27, 1)], &bad_inc_len),
                    rec_with_refs(&[(0x27, 1)], &bad_inc_field),
                    rec_with_refs(&[(0x27, 1)], &typed_incdec_body(0, 2, 5)),
                    rec_with_refs(&[(0x27, 1)], &bad_inc_f64_integer),
                ],
            )
            .build();
        let container = Container::parse(&data).unwrap();
        let resolve =
            |name: &str, index: usize| resolve_func(&container, name, index, &tags, &by_var, 0);
        assert_eq!(
            resolve("FUNC_BIT", 0).summary(),
            format!("ResetBit(Start ({}))", tags[0].address)
        );
        assert_eq!(
            resolve("FUNC_BIT", 1).summary(),
            format!("SetBit(Start ({}))", tags[0].address)
        );
        assert_eq!(
            resolve("FUNC_BIT", 2).summary(),
            format!("InvertBit(Start ({}))", tags[0].address)
        );
        for index in 3..=5 {
            assert_eq!(
                resolve("FUNC_BIT", index),
                Action::Other {
                    section: "FUNC_BIT".into(),
                    index,
                }
            );
        }
        assert_eq!(
            resolve("FUNC_BITWORD", 0).summary(),
            format!("ResetBitInTag(Mode ({}), 5)", tags[1].address)
        );
        assert_eq!(
            resolve("FUNC_BITWORD", 1).summary(),
            format!("SetBitInTag(Mode ({}), 3)", tags[1].address)
        );
        assert_eq!(
            resolve("FUNC_BITWORD", 2).summary(),
            format!("InvertBitInTag(Mode ({}), 3)", tags[1].address)
        );
        assert_eq!(
            resolve("FUNC_BITWORD", 3).summary(),
            format!("SetBit(Start ({}))", tags[0].address)
        );
        assert_eq!(
            resolve("FUNC_BITWORD", 4).summary(),
            format!("ResetBit(Start ({}))", tags[0].address)
        );
        assert_eq!(
            resolve("FUNC_BITWORD", 5).summary(),
            format!("InvertBit(Start ({}))", tags[0].address)
        );
        assert_eq!(
            resolve("FUNC_BITWORD", 6).summary(),
            format!("SetBitInTag(Mode ({}), 0)", tags[1].address)
        );
        assert_eq!(
            resolve("FUNC_BITWORD", 11).summary(),
            format!("SetBitInTag(Mode ({}), 3)", tags[1].address)
        );
        for index in (7..=10).chain(12..=12) {
            assert_eq!(
                resolve("FUNC_BITWORD", index),
                Action::Other {
                    section: "FUNC_BITWORD".into(),
                    index,
                }
            );
        }
        assert_eq!(
            resolve("FUNC_INCDECVAR", 0).summary(),
            format!("IncreaseValue(Mode ({}), 2)", tags[1].address)
        );
        assert_eq!(
            resolve("FUNC_INCDECVAR", 1).summary(),
            format!("DecreaseValue(Mode ({}), 3)", tags[1].address)
        );
        assert_eq!(
            resolve("FUNC_INCDECVAR", 2),
            Action::Other {
                section: "FUNC_INCDECVAR".into(),
                index: 2,
            }
        );
        assert_eq!(
            resolve("FUNC_INCDECVAR", 3).summary(),
            format!("IncreaseValue(Mode ({}), -1)", tags[1].address)
        );
        assert_eq!(
            resolve("FUNC_INCDECVAR", 7).summary(),
            format!("IncreaseValue(Mode ({}), 2)", tags[1].address)
        );
        for index in [4, 5, 6, 8] {
            assert_eq!(
                resolve("FUNC_INCDECVAR", index),
                Action::Other {
                    section: "FUNC_INCDECVAR".into(),
                    index,
                }
            );
        }
        let mut assign = vec![0u8; 24];
        assign[4..8].copy_from_slice(&0x6000_0000u32.to_le_bytes());
        assign[8..12].copy_from_slice(&3u32.to_le_bytes());
        assign[16..20].copy_from_slice(&(-7i32).to_le_bytes());
        let mut assign_f64 = assign.clone();
        assign_f64[8..12].copy_from_slice(&5u32.to_le_bytes());
        assign_f64[16..24].copy_from_slice(&2.5f64.to_le_bytes());
        let mut assign_bad = assign.clone();
        assign_bad[8..12].copy_from_slice(&9u32.to_le_bytes());
        let assign_data = Builder::new()
            .device("OP277")
            .section("VAR", 0x01, vec![vec![]])
            .section(
                "ADAPTLOOPBREAKE",
                0x27,
                vec![rec_with_refs(&[(0x01, 1)], &[])],
            )
            .section(
                "FUNC_ASSIGN",
                0x0e,
                vec![
                    rec_with_refs(&[(0x27, 0)], &assign),
                    rec_with_refs(&[(0x27, 0)], &assign_f64),
                    rec_with_refs(&[(0x27, 0)], &assign_bad),
                ],
            )
            .build();
        let assign_container = Container::parse(&assign_data).unwrap();
        assert_eq!(
            resolve_func(&assign_container, "FUNC_ASSIGN", 0, &tags, &by_var, 0).summary(),
            format!("SetValue(Mode ({}), -7)", tags[1].address)
        );
        match resolve_func(&assign_container, "FUNC_ASSIGN", 1, &tags, &by_var, 0) {
            Action::SetTagValue { value, .. } => assert_eq!(value, 2.5),
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(
            resolve_func(&assign_container, "FUNC_ASSIGN", 2, &tags, &by_var, 0),
            Action::Other {
                section: "FUNC_ASSIGN".into(),
                index: 2,
            }
        );
    }

    #[test]
    fn message_window_ops_six_and_seven_are_named_others_stay_numbered() {
        let show = Action::MessageWindow { index: 0, op: 6 };
        let hide = Action::MessageWindow { index: 0, op: 7 };
        let other = Action::MessageWindow { index: 0, op: 2 };
        assert_eq!(show.summary(), "ShowAlarmWindow()");
        assert_eq!(hide.summary(), "HideAlarmWindow()");
        assert_eq!(other.summary(), "MessageWindow(op=2)");
    }
}
