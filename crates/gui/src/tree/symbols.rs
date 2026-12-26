//! The symbol table of a program as a view, as the Symbol Editor shows it:
//! address, symbol, data type and comment, sorted by any column and
//! filtered by the tree's filter field.

use super::Query;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::project::view::ProjectView;
use std::cmp::Ordering;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolRow {
    /// As the table spells it: `M 10.3`, `FB 315`.
    pub address: String,
    pub symbol: String,
    pub ty: String,
    pub comment: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Address,
    Symbol,
    Type,
    Comment,
}

const COLUMNS: [(Column, &str, f32); 4] = [
    (Column::Address, "Address", 110.),
    (Column::Symbol, "Symbol", 240.),
    (Column::Type, "Data type", 120.),
    (Column::Comment, "Comment", 0.),
];

/// An address in the order of its area, then its numbers: `M 9.7` before
/// `M 10.0`, `FB 2` before `FB 10`.
fn address_order(address: &str) -> (String, Vec<u64>) {
    let digits = address
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(address.len());
    let (area, rest) = address.split_at(digits);
    let numbers = (rest.split(|c: char| !c.is_ascii_digit()))
        .filter_map(|n| n.parse().ok())
        .collect();
    (area.trim().to_ascii_uppercase(), numbers)
}

fn compare(a: &SymbolRow, b: &SymbolRow, column: Column) -> Ordering {
    let text = |x: &str, y: &str| x.to_lowercase().cmp(&y.to_lowercase());
    let by_address = || address_order(&a.address).cmp(&address_order(&b.address));
    match column {
        Column::Address => by_address(),
        Column::Symbol => text(&a.symbol, &b.symbol).then_with(by_address),
        Column::Type => text(&a.ty, &b.ty).then_with(by_address),
        Column::Comment => text(&a.comment, &b.comment).then_with(by_address),
    }
}

/// The indices of the rows `query` finds, in the order of `column`.
pub fn shown(rows: &[SymbolRow], query: &Query, column: Column, descending: bool) -> Vec<usize> {
    let mut shown: Vec<usize> = (0..rows.len())
        .filter(|&ix| {
            let row = &rows[ix];
            query.is_empty()
                || query.finds_compact(&row.address)
                || query.finds(&row.symbol)
                || query.finds(&row.ty)
                || query.finds(&row.comment)
        })
        .collect();
    shown.sort_by(|&a, &b| {
        let order = compare(&rows[a], &rows[b], column);
        if descending { order.reverse() } else { order }
    });
    shown
}

enum Table {
    Loading,
    Ready(Vec<SymbolRow>),
}

pub struct SymbolsPane {
    project: Arc<ProjectView>,
    program: Option<usize>,
    /// The program's name as the tree shows it (the view knows only its block folder).
    name: String,
    table: Table,
    shown: Vec<usize>,
    query: Query,
    column: Column,
    descending: bool,
    _load: Option<Task<()>>,
}

impl SymbolsPane {
    pub fn new(project: Arc<ProjectView>) -> Self {
        SymbolsPane {
            project,
            program: None,
            name: String::new(),
            table: Table::Loading,
            shown: Vec::new(),
            query: Query::default(),
            column: Column::Address,
            descending: false,
            _load: None,
        }
    }

