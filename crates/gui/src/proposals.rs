//! The agents' proposals as a panel of their own: thousands of rows are
//! virtualized, narrowed by block, source and text, and the rows shown, or
//! all of one block's, are accepted or rejected together in one store
//! transaction. Only the blocks whose names changed are lifted again
//! afterwards. A click on a row opens its block under the list, the
//! variable's declaration row selected, beside the model's comment and the
//! evidence it cited; the naming run sits above ([`crate::naming_run`]).

use crate::tree::BlockKey;
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use sclbench_cli::project::view::{Decided, NameRow, NameSource};

/// Which source of proposals the panel shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceFilter {
    All,
    Agent,
    IoTruth,
}

impl SourceFilter {
    fn allows(self, source: NameSource) -> bool {
        match self {
            SourceFilter::All => true,
            SourceFilter::Agent => matches!(source, NameSource::Agent | NameSource::Llm),
            SourceFilter::IoTruth => source == NameSource::IoTruth,
        }
    }
}

/// Whether `row` passes the filters: the block (program id and name) when
/// one is asked for, the source, and `query` (lower case) anywhere in the
/// block, variable, name, comment, type or reason.
pub fn matches(
    row: &NameRow,
    query: &str,
    source: SourceFilter,
    block: Option<(&str, &str)>,
) -> bool {
    if !source.allows(row.source) {
        return false;
    }
    if let Some((program, name)) = block
        && (row.var.program != program || row.var.block != name)
    {
        return false;
    }
    query.is_empty()
        || [
            &row.var.block,
            &row.var.var,
            &row.name,
            &row.comment,
            &row.data_type,
            &row.why,
        ]
        .iter()
        .any(|field| field.to_lowercase().contains(query))
}

/// What the proposal picked is drawn with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickedView {
    /// Its block is the one open: declarations and code below.
    Block(BlockKey),
    /// It names no block of the tree (a symbol): its texts alone.
    Alone,
    /// Another block, or none, is open since: the pick is dropped.
    Gone,
}

/// `own`: the picked proposal's block, if it is one of the tree; `open`: the
/// block selected, which `pick` sets at once: any other selection since
/// drops the pick.
pub fn picked_view(own: Option<BlockKey>, open: Option<BlockKey>) -> PickedView {
    match own {
        None => PickedView::Alone,
        Some(key) if open == Some(key) => PickedView::Block(key),
        Some(_) => PickedView::Gone,
    }
}

/// The ids of the proposals of block `block` of program `program`.
pub fn of_block(rows: &[NameRow], program: &str, block: &str) -> Vec<i64> {
    rows.iter()
        .filter(|r| r.var.program == program && r.var.block == block)
        .map(|r| r.id)
        .collect()
}

pub struct ProposalPanel {
    pub source: SourceFilter,
    pub this_block: bool,
    pub text: Entity<InputState>,
    /// The indices into the proposals that pass the filters.
    pub rows: Vec<usize>,
    /// What the last decision did, or why it failed.
    pub message: Option<String>,
    /// The proposal clicked: its block is shown under the list.
    pub picked: Option<i64>,
    /// The variable whose declaration row is to be selected once its
    /// block's declarations are there (the lifter may still be at it).
    pub(crate) focus: Option<(BlockKey, String)>,
    pub(crate) busy: bool,
    pub(crate) _text: Subscription,
}

pub(crate) const ROW_HEIGHT: f32 = 24.;
pub(crate) const BLOCK_WIDTH: f32 = 90.;
pub(crate) const VAR_WIDTH: f32 = 110.;
pub(crate) const NAME_WIDTH: f32 = 180.;
pub(crate) const TYPE_WIDTH: f32 = 70.;
pub(crate) const SOURCE_WIDTH: f32 = 60.;
pub(crate) const BUTTONS_WIDTH: f32 = 110.;

/// The block of a proposal as the tree names it: the layer's `SYMBOLS` is
/// the tree's Symbols node.
pub(crate) fn shown_block(block: &str) -> &str {
    match block {
        "SYMBOLS" => "Symbols",
        _ => block,
    }
}

