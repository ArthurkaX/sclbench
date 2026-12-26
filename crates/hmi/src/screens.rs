//! Screens: name and size, and the widgets that carry a caption or a bound
//! tag (directly to a tag or through SYMB as a text list). The LZSS body is
//! decompressed when the record is compressed; the nearby label is a
//! separate function over the widgets using the reference parser's rule
//! (same row within 10 pixels, label starting at most 40 pixels to the
//! right of the bound widget's left edge; first such label wins).

use crate::address::{TagAddress, TagType};
use crate::container::Container;
use crate::lzss;
use crate::record::SkippedRecord;
use crate::strings::{StringStore, read_utf16le};
use crate::tags::{LinearScale, Tag};
use crate::text_lists::Symb;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WidgetKind {
    ViewIn,
    ViewOut,
    ViewComboBox,
    ViewButtons,
    ViewOcx,
    ViewDyn,
    ViewMove,
    ViewDark,
    ViewBar,
    ViewStateButton,
    ViewStdCtrls,
    ViewInfo,
    Unknown(String),
}

impl WidgetKind {
    pub fn from_section(name: &str) -> Self {
        match name {
            "VIEW_IN" => Self::ViewIn,
            "VIEW_OUT" => Self::ViewOut,
            "VIEW_COMBOBOX" => Self::ViewComboBox,
            "VIEW_BUTTONS" => Self::ViewButtons,
            "VIEW_OCX" => Self::ViewOcx,
            "VIEW_DYN" => Self::ViewDyn,
            "VIEW_MOVE" => Self::ViewMove,
            "VIEW_DARK" => Self::ViewDark,
            "VIEW_BAR" => Self::ViewBar,
            "VIEW_STATEBUTTO" => Self::ViewStateButton,
            "VIEW_STDCTRLS" => Self::ViewStdCtrls,
            "VIEW_INFO" => Self::ViewInfo,
            other => Self::Unknown(other.to_owned()),
        }
    }

    fn section_name(&self) -> &str {
        match self {
            Self::ViewIn => "VIEW_IN",
            Self::ViewOut => "VIEW_OUT",
            Self::ViewComboBox => "VIEW_COMBOBOX",
            Self::ViewButtons => "VIEW_BUTTONS",
            Self::ViewOcx => "VIEW_OCX",
            Self::ViewDyn => "VIEW_DYN",
            Self::ViewMove => "VIEW_MOVE",
            Self::ViewDark => "VIEW_DARK",
            Self::ViewBar => "VIEW_BAR",
            Self::ViewStateButton => "VIEW_STATEBUTTO",
            Self::ViewStdCtrls => "VIEW_STDCTRLS",
            Self::ViewInfo => "VIEW_INFO",
            Self::Unknown(name) => name,
        }
    }
}

