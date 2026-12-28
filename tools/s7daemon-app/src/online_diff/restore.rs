//! The built-in confirmation, busy state, old-name list and status of taking a block from
//! the CPU or upload: pure state and warnings, with no window or drawing.

use s7daemon::desktop::online_diff::{
    Block, NameWriteOutcome, Origin, PositionalMark, RestoreOutcome, RestoreState, SourceState,
    State, Status, TakeList,
};
use std::collections::BTreeSet;

/// A STEP 7 code time (`YYYY-MM-DD HH:MM:SS`) as a comparable tuple; `None` for anything else.
fn parse_code_time(text: &str) -> Option<(u32, u32, u32, u32, u32, u32)> {
    let b = text.trim().as_bytes();
    if b.len() != 19
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b' '
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num = |a: usize, z: usize| -> Option<u32> {
        let part = text.trim().get(a..z)?;
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    Some((
        num(0, 4)?,
        num(5, 7)?,
        num(8, 10)?,
        num(11, 13)?,
        num(14, 16)?,
        num(17, 19)?,
    ))
}

/// The project's and the taken side's code times when the project's is later: both were
/// already read for the comparison, no extra read is made.
fn project_later_time(block: &Block) -> Option<(&str, &str)> {
    let project = block.offline.as_ref()?.modified.as_deref()?;
    let right = block.cpu.as_ref()?.modified.as_deref()?;
    (parse_code_time(project)? > parse_code_time(right)?).then_some((project, right))
}

/// The confirmation warning when the loaded project text has comments and the loaded taken
/// text has none: they are lost (the backup keeps them). Without the loaded project text (or
/// the taken text), say nothing rather than guess.
pub fn comment_loss_warning(
    origin: Origin,
    project_loaded: bool,
    project_has_comments: bool,
    taken_has_comments: bool,
) -> Option<String> {
    if !project_loaded || !project_has_comments || taken_has_comments {
        return None;
    }
    let source = origin.take_source();
    Some(format!(
        "the project's block has comments and the {source} block has none: they are lost (the project backup keeps them)"
    ))
}

/// The built-in confirmation and busy state of "Take from CPU" in the online-diff window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreUi {
    Idle,
    /// A DB of the project: the merge of its startup values is read before the confirmation,
    /// which then says how many members keep the project's and how many take the CPU's.
    Preparing {
        block: String,
    },
    /// The confirmation shown before the write: warnings, and the DB startup-values checkbox.
    Confirm {
        block: String,
        keep_startup: bool,
        can_keep_startup: bool,
        /// Refresh the block's source (checked when an AWL or SCL source exists and is not KHP).
        update_source: bool,
        can_update_source: bool,
        /// The source file's name (`batch001.awl`, `pump.scl`), shown in the checkbox's label.
        source_file: Option<String>,
        /// Why the source checkbox is disabled (`KNOW_HOW_PROTECT`, encrypted, ...).
        source_note: Option<String>,
        warnings: Vec<String>,
    },
    /// The reduced confirmation of "Update source" on a row equal to the CPU/upload whose
    /// source is stale: only the source is written, the block itself is not copied.
    ConfirmSource {
        block: String,
        source_file: Option<String>,
    },
    /// The background write going on, with its current phase.
    Busy {
        block: String,
        phase: String,
    },
}

