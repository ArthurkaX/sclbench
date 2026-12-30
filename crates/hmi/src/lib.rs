//! WinCC flexible panel evidence: compiled runtime project files (`PDATA.FWX`)
//! and tags, alarms, texts, text lists and languages read from `.hmi` project
//! databases, naming the same S7 addresses as
//! a CPU upload as evidence, never truth.
//!
//! The crate takes `&[u8]` and returns typed data; it knows nothing of
//! `.sclb`, STEP 7 projects, the command line or file paths, and depends on
//! no other crate. Every read is bounds-checked: a malformed record is a
//! [`SkippedRecord`], never a panic.

mod address;
mod alarms;
mod connections;
mod container;
mod lzss;
mod operation;
pub mod project_db;
pub mod psb;
mod record;
mod screens;
mod strings;
mod tags;
mod text_lists;

#[cfg(test)]
mod tests;
#[cfg(test)]
use tests::testfile;

use operation::{events, limits, pictures, recipes, system_areas};

pub use address::{Address, Area, DataType, InternalType, TagAddress, TagType};

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidMagic {
        found: [u8; 4],
    },
    Truncated {
        what: &'static str,
        needed: usize,
        available: usize,
    },
    BadSectionTable {
        reason: &'static str,
    },
    BadStringStore {
        reason: &'static str,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic { found } => write!(
                f,
                "not a WinCC flexible PDATA.FWX file (expected magic ef be 0c 00, found {found:02x?}); a WinCC flexible .hmi project database is not a PDATA.FWX (only compiled .fwx files are read directly; supported OP277 ProSave .psb backups are extracted first)"
            ),
            Self::Truncated {
                what,
                needed,
                available,
            } => write!(
                f,
                "truncated WinCC flexible PDATA.FWX file while reading {what}: needs {needed} bytes, has {available}"
            ),
            Self::BadSectionTable { reason } => {
                write!(f, "corrupt PDATA.FWX section table: {reason}")
            }
            Self::BadStringStore { reason } => {
                write!(f, "corrupt PDATA.FWX string store: {reason}")
            }
        }
    }
}

impl std::error::Error for Error {}
pub use alarms::{Alarm, AlarmText, AreaPointer, AreaPointerKind};
pub use connections::{ConnectionS7, DeviceS7};
pub use container::{Container, MAGIC, Section};
pub use lzss::LzssError;
pub use operation::appearance::{Appearance, AppearanceDetail, AppearanceKind, AppearanceRow};
pub use operation::details::{
    AnimationDetail, EnableDetail, MovementDetail, Visibility, VisibilityCondition,
    VisibilityDetail,
};
pub use operation::events::{
    Action, Events, KeyBinding, KeyEdge, RecipeDirection, ScreenEvents, op277_key_name,
};
pub use operation::limits::{DynamicLink, Limit};
pub use operation::pictures::Picture;
pub use operation::recipes::Recipe;
pub use operation::system_areas::SystemAreaPointer;
pub use project_db::{mdf, wincc};
pub use record::SkippedRecord;
pub use screens::{
    BindingVia, CaptionText, Rect, Screen, Widget, WidgetDataType, WidgetEvent, WidgetEventNotRead,
    WidgetKind, WidgetTag, WidgetWrap, WidgetWrapKind, assign_nearby_labels, nearby_label,
};
pub use strings::{StringStore, lcid_from_name, lcid_name};
pub use tags::{DataLink, LinearScale, Tag};
pub use text_lists::{
    ImageList, ImageListEntry, Symb, SymbPayload, TextList, TextListEntry, TextListText,
    TextListValue,
};

/// Everything parsed from one `PDATA.FWX`.
#[derive(Debug, Clone, PartialEq)]
pub struct Pdata {
    pub device: String,
    pub languages: Vec<u16>,
    pub string_count: u32,
    pub devices: Vec<DeviceS7>,
    pub connections: Vec<ConnectionS7>,
    pub tags: Vec<Tag>,
    pub symbs: Vec<Symb>,
    pub text_lists: Vec<TextList>,
    pub image_lists: Vec<ImageList>,
    pub area_pointers: Vec<AreaPointer>,
    pub alarms: Vec<Alarm>,
    pub screens: Vec<Screen>,
    pub screen_numbers: std::collections::BTreeMap<u32, usize>,
    pub limits: Vec<Limit>,
    pub dynamic_links: Vec<DynamicLink>,
    pub events: Events,
    pub pictures: Vec<Picture>,
    pub recipes: Vec<Recipe>,
    pub system_areas: Vec<SystemAreaPointer>,
    pub skipped: Vec<SkippedRecord>,
    /// Records of `limits`, `events` and `pictures` that could not be read:
    /// apart from `skipped`, as only a dump shows those parts.
    pub skipped_extras: Vec<SkippedRecord>,
}

