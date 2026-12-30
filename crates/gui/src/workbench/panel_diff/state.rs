//! The panel comparison state: A/B sources, background generation guard,
//! and what the window shows for the current read.

use super::model::{ComparisonView, Row, SectionId, SectionView, SlotSide};
use super::verdict::view_of;
use sclbench_cli::hmi::diff::{CompareError, CompareSide, PanelSource, Report};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ErrorView {
    pub slot: SlotSide,
    pub message: String,
}

#[derive(Clone, Debug)]
pub enum Status {
    Idle,
    Loading,
    Ready(ComparisonView),
    Error(ErrorView),
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub source: Option<PanelSource>,
    pub meta: String,
}

impl Slot {
    pub fn name(&self) -> String {
        match &self.source {
            None => "(not chosen)".to_owned(),
            Some(PanelSource::Path(path)) => path.file_name().map_or_else(
                || path.display().to_string(),
                |s| s.to_string_lossy().into_owned(),
            ),
            Some(PanelSource::Kept { name, .. }) => name.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PanelDiffState {
    pub store: PathBuf,
    pub kept_panels: Vec<String>,
    pub a: Slot,
    pub b: Slot,
    pub status: Status,
    pub kept_menu: Option<SlotSide>,
    pub browse_error: Option<ErrorView>,
    pub active: SectionId,
    pub selected: usize,
    /// The text typed into the section filter; empty shows all rows.
    filter: String,
    /// Indices into the active section's rows that match the filter.
    filtered: Vec<usize>,
    pub not_compared_open: bool,
    pub section_note_open: bool,
    pub generation: u64,
    pub started: Option<Instant>,
}

impl PanelDiffState {
    pub fn new(store: PathBuf, kept_panels: Vec<String>) -> Self {
        let mut state = Self {
            store,
            kept_panels,
            a: Slot {
                source: None,
                meta: String::new(),
            },
            b: Slot {
                source: None,
                meta: String::new(),
            },
            status: Status::Idle,
            kept_menu: None,
            browse_error: None,
            active: SectionId::ALL[0],
            selected: 0,
            filter: String::new(),
            filtered: Vec::new(),
            not_compared_open: false,
            section_note_open: false,
            generation: 0,
            started: None,
        };
        state.pick_default_slots();
        state
    }

    fn pick_default_slots(&mut self) {
        let mut kept = self.kept_panels.iter();
        if let Some(name) = kept.next() {
            self.a.source = Some(PanelSource::kept(self.store.clone(), name.clone()));
        }
        if let Some(name) = kept.next() {
            self.b.source = Some(PanelSource::kept(self.store.clone(), name.clone()));
        }
    }

    fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.status = Status::Idle;
        self.started = None;
        self.a.meta.clear();
        self.b.meta.clear();
    }

    pub fn set_source(&mut self, side: SlotSide, source: Option<PanelSource>) {
        self.browse_error = None;
        match side {
            SlotSide::A => self.a.source = source,
            SlotSide::B => self.b.source = source,
        }
        self.invalidate();
    }

    pub fn set_path(&mut self, side: SlotSide, path: PathBuf) {
        self.set_source(side, Some(PanelSource::path(path)));
    }

    pub fn set_kept(&mut self, side: SlotSide, name: &str) {
        self.kept_menu = None;
        self.set_source(
            side,
            Some(PanelSource::kept(self.store.clone(), name.to_owned())),
        );
    }

    pub fn set_kept_menu(&mut self, side: Option<SlotSide>) {
        self.kept_menu = side;
    }

    pub fn clear_browse_error(&mut self) {
        self.browse_error = None;
    }

    pub fn browse_failed(&mut self, side: SlotSide, message: impl Into<String>) {
        self.browse_error = Some(ErrorView {
            slot: side,
            message: message.into(),
        });
    }

    /// Closes the open `From project` menu; true when one was open.
    pub fn close_kept_menu(&mut self) -> bool {
        self.kept_menu.take().is_some()
    }

    pub fn swap_slots(&mut self) {
        std::mem::swap(&mut self.a, &mut self.b);
        self.invalidate();
    }

    pub fn can_read(&self) -> bool {
        self.a.source.is_some() && self.b.source.is_some()
    }

    /// Starts a read of the current A/B pair; returns its generation and the
    /// two sources for the background task. A late answer of an older
    /// generation is dropped in [`Self::finish_read`].
    pub fn begin_read(&mut self) -> Option<(u64, PanelSource, PanelSource)> {
        let (Some(a), Some(b)) = (self.a.source.clone(), self.b.source.clone()) else {
            return None;
        };
        self.generation = self.generation.wrapping_add(1);
        self.status = Status::Loading;
        self.started = Some(Instant::now());
        Some((self.generation, a, b))
    }

    pub fn finish_read(&mut self, generation: u64, result: Result<Report, CompareError>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.started = None;
        match result {
            Ok(report) => {
                self.a.meta = slot_meta(&self.a.source, &report.a, report.alike.tags_a);
                self.b.meta = slot_meta(&self.b.source, &report.b, report.alike.tags_b);
                let view = view_of(&report);
                self.not_compared_open = false;
                self.section_note_open = false;
                self.pick_initial_section(&view);
                self.status = Status::Ready(view);
                self.refresh_filter();
                self.align_selection_after_filter();
            }
            Err(error) => {
                let slot = match error.side {
                    CompareSide::A => {
                        self.a.meta.clear();
                        SlotSide::A
                    }
                    CompareSide::B => {
                        self.b.meta.clear();
                        SlotSide::B
                    }
                };
                self.status = Status::Error(ErrorView {
                    slot,
                    message: plain_error_message(&error.message),
                });
            }
        }
        true
    }

    fn pick_initial_section(&mut self, view: &ComparisonView) {
        let chosen = view
            .sections
            .iter()
            .find(|s| !s.not_read && s.count > 0)
            .or_else(|| view.sections.iter().find(|s| !s.rows.is_empty()))
            .or_else(|| view.sections.iter().find(|s| !s.not_read))
            .or_else(|| view.sections.first());
        if let Some(section) = chosen {
            self.active = section.id;
        }
        self.selected = 0;
    }

    pub fn sections(&self) -> &[SectionView] {
        match &self.status {
            Status::Ready(view) => &view.sections,
            _ => &[],
        }
    }

    pub fn view(&self) -> Option<&ComparisonView> {
        match &self.status {
            Status::Ready(view) => Some(view),
            _ => None,
        }
    }

    pub fn active_section(&self) -> Option<&SectionView> {
        self.sections().iter().find(|s| s.id == self.active)
    }

    pub fn toggle_not_compared(&mut self) {
        self.not_compared_open = !self.not_compared_open;
    }

    pub fn toggle_section_note(&mut self) {
        self.section_note_open = !self.section_note_open;
    }

    /// Closes an open details list; true when one was open. The section's
    /// note closes before the verdict's full list, and both before the
    /// window itself.
    pub fn close_open_details(&mut self) -> bool {
        if self.section_note_open {
            self.section_note_open = false;
            true
        } else if self.not_compared_open {
            self.not_compared_open = false;
            true
        } else {
            false
        }
    }

    pub fn select_section(&mut self, id: SectionId) {
        self.active = id;
        self.section_note_open = false;
        self.refresh_filter();
        self.selected = self.filtered.first().copied().unwrap_or(0);
    }

    pub fn select_row(&mut self, index: usize) {
        if self.filtered.contains(&index) {
            self.selected = index;
        }
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub fn set_filter(&mut self, query: impl Into<String>) {
        let query = query.into();
        if self.filter == query {
            return;
        }
        self.filter = query;
        self.refresh_filter();
        self.align_selection_after_filter();
    }

    /// Clears the filter; true when it had text.
    pub fn clear_filter(&mut self) -> bool {
        if self.filter.is_empty() {
            return false;
        }
        self.filter.clear();
        self.refresh_filter();
        self.align_selection_after_filter();
        true
    }

    /// Actual row indices of the active section that match the filter, in
    /// source order.
    pub fn filtered_rows(&self) -> &[usize] {
        &self.filtered
    }

    pub fn visible_row_count(&self) -> usize {
        self.filtered.len()
    }

    pub fn selected_visible_position(&self) -> Option<usize> {
        self.filtered
            .iter()
            .position(|&index| index == self.selected)
    }

    pub fn selected_row(&self) -> Option<&Row> {
        if !self.filtered.contains(&self.selected) {
            return None;
        }
        self.active_section()
            .and_then(|section| section.rows.get(self.selected))
    }

    fn refresh_filter(&mut self) {
        let query = self.filter.trim().to_lowercase();
        self.filtered = match self.active_section() {
            Some(section) if !query.is_empty() => section
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row_matches(row, &query))
                .map(|(index, _)| index)
                .collect(),
            Some(section) => (0..section.rows.len()).collect(),
            None => Vec::new(),
        };
    }

    fn align_selection_after_filter(&mut self) {
        if self.filtered.is_empty() {
            self.selected = 0;
        } else if !self.filtered.contains(&self.selected) {
            self.selected = self.filtered[0];
        }
    }

    pub fn move_row(&mut self, delta: isize) {
        let len = self.filtered.len();
        if len == 0 {
            self.selected = 0;
            return;
        }
        let position = self
            .selected_visible_position()
            .unwrap_or(if delta < 0 { len } else { 0 });
        let next = (position as isize + delta).clamp(0, len as isize - 1) as usize;
        self.selected = self.filtered[next];
    }

    /// Moves to the next row that counts as a difference among the filtered
    /// rows, wrapping around; true when one was found.
    pub fn next_diff(&mut self, forward: bool) -> bool {
        let found = {
            let Some(section) = self.active_section() else {
                return false;
            };
            let len = self.filtered.len();
            if len == 0 {
                return false;
            }
            let mut position = self.selected_visible_position().unwrap_or(0);
            let mut found = None;
            for _ in 0..len {
                position = if forward {
                    (position + 1) % len
                } else {
                    (position + len - 1) % len
                };
                let actual = self.filtered[position];
                if section.rows[actual].counts {
                    found = Some(actual);
                    break;
                }
            }
            found
        };
        match found {
            Some(actual) => {
                self.selected = actual;
                true
            }
            None => false,
        }
    }
}

fn matches_query(text: &str, query: &str) -> bool {
    text.to_lowercase().contains(query)
}

fn row_matches(row: &Row, query: &str) -> bool {
    matches_query(&row.title, query)
        || matches_query(&row.subtitle, query)
        || row
            .note
            .as_deref()
            .is_some_and(|note| matches_query(note, query))
        || row.fields.iter().any(|field| {
            matches_query(&field.name, query)
                || field
                    .a
                    .as_deref()
                    .is_some_and(|value| matches_query(value, query))
                || field
                    .b
                    .as_deref()
                    .is_some_and(|value| matches_query(value, query))
        })
}

pub fn plain_error_message(message: &str) -> String {
    if let Some((head, _)) =
        message.split_once("; a WinCC flexible .hmi project database is kept whole by")
    {
        format!(
            "{head}. Choose a WinCC flexible .psb/.fwx backup, a .hmi project database, or a panel kept in this project."
        )
    } else {
        message
            .replace("`hmi add`", "Guide step 2 (Evidence)")
            .replace("`hmi show`", "this window")
    }
}

fn slot_meta(
    source: &Option<PanelSource>,
    summary: &sclbench_cli::hmi::diff::FileSummary,
    tags: usize,
) -> String {
    let origin = match source {
        Some(PanelSource::Kept { .. }) => "kept in project",
        _ => "disk",
    };
    let mut parts = vec![origin.to_owned(), summary.format_text.clone()];
    if let Some(device) = &summary.device
        && !summary.format_text.contains(device)
    {
        parts.push(device.clone());
    }
    parts.push(format!(
        "{tags} {}",
        match tags {
            1 => "tag",
            _ => "tags",
        }
    ));
    parts.join(" · ")
}