impl RestoreUi {
    /// The confirmation for `block` against the CPU (the hints are the daemon's computed
    /// facts), with the warnings about a later project time and lost comments.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn confirm(block: &Block) -> RestoreUi {
        Self::confirm_for(block, Origin::Cpu, None)
    }

    /// The reduced source-only confirmation: no block copy, no startup-values or comment
    /// warnings, just the source file that will be updated.
    pub fn confirm_source(block: &Block) -> RestoreUi {
        RestoreUi::ConfirmSource {
            block: block.block.clone(),
            source_file: block.source.file.clone(),
        }
    }

    /// The confirmation with the origin's words (`CPU` / `upload`) and the comment-loss
    /// warning when both texts were already loaded in the window.
    pub fn confirm_for(block: &Block, origin: Origin, comment_warning: Option<&str>) -> RestoreUi {
        let h = &block.restore;
        let src = &block.source;
        let can_keep_startup = h.db && h.in_project;
        let blocked_source = h.source_note.clone().or_else(|| {
            let ob = block.block.to_ascii_uppercase().starts_with("OB");
            let scl = src.kind.as_deref() == Some("SCL")
                || h.source.as_deref().is_some_and(|s| s.starts_with("SCL "));
            (ob && scl)
                .then(|| s7daemon::ops::write_build::online_restore::hints::OB_SCL_NOTE.to_string())
        });
        let can_update_source = src.updatable(h.know_how_protect) && blocked_source.is_none();
        let source_file = src.file.clone();
        let source_note = if source_file.is_some() && !can_update_source {
            Some(if h.know_how_protect {
                "KNOW_HOW_PROTECT".to_string()
            } else if let Some(note) = blocked_source {
                note
            } else {
                "source cannot be updated".to_string()
            })
        } else {
            None
        };
        let mut warnings = h.warnings.clone();
        if let Some((project, right)) = project_later_time(block) {
            let source = origin.take_source();
            let line = format!(
                "the project's code time is later than the {source}'s: project {project}, {source} {right}"
            );
            if !warnings.contains(&line) {
                warnings.push(line);
            }
        }
        if let Some(line) = comment_warning
            && !warnings.contains(&line.to_string())
        {
            warnings.push(line.to_string());
        }
        let is_scl = src.kind.as_deref() == Some("SCL")
            || h.source.as_deref().is_some_and(|s| s.starts_with("SCL "));
        let code_language = block.cpu.as_ref().and_then(|c| c.language.as_deref());
        let m_offered = h.in_project
            && !is_scl
            && code_language.is_none_or(|l| l.eq_ignore_ascii_case("STL"))
            && !block.block.to_ascii_uppercase().starts_with("DB");
        if m_offered
            && warnings
                .iter()
                .all(|w| !w.contains("M can bring") && !w.contains("M brings"))
        {
            warnings.push(
                "M after the take can bring the block's names, comments and titles back from the project backup"
                    .into(),
            );
        }
        RestoreUi::Confirm {
            block: block.block.clone(),
            keep_startup: can_keep_startup,
            can_keep_startup,
            update_source: can_update_source,
            can_update_source,
            source_file,
            source_note,
            warnings,
        }
    }

    pub fn toggle(&mut self) {
        if let RestoreUi::Confirm {
            keep_startup,
            can_keep_startup: true,
            ..
        } = self
        {
            *keep_startup = !*keep_startup;
        }
    }

    /// Toggles the "Update source" checkbox when it is enabled.
    pub fn toggle_source(&mut self) {
        if let RestoreUi::Confirm {
            update_source,
            can_update_source: true,
            ..
        } = self
        {
            *update_source = !*update_source;
        }
    }

    /// Space: the DB startup checkbox when it is there, else the source checkbox.
    pub fn toggle_primary(&mut self) {
        let keep = matches!(
            self,
            RestoreUi::Confirm {
                can_keep_startup: true,
                ..
            }
        );
        if keep {
            self.toggle();
        } else {
            self.toggle_source();
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self, RestoreUi::Busy { .. })
    }

    /// The block whose confirmation is being prepared (nothing asked of the user yet).
    pub fn confirming_block(&self) -> Option<&str> {
        match self {
            RestoreUi::Confirm { block, .. }
            | RestoreUi::ConfirmSource { block, .. }
            | RestoreUi::Preparing { block } => Some(block),
            _ => None,
        }
    }

    /// Whether the open confirmation is the reduced source-only action.
    pub fn is_source_only(&self) -> bool {
        matches!(self, RestoreUi::ConfirmSource { .. })
    }

    /// Moves the confirmation to busy and returns `(block, keep_startup, update_source)` to
    /// run.
    pub fn start(&mut self) -> Option<(String, bool, bool)> {
        let out = match self {
            RestoreUi::Confirm {
                block,
                keep_startup,
                update_source,
                ..
            } => (block.clone(), *keep_startup, *update_source),
            RestoreUi::ConfirmSource { block, .. } => (block.clone(), false, true),
            _ => return None,
        };
        *self = RestoreUi::Busy {
            block: out.0.clone(),
            phase: "writing…".into(),
        };
        Some(out)
    }

    pub fn cancel(&mut self) -> bool {
        if matches!(
            self,
            RestoreUi::Confirm { .. }
                | RestoreUi::ConfirmSource { .. }
                | RestoreUi::Preparing { .. }
        ) {
            *self = RestoreUi::Idle;
            true
        } else {
            false
        }
    }

    /// A progress update from the tray (`true` when it was for the block running).
    pub fn progress(&mut self, block: &str, phase: &str) -> bool {
        if let RestoreUi::Busy { block: b, phase: p } = self
            && b.eq_ignore_ascii_case(block)
        {
            *p = phase.to_string();
            return true;
        }
        false
    }

    /// The run ended (success or failure): back to Idle; `true` when a run was going on.
    pub fn finish(&mut self) -> bool {
        if self.busy() {
            *self = RestoreUi::Idle;
            true
        } else {
            false
        }
    }
}

