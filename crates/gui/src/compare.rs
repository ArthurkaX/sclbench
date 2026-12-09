//! The Compare view: the same project named by several variants, one `.sclb`
//! each, side by side item by item, with the judges' verdicts when verdict
//! files are added. The open store is always the first variant; the others,
//! the one marked truth and the verdict files are remembered per open store.
//! The pairing and counting are `name_metric.py`'s
//! ([`sclbench_cli::naming::metric`]); this module only keeps the state and
//! draws it. It knows nothing of the workbench: the workbench tells it the
//! block selected.

use crate::settings::{remember, remembered};
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::naming::metric::{
    CompareRow, Outcome, RowFilter, Scope, StoreNames, Tally, Verdict, Verdicts, read_store, tally,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

/// The keys the view remembers per open store.
const STORES: &str = "compare-stores";
const TRUTH: &str = "compare-truth";
const VERDICT_FILES: &str = "compare-verdicts";

/// A variant's store as far as it is read.
enum Loaded {
    Reading,
    Ready(Arc<StoreNames>),
    Failed(String),
}

/// What the view shows of one block, or the symbols.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    Block,
    Symbols,
}

pub struct ComparePanel {
    /// The open store, the first variant.
    store: PathBuf,
    /// The other variants' stores, in the order added.
    others: Vec<PathBuf>,
    truth: Option<PathBuf>,
    verdict_files: Vec<PathBuf>,
    loaded: HashMap<PathBuf, Loaded>,
    /// The newest read started per store: an older one ending later is dropped.
    generation: HashMap<PathBuf, u64>,
    verdicts: Verdicts,
    /// The block the workbench has selected (`FB30`).
    block: Option<String>,
    shown: Shown,
    filter: RowFilter,
    rows: Vec<CompareRow>,
    tallies: Vec<Option<Tally>>,
    path: Entity<InputState>,
    message: Option<String>,
    _tasks: Vec<Task<()>>,
    _path: Subscription,
}

