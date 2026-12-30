//! Screens: name and size, and the widgets that carry a caption or a bound
//! tag (directly to a tag or through SYMB as a text list). The LZSS body is
//! decompressed when the record is compressed; the nearby label is a
//! separate function over the widgets using the reference parser's rule
//! (same row within 10 pixels, label starting at most 40 pixels to the
//! right of the bound widget's left edge; first such label wins).

use crate::Action;
use crate::address::{TagAddress, TagType};
use crate::container::{Container, align4, read_u16, read_u32, refs_and_body};
use crate::lzss;
use crate::operation::appearance::{AppearanceDetail, parse_panel_appearance};
use crate::operation::details::{
    AnimationDetail, EnableDetail, MovementDetail, Visibility, VisibilityDetail, parse_panel_limit,
    parse_panel_limit_state, parse_panel_movement, parse_panel_symb_condition,
};
use crate::operation::events::{resolve_widget_event, widget_event_name};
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
pub struct WidgetEvent {
    pub event: String,
    pub field3: u32,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetEventNotRead {
    pub section: String,
    pub index: usize,
    pub field3: u32,
    pub widget_section: String,
}

/// An animation bound to a widget: an appearance, a visibility, enable or
/// movement, an unknown wrapper mode, or a project animation name that is
/// not read. The widget is shown with its animation labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WidgetWrapKind {
    Appearance,
    Visibility { visible: Option<bool> },
    Enable,
    Movement,
    Mode(u32),
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetWrap {
    pub kind: WidgetWrapKind,
    pub tag: Option<String>,
    pub tag_index: Option<usize>,
    /// Appearance rows when this is a known appearance animation.
    pub appearance: Option<AppearanceDetail>,
    /// Visibility, enable or movement details when this is that animation.
    pub detail: Option<AnimationDetail>,
}

impl WidgetWrap {
    /// A short label such as `appearance by Level_SP`, `visible by Pump_On`
    /// or `moves by Level_SP`.
    pub fn label(&self) -> String {
        let by = self
            .tag
            .as_ref()
            .map(|tag| format!(" by {tag}"))
            .unwrap_or_default();
        match &self.kind {
            WidgetWrapKind::Appearance => format!("appearance{by}"),
            WidgetWrapKind::Visibility {
                visible: Some(true),
            } => format!("visible{by}"),
            WidgetWrapKind::Visibility {
                visible: Some(false),
            } => format!("hidden{by}"),
            WidgetWrapKind::Visibility { visible: None } => format!("visibility{by}"),
            WidgetWrapKind::Enable => {
                if matches!(
                    &self.detail,
                    Some(AnimationDetail::Enable(EnableDetail::Known {
                        enabled: false,
                        ..
                    }))
                ) {
                    format!("disabled{by}")
                } else {
                    format!("enabled{by}")
                }
            }
            WidgetWrapKind::Movement => format!("moves{by}"),
            WidgetWrapKind::Mode(mode) => format!("mode {mode}{by}"),
            WidgetWrapKind::Unknown(name) => format!("{name}{by}"),
        }
    }

    /// The animation family, without its tag or mode number.
    pub fn kind_label(&self) -> String {
        match &self.kind {
            WidgetWrapKind::Appearance => "appearance".into(),
            WidgetWrapKind::Visibility { .. } => "visibility".into(),
            WidgetWrapKind::Enable => "enable".into(),
            WidgetWrapKind::Movement => "movement".into(),
            WidgetWrapKind::Mode(mode) => format!("mode {mode}"),
            WidgetWrapKind::Unknown(name) => name.clone(),
        }
    }

    /// Unknown project animation names stay named but are not compared.
    pub fn is_known(&self) -> bool {
        !matches!(self.kind, WidgetWrapKind::Unknown(_))
    }