/// The old-name list shown in the window, before confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeNameUi {
    pub list: TakeList,
    /// Member paths ticked for the write (sure matches at first).
    pub chosen: BTreeSet<String>,
    /// The row Space toggles and Up/Down move.
    pub cursor: usize,
}

impl TakeNameUi {
    pub fn new(list: TakeList) -> Self {
        let chosen = list
            .members
            .iter()
            .filter(|m| m.sure)
            .map(|m| m.var.clone())
            .collect();
        Self {
            list,
            chosen,
            cursor: 0,
        }
    }

    /// The member paths ticked for the write, in list order.
    pub fn selected(&self) -> Vec<String> {
        self.list
            .members
            .iter()
            .filter(|m| self.chosen.contains(&m.var))
            .map(|m| m.var.clone())
            .collect()
    }

    pub fn toggle(&mut self) {
        let Some(m) = self.list.members.get(self.cursor) else {
            return;
        };
        if !self.chosen.remove(&m.var) {
            self.chosen.insert(m.var.clone());
        }
    }

    pub fn up(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
        }
    }

    pub fn down(&mut self) {
        if self.cursor + 1 < self.list.members.len() {
            self.cursor += 1;
        }
    }

    /// How many members stay positional if the ticked rows are written: the
    /// list's left count less the ticked offers that count as left.
    pub fn left_after(&self) -> usize {
        let ticked = (self.list.members.iter())
            .filter(|m| m.left && self.chosen.contains(&m.var))
            .count();
        self.list.left.saturating_sub(ticked)
    }

    /// The child index in the scrolling list body of the cursor row: the
    /// sure header, sure rows (or "none"), the unsure header, unsure rows
    /// (or "none"), then the callers.
    pub fn cursor_row(&self) -> usize {
        let list = &self.list;
        let mut at = 1; // "sure (N)"
        let any_sure = list.members.iter().any(|m| m.sure);
        for (i, m) in list.members.iter().enumerate() {
            if !m.sure {
                continue;
            }
            if i == self.cursor {
                return at;
            }
            at += 1;
        }
        if !any_sure {
            at += 1; // "none"
        }
        at += 1; // "unsure (N)"
        let any_unsure = list.members.iter().any(|m| !m.sure);
        for (i, m) in list.members.iter().enumerate() {
            if m.sure {
                continue;
            }
            if i == self.cursor {
                return at;
            }
            at += 1;
        }
        if !any_unsure {
            at += 1; // "none"
        }
        at
    }
}

/// The status line of an old-name list: the block's positional names now
/// (`list.left`), separate from the panel's forecast after the ticked rows.
pub fn take_list_summary(list: &TakeList) -> String {
    let mut summary = list.summary_line();
    if list.left > 0 && !list.sync_only {
        summary.push_str("; name the rest with `sclbench edit`");
    }
    summary
}

/// The names of the rows the take's single-block recheck replaced; empty when it did not run.
pub fn rechecked_names(outcome: &RestoreOutcome) -> Vec<String> {
    outcome
        .rechecked
        .as_ref()
        .map(|rows| rows.iter().map(|b| b.block.clone()).collect())
        .unwrap_or_default()
}

/// The status line after a "Take from CPU": the result and its warnings, red on error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreStatus {
    pub block: String,
    pub summary: String,
    pub warnings: Vec<String>,
    pub error: bool,
}

impl RestoreStatus {
    /// A result that is not a failure but has warnings (for example the block was written
    /// while the `.sclb` did not keep it): shown as a warning, never as an error.
    pub fn is_warning(&self) -> bool {
        !self.error && !self.warnings.is_empty()
    }
}

