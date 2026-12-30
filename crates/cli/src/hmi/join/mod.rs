//! The typed join of a panel project's evidence to the program's DB layout:
//! every evidence line is placed at a PLC address, matched by byte range
//! against the DB's members, and sorted stably for export, status and
//! `context`. Nothing here reads rendered text back: it works on the
//! parsed `Pdata` and the typed `DbLayout`.

use sclbench_hmi::wincc::{self, Database as WinccDatabase, Field as WinccField};
use sclbench_hmi::{
    Address, Alarm, Area, Pdata, Tag, TagAddress, TextListValue, Widget, WidgetDataType,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

mod project;
pub(crate) use project::escape_quoted;
pub use project::{annotate_differences, join_project, markdown_project};

/// One DB member as the join needs it: the program's typed layout, without
/// this module depending on where that layout is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub positional: String,
    pub shown: String,
    pub byte: usize,
    pub bit: Option<u8>,
    pub size: usize,
    pub ty: String,
}

/// One DB layout the join matches addresses against.
#[derive(Debug, Clone)]
pub struct Layout {
    pub db: u16,
    pub symbol: Option<String>,
    pub members: Vec<Member>,
}

impl Layout {
    fn display(&self, path: &str) -> String {
        match &self.symbol {
            Some(symbol) => sclbench_mc7::symbolic_db_path(symbol, path),
            None => format!("DB{}.{path}", self.db),
        }
    }
}

/// What the join reads of one program: its id and its DB layouts, and the
/// addresses a block's code uses.
pub trait ProgramLayouts {
    fn program_id(&self) -> &str;
    fn layouts(&self) -> BTreeMap<u16, Option<Layout>>;
    fn block_queries(&self, block: &str) -> Vec<QueryAddress>;
}

impl<P: ProgramLayouts + ?Sized> ProgramLayouts for &P {
    fn program_id(&self) -> &str {
        (*self).program_id()
    }

    fn layouts(&self) -> BTreeMap<u16, Option<Layout>> {
        (*self).layouts()
    }

    fn block_queries(&self, block: &str) -> Vec<QueryAddress> {
        (*self).block_queries(block)
    }
}

/// How one evidence address meets the program's DB layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    /// The address covers exactly one member.
    ExactMember,
    /// A bit access inside a 2 or 4 byte integer, WORD or DWORD member
    /// (the alarm words).
    BitInWord,
    /// A member lies inside a tag wider than the member.
    MemberInWiderTag,
    /// The tag lies inside a wider member (or is a bit in a member whose
    /// kind is not a 2 or 4 byte integer, WORD or DWORD).
    TagInsideWiderMember,
    /// The tag overlaps one or more members without being inside any.
    PartialOverlap,
    /// No such DB in the program, or no member on any byte of the address.
    NoBlock,
    /// The DB exists but its layout cannot be read.
    UnreadableLayout,
    /// M, I, Q or another area with no DB layout to match.
    NonDb,
}

impl MatchKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::ExactMember => "exact member",
            Self::BitInWord => "bit in word member",
            Self::MemberInWiderTag => "member in wider tag",
            Self::TagInsideWiderMember => "tag inside a wider member",
            Self::PartialOverlap => "partial overlap",
            Self::NoBlock => "no block in the program",
            Self::UnreadableLayout => "unreadable layout",
            Self::NonDb => "M/I/Q or other area",
        }
    }
}

/// What kind of panel evidence a line came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Tag,
    Alarm,
    TextList,
    Led,
    Widget,
    Event,
    Limit,
    Recipe,
    SystemArea,
}

/// Which kind of kept HMI original a join comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelFormat {
    Fwx,
    HmiProject,
}

/// One evidence line below an address.
#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub panel: String,
    pub address: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    /// The place in the panel: tag, alarm role, text-list entry, LED or
    /// screen widget.
    pub place: String,
    /// The evidence text itself: alarm or text-list texts, caption, label.
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guess: Option<String>,
    pub source: SourceKind,
    #[serde(skip)]
    pub screen: Option<String>,
    /// The widget record index when the place is a screen widget.
    #[serde(skip)]
    pub record_index: Option<usize>,
    /// The numeric key of a text-list value for ordering.
    #[serde(skip)]
    pub sort_value: Option<(i64, i64)>,
    /// A tag comment (rank 6 evidence), quoted by the renderers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// On how many distinct addresses of the panel this comment occurs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_addresses: Option<usize>,
    /// A disagreement with a panel of the other format at the same address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub differs: Option<String>,
    /// Structured tag identity for comparing formats (never rendered text).
    #[serde(skip)]
    pub tag_name: Option<String>,
    #[serde(skip)]
    pub type_text: Option<String>,
    /// Structured alarm text for comparing formats.
    #[serde(skip)]
    pub alarm_text: Option<String>,
}

/// All evidence of one panel at one address on one connection.
#[derive(Debug, Clone, Serialize)]
pub struct AddressGroup {
    pub panel: String,
    pub program: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    pub address: String,
    #[serde(skip)]
    pub raw_address: Address,
    pub match_kind: MatchKind,
    pub matched: String,
    pub items: Vec<Item>,
}

/// One connection as the export lists it. A `.fwx` connection has its
/// numeric device fields; a `.hmi` connection has its GUID instead.
#[derive(Debug, Clone, Serialize)]
pub struct JoinedConnection {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_index: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network_type: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plc_address: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rack: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<u8>,
}