/// What a batch did, in a line: how many taken and turned down, and why the
/// first acceptance left waiting was.
pub(crate) fn decision_message(done: &Decided) -> String {
    let accepted = done
        .rows
        .iter()
        .filter(|r| r.status == sclbench_cli::project::view::NameStatus::Accepted)
        .count();
    let rejected = done.rows.len() - accepted;
    let mut message = format!("accepted {accepted}, rejected {rejected}");
    if let Some((_, why)) = done.skipped.first() {
        message.push_str(&format!(
            "; {} left waiting (stale), first: {why}",
            done.skipped.len()
        ));
    }
    message
}

#[cfg(test)]
mod tests {
    use super::{PickedView, SourceFilter, matches, of_block, picked_view, shown_block};
    use crate::tree::BlockKey;
    use sclbench_cli::project::view::{NameRow, NameSource, NameStatus};
    use sclbench_db::VarRef;

    fn row(program: &str, block: &str, source: NameSource, name: &str, why: &str) -> NameRow {
        NameRow {
            id: 1,
            var: VarRef {
                program: program.into(),
                block: block.into(),
                var: "STAT0".into(),
            },
            name: name.into(),
            comment: String::new(),
            why: why.into(),
            source,
            status: NameStatus::Proposed,
            data_type: String::new(),
            at: String::new(),
            superseded_by: None,
        }
    }

    /// Block, source and text narrow the rows together; the text looks in
    /// every column, in any case.
    #[test]
    fn filters_narrow_together() {
        let agent = row("p1", "FB20", NameSource::Agent, "Motor_Run", "drives Q4.0");
        let io = row("p1", "FB21", NameSource::IoTruth, "Pump", "from the list");
        let cases = [
            (&agent, "", SourceFilter::All, None, true),
            (&agent, "", SourceFilter::IoTruth, None, false),
            (&io, "", SourceFilter::IoTruth, None, true),
            (&agent, "", SourceFilter::All, Some(("p1", "FB20")), true),
            (&agent, "", SourceFilter::All, Some(("p1", "FB21")), false),
            (&agent, "", SourceFilter::All, Some(("p2", "FB20")), false),
            (&agent, "motor", SourceFilter::Agent, None, true),
            (&agent, "q4.0", SourceFilter::All, None, true),
            (&agent, "pump", SourceFilter::All, None, false),
        ];
        for (row, query, source, block, want) in cases {
            assert_eq!(
                matches(row, query, source, block),
                want,
                "{query} {source:?}"
            );
        }
    }

    #[test]
    fn a_block_s_proposals_are_its_own_in_its_program() {
        let mut rows = vec![
            row("p1", "FB20", NameSource::Llm, "A", ""),
            row("p1", "FB21", NameSource::Llm, "B", ""),
            row("p2", "FB20", NameSource::Llm, "C", ""),
            row("p1", "FB20", NameSource::IoTruth, "D", ""),
        ];
        for (n, r) in rows.iter_mut().enumerate() {
            r.id = n as i64 + 1;
        }
        assert_eq!(of_block(&rows, "p1", "FB20"), [1, 4]);
        assert_eq!(of_block(&rows, "p2", "FB20"), [3]);
        assert!(of_block(&rows, "p1", "FB2").is_empty());
    }

    #[test]
    fn a_pick_shows_its_own_block_and_is_dropped_when_another_opens() {
        let fb = BlockKey {
            program: 0,
            entry: 3,
        };
        let fc = BlockKey {
            program: 0,
            entry: 7,
        };
        let cases = [
            (Some(fb), Some(fb), PickedView::Block(fb)),
            (Some(fb), Some(fc), PickedView::Gone),
            (Some(fb), None, PickedView::Gone),
            (None, Some(fc), PickedView::Alone),
            (None, None, PickedView::Alone),
        ];
        for (own, open, view) in cases {
            assert_eq!(picked_view(own, open), view, "{own:?} {open:?}");
        }
    }

    #[test]
    fn the_symbols_block_is_named_as_in_the_tree() {
        assert_eq!(shown_block("SYMBOLS"), "Symbols");
        assert_eq!(shown_block("FB10"), "FB10");
    }
}