/// What the window does after an update from "Take from CPU": nothing, or reread the comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreEffect {
    None,
    Refresh,
}

/// Applies one restore update to the pure state of the window (confirmation/busy, status and the
/// comparison state). The view then clears its diff cache and asks for a refresh on
/// [`RestoreEffect::Refresh`].
pub fn apply_restore_update(
    restore: &mut RestoreUi,
    status: &mut Option<RestoreStatus>,
    state: &mut State,
    block: &str,
    update: RestoreState,
    origin: Origin,
) -> RestoreEffect {
    match update {
        RestoreState::Preview {
            kept,
            from_cpu,
            positional,
            copy,
            instance_fb,
        } => {
            let waiting = matches!(
                restore,
                RestoreUi::Preparing { block: b } if b.eq_ignore_ascii_case(block)
            );
            if !waiting {
                // cancelled while the merge was read: nothing to confirm
                return RestoreEffect::None;
            }
            let Some(found) = state.report().and_then(|r| {
                r.blocks
                    .iter()
                    .find(|b| b.block.eq_ignore_ascii_case(block))
            }) else {
                *restore = RestoreUi::Idle;
                return RestoreEffect::None;
            };
            let mut found = found.clone();
            found.restore.positional = positional;
            found.restore.code_positional = None;
            if found.restore.instance_fb.is_none()
                && let Some(fb) = &instance_fb
            {
                // the project's text named the FB by its symbol: the warnings are made again
                // with the number
                found.restore.fb_differs = state.report().is_none_or(|r| {
                    (r.blocks.iter())
                        .find(|b| b.block.eq_ignore_ascii_case(fb))
                        .is_none_or(|b| b.status() != Status::Equal)
                });
                found.restore.instance_fb = instance_fb;
                found.restore.warnings =
                    s7daemon::ops::write_build::online_restore::hints::warnings_for(
                        &found.restore,
                        origin,
                    );
            }
            let instance_fb = found.restore.instance_fb.clone();
            let mut ui = RestoreUi::confirm_for(&found, origin, None);
            if let RestoreUi::Confirm {
                keep_startup,
                can_keep_startup,
                warnings,
                ..
            } = &mut ui
            {
                if copy || kept == 0 {
                    *keep_startup = false;
                    *can_keep_startup = false;
                }
                if positional > 0 {
                    let line =
                        s7daemon::ops::write_build::online_restore::hints::positional_warning_for(
                            positional, origin,
                        );
                    if !warnings.contains(&line) {
                        warnings.push(line);
                    }
                }
                warnings.extend(RestoreState::startup_lines_for(
                    kept,
                    from_cpu,
                    instance_fb.as_deref(),
                    copy,
                    origin,
                ));
            }
            *restore = ui;
            RestoreEffect::None
        }
        RestoreState::Progress(phase) => {
            if restore.progress(block, &phase)
                && let Some(st) = status.as_mut()
            {
                st.summary = phase;
            }
            RestoreEffect::None
        }
        RestoreState::Done(outcome) => {
            restore.finish();
            let fallback = outcome.recheck_failure.is_some()
                || outcome.rechecked.is_none()
                || !matches!(state, State::Connected(_));
            if !fallback
                && let Some(rows) = &outcome.rechecked
                && let State::Connected(report) = state
            {
                apply_rechecked(report, rows);
                if let Some(b) = report
                    .blocks
                    .iter_mut()
                    .find(|b| b.block.eq_ignore_ascii_case(block))
                {
                    if let Some(su) = &outcome.source {
                        b.source.state = su.state;
                        b.source.detail = su.detail.clone();
                        if su.file.is_some() {
                            b.source.file = su.file.clone();
                        }
                    }
                    b.positional = outcome.positional.clone();
                    match &outcome.positional {
                        Some(mark) if mark.code => {
                            b.restore.positional = 0;
                            b.restore.code_positional =
                                Some((mark.members, mark.comments, mark.titles));
                            b.restore.warnings =
                                s7daemon::ops::write_build::online_restore::hints::warnings_for(
                                    &b.restore, origin,
                                );
                        }
                        Some(mark) => {
                            b.restore.positional = mark.members;
                            b.restore.code_positional = None;
                        }
                        None => {
                            b.restore.positional = 0;
                            b.restore.code_positional = None;
                        }
                    }
                }
                if let Some(su) = &outcome.source {
                    for other in &su.with {
                        if other.eq_ignore_ascii_case(block) {
                            continue;
                        }
                        if let Some(row) = report
                            .blocks
                            .iter_mut()
                            .find(|b| b.block.eq_ignore_ascii_case(other))
                        {
                            row.source.state = SourceState::Match;
                            row.source.detail = format!("text matches (updated with {block})");
                            if su.file.is_some() {
                                row.source.file = su.file.clone();
                            }
                        }
                    }
                }
            }
            let mut summary = outcome.summary.clone();
            if let Some(backup) = &outcome.backup {
                summary.push_str(&format!("; project backup: {backup}"));
            }
            *status = Some(RestoreStatus {
                block: block.to_string(),
                summary,
                warnings: outcome.warnings,
                error: false,
            });
            match fallback {
                true => RestoreEffect::Refresh,
                false => RestoreEffect::None,
            }
        }
        RestoreState::NameProgress(phase) => {
            match status
                .as_mut()
                .filter(|s| s.block.eq_ignore_ascii_case(block))
            {
                Some(st) => st.summary = phase,
                None => {
                    *status = Some(RestoreStatus {
                        block: block.to_string(),
                        summary: phase,
                        warnings: Vec::new(),
                        error: false,
                    });
                }
            }
            RestoreEffect::None
        }
        RestoreState::Named(outcome) => {
            restore.finish();
            *status = Some(RestoreStatus {
                block: outcome.block,
                summary: outcome.summary,
                warnings: outcome.warnings,
                error: outcome.error,
            });
            RestoreEffect::None
        }
        RestoreState::NameList { .. } => RestoreEffect::None,
        RestoreState::CodeList { .. } => RestoreEffect::None,
        RestoreState::NameWritten(outcome) => {
            restore.finish();
            apply_name_written(status, state, block, &outcome);
            RestoreEffect::None
        }
        RestoreState::Failed(why) => {
            // a failed startup-values read still asks: the hints alone, and why they are alone
            let waiting = matches!(
                restore,
                RestoreUi::Preparing { block: b } if b.eq_ignore_ascii_case(block)
            );
            if waiting {
                match state.report().and_then(|r| {
                    r.blocks
                        .iter()
                        .find(|b| b.block.eq_ignore_ascii_case(block))
                }) {
                    Some(found) => {
                        let mut ui = RestoreUi::confirm_for(found, origin, None);
                        if let RestoreUi::Confirm { warnings, .. } = &mut ui {
                            warnings.push(format!("startup values not read: {why}"));
                        }
                        *restore = ui;
                    }
                    None => *restore = RestoreUi::Idle,
                }
            } else {
                restore.finish();
            }
            *status = Some(RestoreStatus {
                block: block.to_string(),
                summary: format!("error: {why}"),
                warnings: Vec::new(),
                error: true,
            });
            RestoreEffect::None
        }
    }
}