impl ComparePanel {
    pub fn new(store: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path = cx
            .new(|cx| InputState::new(window, cx).placeholder("path of a .sclb or a verdict .tsv"));
        let events = cx.subscribe_in(&path, window, |this: &mut Self, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.add_typed(window, cx);
            }
        });
        let list = |key| split_list(&remembered(&store, key).unwrap_or_default());
        let mut panel = ComparePanel {
            others: list(STORES),
            truth: remembered(&store, TRUTH)
                .filter(|t| !t.is_empty())
                .map(PathBuf::from),
            verdict_files: list(VERDICT_FILES),
            store,
            loaded: HashMap::new(),
            generation: HashMap::new(),
            verdicts: Verdicts::default(),
            block: None,
            shown: Shown::Block,
            filter: RowFilter::default(),
            rows: Vec::new(),
            tallies: Vec::new(),
            path,
            message: None,
            _tasks: Vec::new(),
            _path: events,
        };
        panel.read_verdicts();
        for p in panel.variants() {
            panel.load(p, cx);
        }
        panel
    }

    /// The variants' stores: the open one first.
    fn variants(&self) -> Vec<PathBuf> {
        std::iter::once(self.store.clone())
            .chain(self.others.iter().cloned())
            .collect()
    }

    /// Follows the block selected in the tree.
    pub fn set_block(&mut self, block: Option<String>, cx: &mut Context<Self>) {
        if self.block != block {
            self.block = block;
            self.recompute(cx);
        }
    }

    /// Reads the store at `path` on a background thread.
    fn load(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.loaded.contains_key(&path) {
            return;
        }
        self.loaded.insert(path.clone(), Loaded::Reading);
        self.read(path, cx);
    }

    /// The open store read again after its names changed (a decision, a
    /// naming run): its column keeps the old names until the new ones are
    /// read, so the rows do not blank out meanwhile.
    pub fn reload_store(&mut self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        match self.loaded.contains_key(&store) {
            true => self.read(store, cx),
            false => self.load(store, cx),
        }
    }

    fn read(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let generation = self.generation.entry(path.clone()).or_default();
        *generation += 1;
        let generation = *generation;
        let task = cx.spawn(async move |this, cx| {
            let from = path.clone();
            let read = cx
                .background_executor()
                .spawn(async move { read_store(&from) })
                .await;
            this.update(cx, |this, cx| {
                // a read started later owns the column; a removed variant is gone
                let latest = this.generation.get(&path) == Some(&generation);
                if !latest || !this.loaded.contains_key(&path) {
                    return;
                }
                let state = match read {
                    Ok(names) => Loaded::Ready(Arc::new(names)),
                    Err(error) => Loaded::Failed(error),
                };
                this.loaded.insert(path, state);
                this.recompute(cx);
            })
            .ok();
        });
        self._tasks.push(task);
    }

    fn read_verdicts(&mut self) {
        self.verdicts = Verdicts::default();
        let mut notes = Vec::new();
        for file in &self.verdict_files {
            match std::fs::read_to_string(file) {
                Ok(text) => {
                    let skipped = self.verdicts.add_tsv(&text);
                    if !skipped.is_empty() {
                        notes.push(format!("{}: {} lines skipped", label(file), skipped.len()));
                    }
                }
                Err(error) => notes.push(format!("{}: {error}", file.display())),
            }
        }
        self.message = (!notes.is_empty()).then(|| notes.join("; "));
    }

    /// Where the truth store is among the variants: its column is drawn
    /// whenever one is marked, whether or not its names are read yet.
    fn truth_ix(&self) -> Option<usize> {
        let paths = self.variants();
        self.truth
            .as_ref()
            .and_then(|t| paths.iter().position(|p| p == t))
    }

    /// Whether the truth store's names are read: until they are, a variant's
    /// counts are only against no truth at all.
    fn truth_loaded(&self) -> bool {
        self.truth
            .as_deref()
            .and_then(|t| self.names_of(t))
            .is_some()
    }

    fn names_of(&self, path: &Path) -> Option<&StoreNames> {
        match self.loaded.get(path)? {
            Loaded::Ready(names) => Some(names),
            _ => None,
        }
    }

    /// The rows and the counts again, from what is read so far.
    fn recompute(&mut self, cx: &mut Context<Self>) {
        static EMPTY: std::sync::LazyLock<StoreNames> = std::sync::LazyLock::new(Default::default);
        let paths = self.variants();
        let names: Vec<&StoreNames> = paths
            .iter()
            .map(|p| self.names_of(p).unwrap_or(&EMPTY))
            .collect();
        let truth = self
            .truth
            .as_ref()
            .and_then(|t| paths.iter().position(|p| p == t));
        let scope = match (self.shown, &self.block) {
            (Shown::Symbols, _) => Some(Scope::Symbols),
            (Shown::Block, Some(block)) => Some(Scope::Block(block)),
            (Shown::Block, None) => None,
        };
        let rows = scope.map_or_else(Vec::new, |scope| {
            let verdicts = &self.verdicts;
            sclbench_cli::naming::metric::compare_rows(&names, truth, verdicts, scope, self.filter)
        });
        let truth_names = truth.and_then(|t| self.names_of(&paths[t]));
        let tallies = paths
            .iter()
            .map(|p| {
                let own = self.names_of(p)?;
                Some(tally(own, truth_names, &self.verdicts))
            })
            .collect();
        (self.rows, self.tallies) = (rows, tallies);
        cx.notify();
    }

    /// Saves what the view holds for the open store.
    fn save(&mut self) {
        let truth = self
            .truth
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        let saved = remember(&self.store, STORES, &join_list(&self.others))
            .and_then(|_| remember(&self.store, TRUTH, truth.as_deref().unwrap_or("")))
            .and_then(|_| remember(&self.store, VERDICT_FILES, &join_list(&self.verdict_files)));
        if let Err(error) = saved {
            self.message = Some(format!("settings not saved: {error}"));
        }
    }

    /// Adds stores and verdict files, each by its extension.
    fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        for path in paths {
            let list = match is_store(&path) {
                true => &mut self.others,
                false => &mut self.verdict_files,
            };
            if path != self.store && !list.contains(&path) {
                list.push(path.clone());
                if is_store(&path) {
                    self.load(path, cx);
                }
            }
        }
        self.read_verdicts();
        self.save();
        self.recompute(cx);
    }

    /// Adds the path typed; the field is emptied for the next one.
    fn add_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.path.read(cx).value().trim().to_owned();
        if typed.is_empty() {
            return;
        }
        let path = PathBuf::from(typed);
        if !path.is_file() {
            self.message = Some(format!("{}: no such file", path.display()));
            cx.notify();
            return;
        }
        self.add_paths(vec![path], cx);
        self.path
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    fn browse(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add".into()),
        });
        let task = cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            this.update(cx, |this, cx| this.add_paths(paths, cx)).ok();
        });
        self._tasks.push(task);
    }

    fn remove(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.others.retain(|p| p != path);
        self.verdict_files.retain(|p| p != path);
        self.loaded.remove(path);
        if self.truth.as_deref() == Some(path) {
            self.truth = None;
        }
        self.read_verdicts();
        self.save();
        self.recompute(cx);
    }

    fn toggle_truth(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.truth = match self.truth.as_ref() == Some(&path) {
            true => None,
            false => Some(path),
        };
        self.save();
        self.recompute(cx);
    }
}