impl Pdata {
    pub fn parse(data: &[u8]) -> Result<Self, Error> {
        Self::parse_container(Container::parse(data)?)
    }

    pub(crate) fn parse_strict(data: &[u8]) -> Result<Self, Error> {
        Self::parse_container(Container::parse_strict(data)?)
    }

    fn parse_container(container: Container<'_>) -> Result<Self, Error> {
        let mut skipped = container.skipped.clone();
        let store = match container.record("STRINGSTORE", 0) {
            Some(record) => Some(StringStore::parse(record)?),
            None => None,
        };
        let (languages, string_count) = store
            .as_ref()
            .map_or_else(|| (Vec::new(), 0), |s| (s.languages().to_vec(), s.len()));
        let scales = tags::parse_scales(container.records("FUNC_LINSCALE"), &mut skipped);
        let devices = connections::parse_devices(container.records("DEVICE_S7"), &mut skipped);
        let connections =
            connections::parse_connections(container.records("CONNECTION_S7"), &mut skipped);
        let links = tags::parse_datalinks(container.records("DATALINK_READWR"), &mut skipped);
        let system_areas = system_areas::parse_system_areas(&container, &links);
        let (var_auth, limit_auth) = events::collect_auth_levels(&container);
        let (mut tags, by_var) =
            tags::parse_tags(container.records("VAR"), &links, &scales, &mut skipped);
        for tag in &mut tags {
            tag.auth_level = var_auth.get(&tag.index).copied();
        }
        let symb_slots = text_lists::parse_symbs(
            container.records("SYMB"),
            &by_var,
            store.as_ref(),
            &mut skipped,
        );
        let symbs: Vec<Symb> = symb_slots.iter().flatten().cloned().collect();
        let text_lists = text_lists::text_lists(&symb_slots);
        let image_lists = text_lists::image_lists(&symb_slots);
        let (alarms, area_pointers) = alarms::parse_alarms(
            &container,
            container.records("MSG_NUMEVENT"),
            container.records("MSG_NUMHANDLER"),
            container.records("AREAPTR"),
            &links,
            &tags,
            &by_var,
            store.as_ref(),
            &mut skipped,
        );
        let screens = screens::parse_screens(
            &container,
            store.as_ref(),
            &tags,
            &by_var,
            &symb_slots,
            &mut skipped,
        );
        let mut skipped_extras = Vec::new();
        let screen_numbers = limits::parse_screen_numbers(&container);
        let mut parsed_limits = limits::parse_limits(&container, &by_var, &mut skipped_extras);
        for limit in &mut parsed_limits {
            limit.auth_level = limit_auth.get(&limit.index).copied();
        }
        let dynamic_links = limits::parse_dynamic_links(&container, &tags, &symb_slots);
        let events = events::parse_events(&container, &tags, &by_var, &mut skipped_extras);
        let pictures = pictures::parse_pictures(container.records("PICTURE"), &mut skipped_extras);
        let recipes = recipes::parse_recipes(container.records("RECVAR"), &by_var, &mut skipped);
        Ok(Self {
            device: container.device_name.clone(),
            languages,
            string_count,
            devices,
            connections,
            tags,
            symbs,
            text_lists,
            image_lists,
            area_pointers,
            alarms,
            screens,
            screen_numbers,
            limits: parsed_limits,
            dynamic_links,
            events,
            pictures,
            recipes,
            system_areas,
            skipped,
            skipped_extras,
        })
    }
}

/// Parses `data` as a WinCC flexible `PDATA.FWX`.
pub fn parse(data: &[u8]) -> Result<Pdata, Error> {
    Pdata::parse(data)
}