/// A panel or project database joined against one program.
#[derive(Debug, Clone, Serialize)]
pub struct PanelJoin {
    pub panel: String,
    pub format: PanelFormat,
    pub program: String,
    pub device: String,
    pub connections: Vec<JoinedConnection>,
    pub multi_connection: bool,
    pub groups: Vec<AddressGroup>,
    pub screens: Vec<ScreenGroup>,
    pub screens_not_read: bool,
    pub skipped: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectNotes>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectUnreadTag {
    pub name: String,
    pub address: Option<String>,
    pub type_text: Option<String>,
    pub comment: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectTextEntry {
    pub range: String,
    pub texts: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectTextList {
    pub index: usize,
    pub name: String,
    pub list_type: String,
    pub list_range: String,
    pub entries: Vec<ProjectTextEntry>,
    pub reason: Option<String>,
}

/// What a `.hmi` project database carries apart from its address evidence:
/// warnings, tags not understood and named text lists (no guessed tag link).
#[derive(Debug, Clone, Serialize)]
pub struct ProjectNotes {
    pub warnings: Vec<String>,
    pub unread_tags: Vec<ProjectUnreadTag>,
    pub text_lists: Vec<ProjectTextList>,
    pub system_message_count: usize,
    pub analog_alarm_count: usize,
    pub controller_alarm_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenGroup {
    pub screen: String,
    pub index: usize,
    pub width: u16,
    pub height: u16,
    pub items: Vec<Item>,
}

/// Counts of this join's addresses by match kind (one address per group).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MatchCounts {
    pub exact_member: usize,
    pub bit_in_word: usize,
    pub member_in_wider_tag: usize,
    pub tag_inside_wider_member: usize,
    pub partial_overlap: usize,
    pub no_block: usize,
    pub unreadable_layout: usize,
    pub non_db: usize,
}

impl MatchCounts {
    pub fn add(&mut self, kind: MatchKind) {
        match kind {
            MatchKind::ExactMember => self.exact_member += 1,
            MatchKind::BitInWord => self.bit_in_word += 1,
            MatchKind::MemberInWiderTag => self.member_in_wider_tag += 1,
            MatchKind::TagInsideWiderMember => self.tag_inside_wider_member += 1,
            MatchKind::PartialOverlap => self.partial_overlap += 1,
            MatchKind::NoBlock => self.no_block += 1,
            MatchKind::UnreadableLayout => self.unreadable_layout += 1,
            MatchKind::NonDb => self.non_db += 1,
        }
    }
}

impl PanelJoin {
    pub fn counts(&self) -> MatchCounts {
        let mut counts = MatchCounts::default();
        for group in &self.groups {
            counts.add(group.match_kind);
        }
        counts
    }

    /// Addresses of this panel that lie in DB `db` (matched or not).
    pub fn db_addresses(&self, db: u16) -> usize {
        self.groups
            .iter()
            .filter(|g| matches!(g.raw_address.area, Area::DataBlock(n) if n == db))
            .count()
    }
}

pub(super) struct Layouts {
    /// DB number -> layout; `None` when the DB exists but its layout is unreadable.
    by_db: BTreeMap<u16, Option<Layout>>,
}

impl Layouts {
    pub(super) fn of<P: ProgramLayouts + ?Sized>(program: &P) -> Self {
        Layouts {
            by_db: program.layouts(),
        }
    }

    pub(super) fn layout(&self, db: u16) -> Option<&Layout> {
        self.by_db.get(&db).and_then(Option::as_ref)
    }
}

pub(super) struct Match {
    pub(super) kind: MatchKind,
    pub(super) detail: String,
}

fn bytes_of(address: &Address) -> usize {
    let bits = usize::from(address.width_bits).max(1);
    let per = bits.div_ceil(8);
    per.saturating_mul(usize::from(address.elements).max(1))
}

fn is_bit(address: &Address) -> bool {
    address.width_bits == 1 && address.elements <= 1
}

fn is_container(member: &Member) -> bool {
    member.ty == "STRUCT"
        || member.ty.starts_with("ARRAY[")
        || (member.ty.starts_with("FB") && member.bit.is_none())
        || (member.ty.starts_with("SFB") && member.bit.is_none())
}

fn member_text(layout: &Layout, member: &Member) -> String {
    let at = match member.bit {
        Some(bit) => format!("{}.{bit}", member.byte),
        None => match member.size {
            1 => format!("{}", member.byte),
            n => format!("{}..{}", member.byte, member.byte + n - 1),
        },
    };
    format!("{} [{}] at {at}", layout.display(&member.shown), member.ty)
}

fn member_end(member: &Member) -> usize {
    member.byte.saturating_add(member.size.max(1))
}

fn is_word_integer(member: &Member) -> bool {
    matches!(member.size, 2 | 4) && matches!(member.ty.as_str(), "INT" | "WORD" | "DINT" | "DWORD")
}

fn overlaps(start: usize, end: usize, member: &Member) -> bool {
    start < member_end(member) && member.byte < end
}

fn listed_members(members: &[&Member]) -> String {
    members
        .iter()
        .map(|member| format!("{} [{}]", member.shown, member.ty))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The member a tag of `address` names exactly: the same byte range, and the
/// same bit for a BOOL. `None` for a tag inside a wider member, a wider tag,
/// an overlap or a bit in a word.
pub(super) fn exact_member<'a>(layout: &'a Layout, address: &Address) -> Option<&'a Member> {
    let start = usize::from(address.byte);
    let end = start.saturating_add(bytes_of(address));
    let bit_access = is_bit(address);
    let mut exact: Vec<&Member> = layout
        .members
        .iter()
        .filter(|m| !is_container(m))
        .filter(|m| {
            let m_end = member_end(m);
            if bit_access {
                m.bit == Some(address.bit as u8) && m.byte == start
            } else {
                m.bit.is_none() && m.byte == start && m_end == end
            }
        })
        .collect();
    exact.sort_by(|a, b| a.shown.cmp(&b.shown).then(a.byte.cmp(&b.byte)));
    exact.into_iter().next()
}

fn match_db_address(address: &Address, db: u16, layout: &Layout) -> Match {
    let start = usize::from(address.byte);
    let end = start.saturating_add(bytes_of(address));
    let tag_bytes = end.saturating_sub(start).max(1);
    let bit_access = is_bit(address);

    // exact: the same byte range (and bit for a BOOL)
    if let Some(first) = exact_member(layout, address) {
        return Match {
            kind: MatchKind::ExactMember,
            detail: member_text(layout, first),
        };
    }

    if bit_access {
        let mut holding: Vec<&Member> = layout
            .members
            .iter()
            .filter(|m| !is_container(m) && m.bit.is_none())
            .filter(|m| start >= m.byte && start < member_end(m))
            .collect();
        holding.sort_by(|a, b| {
            a.size
                .cmp(&b.size)
                .then_with(|| a.shown.cmp(&b.shown))
                .then_with(|| a.byte.cmp(&b.byte))
        });
        if let Some(member) = holding.first() {
            if is_word_integer(member) {
                let offset_bits =
                    (member.byte + member.size - 1 - start) * 8 + usize::from(address.bit.min(7));
                return Match {
                    kind: MatchKind::BitInWord,
                    detail: format!(
                        "{} (bit {offset_bits} inside the word)",
                        member_text(layout, member)
                    ),
                };
            }
            return Match {
                kind: MatchKind::TagInsideWiderMember,
                detail: format!("access inside {}", listed_members(&holding)),
            };
        }
        return Match {
            kind: MatchKind::NoBlock,
            detail: format!(
                "DB{db} has no member at byte {start}.{}",
                address.bit.min(7)
            ),
        };
    }

    let mut touching: Vec<&Member> = layout
        .members
        .iter()
        .filter(|m| !is_container(m) && overlaps(start, end, m))
        .collect();
    touching.sort_by(|a, b| a.byte.cmp(&b.byte).then_with(|| a.shown.cmp(&b.shown)));
    if touching.is_empty() {
        return Match {
            kind: MatchKind::NoBlock,
            detail: format!("DB{db} has no member at byte {start} (tag {tag_bytes} byte(s))"),
        };
    }

    let all_inside_tag = touching
        .iter()
        .all(|m| m.byte >= start && member_end(m) <= end && tag_bytes > m.size.max(1));
    if all_inside_tag {
        return Match {
            kind: MatchKind::MemberInWiderTag,
            detail: format!(
                "DB{db} tag of {tag_bytes} bytes holds {}",
                listed_members(&touching)
            ),
        };
    }

    let inside_member: Vec<&Member> = touching
        .iter()
        .copied()
        .filter(|m| {
            m.bit.is_none()
                && m.byte <= start
                && end <= member_end(m)
                && (member_end(m) - m.byte) > tag_bytes
        })
        .collect();
    if inside_member.len() == touching.len() && !inside_member.is_empty() {
        return Match {
            kind: MatchKind::TagInsideWiderMember,
            detail: format!(
                "tag of {tag_bytes} byte(s) inside {}",
                listed_members(&inside_member)
            ),
        };
    }

    Match {
        kind: MatchKind::PartialOverlap,
        detail: format!(
            "tag of {tag_bytes} byte(s) overlaps {}",
            listed_members(&touching)
        ),
    }
}

pub(super) fn match_address(address: &Address, layouts: &Layouts) -> Match {
    match &address.area {
        Area::DataBlock(db) => match layouts.by_db.get(db) {
            Some(Some(layout)) => match_db_address(address, *db, layout),
            Some(None) => Match {
                kind: MatchKind::UnreadableLayout,
                detail: format!("DB{db} has no readable layout in the program"),
            },
            None => Match {
                kind: MatchKind::NoBlock,
                detail: format!("no DB{db} in the program"),
            },
        },
        Area::Memory | Area::Input | Area::Output => Match {
            kind: MatchKind::NonDb,
            detail: format!(
                "{} (no DB layout)",
                match &address.area {
                    Area::Memory => "M",
                    Area::Input => "I",
                    Area::Output => "Q",
                    _ => "",
                }
            ),
        },
        Area::Timer => Match {
            kind: MatchKind::NonDb,
            detail: "T (no DB layout)".into(),
        },
        Area::Counter => Match {
            kind: MatchKind::NonDb,
            detail: "C (no DB layout)".into(),
        },
        Area::PeripheralInput => Match {
            kind: MatchKind::NonDb,
            detail: "PI (no DB layout)".into(),
        },
        Area::PeripheralOutput => Match {
            kind: MatchKind::NonDb,
            detail: "PQ (no DB layout)".into(),
        },
        Area::Unknown(code) => Match {
            kind: MatchKind::NonDb,
            detail: format!("unknown area 0x{code:02x}"),
        },
    }
}

fn tag_plc_address(tag: &Tag) -> Option<&Address> {
    match &tag.address {
        TagAddress::Plc(address) => Some(address),
        TagAddress::Internal => None,
    }
}

fn connection_index(connection: Option<u8>, data: &Pdata) -> Option<usize> {
    let index = usize::from(connection?);
    (index < data.connections.len()).then_some(index)
}

fn connection_by_tag(tag: &Tag, data: &Pdata) -> Option<usize> {
    connection_index(tag.connection, data)
}

fn address_covers(outer: &Address, inner: &Address) -> bool {
    if outer.area != inner.area {
        return false;
    }
    let start = usize::from(outer.byte);
    let end = start.saturating_add(bytes_of(outer));
    let inner_start = usize::from(inner.byte);
    let inner_end = inner_start.saturating_add(bytes_of(inner));
    inner_start >= start && inner_end <= end
}

/// The connection of an address: from the tag whose PLC address covers it,
/// when all such tags agree.
fn address_connection(address: &Address, data: &Pdata) -> Option<usize> {
    let mut found: Option<usize> = None;
    for tag in &data.tags {
        let Some(tag_address) = tag_plc_address(tag) else {
            continue;
        };
        if !address_covers(tag_address, address) {
            continue;
        }
        let Some(index) = connection_by_tag(tag, data) else {
            continue;
        };
        match found {
            Some(previous) if previous != index => return None,
            _ => found = Some(index),
        }
    }
    found
}

fn find_tag_for_widget<'a>(widget: &Widget, data: &'a Pdata) -> Option<&'a Tag> {
    let bound = widget.tag.as_ref()?;
    data.tags
        .iter()
        .find(|t| t.name == bound.name)
        .or_else(|| data.tags.iter().find(|t| t.address == bound.address))
}