    /// Shows the symbols of the project view's program `program`, read
    /// again from `project` (a change of names renames them).
    pub fn open(
        &mut self,
        project: Arc<ProjectView>,
        program: usize,
        name: String,
        cx: &mut Context<Self>,
    ) {
        self.project = project;
        self.program = Some(program);
        self.name = name;
        self.table = Table::Loading;
        self.shown.clear();
        let from = self.project.clone();
        // the users of each symbol are the decoding of every block: seconds
        self._load = Some(cx.spawn(async move |this, cx| {
            let rows = cx
                .background_executor()
                .spawn(async move { read_rows(&from, program) })
                .await;
            this.update(cx, |this, cx| {
                this.table = Table::Ready(rows);
                this.resort();
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The program whose table is shown, if one is.
    pub fn program(&self) -> Option<usize> {
        self.program
    }

    /// The table again under the project now open, when one is shown.
    pub fn reopen(&mut self, project: Arc<ProjectView>, cx: &mut Context<Self>) {
        match self.program {
            Some(program) => self.open(project, program, self.name.clone(), cx),
            None => self.project = project,
        }
    }

    pub fn set_query(&mut self, query: Query, cx: &mut Context<Self>) {
        self.query = query;
        self.resort();
        cx.notify();
    }

    fn sort_by(&mut self, column: Column, cx: &mut Context<Self>) {
        self.descending = self.column == column && !self.descending;
        self.column = column;
        self.resort();
        cx.notify();
    }

    fn resort(&mut self) {
        if let Table::Ready(rows) = &self.table {
            self.shown = shown(rows, &self.query, self.column, self.descending);
        }
    }
}

fn read_rows(project: &ProjectView, program: usize) -> Vec<SymbolRow> {
    let Some(program) = project.programs.get(program) else {
        return Vec::new();
    };
    (program.symbols().into_iter())
        .map(|s| SymbolRow {
            address: s.variable.var,
            symbol: s.variable.name,
            ty: s.variable.ty,
            comment: s.comment,
        })
        .collect()
}

fn cell(width: f32, text: impl Into<SharedString>) -> Div {
    let cell = div().truncate().pr_2().child(text.into());
    match width {
        0. => cell.flex_1().min_w_0(),
        width => cell.flex_none().w(px(width)),
    }
}

impl Render for SymbolsPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let title = match (&self.table, self.program) {
            (Table::Loading, _) => "Symbols: reading ...".to_owned(),
            (Table::Ready(rows), Some(_)) => format!(
                "Symbols of {}: {} of {}",
                self.name,
                self.shown.len(),
                rows.len()
            ),
            (Table::Ready(_), None) => "Symbols".to_owned(),
        };
        let header = h_flex()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .text_color(theme.muted_foreground)
            .children(COLUMNS.map(|(column, name, width)| {
                let arrow = match (self.column == column, self.descending) {
                    (false, _) => "",
                    (true, false) => " ▲",
                    (true, true) => " ▼",
                };
                cell(width, format!("{name}{arrow}"))
                    .id(name)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.sort_by(column, cx)))
            }));
        let list = uniform_list(
            "symbols",
            self.shown.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                let Table::Ready(rows) = &this.table else {
                    return Vec::new();
                };
                range
                    .map(|i| {
                        let row = &rows[this.shown[i]];
                        h_flex()
                            .px_3()
                            .h(px(22.))
                            .child(cell(COLUMNS[0].2, row.address.clone()))
                            .child(cell(COLUMNS[1].2, row.symbol.clone()))
                            .child(cell(COLUMNS[2].2, row.ty.clone()))
                            .child(cell(COLUMNS[3].2, row.comment.clone()))
                    })
                    .collect()
            }),
        )
        .flex_1();
        v_flex()
            .size_full()
            .text_sm()
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(title),
            )
            .child(header)
            .when(matches!(self.table, Table::Ready(_)), |col| col.child(list))
    }
}

#[cfg(test)]
mod tests {
    // not the glob: gpui's `test` attribute would take the place of the standard one
    use super::{Column, Query, SymbolRow, shown};

    fn row(address: &str, symbol: &str, ty: &str, comment: &str) -> SymbolRow {
        SymbolRow {
            address: address.into(),
            symbol: symbol.into(),
            ty: ty.into(),
            comment: comment.into(),
        }
    }

    fn table() -> Vec<SymbolRow> {
        vec![
            row("M 10.0", "Pump on", "BOOL", "started by the operator"),
            row("FB 10", "Valve", "FB 10", ""),
            row("M 9.7", "Alarm", "BOOL", ""),
            row("MW 2", "Speed", "INT", "rpm"),
            row("FB 2", "pump control", "FB 2", ""),
        ]
    }

    fn addresses(rows: &[SymbolRow], shown: &[usize]) -> Vec<String> {
        shown.iter().map(|&ix| rows[ix].address.clone()).collect()
    }

    #[test]
    fn addresses_sort_by_area_then_number() {
        let rows = table();
        let all = shown(&rows, &Query::default(), Column::Address, false);
        assert_eq!(
            addresses(&rows, &all),
            ["FB 2", "FB 10", "M 9.7", "M 10.0", "MW 2"]
        );
        let back = shown(&rows, &Query::default(), Column::Address, true);
        assert_eq!(
            addresses(&rows, &back),
            ["MW 2", "M 10.0", "M 9.7", "FB 10", "FB 2"]
        );
    }

    #[test]
    fn text_columns_sort_without_case() {
        let rows = table();
        let by_symbol = shown(&rows, &Query::default(), Column::Symbol, false);
        assert_eq!(
            addresses(&rows, &by_symbol),
            ["M 9.7", "FB 2", "M 10.0", "MW 2", "FB 10"]
        );
        // equal types keep the address order
        let by_type = shown(&rows, &Query::default(), Column::Type, false);
        assert_eq!(
            addresses(&rows, &by_type),
            ["M 9.7", "M 10.0", "FB 10", "FB 2", "MW 2"]
        );
    }

    #[test]
    fn the_filter_finds_any_column() {
        let rows = table();
        let found = |text: &str| {
            addresses(
                &rows,
                &shown(&rows, &Query::new(text), Column::Address, false),
            )
        };
        assert_eq!(found("pump"), ["FB 2", "M 10.0"]);
        assert_eq!(found("m10"), ["M 10.0"]);
        assert_eq!(found("RPM"), ["MW 2"]);
        assert_eq!(found("int"), ["MW 2"]);
    }
}