impl fmt::Display for WidgetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.section_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x1: u16,
    pub y1: u16,
    pub x2: u16,
    pub y2: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingVia {
    Direct,
    Symbol,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WidgetDataType {
    Tag {
        data_type: TagType,
        scaling: Option<LinearScale>,
    },
    TextList,
}

impl fmt::Display for WidgetDataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TextList => write!(f, "TextList"),
            Self::Tag { data_type, scaling } => {
                write!(f, "{data_type}")?;
                if let Some(scale) = scaling {
                    write!(f, " [{scale}]")?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WidgetTag {
    pub name: String,
    pub address: TagAddress,
    pub data_type: WidgetDataType,
    pub via: BindingVia,
    /// SYMB record index when the widget binds through section 0x34.
    pub symb_index: Option<usize>,
}

/// One caption text in a language, parallel to `AlarmText` and
/// `TextListText`; every language of the store is kept in store order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptionText {
    pub lcid: u16,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    pub record_index: usize,
    pub kind: WidgetKind,
    pub rect: Option<Rect>,
    /// The script's caption fallback: language 0, or language 1 when
    /// language 0 is empty.
    pub caption: String,
    /// All caption texts from the string store, in its language order.
    pub captions: Vec<CaptionText>,
    pub tag: Option<WidgetTag>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub index: usize,
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub widgets: Vec<Widget>,
}

/// Assigns each unbound caption label on a screen to at most one closest
/// bound widget on the same row (within 10 px vertically, label ending left of
/// or slightly overlapping the widget with at most a 40 px horizontal gap).
/// Keyed by bound widget index in `widgets`.
pub fn assign_nearby_labels(widgets: &[Widget]) -> std::collections::BTreeMap<usize, String> {
    let mut best_for_label: Vec<(usize, usize, (i32, i32))> = Vec::new();
    for (li, label) in widgets.iter().enumerate() {
        if label.tag.is_some() || label.caption.is_empty() {
            continue;
        }
        let Some(lr) = label.rect else { continue };
        let best = widgets
            .iter()
            .enumerate()
            .filter(|(_, w)| w.tag.is_some())
            .filter_map(|(wi, w)| w.rect.map(|r| (wi, r)))
            .filter(|(_, r)| {
                (i32::from(lr.y1) - i32::from(r.y1)).abs() <= 10
                    && i32::from(lr.x2) <= i32::from(r.x1) + 12
                    && i32::from(r.x1) - i32::from(lr.x2) <= 40
            })
            .map(|(wi, r)| {
                (
                    wi,
                    (
                        (i32::from(r.x1) - i32::from(lr.x2)).abs(),
                        (i32::from(lr.y1) - i32::from(r.y1)).abs(),
                    ),
                )
            })
            .min_by_key(|&(_, dist)| dist);
        if let Some((wi, dist)) = best {
            best_for_label.push((li, wi, dist));
        }
    }
    // If two labels claim the same widget, keep the closer one.
    best_for_label.sort_by_key(|&(_, _, dist)| dist);
    let mut result = std::collections::BTreeMap::new();
    for (li, wi, _) in best_for_label {
        result
            .entry(wi)
            .or_insert_with(|| widgets[li].caption.replace('\n', " "));
    }
    result
}

/// Nearby label for a single bound widget, respecting one-label-per-widget
/// assignment from [`assign_nearby_labels`].
pub fn nearby_label(widgets: &[Widget], bound: &Widget) -> Option<String> {
    let idx = widgets.iter().position(|w| std::ptr::eq(w, bound))?;
    assign_nearby_labels(widgets).remove(&idx)
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

pub(crate) fn parse_screens(
    container: &Container<'_>,
    strings: Option<&StringStore<'_>>,
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
    skipped: &mut Vec<SkippedRecord>,
) -> Vec<Screen> {
    let mut screens = Vec::new();
    for (index, record) in container.records("SCREEN").iter().enumerate() {
        let Some(sr) = record else { continue };
        let Some(screen) =
            parse_screen(container, sr, index, strings, tags, by_var, symbs, skipped)
        else {
            continue;
        };
        screens.push(screen);
    }
    screens
}

#[allow(clippy::too_many_arguments)]
fn parse_screen(
    container: &Container<'_>,
    sr: &[u8],
    index: usize,
    strings: Option<&StringStore<'_>>,
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
    skipped: &mut Vec<SkippedRecord>,
) -> Option<Screen> {
    let skip = |skipped: &mut Vec<SkippedRecord>, reason: &str| {
        skipped.push(SkippedRecord {
            section: "SCREEN".into(),
            index,
            reason: reason.into(),
        });
    };
    let Some(name_len) = read_u16(sr, 2) else {
        skip(skipped, "screen name length past the end of the record");
        return None;
    };
    let name_end = 4usize.checked_add(usize::from(name_len) * 2)?;
    let Some(name_bytes) = sr.get(4..name_end) else {
        skip(skipped, "screen name past the end of the record");
        return None;
    };
    let name = read_utf16le(name_bytes);
    let m = align4(name_end);
    let (Some(ref_count), Some(flags)) = (read_u16(sr, m), read_u16(sr, m + 2)) else {
        skip(
            skipped,
            "screen reference header past the end of the record",
        );
        return None;
    };
    let body_at = m
        .checked_add(4)?
        .checked_add(usize::from(ref_count) * 8)?
        .checked_add(if flags & 4 != 0 { 4 } else { 0 })?;
    if body_at > sr.len() {
        skip(skipped, "screen reference table past the end of the record");
        return None;
    }
    let body = if sr.get(body_at..body_at + 4) == Some(&[0x40, 0x00, 0x00, 0x40]) {
        sr[body_at..].to_vec()
    } else {
        let (Some(expected), Some(checksum), Some(compressed_len)) = (
            read_u32(sr, body_at + 4),
            read_u32(sr, body_at + 8),
            read_u16(sr, body_at + 12),
        ) else {
            skip(
                skipped,
                "compressed screen header past the end of the record",
            );
            return None;
        };
        let start = body_at + 16;
        let Some(raw) = sr.get(start..start.checked_add(usize::from(compressed_len))?) else {
            skip(skipped, "compressed screen data past the end of the record");
            return None;
        };
        match lzss::decompress(raw, expected, Some(checksum)) {
            Ok(body) => body,
            Err(error) => {
                skip(skipped, &format!("compressed screen: {error}"));
                return None;
            }
        }
    };
    if body.len() < 20 {
        skip(skipped, "screen body shorter than its header");
        return None;
    }
    let width = read_u16(&body, 8)?;
    let height = read_u16(&body, 10)?;
    let object_count = usize::from(read_u16(&body, 18)?);
    let objects_end = 20usize.checked_add(object_count.checked_mul(4)?)?;
    if objects_end > body.len() {
        skip(skipped, "screen object table past the end of the body");
        return None;
    }
    let mut widgets = Vec::new();
    for k in 0..object_count {
        let at = 20 + k * 4;
        let Some(oid) = read_u16(&body, at) else {
            break;
        };
        let Some(sec_id) = read_u16(&body, at + 2) else {
            break;
        };
        let sec_name = container
            .name_of(sec_id)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("0x{sec_id:02x}"));
        let Some(rec) = container.record(&sec_name, usize::from(oid)) else {
            skipped.push(SkippedRecord {
                section: sec_name,
                index: usize::from(oid),
                reason: "screen object references a missing record".into(),
            });
            continue;
        };
        let kind = WidgetKind::from_section(&sec_name);
        let Some(widget) = parse_widget(
            rec,
            usize::from(oid),
            kind,
            strings,
            tags,
            by_var,
            symbs,
            skipped,
        ) else {
            continue;
        };
        widgets.push(widget);
    }
    widgets.sort_by_key(|widget| {
        widget
            .rect
            .map_or((9999u16, 9999u16), |rect| (rect.y1, rect.x1))
    });
    Some(Screen {
        index,
        name,
        width,
        height,
        widgets,
    })
}

#[allow(clippy::too_many_arguments)]
fn parse_widget(
    rec: &[u8],
    record_index: usize,
    kind: WidgetKind,
    strings: Option<&StringStore<'_>>,
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
    skipped: &mut Vec<SkippedRecord>,
) -> Option<Widget> {
    if follows_layout(&kind) {
        parse_layout_widget(
            rec,
            record_index,
            kind,
            strings,
            tags,
            by_var,
            symbs,
            skipped,
        )
    } else {
        parse_legacy_widget(
            rec,
            record_index,
            kind,
            strings,
            tags,
            by_var,
            symbs,
            skipped,
        )
    }
}

/// The nine VIEW_* sections whose header, references, style and rectangle
/// sit at the layout confirmed on all 1856 records of the 13 checked
/// panels. VIEW_OCX, VIEW_DARK and VIEW_MOVE do not follow it; their layout
/// is not known and they keep the earlier scan.
fn follows_layout(kind: &WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::ViewIn
            | WidgetKind::ViewOut
            | WidgetKind::ViewComboBox
            | WidgetKind::ViewButtons
            | WidgetKind::ViewDyn
            | WidgetKind::ViewBar
            | WidgetKind::ViewStateButton
            | WidgetKind::ViewStdCtrls
            | WidgetKind::ViewInfo
    )
}

fn caption_reads_at_end(kind: &WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::ViewOut | WidgetKind::ViewButtons | WidgetKind::ViewComboBox
    )
}