fn text_list_value(value: &TextListValue) -> String {
    match value {
        TextListValue::Default => "default".to_owned(),
        TextListValue::Range { min, max } if min == max => format!("value {min}"),
        TextListValue::Range { min, max } => format!("values {min}..{max}"),
        TextListValue::Value(value) => format!("value {value}"),
        TextListValue::Boolean(value) => format!("boolean {value}"),
    }
}

fn text_list_order(value: &TextListValue) -> (i64, i64) {
    match value {
        TextListValue::Default => (i64::MIN, i64::MIN),
        TextListValue::Range { min, max } => (i64::from(*min), i64::from(*max)),
        TextListValue::Value(value) => {
            let value = i64::from(*value);
            (value, value)
        }
        TextListValue::Boolean(value) => {
            let value = i64::from(*value);
            (value, value)
        }
    }
}

fn text_list_entries(
    data: &Pdata,
    list: &sclbench_hmi::TextList,
) -> Vec<(String, String, (i64, i64))> {
    let mut out = Vec::new();
    let tag = list.tag.and_then(|i| data.tags.get(i));
    let tag_name = tag.map_or("?", |t| t.name.as_str());
    for entry in &list.entries {
        let texts: Vec<String> = entry
            .texts
            .iter()
            .map(|t| {
                let lang = sclbench_hmi::lcid_name(t.lcid)
                    .map_or_else(|| format!("0x{:04x}", t.lcid), str::to_owned);
                format!("{lang}: \"{}\"", t.text.replace('\n', "\\n"))
            })
            .collect();
        let detail = if texts.is_empty() {
            "(no text)".to_owned()
        } else {
            texts.join("; ")
        };
        out.push((
            format!(
                "text list [{}] tag \"{tag_name}\" {}",
                list.index,
                text_list_value(&entry.value)
            ),
            detail,
            text_list_order(&entry.value),
        ));
    }
    out.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
    out
}