/// A list kept in one settings line, its paths apart by tabs.
fn split_list(text: &str) -> Vec<PathBuf> {
    text.split('\t')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn join_list(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\t")
}

fn is_store(path: &Path) -> bool {
    sclbench_cli::project::is_store(path)
}

/// A variant's name in the view: its file name without the extension.
fn label(path: &Path) -> String {
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// The labels of `paths`, a file name two share told apart by its folder.
fn labels(paths: &[PathBuf]) -> Vec<String> {
    let plain: Vec<String> = paths.iter().map(|p| label(p)).collect();
    paths
        .iter()
        .zip(&plain)
        .map(|(path, name)| {
            let twice = plain.iter().filter(|n| *n == name).count() > 1;
            let folder = path.parent().and_then(|d| d.file_name());
            match (twice, folder) {
                (true, Some(folder)) => format!("{name} ({})", folder.to_string_lossy()),
                _ => name.clone(),
            }
        })
        .collect()
}

/// A variant's counts in a line.
fn tally_line(t: &Tally, with_truth: bool) -> String {
    match with_truth {
        true => format!(
            "named {} of {} · same {} · close {} · wrong {} · unjudged {}",
            t.named, t.items, t.same, t.close, t.wrong, t.unjudged
        ),
        false => format!("named {} of {}", t.named, t.items),
    }
}

const ROW_HEIGHT: f32 = 24.;
/// The item column shares the width with the names up to this, and gives
/// way down to its minimum in a narrow window: no variant's column is cut off.
const VAR_WIDTH: f32 = 190.;
const VAR_MIN_WIDTH: f32 = 110.;
const TYPE_WIDTH: f32 = 72.;
/// A badge and a few letters of the name: four variants beside the tree
/// still fit a window 900 pixels wide.
const NAME_MIN_WIDTH: f32 = 72.;

impl Render for ComparePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        v_flex()
            .size_full()
            .text_sm()
            .child(self.render_variants(cx))
            .child(self.render_add(cx))
            .child(self.render_filters(cx))
            .child(self.render_header(cx))
            .child(self.render_rows(cx))
            .border_color(border)
    }
}

impl ComparePanel {
    /// What the line of variant `ix` says: its counts, or why it has none.
    fn variant_state(&self, ix: usize, path: &Path, with_truth: bool) -> String {
        match self.loaded.get(path) {
            Some(Loaded::Ready(_)) => match self.tallies.get(ix) {
                // the counts are against a truth only once its store is read
                Some(Some(_)) if with_truth && !self.truth_loaded() => {
                    "truth not loaded".to_owned()
                }
                Some(Some(t)) if self.truth.as_deref() == Some(path) => {
                    format!("{} items, the names compared with", t.items)
                }
                Some(Some(t)) => tally_line(t, with_truth),
                _ => String::new(),
            },
            Some(Loaded::Failed(error)) => error.clone(),
            Some(Loaded::Reading) | None => "reading ...".to_owned(),
        }
    }