fn skip_widget(
    skipped: &mut Vec<SkippedRecord>,
    kind: &WidgetKind,
    record_index: usize,
    reason: &str,
) {
    skipped.push(SkippedRecord {
        section: kind.to_string(),
        index: record_index,
        reason: reason.into(),
    });
}

fn resolve_binding(
    sec_id: u16,
    idx: u16,
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
) -> Option<WidgetTag> {
    match sec_id {
        0x01 => {
            let tag_index = by_var.get(usize::from(idx)).copied().flatten()?;
            let tag = tags.get(tag_index)?;
            Some(WidgetTag {
                name: tag.name.clone(),
                address: tag.address.clone(),
                data_type: WidgetDataType::Tag {
                    data_type: tag.data_type.clone(),
                    scaling: tag.scaling.clone(),
                },
                via: BindingVia::Direct,
                symb_index: None,
            })
        }
        0x34 => {
            let symb = symbs.get(usize::from(idx)).and_then(Option::as_ref)?;
            let tag_index = symb.tag?;
            let tag = tags.get(tag_index)?;
            Some(WidgetTag {
                name: tag.name.clone(),
                address: tag.address.clone(),
                data_type: WidgetDataType::TextList,
                via: BindingVia::Symbol,
                symb_index: Some(usize::from(idx)),
            })
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_layout_widget(
    rec: &[u8],
    record_index: usize,
    kind: WidgetKind,
    strings: Option<&StringStore<'_>>,
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
    skipped: &mut Vec<SkippedRecord>,
) -> Option<Widget> {
    let header = if read_u16(rec, 0) == Some(3) {
        let Some(name_len) = read_u16(rec, 2) else {
            skip_widget(
                skipped,
                &kind,
                record_index,
                "widget name length past the end of the record",
            );
            return None;
        };
        let Some(header) = usize::from(name_len)
            .checked_mul(2)
            .and_then(|n| n.checked_add(4))
            .map(align4)
        else {
            skip_widget(skipped, &kind, record_index, "widget name offset overflows");
            return None;
        };
        if header > rec.len() {
            skip_widget(
                skipped,
                &kind,
                record_index,
                "widget name past the end of the record",
            );
            return None;
        }
        header
    } else {
        4
    };
    let (Some(ref_count), Some(ref_flags)) = (read_u16(rec, header), read_u16(rec, header + 2))
    else {
        skip_widget(
            skipped,
            &kind,
            record_index,
            "widget header past the end of the record",
        );
        return None;
    };
    let Some(refs_end) = usize::from(ref_count)
        .checked_mul(8)
        .and_then(|bytes| header.checked_add(4)?.checked_add(bytes))
    else {
        skip_widget(
            skipped,
            &kind,
            record_index,
            "widget reference table overflows",
        );
        return None;
    };
    if refs_end > rec.len() {
        skip_widget(
            skipped,
            &kind,
            record_index,
            "widget reference table past the end of the record",
        );
        return None;
    }
    let mut bound = None;
    for r in 0..usize::from(ref_count) {
        let at = header + 4 + r * 8;
        let (Some(sec_id), Some(idx)) = (read_u16(rec, at), read_u16(rec, at + 2)) else {
            break;
        };
        if let Some(found) = resolve_binding(sec_id, idx, tags, by_var, symbs) {
            bound = Some(found);
        }
    }
    let Some(body) = refs_end.checked_add(if ref_flags & 4 != 0 { 4 } else { 0 }) else {
        skip_widget(skipped, &kind, record_index, "widget body offset overflows");
        return None;
    };
    let Some(rect_end) = body.checked_add(12) else {
        skip_widget(
            skipped,
            &kind,
            record_index,
            "widget rectangle offset overflows",
        );
        return None;
    };
    if rect_end > rec.len() {
        skip_widget(
            skipped,
            &kind,
            record_index,
            "widget body shorter than style and rectangle",
        );
        return None;
    }
    let rect = read_layout_rect(rec, body);
    let (caption, captions) = if caption_reads_at_end(&kind) {
        extract_caption_at_end(rec, strings)
    } else {
        extract_caption_scan(rec, strings)
    };
    if bound.is_none() && caption.is_empty() {
        return None;
    }
    Some(Widget {
        record_index,
        kind,
        rect,
        caption,
        captions,
        tag: bound,
    })
}

fn read_layout_rect(rec: &[u8], body: usize) -> Option<Rect> {
    let x1 = read_u16(rec, body + 4)?;
    let y1 = read_u16(rec, body + 6)?;
    let x2 = read_u16(rec, body + 8)?;
    let y2 = read_u16(rec, body + 10)?;
    if x1 <= x2 && x2 <= 2000 && y1 <= y2 && y2 <= 2000 {
        Some(Rect { x1, y1, x2, y2 })
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_legacy_widget(
    rec: &[u8],
    record_index: usize,
    kind: WidgetKind,
    strings: Option<&StringStore<'_>>,
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
    skipped: &mut Vec<SkippedRecord>,
) -> Option<Widget> {
    let header_offset = if read_u16(rec, 0) == Some(3) {
        let Some(name_len) = read_u16(rec, 2) else {
            skip_widget(
                skipped,
                &kind,
                record_index,
                "widget name length past the end of the record",
            );
            return None;
        };
        let Some(offset) = usize::from(name_len)
            .checked_mul(2)
            .and_then(|n| n.checked_add(4))
            .map(align4)
        else {
            skip_widget(skipped, &kind, record_index, "widget name offset overflows");
            return None;
        };
        if offset > rec.len() {
            skip_widget(
                skipped,
                &kind,
                record_index,
                "widget name past the end of the record",
            );
            return None;
        }
        offset
    } else {
        0
    };
    let (Some(version), Some(ref_count)) = (
        read_u32(rec, header_offset),
        read_u16(rec, header_offset + 4),
    ) else {
        skip_widget(
            skipped,
            &kind,
            record_index,
            "widget header past the end of the record",
        );
        return None;
    };
    let mut bound = None;
    if matches!(version, 1 | 9) && ref_count < 32 {
        let Some(refs_end) = usize::from(ref_count)
            .checked_mul(8)
            .and_then(|bytes| header_offset.checked_add(8)?.checked_add(bytes))
        else {
            skip_widget(
                skipped,
                &kind,
                record_index,
                "widget reference table overflows",
            );
            return None;
        };
        if refs_end > rec.len() {
            skip_widget(
                skipped,
                &kind,
                record_index,
                "widget reference table past the end of the record",
            );
            return None;
        }
        for r in 0..usize::from(ref_count) {
            let at = header_offset + 8 + r * 8;
            let (Some(sec_id), Some(idx)) = (read_u16(rec, at), read_u16(rec, at + 2)) else {
                break;
            };
            if let Some(found) = resolve_binding(sec_id, idx, tags, by_var, symbs) {
                bound = Some(found);
            }
        }
    }
    let rect = extract_rect_scan(rec);
    let (caption, captions) = extract_caption_scan(rec, strings);
    if bound.is_none() && caption.is_empty() {
        return None;
    }
    Some(Widget {
        record_index,
        kind,
        rect,
        caption,
        captions,
        tag: bound,
    })
}

fn extract_rect_scan(rec: &[u8]) -> Option<Rect> {
    let limit = rec.len().saturating_sub(12).min(96);
    let mut offset = 8usize;
    while offset < limit {
        if rec.get(offset..offset + 2) == Some(&[0x00, 0x00]) && rec.get(offset + 3) == Some(&0x50)
        {
            let x1 = read_u16(rec, offset + 4)?;
            let y1 = read_u16(rec, offset + 6)?;
            let x2 = read_u16(rec, offset + 8)?;
            let y2 = read_u16(rec, offset + 10)?;
            if x1 <= x2 && x2 <= 2000 && y1 <= y2 && y2 <= 2000 {
                return Some(Rect { x1, y1, x2, y2 });
            }
        }
        offset += 2;
    }
    None
}

const CAPTION_MARKER: [u8; 4] = [0xfa, 0xfd, 0xff, 0x0f];

/// In VIEW_OUT, VIEW_BUTTONS and VIEW_COMBOBOX the caption marker is
/// either exactly 24 bytes before the end of the record or absent; there is
/// no search.
fn caption_texts(strings: &StringStore<'_>, text_id: u32) -> (String, Vec<CaptionText>) {
    let captions = strings
        .languages()
        .iter()
        .zip(strings.read_all(text_id))
        .map(|(&lcid, text)| CaptionText { lcid, text })
        .collect();
    (strings.read_first(text_id), captions)
}

fn extract_caption_at_end(
    rec: &[u8],
    strings: Option<&StringStore<'_>>,
) -> (String, Vec<CaptionText>) {
    let Some(strings) = strings else {
        return (String::new(), Vec::new());
    };
    if rec.len() < 24 {
        return (String::new(), Vec::new());
    }
    let marker = rec.len() - 24;
    if rec.get(marker..marker + 4) != Some(&CAPTION_MARKER[..]) {
        return (String::new(), Vec::new());
    }
    let Some(text_id) = read_u32(rec, marker + 4) else {
        return (String::new(), Vec::new());
    };
    caption_texts(strings, text_id)
}

fn extract_caption_scan(
    rec: &[u8],
    strings: Option<&StringStore<'_>>,
) -> (String, Vec<CaptionText>) {
    let Some(strings) = strings else {
        return (String::new(), Vec::new());
    };
    if rec.len() < CAPTION_MARKER.len() {
        return (String::new(), Vec::new());
    }
    let marker = (0..=rec.len() - CAPTION_MARKER.len())
        .rev()
        .find(|&i| rec[i..i + CAPTION_MARKER.len()] == CAPTION_MARKER);
    let Some(marker) = marker else {
        return (String::new(), Vec::new());
    };
    if marker + 8 > rec.len() {
        return (String::new(), Vec::new());
    }
    let Some(text_id) = read_u32(rec, marker + 4) else {
        return (String::new(), Vec::new());
    };
    caption_texts(strings, text_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::{Address, Area, DataType, TagAddress, TagType};

    fn bound_widget(idx: usize, x1: u16, x2: u16) -> Widget {
        Widget {
            record_index: idx,
            kind: WidgetKind::ViewOut,
            rect: Some(Rect {
                x1,
                y1: 0,
                x2,
                y2: 15,
            }),
            caption: String::new(),
            captions: Vec::new(),
            tag: Some(WidgetTag {
                name: format!("T{idx}"),
                address: TagAddress::Plc(Address {
                    area: Area::DataBlock(1),
                    byte: idx as u16,
                    bit: 0,
                    width_bits: 16,
                    elements: 1,
                    sub_type: 0,
                }),
                data_type: WidgetDataType::Tag {
                    data_type: TagType::Plc(DataType::Int),
                    scaling: None,
                },
                via: BindingVia::Direct,
                symb_index: None,
            }),
        }
    }

    #[test]
    fn one_label_attaches_only_to_closest_bound_widget() {
        let widgets = vec![
            Widget {
                record_index: 0,
                kind: WidgetKind::ViewOut,
                rect: Some(Rect {
                    x1: 2,
                    y1: 0,
                    x2: 28,
                    y2: 15,
                }),
                caption: "No:".into(),
                captions: Vec::new(),
                tag: None,
            },
            bound_widget(1, 27, 47),
            bound_widget(2, 48, 96),
            bound_widget(3, 56, 92),
        ];
        assert_eq!(nearby_label(&widgets, &widgets[1]).as_deref(), Some("No:"));
        assert_eq!(nearby_label(&widgets, &widgets[2]), None);
        assert_eq!(nearby_label(&widgets, &widgets[3]), None);
    }

    #[test]
    fn two_language_store_keeps_every_caption() {
        use crate::testfile::{Builder, screen, string_store, widget};
        let file = Builder::new()
            .section(
                "STRINGSTORE",
                4,
                vec![string_store(
                    &[0x0407, 0x0419],
                    &[vec!["Start"], vec!["Launch"]],
                )],
            )
            .section(
                "VIEW_OUT",
                10,
                vec![widget(Some(1), None, Some((10, 20, 100, 40)), false)],
            )
            .section(
                "SCREEN",
                8,
                vec![screen("Main", 320, 240, &[(0, 10)], true)],
            )
            .build();
        let data = crate::Pdata::parse(&file).unwrap();
        let widget = &data.screens[0].widgets[0];
        assert_eq!(widget.caption, "Start");
        assert_eq!(
            widget.captions,
            vec![
                CaptionText {
                    lcid: 0x0407,
                    text: "Start".into(),
                },
                CaptionText {
                    lcid: 0x0419,
                    text: "Launch".into(),
                },
            ]
        );
    }
}