fn alarm_detail(alarm: &Alarm) -> String {
    let mut parts = Vec::new();
    for text in &alarm.texts {
        let lang = sclbench_hmi::lcid_name(text.lcid)
            .map_or_else(|| format!("0x{:04x}", text.lcid), str::to_owned);
        parts.push(format!("{lang}: \"{}\"", text.text.replace('\n', "\\n")));
    }
    if parts.is_empty() {
        "(no text)".to_owned()
    } else {
        parts.join("; ")
    }
}

fn collect_event_actions(
    actions: &[sclbench_hmi::Action],
    place: &str,
    out: &mut Vec<(Option<usize>, String, Address, String)>,
) {
    for action in actions {
        collect_event_action(action, place, None, out);
    }
}

fn collect_event_action(
    action: &sclbench_hmi::Action,
    place: &str,
    auth_level: Option<u32>,
    out: &mut Vec<(Option<usize>, String, Address, String)>,
) {
    let mut detail = match action {
        sclbench_hmi::Action::List(items) => {
            for item in items {
                collect_event_action(item, place, auth_level, out);
            }
            return;
        }
        sclbench_hmi::Action::Protected { level, inner } => {
            collect_event_action(inner, place, Some(*level), out);
            return;
        }
        sclbench_hmi::Action::SetBit {
            tag,
            tag_name,
            address,
        } => {
            let Some(TagAddress::Plc(address)) = address else {
                return;
            };
            (
                *tag,
                address,
                format!(
                    "SetBit (tag \"{}\") (inferred)",
                    tag_name.as_deref().unwrap_or("?")
                ),
            )
        }
        sclbench_hmi::Action::ResetBit {
            tag,
            tag_name,
            address,
        } => {
            let Some(TagAddress::Plc(address)) = address else {
                return;
            };
            (
                *tag,
                address,
                format!(
                    "ResetBit (tag \"{}\") (inferred)",
                    tag_name.as_deref().unwrap_or("?")
                ),
            )
        }
        sclbench_hmi::Action::SetTagValue {
            tag,
            tag_name,
            address,
            value,
        } => {
            let Some(TagAddress::Plc(address)) = address else {
                return;
            };
            (
                *tag,
                address,
                format!(
                    "SetValue({value}) (tag \"{}\") (inferred)",
                    tag_name.as_deref().unwrap_or("?")
                ),
            )
        }
        _ => return,
    };
    if let Some(level) = auth_level {
        detail.2.push_str(&format!(" (auth level {level})"));
    }
    out.push((detail.0, place.to_owned(), detail.1.clone(), detail.2));
}

/// What one evidence line says, before its address group is known.
struct Pushed {
    source: SourceKind,
    place: String,
    detail: String,
    guess: Option<String>,
    screen: Option<String>,
    record_index: Option<usize>,
    sort_value: Option<(i64, i64)>,
    tag_name: Option<String>,
    type_text: Option<String>,
    alarm_text: Option<String>,
}

impl Pushed {
    fn new(source: SourceKind, place: String, detail: String) -> Self {
        Pushed {
            source,
            place,
            detail,
            guess: None,
            screen: None,
            record_index: None,
            sort_value: None,
            tag_name: None,
            type_text: None,
            alarm_text: None,
        }
    }
}

/// One typed observation from either native reader, placed at a PLC address.
#[derive(Debug, Clone)]
pub struct Observation {
    pub connection: Option<usize>,
    pub address: Address,
    pub source: SourceKind,
    pub place: String,
    pub detail: String,
    pub guess: Option<String>,
    pub screen: Option<String>,
    pub record_index: Option<usize>,
    pub sort_value: Option<(i64, i64)>,
    pub comment: Option<String>,
    pub comment_addresses: Option<usize>,
    pub differs: Option<String>,
    pub tag_name: Option<String>,
    pub type_text: Option<String>,
    pub alarm_text: Option<String>,
}

struct Collector<'a> {
    panel: &'a str,
    data: &'a Pdata,
    observations: Vec<Observation>,
}

struct RawGroup {
    connection: Option<usize>,
    address: Address,
    match_kind: MatchKind,
    matched: String,
    items: Vec<Item>,
}

impl<'a> Collector<'a> {
    fn new(panel: &'a str, data: &'a Pdata) -> Self {
        Collector {
            panel,
            data,
            observations: Vec::new(),
        }
    }

    fn push(&mut self, address: &Address, connection: Option<usize>, item: Pushed) {
        self.observations.push(Observation {
            connection,
            address: address.clone(),
            source: item.source,
            place: item.place,
            detail: item.detail,
            guess: item.guess,
            screen: item.screen,
            record_index: item.record_index,
            sort_value: item.sort_value,
            comment: None,
            comment_addresses: None,
            differs: None,
            tag_name: item.tag_name,
            type_text: item.type_text,
            alarm_text: item.alarm_text,
        });
    }