    /// One variant: its label, the truth toggle, its counts, its path.
    fn render_variant(
        &self,
        ix: usize,
        path: &Path,
        name: String,
        with_truth: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let danger = cx.theme().danger;
        let failed = matches!(self.loaded.get(path), Some(Loaded::Failed(_)));
        let is_truth = self.truth.as_deref() == Some(path);
        let (for_truth, for_remove) = (path.to_owned(), path.to_owned());
        let shown_path = path.display().to_string();
        h_flex()
            .gap_2()
            .items_center()
            // the path in a tooltip: in a narrow window the counts matter more
            .child(
                div()
                    .id(("variant", ix))
                    .w(px(160.))
                    .flex_none()
                    .truncate()
                    .child(name)
                    .tooltip(move |window, cx| Tooltip::new(shown_path.clone()).build(window, cx)),
            )
            .child(
                Button::new(("truth", ix))
                    .label("truth")
                    .xsmall()
                    .ghost()
                    .selected(is_truth)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.toggle_truth(for_truth.clone(), cx)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(failed, |d| d.text_color(danger))
                    .child(self.variant_state(ix, path, with_truth)),
            )
            // the open store is always there
            .when(ix > 0, |line| {
                line.child(
                    Button::new(("remove-store", ix))
                        .label("remove")
                        .xsmall()
                        .ghost()
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.remove(&for_remove.clone(), cx)),
                        ),
                )
            })
    }

    /// One line per variant, then the verdict files.
    fn render_variants(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let paths = self.variants();
        let with_truth = self.truth.as_ref().is_some_and(|t| paths.contains(t));
        let lines: Vec<_> = paths
            .iter()
            .zip(labels(&paths))
            .enumerate()
            .map(|(ix, (path, name))| self.render_variant(ix, path, name, with_truth, cx))
            .collect();
        let files = self.verdict_files.iter().enumerate().map(|(ix, path)| {
            let for_remove = path.clone();
            h_flex().gap_1().items_center().child(label(path)).child(
                Button::new(("remove-verdicts", ix))
                    .label("×")
                    .xsmall()
                    .ghost()
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.remove(&for_remove.clone(), cx)),
                    ),
            )
        });
        v_flex()
            .gap_1()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(border)
            .children(lines)
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .text_color(muted)
                    .child(format!("verdicts: {} pairs", self.verdicts.len()))
                    .children(files),
            )
    }

    fn render_add(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .items_center()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .w(px(420.))
                    .child(Input::new(&self.path).small().cleanable(true)),
            )
            .child(
                Button::new("compare-add")
                    .label("Add")
                    .small()
                    .on_click(cx.listener(|this, _, window, cx| this.add_typed(window, cx))),
            )
            .child(
                Button::new("compare-browse")
                    .label("Browse ...")
                    .small()
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.browse(cx))),
            )
            .when_some(self.message.clone(), |bar, message| {
                bar.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(muted)
                        .child(message),
                )
            })
    }

    fn render_filters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let block = match &self.block {
            Some(block) => format!("Block {block}"),
            None => "Block (none selected)".to_owned(),
        };
        let shown = |id: &'static str, label: String, shown: Shown| {
            Button::new(id)
                .label(label)
                .small()
                .ghost()
                .selected(self.shown == shown)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.shown = shown;
                    this.recompute(cx);
                }))
        };
        let toggle = |id: &'static str, label: &'static str, on: bool, flip: fn(&mut RowFilter)| {
            Button::new(id)
                .label(label)
                .small()
                .ghost()
                .selected(on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    flip(&mut this.filter);
                    this.recompute(cx);
                }))
        };
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .items_center()
            .border_b_1()
            .border_color(border)
            .child(shown("compare-block", block, Shown::Block))
            .child(shown(
                "compare-symbols",
                "Symbols".to_owned(),
                Shown::Symbols,
            ))
            .child(toggle(
                "compare-differ",
                "Only differing",
                self.filter.differing,
                |f| f.differing = !f.differing,
            ))
            .child(toggle(
                "compare-wrong",
                "Only wrong",
                self.filter.wrong,
                |f| f.wrong = !f.wrong,
            ))
            .child(div().flex_1())
            .child(format!("{} rows", self.rows.len()))
    }

    /// The column names: the item, its type, the truth when one is marked,
    /// then the other variants.
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let paths = self.variants();
        let names = labels(&paths);
        let truth = self.truth_ix();
        let columns = names
            .into_iter()
            .enumerate()
            .filter(|(ix, _)| Some(*ix) != truth)
            .map(|(_, name)| name_cell(name));
        h_flex()
            .h(px(ROW_HEIGHT + 4.))
            .px_3()
            .border_b_1()
            .border_color(border)
            .text_color(muted)
            .child(item_cell("Variable"))
            .child(fixed(TYPE_WIDTH, "Type"))
            .when_some(truth, |row, ix| {
                row.child(name_cell(format!("{} (truth)", label(&paths[ix]))))
            })
            .children(columns)
    }

    fn render_rows(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.rows.is_empty() {
            let muted = cx.theme().muted_foreground;
            let why = match (self.shown, &self.block) {
                (Shown::Block, None) => "select a block in the tree",
                _ => "no rows: the block has no variables, or none passes the filters",
            };
            return div().p_4().text_color(muted).child(why).into_any_element();
        }
        uniform_list(
            "compare-rows",
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range.map(|i| this.render_row(i, cx)).collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .into_any_element()
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let row = &self.rows[ix];
        let muted = theme.muted_foreground;
        let cells = row.cells.iter().map(|c| {
            let badge = c.outcome.and_then(|o| badge(o, cx));
            h_flex()
                .flex_1()
                .min_w(px(NAME_MIN_WIDTH))
                .pr_2()
                .gap_1()
                .child(div().truncate().child(c.name.clone()))
                .children(badge)
        });
        h_flex()
            .id(("compare-row", ix))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px_3()
            .hover(|d| d.bg(theme.accent))
            .child(item_cell(row.key.item.clone()))
            .child(fixed(TYPE_WIDTH, row.ty.clone()).text_color(muted))
            // drawn even for a row the truth lacks, that the variants keep
            // their columns under their headings
            .when_some(self.truth_ix(), |line, _| {
                line.child(match row.truth.clone() {
                    Some((name, counts)) => name_cell(name)
                        .when(!counts, |d| d.text_color(muted))
                        .into_any_element(),
                    None => name_cell(String::new()).into_any_element(),
                })
            })
            .children(cells)
            .into_any_element()
    }
}