/// Replaces the rows the single-block recheck read, keeping the old restore hints and
/// positional marks of rows the take did not touch.
fn apply_rechecked(report: &mut s7daemon::desktop::online_diff::Report, rows: &[Block]) {
    for row in rows {
        match report
            .blocks
            .iter_mut()
            .find(|b| b.block.eq_ignore_ascii_case(&row.block))
        {
            Some(old) => {
                let restore = old.restore.clone();
                let positional = old.positional.clone();
                *old = row.clone();
                old.restore = restore;
                old.positional = positional;
            }
            None => report.blocks.push(row.clone()),
        }
    }
}

fn apply_name_written(
    status: &mut Option<RestoreStatus>,
    state: &mut State,
    block: &str,
    outcome: &NameWriteOutcome,
) {
    if let State::Connected(report) = state
        && let Some(b) = report
            .blocks
            .iter_mut()
            .find(|b| b.block.eq_ignore_ascii_case(block))
        && let Some(left) = outcome.left
    {
        b.restore.positional = left;
        b.restore.code_positional = None;
        b.positional = if left == 0 {
            None
        } else {
            Some(PositionalMark {
                members: left,
                backup: outcome.backup.clone(),
                comments: 0,
                titles: 0,
                code: false,
            })
        };
    }
    *status = Some(RestoreStatus {
        block: block.to_string(),
        summary: outcome.summary.clone(),
        warnings: outcome.warnings.clone(),
        error: outcome.error,
    });
}