    fn tags(&mut self) {
        for tag in &self.data.tags {
            let Some(address) = tag_plc_address(tag) else {
                continue;
            };
            let place = format!("tag \"{}\"", tag.name);
            let mut detail = format!("{} {}", tag.address, tag.type_text());
            if tag.cycle_ms > 0 {
                detail.push_str(&format!(" cycle {} ms", tag.cycle_ms));
            }
            if let Some(level) = tag.auth_level {
                detail.push_str(&format!(" auth level {level}"));
            }
            let mut item = Pushed::new(SourceKind::Tag, place, detail);
            item.tag_name = Some(tag.name.clone());
            item.type_text = Some(tag.type_text().to_string());
            self.push(address, connection_by_tag(tag, self.data), item);
        }
    }

    fn alarms(&mut self) {
        for alarm in &self.data.alarms {
            let text = alarm_detail(alarm);
            if let Some(address) = &alarm.trigger {
                let place = format!(
                    "alarm {} (message {}) trigger",
                    alarm.number, alarm.message_number
                );
                let mut item = Pushed::new(SourceKind::Alarm, place, text.clone());
                item.alarm_text = Some(text.clone());
                self.push(address, address_connection(address, self.data), item);
            }
            if let Some(address) = &alarm.acknowledge {
                let place = format!(
                    "alarm {} (message {}) acknowledge",
                    alarm.number, alarm.message_number
                );
                let mut item = Pushed::new(SourceKind::Alarm, place, text.clone());
                item.alarm_text = Some(text.clone());
                self.push(address, address_connection(address, self.data), item);
            }
        }
    }

    fn text_lists(&mut self) {
        for list in &self.data.text_lists {
            let Some(tag) = list.tag.and_then(|i| self.data.tags.get(i)) else {
                continue;
            };
            let Some(address) = tag_plc_address(tag) else {
                continue;
            };
            let connection = connection_by_tag(tag, self.data);
            for (place, detail, order) in text_list_entries(self.data, list) {
                let mut item = Pushed::new(SourceKind::TextList, place, detail);
                item.sort_value = Some(order);
                self.push(address, connection, item);
            }
        }
    }

    fn leds(&mut self) {
        for pointer in &self.data.area_pointers {
            if pointer.kind != sclbench_hmi::AreaPointerKind::Led {
                continue;
            }
            let Some(tag) = pointer.tag.and_then(|i| self.data.tags.get(i)) else {
                continue;
            };
            let Some(address) = tag_plc_address(tag) else {
                continue;
            };
            let place = format!("LED assignment [{}] \"{}\"", pointer.index, pointer.name);
            let detail = format!("tag \"{}\" {}", tag.name, tag.address);
            self.push(
                address,
                connection_by_tag(tag, self.data),
                Pushed::new(SourceKind::Led, place, detail),
            );
        }
    }

    fn widgets(&mut self) {
        for screen in &self.data.screens {
            for widget in &screen.widgets {
                let Some(bound) = widget.tag.as_ref() else {
                    continue;
                };
                let Some(address) = (match &bound.address {
                    TagAddress::Plc(address) => Some(address),
                    TagAddress::Internal => None,
                }) else {
                    continue;
                };
                let connection = find_tag_for_widget(widget, self.data)
                    .and_then(|tag| connection_by_tag(tag, self.data));
                let kind = match &bound.data_type {
                    WidgetDataType::TextList => "text list bound".to_owned(),
                    WidgetDataType::Tag { .. } => "tag bound".to_owned(),
                };
                let nearby = sclbench_hmi::nearby_label(&screen.widgets, widget)
                    .map(|label| label.trim().to_owned())
                    .filter(|label| !label.is_empty());
                let mut detail = if widget.caption.trim().is_empty() {
                    format!("bound tag \"{}\"", bound.name)
                } else {
                    format!(
                        "bound tag \"{}\" caption \"{}\"",
                        bound.name,
                        widget.caption.replace('\n', "\\n")
                    )
                };
                if !widget.wraps.is_empty() {
                    let wraps = widget
                        .wraps
                        .iter()
                        .map(|wrap| wrap.label())
                        .collect::<Vec<_>>()
                        .join("; ");
                    detail.push_str(&format!("; {wraps}"));
                }
                let guess = nearby.map(|label| format!("nearby label \"{label}\" (guess)"));
                let place = format!(
                    "screen \"{}\" widget record {} ({kind}, {})",
                    screen.name, widget.record_index, widget.kind
                );
                self.push(
                    address,
                    connection,
                    Pushed {
                        source: SourceKind::Widget,
                        place,
                        detail,
                        guess,
                        screen: Some(screen.name.clone()),
                        record_index: Some(widget.record_index),
                        sort_value: None,
                        tag_name: None,
                        type_text: None,
                        alarm_text: None,
                    },
                );
            }
            for widget in &screen.widgets {
                for wrap in &widget.wraps {
                    let Some(tag) = wrap.tag_index.and_then(|index| self.data.tags.get(index))
                    else {
                        continue;
                    };
                    let Some(address) = tag_plc_address(tag) else {
                        continue;
                    };
                    let label = wrap.label();
                    let detail = if widget.caption.trim().is_empty() {
                        label
                    } else {
                        format!(
                            "{} caption \"{}\"",
                            label,
                            widget.caption.replace('\n', "\\n")
                        )
                    };
                    let place = format!(
                        "screen \"{}\" widget record {} (wrapper {}, {})",
                        screen.name,
                        widget.record_index,
                        wrap.kind_label(),
                        widget.kind
                    );
                    let nearby = sclbench_hmi::nearby_label(&screen.widgets, widget)
                        .map(|label| label.trim().to_owned())
                        .filter(|label| !label.is_empty());
                    let guess = nearby.map(|label| format!("nearby label \"{label}\" (guess)"));
                    self.push(
                        address,
                        connection_by_tag(tag, self.data),
                        Pushed {
                            source: SourceKind::Widget,
                            place,
                            detail,
                            guess,
                            screen: Some(screen.name.clone()),
                            record_index: Some(widget.record_index),
                            sort_value: None,
                            tag_name: None,
                            type_text: None,
                            alarm_text: None,
                        },
                    );
                }
            }
        }
    }