    /// Lines for `hmi show`: appearance rows or visibility, enable and
    /// movement details, with reasons when they are not read.
    pub fn show_lines(&self) -> Vec<String> {
        if let Some(appearance) = &self.appearance {
            return appearance.show_lines(&self.label());
        }
        if let Some(detail) = &self.detail {
            return detail.show_lines(&self.label());
        }
        Vec::new()
    }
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
    /// Decoded widget events in reference order.
    pub events: Vec<WidgetEvent>,
    /// Event references that cannot be read (unknown code, or an unproven
    /// section such as VIEW_STATEBUTTO).
    pub events_not_read: Vec<WidgetEventNotRead>,
    /// Wrappers reached from the screen object (`VIEW_DARK`, or a `VIEW_MOVE`
    /// that refers to `VIEW_MOVE_ADAPT`), outermost first. Empty for a directly
    /// placed widget and for widgets only grouped by a compiler `VIEW_MOVE`.
    pub wraps: Vec<WidgetWrap>,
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
        let mut stack = Vec::new();
        let parsed = parse_screen_object(
            container,
            &sec_name,
            rec,
            usize::from(oid),
            0,
            &mut stack,
            strings,
            tags,
            by_var,
            symbs,
            skipped,
        );
        widgets.extend(parsed);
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

const MAX_WRAP_DEPTH: usize = 4;

fn resolve_wrapper_ref_tag(
    container: &Container<'_>,
    sec_id: u16,
    idx: u16,
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
    depth: usize,
) -> Option<usize> {
    if depth >= MAX_WRAP_DEPTH {
        return None;
    }
    let sec_name = container.name_of(sec_id)?;
    let index = usize::from(idx);
    match sec_name {
        "VAR" => by_var.get(index).copied().flatten(),
        "SYMB" => symbs
            .get(index)
            .and_then(Option::as_ref)
            .and_then(|symb| symb.tag),
        "LIMIT" | "VIEW_MOVE_ADAPT" => {
            let rec = container.record(sec_name, index)?;
            let (refs, _) = refs_and_body(rec)?;
            refs.iter().find_map(|&(sub_sec, sub_idx, _)| {
                resolve_wrapper_ref_tag(container, sub_sec, sub_idx, by_var, symbs, depth + 1)
            })
        }
        _ => None,
    }
}

fn resolved_tag(candidate: Option<usize>, tags: &[Tag]) -> (Option<String>, Option<usize>) {
    match candidate.and_then(|index| tags.get(index).map(|tag| (tag.name.clone(), index))) {
        Some((name, index)) => (Some(name), Some(index)),
        None => (None, None),
    }
}

fn appearance_wrap(
    container: &Container<'_>,
    adapt_index: u16,
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
) -> WidgetWrap {
    let adapt = container
        .record("ADAPTDYNATTRIBU", usize::from(adapt_index))
        .and_then(refs_and_body);
    let tag_candidate = adapt.as_ref().and_then(|(refs, _)| {
        refs.iter().find_map(|&(sec_id, idx, _)| {
            resolve_wrapper_ref_tag(container, sec_id, idx, by_var, symbs, 0)
        })
    });
    let (tag, tag_index) = resolved_tag(tag_candidate, tags);
    let appearance = match &adapt {
        None => AppearanceDetail::Unread("appearance reference not read".into()),
        Some((refs, _)) => match refs
            .iter()
            .find(|&&(sec_id, _, _)| container.name_of(sec_id) == Some("SYMB"))
        {
            Some(&(_, idx, _)) => match container.record("SYMB", usize::from(idx)) {
                Some(record) => parse_panel_appearance(record),
                None => AppearanceDetail::Unread(format!("appearance SYMB[{idx}] is missing")),
            },
            None => AppearanceDetail::Unread("appearance has no SYMB reference".into()),
        },
    };
    WidgetWrap {
        kind: WidgetWrapKind::Appearance,
        tag,
        tag_index,
        appearance: Some(appearance),
        detail: None,
    }
}

struct ParsedWrapper {
    targets: Vec<(u16, u16)>,
    /// `None` for a compiler `VIEW_MOVE` group without a movement reference.
    wrap: Option<WidgetWrap>,
}

fn parse_dark_wrapper(
    container: &Container<'_>,
    rec: &[u8],
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
) -> Result<ParsedWrapper, &'static str> {
    let (refs, body) = refs_and_body(rec)
        .ok_or("VIEW_DARK header or reference table past the end of the record")?;
    let body_len = rec.len() - body;
    if body_len < 8 {
        return Err("VIEW_DARK body shorter than 8 bytes");
    }
    let target_idx = read_u16(rec, body).ok_or("VIEW_DARK target past the end")?;
    let target_sec = read_u16(rec, body + 2).ok_or("VIEW_DARK target past the end")?;
    let mode = read_u32(rec, body + 4).ok_or("VIEW_DARK mode past the end")?;
    let mut limit: Option<Result<(bool, i64, i64), String>> = None;
    let mut limit_state = None;
    let mut symb = None;
    let mut tag_candidate = None;
    for &(sec_id, idx, _) in &refs {
        if container.name_of(sec_id) == Some("LIMIT") {
            let parsed = match container.record("LIMIT", usize::from(idx)) {
                Some(record) => {
                    limit_state = parse_panel_limit_state(record);
                    parse_panel_limit(record)
                }
                None => Err(format!("LIMIT[{idx}] is missing")),
            };
            limit = Some(parsed);
            if let Some(limit_record) = container.record("LIMIT", usize::from(idx))
                && let Some((limit_refs, _)) = refs_and_body(limit_record)
                && tag_candidate.is_none()
            {
                tag_candidate = limit_refs.iter().find_map(|&(sub_sec, sub_idx, _)| {
                    resolve_wrapper_ref_tag(container, sub_sec, sub_idx, by_var, symbs, 0)
                });
            }
        }
        if mode == 2 && symb.is_none() && container.name_of(sec_id) == Some("SYMB") {
            symb = container.record("SYMB", usize::from(idx));
        }
        if tag_candidate.is_none() {
            tag_candidate = resolve_wrapper_ref_tag(container, sec_id, idx, by_var, symbs, 0);
        }
    }
    let (tag, tag_index) = resolved_tag(tag_candidate, tags);
    let mut visible = None;
    let detail = match mode {
        2 => {
            let detail = match limit {
                Some(Ok((state, from, to))) => {
                    visible = Some(state);
                    VisibilityDetail::Known(Visibility {
                        visible: state,
                        from,
                        to,
                    })
                }
                Some(Err(reason)) => {
                    visible = limit_state;
                    VisibilityDetail::Unread(reason)
                }
                None => match symb {
                    Some(record) => parse_panel_symb_condition(record),
                    None => {
                        VisibilityDetail::Unread("visibility has no LIMIT or SYMB reference".into())
                    }
                },
            };
            Some(AnimationDetail::Visibility(detail))
        }
        3 => {
            let detail = match limit {
                Some(Ok((enabled, from, to))) => EnableDetail::Known { enabled, from, to },
                Some(Err(reason)) => EnableDetail::Unread(reason),
                None => EnableDetail::Unread("enable has no LIMIT reference".into()),
            };
            Some(AnimationDetail::Enable(detail))
        }
        _ => None,
    };
    let kind = match mode {
        2 => WidgetWrapKind::Visibility { visible },
        3 => WidgetWrapKind::Enable,
        other => WidgetWrapKind::Mode(other),
    };
    Ok(ParsedWrapper {
        targets: vec![(target_sec, target_idx)],
        wrap: Some(WidgetWrap {
            kind,
            tag,
            tag_index,
            appearance: None,
            detail,
        }),
    })
}
fn parse_move_wrapper(
    container: &Container<'_>,
    rec: &[u8],
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
) -> Result<ParsedWrapper, &'static str> {
    let (refs, body) = refs_and_body(rec)
        .ok_or("VIEW_MOVE header or reference table past the end of the record")?;
    if rec.len() < body + 4 {
        return Err("VIEW_MOVE body shorter than 4 bytes");
    }
    let count = usize::from(read_u16(rec, body + 2).ok_or("VIEW_MOVE count past the end")?);
    if count == 0 {
        return Err("VIEW_MOVE has no wrapped target");
    }
    let targets_end = body
        .checked_add(4)
        .and_then(|start| start.checked_add(count.checked_mul(4)?))
        .ok_or("VIEW_MOVE target list overflows")?;
    if targets_end > rec.len() {
        return Err("VIEW_MOVE target list past the end of the record");
    }
    let mut targets = Vec::with_capacity(count);
    for i in 0..count {
        let at = body + 4 + i * 4;
        let idx = read_u16(rec, at).ok_or("VIEW_MOVE target past the end")?;
        let sec = read_u16(rec, at + 2).ok_or("VIEW_MOVE target past the end")?;
        targets.push((sec, idx));
    }
    // Without a VIEW_MOVE_ADAPT reference this is the compiler's container for
    // overlapping or touching widgets, not a movement: keep its targets and
    // add no animation. A movement whose tag cannot be read stays untagged.
    let adapt = refs
        .iter()
        .find(|&&(sec_id, _, _)| container.name_of(sec_id) == Some("VIEW_MOVE_ADAPT"));
    let wrap = adapt.map(|&(sec_id, idx, _)| {
        let tag_candidate = resolve_wrapper_ref_tag(container, sec_id, idx, by_var, symbs, 0);
        let (tag, tag_index) = resolved_tag(tag_candidate, tags);
        let detail = match container.record("VIEW_MOVE_ADAPT", usize::from(idx)) {
            Some(record) => parse_panel_movement(record),
            None => MovementDetail::Unread(format!("VIEW_MOVE_ADAPT[{idx}] is missing")),
        };
        WidgetWrap {
            kind: WidgetWrapKind::Movement,
            tag,
            tag_index,
            appearance: None,
            detail: Some(AnimationDetail::Movement(detail)),
        }
    });
    Ok(ParsedWrapper { targets, wrap })
}