fn fixed(width: f32, text: impl Into<SharedString>) -> Div {
    div()
        .w(px(width))
        .flex_none()
        .pr_2()
        .truncate()
        .child(text.into())
}

fn item_cell(text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w(px(VAR_MIN_WIDTH))
        .max_w(px(VAR_WIDTH))
        .pr_2()
        .truncate()
        .child(text.into())
}

fn name_cell(text: String) -> Div {
    div()
        .flex_1()
        .min_w(px(NAME_MIN_WIDTH))
        .pr_2()
        .truncate()
        .child(text)
}

/// The verdict as a small colored word; none for a name not counted.
fn badge(outcome: Outcome, cx: &App) -> Option<Div> {
    let theme = cx.theme();
    let color = match outcome {
        Outcome::NoTruth | Outcome::Unnamed => return None,
        Outcome::Judged(Verdict::Same) => theme.success,
        Outcome::Judged(Verdict::Close) => theme.warning,
        Outcome::Judged(Verdict::Wrong) => theme.danger,
        Outcome::Unjudged => theme.muted_foreground,
    };
    Some(
        div()
            .flex_none()
            .px_1()
            .rounded_sm()
            .border_1()
            .border_color(color)
            .text_color(color)
            .text_xs()
            .child(outcome.code()),
    )
}

#[cfg(test)]
mod tests {
    // not `super::*`: gpui's `test` attribute would shadow the standard one
    use super::{PathBuf, Tally, join_list, labels, split_list, tally_line};

    #[test]
    fn a_list_round_trips_through_its_settings_line() {
        let paths = vec![PathBuf::from("/a/x.sclb"), PathBuf::from("/b/y z.sclb")];
        assert_eq!(split_list(&join_list(&paths)), paths);
        assert!(split_list("").is_empty());
        assert_eq!(split_list("\t/a.sclb\t"), [PathBuf::from("/a.sclb")]);
    }

    #[test]
    fn labels_tell_apart_stores_of_one_name() {
        let paths = [
            "/s/truth.sclb",
            "/v1/agent.sclb",
            "/v2/agent.sclb",
            "/s/pi.sclb",
        ]
        .map(PathBuf::from);
        assert_eq!(labels(&paths), ["truth", "agent (v1)", "agent (v2)", "pi"]);
    }

    #[test]
    fn the_counts_say_only_what_is_known() {
        let t = Tally {
            items: 10,
            named: 8,
            same: 3,
            close: 2,
            wrong: 1,
            unjudged: 2,
        };
        assert_eq!(tally_line(&t, false), "named 8 of 10");
        assert_eq!(
            tally_line(&t, true),
            "named 8 of 10 · same 3 · close 2 · wrong 1 · unjudged 2"
        );
    }
}