    fn events(&mut self) {
        let screen_names: BTreeMap<usize, String> = self
            .data
            .screens
            .iter()
            .map(|screen| (screen.index, screen.name.clone()))
            .collect();
        let mut entries: Vec<(Option<usize>, String, Address, String)> = Vec::new();
        for binding in &self.data.events.global {
            let place = format!("global key \"{}\" ({})", binding.key_name, binding.edge);
            collect_event_actions(&binding.actions, &place, &mut entries);
        }
        for screen_events in &self.data.events.by_screen {
            let screen = screen_names
                .get(&screen_events.screen_index)
                .map_or("?", String::as_str);
            for binding in &screen_events.bindings {
                let place = format!(
                    "screen \"{screen}\" key \"{}\" ({})",
                    binding.key_name, binding.edge
                );
                collect_event_actions(&binding.actions, &place, &mut entries);
            }
        }
        for (tag, place, address, detail) in entries {
            let connection = tag
                .and_then(|index| self.data.tags.get(index))
                .and_then(|tag| connection_by_tag(tag, self.data));
            self.push(
                &address,
                connection,
                Pushed::new(SourceKind::Event, place, detail),
            );
        }
    }

    fn limits(&mut self) {
        for limit in &self.data.limits {
            let Some(tag) = limit.tag.and_then(|index| self.data.tags.get(index)) else {
                continue;
            };
            let Some(address) = tag_plc_address(tag) else {
                continue;
            };
            let name = limit
                .name
                .as_ref()
                .map_or_else(String::new, |name| format!(" \"{name}\""));
            let place = format!("limit [{}]{name}", limit.index);
            let mut detail = format!("{} (inferred)", limit.range_text());
            if let Some(level) = limit.auth_level {
                detail.push_str(&format!(" (auth level {level})"));
            }
            self.push(
                address,
                connection_by_tag(tag, self.data),
                Pushed::new(SourceKind::Limit, place, detail),
            );
        }
    }

    fn system_areas(&mut self) {
        for pointer in &self.data.system_areas {
            let name = pointer
                .name
                .as_deref()
                .map(|name| format!(" \"{name}\""))
                .unwrap_or_default();
            let place = format!(
                "system area {} [{}]{name}",
                pointer.source, pointer.record_index
            );
            let detail = format!("{} (inferred)", pointer.address);
            self.push(
                &pointer.address,
                address_connection(&pointer.address, self.data),
                Pushed::new(SourceKind::SystemArea, place, detail),
            );
        }
    }

    fn recipes(&mut self) {
        for recipe in &self.data.recipes {
            let Some(tag) = recipe.tag.and_then(|index| self.data.tags.get(index)) else {
                continue;
            };
            let Some(address) = tag_plc_address(tag) else {
                continue;
            };
            let place = format!("recipe [{}] \"{}\"", recipe.index, recipe.element);
            let detail = format!("tag \"{}\" {}", tag.name, tag.address);
            self.push(
                address,
                connection_by_tag(tag, self.data),
                Pushed::new(SourceKind::Recipe, place, detail),
            );
        }
    }

    fn finish(self, program: &str, layouts: &Layouts) -> PanelJoin {
        let connections: Vec<JoinedConnection> = self
            .data
            .connections
            .iter()
            .map(|c| JoinedConnection {
                name: c.name.clone(),
                guid: None,
                device_index: Some(c.device_index),
                network_type: Some(c.network_type),
                plc_address: Some(c.plc_address),
                rack: Some(c.rack),
                slot: Some(c.slot),
            })
            .collect();
        let meta = PanelMeta {
            panel: self.panel.to_owned(),
            format: PanelFormat::Fwx,
            device: self.data.device.clone(),
            connections,
            multi_connection: self.data.connections.len() > 1,
            skipped: self.data.skipped.len(),
            project: None,
            screens_not_read: false,
        };
        join_observations(meta, self.observations, program, layouts)
    }
}

struct PanelMeta {
    panel: String,
    format: PanelFormat,
    device: String,
    connections: Vec<JoinedConnection>,
    multi_connection: bool,
    skipped: usize,
    project: Option<ProjectNotes>,
    screens_not_read: bool,
}

fn connection_label(index: Option<usize>, connections: &[JoinedConnection]) -> Option<String> {
    match index {
        Some(i) => connections
            .get(i)
            .map(|c| format!("connection {i} \"{}\"", c.name)),
        None => Some("connection ?".to_owned()),
    }
}

fn join_observations(
    meta: PanelMeta,
    observations: Vec<Observation>,
    program: &str,
    layouts: &Layouts,
) -> PanelJoin {
    let mut groups: BTreeMap<(Option<usize>, String), RawGroup> = BTreeMap::new();
    for obs in observations {
        let matched = match_address(&obs.address, layouts);
        let key = (obs.connection, obs.address.to_string());
        let group = groups.entry(key).or_insert_with(|| RawGroup {
            connection: obs.connection,
            address: obs.address.clone(),
            match_kind: matched.kind,
            matched: matched.detail.clone(),
            items: Vec::new(),
        });
        group.items.push(Item {
            panel: meta.panel.clone(),
            address: obs.address.to_string(),
            connection: connection_label(obs.connection, &meta.connections),
            place: obs.place,
            detail: obs.detail,
            guess: obs.guess,
            source: obs.source,
            screen: obs.screen,
            record_index: obs.record_index,
            sort_value: obs.sort_value,
            comment: obs.comment,
            comment_addresses: obs.comment_addresses,
            differs: obs.differs,
            tag_name: obs.tag_name,
            type_text: obs.type_text,
            alarm_text: obs.alarm_text,
        });
    }
    let mut out_groups = Vec::new();
    for ((_, _), mut raw) in std::mem::take(&mut groups) {
        raw.items.sort_by(|a, b| {
            a.source
                .cmp(&b.source)
                .then_with(|| a.sort_value.cmp(&b.sort_value))
                .then_with(|| a.record_index.cmp(&b.record_index))
                .then_with(|| a.place.cmp(&b.place))
                .then_with(|| a.detail.cmp(&b.detail))
        });
        out_groups.push(AddressGroup {
            panel: meta.panel.clone(),
            program: program.to_owned(),
            connection: connection_label(raw.connection, &meta.connections),
            address: raw.address.to_string(),
            raw_address: raw.address,
            match_kind: raw.match_kind,
            matched: raw.matched,
            items: raw.items,
        });
    }
    out_groups.sort_by(|a, b| {
        area_sort_key(&a.raw_address.area)
            .cmp(&area_sort_key(&b.raw_address.area))
            .then_with(|| a.raw_address.byte.cmp(&b.raw_address.byte))
            .then_with(|| a.raw_address.bit.cmp(&b.raw_address.bit))
            .then_with(|| a.raw_address.width_bits.cmp(&b.raw_address.width_bits))
            .then_with(|| a.raw_address.elements.cmp(&b.raw_address.elements))
            .then_with(|| a.connection.cmp(&b.connection))
            .then_with(|| a.address.cmp(&b.address))
    });
    let screens = screen_groups(&out_groups);
    PanelJoin {
        panel: meta.panel,
        format: meta.format,
        program: program.to_owned(),
        device: meta.device,
        connections: meta.connections,
        multi_connection: meta.multi_connection,
        groups: out_groups,
        screens,
        screens_not_read: meta.screens_not_read,
        skipped: meta.skipped,
        project: meta.project,
    }
}