#[allow(clippy::too_many_arguments)]
fn parse_screen_object(
    container: &Container<'_>,
    sec_name: &str,
    rec: &[u8],
    record_index: usize,
    depth: usize,
    stack: &mut Vec<(String, usize)>,
    strings: Option<&StringStore<'_>>,
    tags: &[Tag],
    by_var: &[Option<usize>],
    symbs: &[Option<Symb>],
    skipped: &mut Vec<SkippedRecord>,
) -> Vec<Widget> {
    let wrapped = sec_name == "VIEW_DARK" || sec_name == "VIEW_MOVE";
    if !wrapped {
        let kind = WidgetKind::from_section(sec_name);
        return parse_widget(
            container,
            rec,
            record_index,
            kind,
            strings,
            tags,
            by_var,
            symbs,
            skipped,
        )
        .into_iter()
        .collect();
    }
    if depth >= MAX_WRAP_DEPTH {
        skipped.push(SkippedRecord {
            section: sec_name.into(),
            index: record_index,
            reason: format!("widget wrapper nesting deeper than {MAX_WRAP_DEPTH}"),
        });
        return Vec::new();
    }
    let key = (sec_name.to_owned(), record_index);
    if stack.contains(&key) {
        skipped.push(SkippedRecord {
            section: sec_name.into(),
            index: record_index,
            reason: format!("widget wrapper cycle through {sec_name}[{record_index}]"),
        });
        return Vec::new();
    }
    stack.push(key);
    let parsed = if sec_name == "VIEW_DARK" {
        parse_dark_wrapper(container, rec, tags, by_var, symbs)
    } else {
        parse_move_wrapper(container, rec, tags, by_var, symbs)
    };
    let mut out = Vec::new();
    match parsed {
        Err(reason) => skipped.push(SkippedRecord {
            section: sec_name.into(),
            index: record_index,
            reason: reason.into(),
        }),
        Ok(parsed) => {
            for (target_sec, target_idx) in parsed.targets {
                let target_idx = usize::from(target_idx);
                let Some(target_name) = container.name_of(target_sec) else {
                    skipped.push(SkippedRecord {
                        section: sec_name.into(),
                        index: record_index,
                        reason: format!("wrapped target section 0x{target_sec:02x} is unknown"),
                    });
                    continue;
                };
                if target_name == "VIEW_DARK" || target_name == "VIEW_MOVE" {
                    let Some(target_rec) = container.record(target_name, target_idx) else {
                        skipped.push(SkippedRecord {
                            section: sec_name.into(),
                            index: record_index,
                            reason: format!(
                                "wrapped target {target_name}[{target_idx}] is missing"
                            ),
                        });
                        continue;
                    };
                    let inner = parse_screen_object(
                        container,
                        target_name,
                        target_rec,
                        target_idx,
                        depth + 1,
                        stack,
                        strings,
                        tags,
                        by_var,
                        symbs,
                        skipped,
                    );
                    for mut widget in inner {
                        if let Some(wrap) = &parsed.wrap {
                            widget.wraps.insert(0, wrap.clone());
                        }
                        out.push(widget);
                    }
                    continue;
                }
                let target_kind = WidgetKind::from_section(target_name);
                let Some(target_rec) = container.record(target_name, target_idx) else {
                    skipped.push(SkippedRecord {
                        section: sec_name.into(),
                        index: record_index,
                        reason: format!("wrapped target {target_name}[{target_idx}] is missing"),
                    });
                    continue;
                };
                if !matches!(
                    target_kind,
                    WidgetKind::ViewIn
                        | WidgetKind::ViewOut
                        | WidgetKind::ViewComboBox
                        | WidgetKind::ViewButtons
                        | WidgetKind::ViewDyn
                        | WidgetKind::ViewBar
                        | WidgetKind::ViewStateButton
                        | WidgetKind::ViewStdCtrls
                        | WidgetKind::ViewInfo
                        | WidgetKind::ViewOcx
                ) {
                    skipped.push(SkippedRecord {
                        section: sec_name.into(),
                        index: record_index,
                        reason: format!(
                            "wrapped target {target_name}[{target_idx}] is not a widget record"
                        ),
                    });
                    continue;
                }
                if let Some(mut widget) = parse_widget(
                    container,
                    target_rec,
                    target_idx,
                    target_kind,
                    strings,
                    tags,
                    by_var,
                    symbs,
                    skipped,
                ) {
                    if let Some(wrap) = &parsed.wrap {
                        widget.wraps.insert(0, wrap.clone());
                    }
                    out.push(widget);
                }
            }
        }
    }
    stack.pop();
    out
}