fn area_sort_key(area: &Area) -> (u8, u16) {
    match area {
        Area::DataBlock(db) => (0, *db),
        Area::Memory => (1, 0),
        Area::Input => (2, 0),
        Area::Output => (3, 0),
        Area::PeripheralInput => (4, 0),
        Area::PeripheralOutput => (5, 0),
        Area::Timer => (6, 0),
        Area::Counter => (7, 0),
        Area::Unknown(code) => (8, *code),
    }
}

fn screen_groups(groups: &[AddressGroup]) -> Vec<ScreenGroup> {
    let mut found: BTreeMap<String, ScreenGroup> = BTreeMap::new();
    for group in groups {
        for item in &group.items {
            let Some(screen) = &item.screen else {
                continue;
            };
            let entry = found.entry(screen.clone()).or_insert_with(|| ScreenGroup {
                screen: screen.clone(),
                index: 0,
                width: 0,
                height: 0,
                items: Vec::new(),
            });
            entry.items.push(item.clone());
        }
    }
    let mut list: Vec<ScreenGroup> = found.into_values().collect();
    list.sort_by(|a, b| a.screen.cmp(&b.screen));
    for group in &mut list {
        group.items.sort_by(|a, b| {
            a.record_index
                .cmp(&b.record_index)
                .then_with(|| a.place.cmp(&b.place))
        });
    }
    list
}

/// Joins one panel to one program.
pub fn join_panel<P: ProgramLayouts + ?Sized>(panel: &str, data: &Pdata, program: &P) -> PanelJoin {
    let layouts = Layouts::of(program);
    let mut collector = Collector::new(panel, data);
    collector.tags();
    collector.alarms();
    collector.text_lists();
    collector.leds();
    collector.widgets();
    collector.events();
    collector.limits();
    collector.recipes();
    collector.system_areas();
    let mut joined = collector.finish(program.program_id(), &layouts);
    for screen in &mut joined.screens {
        if let Some(found) = data.screens.iter().find(|s| s.name == screen.screen) {
            screen.index = found.index;
            screen.width = found.width;
            screen.height = found.height;
        }
    }
    joined
}

/// An address query from `context`: a symbol key or a block's operand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryAddress {
    Db(u16),
    Address(Address),
}

/// Whether evidence group `group` matches query `query` by byte range.
pub fn query_matches(group: &AddressGroup, query: &QueryAddress) -> bool {
    match query {
        QueryAddress::Db(db) => matches!(group.raw_address.area, Area::DataBlock(n) if n == *db),
        QueryAddress::Address(asked) => {
            if group.raw_address.area != asked.area {
                return false;
            }
            let a_start = usize::from(group.raw_address.byte);
            let a_end = a_start.saturating_add(bytes_of(&group.raw_address));
            let b_start = usize::from(asked.byte);
            let b_end = b_start.saturating_add(bytes_of(asked));
            let overlap = a_start < b_end && b_start < a_end;
            if !overlap {
                return false;
            }
            if is_bit(&group.raw_address) && is_bit(asked) {
                group.raw_address.bit == asked.bit
            } else {
                true
            }
        }
    }
}

/// The evidence line of one group and item, as `context` prints it:
/// panel, connection when the panel has several, place and detail.
pub fn context_line(group: &AddressGroup, item: &Item, multi_connection: bool) -> String {
    let mut line = format!(
        "hmi\t{}\t{}\t{}\t{}",
        item.panel, group.address, item.place, item.detail
    );
    if multi_connection {
        let connection = group.connection.as_deref().unwrap_or("connection ?");
        line = format!("{line}\t{connection}");
    }
    line += &format!("\t[{}: {}]", group.match_kind.label(), group.matched);
    if let Some(guess) = &item.guess {
        line += &format!("\t{guess}");
    }
    line
}

/// Whether an address has no DB match: counted and listed for export.
pub fn is_unmatched(kind: MatchKind) -> bool {
    kind == MatchKind::NoBlock
}

/// All DB numbers touched by `groups`, used for the export pointer.
pub fn dbs_with_evidence(join: &PanelJoin) -> BTreeSet<u16> {
    join.groups
        .iter()
        .filter_map(|g| match g.raw_address.area {
            Area::DataBlock(db) => Some(db),
            _ => None,
        })
        .collect()
}

/// The export text of one panel (`hmi/PANEL.md`): connections, the
/// evidence grouped by DB and address and then M/I/Q, and the screens.
/// Every evidence line names the panel and its place; the order is stable.
pub fn markdown(panel: &str, joins: &[PanelJoin]) -> String {
    let mut out = format!("# HMI panel `{panel}`\n\n");
    let source = joins.first();
    if let Some(join) = source {
        out += &format!("- Device: `{}`\n", join.device);
        out += &format!("- Programs: {}\n", joins.len());
        out += &format!(
            "- Connections: {} ({})\n",
            join.connections.len(),
            match join.multi_connection {
                true => "every line names its connection",
                false => "one connection",
            }
        );
        out += &format!("- Skipped records: {}\n", join.skipped);
        let counts = all_counts(joins);
        out += &format!(
            "- Addresses: {} (exact member {}, bit in word member {}, member in wider tag {}, tag inside a wider member {}, partial overlap {}, no block {}, unreadable layout {}, M/I/Q {})\n",
            counts.exact_member
                + counts.bit_in_word
                + counts.member_in_wider_tag
                + counts.tag_inside_wider_member
                + counts.partial_overlap
                + counts.no_block
                + counts.unreadable_layout
                + counts.non_db,
            counts.exact_member,
            counts.bit_in_word,
            counts.member_in_wider_tag,
            counts.tag_inside_wider_member,
            counts.partial_overlap,
            counts.no_block,
            counts.unreadable_layout,
            counts.non_db
        );
    }
    out += "\n## Connections\n\n";
    if let Some(join) = source {
        if join.connections.is_empty() {
            out += "- none\n";
        }
        for (index, connection) in join.connections.iter().enumerate() {
            out += &format!(
                "- connection {index}: `{}`, device {}, network type {}, PLC address {}, rack {}, slot {}\n",
                connection.name,
                connection.device_index.unwrap_or(0),
                connection.network_type.unwrap_or(0),
                connection.plc_address.unwrap_or(0),
                connection.rack.unwrap_or(0),
                connection.slot.unwrap_or(0)
            );
        }
    }
    out += "\n## Summary\n\n";
    let total = all_counts(joins);
    for (kind, count) in [
        (MatchKind::ExactMember, total.exact_member),
        (MatchKind::BitInWord, total.bit_in_word),
        (MatchKind::MemberInWiderTag, total.member_in_wider_tag),
        (
            MatchKind::TagInsideWiderMember,
            total.tag_inside_wider_member,
        ),
        (MatchKind::PartialOverlap, total.partial_overlap),
        (MatchKind::NoBlock, total.no_block),
        (MatchKind::UnreadableLayout, total.unreadable_layout),
        (MatchKind::NonDb, total.non_db),
    ] {
        out += &format!("- {}: {count}\n", kind.label());
    }
    let unmatched: Vec<&AddressGroup> = joins
        .iter()
        .flat_map(|j| &j.groups)
        .filter(|g| is_unmatched(g.match_kind))
        .collect();
    out += &format!("\n## No block in the program ({})\n\n", unmatched.len());
    if unmatched.is_empty() {
        out += "- none\n";
    }
    for group in &unmatched {
        for item in &group.items {
            let connection = match joins.first().is_some_and(|j| j.multi_connection) {
                true => format!(
                    " | {}",
                    group.connection.as_deref().unwrap_or("connection ?")
                ),
                false => String::new(),
            };
            out += &format!(
                "- {} | {}{} | {} | {} | {}\n",
                item.panel, group.address, connection, item.place, group.matched, item.detail
            );
        }
    }
    for join in joins {
        if joins.len() > 1 {
            out += &format!("\n## Program `{}`\n", join.program);
        }
        out += "\n## Evidence by DB and address\n\n";
        let mut dbs: BTreeMap<u16, Vec<&AddressGroup>> = BTreeMap::new();
        for group in &join.groups {
            if let Area::DataBlock(db) = group.raw_address.area {
                dbs.entry(db).or_default().push(group);
            }
        }
        if dbs.is_empty() {
            out += "- no DB addresses\n";
        }
        for (db, groups) in &dbs {
            out += &format!("### DB{db}\n\n");
            for group in groups {
                out += &format!(
                    "#### {} — {}: {}\n\n",
                    group.address,
                    group.match_kind.label(),
                    group.matched
                );
                for item in &group.items {
                    out += &render_item(join, group, item);
                }
                out += "\n";
            }
        }
        out += "## M/I/Q and other areas\n\n";
        let mut areas: BTreeMap<(u8, u16), Vec<&AddressGroup>> = BTreeMap::new();
        for group in &join.groups {
            if !matches!(group.raw_address.area, Area::DataBlock(_)) {
                areas
                    .entry(area_sort_key(&group.raw_address.area))
                    .or_default()
                    .push(group);
            }
        }
        if areas.is_empty() {
            out += "- none\n";
        }
        for groups in areas.values() {
            for group in groups {
                out += &format!(
                    "### {} — {}: {}\n\n",
                    group.address,
                    group.match_kind.label(),
                    group.matched
                );
                for item in &group.items {
                    out += &render_item(join, group, item);
                }
                out += "\n";
            }
        }
    }
    out += "\n## Screens\n\n";
    let mut any_screen = false;
    for join in joins {
        for screen in &join.screens {
            any_screen = true;
            out += &format!(
                "### Screen \"{}\" [{}] {}x{}\n\n",
                screen.screen, screen.index, screen.width, screen.height
            );
            for item in &screen.items {
                let connection = match join.multi_connection {
                    true => format!(
                        " | {}",
                        item.connection.as_deref().unwrap_or("connection ?")
                    ),
                    false => String::new(),
                };
                out += &format!(
                    "- {} | {}{} | {} | {}",
                    item.panel, item.address, connection, item.place, item.detail
                );
                if let Some(guess) = &item.guess {
                    out += &format!(" | {guess}");
                }
                out += "\n";
            }
            out += "\n";
        }
    }
    if !any_screen {
        out += "- no bound screen widgets\n";
    }
    out
}

fn all_counts(joins: &[PanelJoin]) -> MatchCounts {
    let mut counts = MatchCounts::default();
    for join in joins {
        for group in &join.groups {
            counts.add(group.match_kind);
        }
    }
    counts
}

fn render_item(join: &PanelJoin, group: &AddressGroup, item: &Item) -> String {
    let connection = match join.multi_connection {
        true => format!(
            " | {}",
            group.connection.as_deref().unwrap_or("connection ?")
        ),
        false => String::new(),
    };
    let mut line = format!(
        "- {} | {}{} | {} | {}",
        item.panel, group.address, connection, item.place, item.detail
    );
    if let Some(guess) = &item.guess {
        line += &format!(" | {guess}");
    }
    if let Some(differs) = &item.differs {
        line += &format!(" | {differs}");
    }
    line + "\n"
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