#[allow(clippy::too_many_arguments)]
fn parse_widget(
    container: &Container<'_>,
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
            container,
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
            container,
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
    container: &Container<'_>,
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
    let mut wraps = Vec::new();
    let mut events = Vec::new();
    let mut events_not_read = Vec::new();
    for r in 0..usize::from(ref_count) {
        let at = header + 4 + r * 8;
        let (Some(sec_id), Some(idx)) = (read_u16(rec, at), read_u16(rec, at + 2)) else {
            break;
        };
        if let Some(found) = resolve_binding(sec_id, idx, tags, by_var, symbs) {
            bound = Some(found);
        }
        let field3 = read_u32(rec, at + 4).unwrap_or(0);
        let Some(name) = container.name_of(sec_id) else {
            continue;
        };
        if name == "ADAPTDYNATTRIBU" && field3 == 0x0001_0001 {
            wraps.push(appearance_wrap(container, idx, tags, by_var, symbs));
        }
        let is_event_ref = name.starts_with("FUNC_") || name == "ADAPTDEMULTIPLE";
        if !is_event_ref {
            continue;
        }
        if kind == WidgetKind::ViewStateButton {
            events_not_read.push(WidgetEventNotRead {
                section: name.to_owned(),
                index: usize::from(idx),
                field3,
                widget_section: kind.to_string(),
            });
            continue;
        }
        if !matches!(kind, WidgetKind::ViewButtons | WidgetKind::ViewIn) {
            continue;
        }
        if let Some(event) = widget_event_name(field3) {
            events.push(WidgetEvent {
                event: event.to_owned(),
                field3,
                actions: resolve_widget_event(container, sec_id, idx, tags, by_var),
            });
        } else {
            events_not_read.push(WidgetEventNotRead {
                section: name.to_owned(),
                index: usize::from(idx),
                field3,
                widget_section: kind.to_string(),
            });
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
        events,
        events_not_read,
        wraps,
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
    container: &Container<'_>,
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
    let mut wraps = Vec::new();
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
            let field3 = read_u32(rec, at + 4).unwrap_or(0);
            if container.name_of(sec_id) == Some("ADAPTDYNATTRIBU") && field3 == 0x0001_0001 {
                wraps.push(appearance_wrap(container, idx, tags, by_var, symbs));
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
        events: Vec::new(),
        events_not_read: Vec::new(),
        wraps,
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
            events: Vec::new(),
            events_not_read: Vec::new(),
            wraps: Vec::new(),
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
                events: Vec::new(),
                events_not_read: Vec::new(),
                wraps: Vec::new(),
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

    fn refs_record(version: u32, refs: &[(u16, u16, u32)], body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for &(section, index, field3) in refs {
            out.extend_from_slice(&section.to_le_bytes());
            out.extend_from_slice(&index.to_le_bytes());
            out.extend_from_slice(&field3.to_le_bytes());
        }
        out.extend_from_slice(body);
        out
    }

    fn limit_record(visible: bool) -> Vec<u8> {
        let mut body = vec![0u8; 40];
        body[1] = if visible { 0x7c } else { 0x74 };
        body[8..16].copy_from_slice(&17u64.to_le_bytes());
        body[16..24].copy_from_slice(&1i64.to_le_bytes());
        body[24..32].copy_from_slice(&17u64.to_le_bytes());
        body[32..40].copy_from_slice(&1i64.to_le_bytes());
        refs_record(1, &[(1, 0, 0)], &body)
    }

    fn dark_record(limit: u16, target_idx: u16, target_sec: u16, mode: u32) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&target_idx.to_le_bytes());
        body.extend_from_slice(&target_sec.to_le_bytes());
        body.extend_from_slice(&mode.to_le_bytes());
        refs_record(1, &[(17, limit, 0x10)], &body)
    }

    fn move_record(adapt: Option<u16>, targets: &[(u16, u16)]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&(targets.len() as u16).to_le_bytes());
        for &(index, section) in targets {
            body.extend_from_slice(&index.to_le_bytes());
            body.extend_from_slice(&section.to_le_bytes());
        }
        body.extend_from_slice(&0u32.to_le_bytes());
        let refs: Vec<(u16, u16, u32)> = adapt
            .into_iter()
            .map(|index| (260, index, 0x0019_013a))
            .collect();
        refs_record(if refs.is_empty() { 0 } else { 1 }, &refs, &body)
    }

    fn wrapper_file(
        dark: Vec<Vec<u8>>,
        limit: Vec<Vec<u8>>,
        moves: Vec<Vec<u8>>,
        adapt: Vec<Vec<u8>>,
        buttons: Vec<Vec<u8>>,
        objects: &[(u16, u16)],
    ) -> Vec<u8> {
        let mut builder = crate::testfile::Builder::new()
            .section(
                "STRINGSTORE",
                4,
                vec![crate::testfile::string_store(
                    &[0x0409],
                    &[vec!["A01", "A02", "A03", "A04", "A05"]],
                )],
            )
            .section(
                "VAR",
                1,
                vec![crate::testfile::var("Pump_On", &[(0x35, 0)], 0)],
            )
            .section(
                "DATALINK_READWR",
                2,
                vec![crate::testfile::datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
            )
            .section("LIMIT", 17, limit)
            .section("FUNC_BITWORD", 106, Vec::new())
            .section("VIEW_BUTTONS", 23, buttons)
            .section("VIEW_DARK", 115, dark)
            .section("VIEW_MOVE", 6, moves)
            .section("VIEW_MOVE_ADAPT", 260, adapt)
            .section(
                "SCREEN",
                7,
                vec![crate::testfile::screen("Main", 320, 240, objects, true)],
            );
        let _ = &mut builder;
        builder.build()
    }

    #[test]
    fn dark_wrapper_keeps_target_widget_and_names_visibility() {
        for (mode, visible, expected) in [
            (2u32, true, "visible by Pump_On"),
            (2u32, false, "hidden by Pump_On"),
            (3u32, true, "enabled by Pump_On"),
            (9u32, true, "mode 9 by Pump_On"),
        ] {
            let file = wrapper_file(
                vec![dark_record(0, 0, 23, mode)],
                vec![limit_record(visible)],
                Vec::new(),
                Vec::new(),
                vec![crate::testfile::widget(
                    Some(4),
                    None,
                    Some((10, 10, 90, 30)),
                    false,
                )],
                &[(0, 115)],
            );
            let data = crate::Pdata::parse(&file).unwrap();
            assert!(data.skipped.is_empty(), "{:?}", data.skipped);
            assert_eq!(data.screens[0].widgets.len(), 1);
            let widget = &data.screens[0].widgets[0];
            assert_eq!(widget.kind, WidgetKind::ViewButtons);
            assert_eq!(widget.caption, "A04");
            assert_eq!(widget.wraps.len(), 1);
            assert_eq!(widget.wraps[0].label(), expected);
            assert_eq!(widget.wraps[0].tag.as_deref(), Some("Pump_On"));
            if mode == 2 {
                assert_eq!(
                    widget.wraps[0].detail,
                    Some(AnimationDetail::Visibility(VisibilityDetail::Known(
                        Visibility {
                            visible,
                            from: 1,
                            to: 1,
                        }
                    )))
                );
            }
            if mode == 3 {
                assert_eq!(
                    widget.wraps[0].detail,
                    Some(AnimationDetail::Enable(EnableDetail::Known {
                        enabled: true,
                        from: 1,
                        to: 1,
                    }))
                );
            }
        }
    }

    #[test]
    fn move_wrapper_expands_every_target_and_reads_the_tag_through_adapt() {
        let file = wrapper_file(
            Vec::new(),
            Vec::new(),
            vec![move_record(Some(0), &[(0, 23), (1, 23)])],
            vec![refs_record(0, &[(1, 0, 0)], &[0u8; 32])],
            vec![
                crate::testfile::widget(Some(1), None, Some((10, 10, 90, 30)), false),
                crate::testfile::widget(Some(2), None, Some((10, 50, 90, 70)), false),
            ],
            &[(0, 6)],
        );
        let data = crate::Pdata::parse(&file).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        let widgets = &data.screens[0].widgets;
        assert_eq!(widgets.len(), 2);
        assert_eq!(widgets[0].caption, "A01");
        assert_eq!(widgets[1].caption, "A02");
        for widget in widgets {
            assert_eq!(widget.kind, WidgetKind::ViewButtons);
            assert_eq!(widget.wraps.len(), 1);
            assert_eq!(widget.wraps[0].label(), "moves by Pump_On");
        }
    }

    #[test]
    fn move_group_without_references_keeps_targets_without_a_moves_label() {
        let file = wrapper_file(
            Vec::new(),
            Vec::new(),
            vec![move_record(None, &[(0, 23), (1, 23)])],
            Vec::new(),
            vec![
                crate::testfile::widget(Some(1), None, Some((10, 10, 90, 30)), false),
                crate::testfile::widget(Some(2), None, Some((10, 50, 90, 70)), false),
            ],
            &[(0, 6)],
        );
        let data = crate::Pdata::parse(&file).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        let widgets = &data.screens[0].widgets;
        assert_eq!(widgets.len(), 2);
        assert_eq!(widgets[0].caption, "A01");
        assert_eq!(widgets[1].caption, "A02");
        for widget in widgets {
            assert_eq!(widget.kind, WidgetKind::ViewButtons);
            assert!(widget.wraps.is_empty(), "{:?}", widget.wraps);
        }
    }

    #[test]
    fn movement_with_an_unreadable_tag_stays_a_named_untagged_movement() {
        let file = wrapper_file(
            Vec::new(),
            Vec::new(),
            vec![move_record(Some(0), &[(0, 23)])],
            vec![refs_record(0, &[], &[0u8; 32])],
            vec![crate::testfile::widget(
                Some(1),
                None,
                Some((10, 10, 90, 30)),
                false,
            )],
            &[(0, 6)],
        );
        let data = crate::Pdata::parse(&file).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        let widget = &data.screens[0].widgets[0];
        assert_eq!(widget.wraps.len(), 1);
        assert_eq!(widget.wraps[0].label(), "moves");
        assert_eq!(widget.wraps[0].kind_label(), "movement");
        assert!(widget.wraps[0].tag.is_none());
    }

    #[test]
    fn move_group_around_a_dark_wrapped_widget_keeps_only_the_visibility() {
        let file = wrapper_file(
            vec![dark_record(0, 0, 23, 2)],
            vec![limit_record(true)],
            vec![move_record(None, &[(0, 115)])],
            Vec::new(),
            vec![crate::testfile::widget(
                Some(1),
                None,
                Some((10, 10, 90, 30)),
                false,
            )],
            &[(0, 6)],
        );
        let data = crate::Pdata::parse(&file).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        let widget = &data.screens[0].widgets[0];
        assert_eq!(widget.caption, "A01");
        assert_eq!(widget.wraps.len(), 1);
        assert_eq!(widget.wraps[0].label(), "visible by Pump_On");
    }

    #[test]
    fn wrapper_bad_target_and_cycle_are_skipped_records_with_reasons() {
        let bad = wrapper_file(
            vec![dark_record(0, 99, 23, 2)],
            vec![limit_record(true)],
            Vec::new(),
            Vec::new(),
            vec![crate::testfile::widget(
                Some(4),
                None,
                Some((10, 10, 90, 30)),
                false,
            )],
            &[(0, 115)],
        );
        let data = crate::Pdata::parse(&bad).unwrap();
        assert!(data.screens[0].widgets.is_empty());
        let skipped = data
            .skipped
            .iter()
            .find(|record| record.section == "VIEW_DARK")
            .expect("bad target skipped record");
        assert_eq!(skipped.index, 0);
        assert!(skipped.reason.contains("missing"), "{}", skipped.reason);

        let cycle = wrapper_file(
            vec![dark_record(0, 0, 115, 2)],
            vec![limit_record(true)],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            &[(0, 115)],
        );
        let data = crate::Pdata::parse(&cycle).unwrap();
        assert!(data.screens[0].widgets.is_empty());
        let skipped = data
            .skipped
            .iter()
            .find(|record| record.section == "VIEW_DARK")
            .expect("cycle skipped record");
        assert!(skipped.reason.contains("cycle"), "{}", skipped.reason);
    }

    #[test]
    fn wrapper_nesting_is_bounded_at_four() {
        let deep = wrapper_file(
            vec![
                dark_record(0, 1, 115, 2),
                dark_record(0, 2, 115, 2),
                dark_record(0, 3, 115, 2),
                dark_record(0, 4, 115, 2),
                dark_record(0, 0, 23, 2),
            ],
            vec![limit_record(true)],
            Vec::new(),
            Vec::new(),
            vec![crate::testfile::widget(
                Some(4),
                None,
                Some((10, 10, 90, 30)),
                false,
            )],
            &[(0, 115)],
        );
        let data = crate::Pdata::parse(&deep).unwrap();
        assert!(data.screens[0].widgets.is_empty());
        assert!(
            data.skipped
                .iter()
                .any(|record| record.reason.contains("deeper than 4")),
            "{:?}",
            data.skipped
        );

        let four = wrapper_file(
            vec![
                dark_record(0, 1, 115, 2),
                dark_record(0, 2, 115, 2),
                dark_record(0, 3, 115, 2),
                dark_record(0, 0, 23, 2),
            ],
            vec![limit_record(true)],
            Vec::new(),
            Vec::new(),
            vec![crate::testfile::widget(
                Some(4),
                None,
                Some((10, 10, 90, 30)),
                false,
            )],
            &[(0, 115)],
        );
        let data = crate::Pdata::parse(&four).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        assert_eq!(data.screens[0].widgets.len(), 1);
        assert_eq!(data.screens[0].widgets[0].wraps.len(), 4);
        assert_eq!(
            data.screens[0].widgets[0].wraps[0].label(),
            "visible by Pump_On"
        );
    }

    #[test]
    fn appearance_reference_with_field3_10001_names_its_tag() {
        // SYMB record with a tag reference and an unread payload kind.
        let symb = refs_record(1, &[(1, 0, 0)], &[0, 0, 4, 0, 0, 0]);
        let adapt = refs_record(1, &[(9, 0, 0x52)], &[0u8; 12]);
        let file = crate::testfile::Builder::new()
            .section(
                "STRINGSTORE",
                4,
                vec![crate::testfile::string_store(
                    &[0x0409],
                    &[vec!["A01", "A02", "A03", "A04", "A05"]],
                )],
            )
            .section(
                "VAR",
                1,
                vec![crate::testfile::var("Level_SP", &[(0x35, 0)], 0)],
            )
            .section(
                "DATALINK_READWR",
                2,
                vec![crate::testfile::datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
            )
            .section("SYMB", 9, vec![symb])
            .section("ADAPTDYNATTRIBU", 44, vec![adapt])
            .section(
                "VIEW_BUTTONS",
                23,
                vec![crate::testfile::widget_with_event_refs(
                    Some(4),
                    &[(44, 0, 0x0001_0001), (44, 0, 0x0002_0001)],
                    Some((10, 10, 90, 30)),
                    false,
                    0,
                )],
            )
            .section(
                "SCREEN",
                7,
                vec![crate::testfile::screen("Main", 320, 240, &[(0, 23)], true)],
            )
            .build();
        let data = crate::Pdata::parse(&file).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        let widget = &data.screens[0].widgets[0];
        assert_eq!(widget.wraps.len(), 1);
        assert_eq!(widget.wraps[0].label(), "appearance by Level_SP");
        assert_eq!(widget.wraps[0].kind_label(), "appearance");
        assert_eq!(widget.wraps[0].tag_index, Some(0));
    }

    #[test]
    fn limit_referenced_only_by_dark_is_not_a_limit() {
        let file = wrapper_file(
            vec![dark_record(0, 0, 23, 2)],
            vec![limit_record(true)],
            Vec::new(),
            Vec::new(),
            vec![crate::testfile::widget(
                Some(4),
                None,
                Some((10, 10, 90, 30)),
                false,
            )],
            &[(0, 115)],
        );
        let data = crate::Pdata::parse(&file).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        assert!(data.limits.is_empty());
        assert_eq!(
            data.screens[0].widgets[0].wraps[0].label(),
            "visible by Pump_On"
        );
    }

    #[test]
    fn limit_referenced_by_dark_and_another_record_stays() {
        let monito = refs_record(1, &[(17, 0, 0)], &1u32.to_le_bytes());
        let mut builder = crate::testfile::Builder::new()
            .section(
                "STRINGSTORE",
                4,
                vec![crate::testfile::string_store(
                    &[0x0409],
                    &[vec!["A01", "A02", "A03", "A04", "A05"]],
                )],
            )
            .section(
                "VAR",
                1,
                vec![crate::testfile::var("Pump_On", &[(0x35, 0)], 0)],
            )
            .section(
                "DATALINK_READWR",
                2,
                vec![crate::testfile::datalink(0, 2, 10, 0, 0, 2, 16, 1, 1000, 0)],
            )
            .section("LIMIT", 17, vec![limit_record(true)])
            .section(
                "VIEW_BUTTONS",
                23,
                vec![crate::testfile::widget(
                    Some(4),
                    None,
                    Some((10, 10, 90, 30)),
                    false,
                )],
            )
            .section("VIEW_DARK", 115, vec![dark_record(0, 0, 23, 2)])
            .section("SECURITY_MONITO", 0x2d, vec![monito])
            .section(
                "SCREEN",
                7,
                vec![crate::testfile::screen("Main", 320, 240, &[(0, 115)], true)],
            );
        let _ = &mut builder;
        let file = builder.build();
        let data = crate::Pdata::parse(&file).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        assert_eq!(data.limits.len(), 1);
        assert_eq!(data.limits[0].index, 0);
        assert_eq!(data.limits[0].auth_level, Some(1));
        assert_eq!(data.screens[0].widgets.len(), 1);
    }

    #[test]
    fn wrapped_button_events_are_read() {
        let file = wrapper_file(
            vec![dark_record(0, 0, 23, 2)],
            vec![limit_record(true)],
            Vec::new(),
            Vec::new(),
            vec![crate::testfile::widget_with_event_refs(
                Some(4),
                &[(106, 0, 0x8000_0000)],
                Some((10, 10, 90, 30)),
                false,
                0,
            )],
            &[(0, 115)],
        );
        let data = crate::Pdata::parse(&file).unwrap();
        let widget = &data.screens[0].widgets[0];
        assert_eq!(widget.kind, WidgetKind::ViewButtons);
        assert_eq!(widget.wraps[0].label(), "visible by Pump_On");
        assert_eq!(widget.events.len(), 1);
        assert_eq!(widget.events[0].event, "OnClick");
    }
}
