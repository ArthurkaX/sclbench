//! Blind A/B voting on the sheet `name_metric.py ab` writes (`ab-key.tsv`
//! and `ab.md` beside it), in place of its HTML page. Each item shows the
//! variable, its type, the line of code that uses it and the options in the
//! sheet's own shuffled order, by letter only. A vote is saved at once to
//! the votes file `name_metric.py ab-tally KEY VOTES` reads, so voting goes
//! on where it stopped; which variant proposed which option shows only when
//! every item has a vote. The sheet and the tally are
//! [`sclbench_cli::naming::metric::ab`]'s; this module keeps the place and
//! draws it.

use crate::settings::{remember, remembered};
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use sclbench_cli::naming::metric::ab::{AbOption, AbSheet, AbTally, Choice, Votes, tally};
use std::path::{Path, PathBuf};

/// The keys the view remembers per open store.
const KEY_FILE: &str = "ab-key";
const VOTES_FILE: &str = "ab-votes";

/// The votes file when none is given: beside the key.
const VOTES_DEFAULT: &str = "ab-votes.tsv";

/// What a key pressed on the item card does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyAction {
    Vote(Choice),
    Next,
    Previous,
    /// The next item without a vote.
    NextOpen,
}

/// A letter or its number (`b` or `2`) picks that option of the item's
/// `options`; `0` all bad, `?` unclear; the arrows move.
fn key_action(key: &str, typed: Option<&str>, options: usize) -> Option<KeyAction> {
    let letter = |ix: usize| (ix < options).then(|| ((b'A' + ix as u8) as char).to_string());
    match (key, typed) {
        ("right" | "pagedown", _) => Some(KeyAction::Next),
        ("left" | "pageup", _) => Some(KeyAction::Previous),
        ("enter" | "tab", _) => Some(KeyAction::NextOpen),
        (_, Some("?")) => Some(KeyAction::Vote(Choice::Unclear)),
        ("0", _) => Some(KeyAction::Vote(Choice::Bad)),
        (k, _) if k.len() == 1 => {
            let c = k.chars().next()?;
            let ix = match c {
                '1'..='9' => c as usize - '1' as usize,
                'a'..='z' => c as usize - 'a' as usize,
                _ => return None,
            };
            letter(ix).map(|l| KeyAction::Vote(Choice::Letter(l)))
        }
        _ => None,
    }
}

/// The votes file of `key`: the one given, else beside the key.
fn votes_path(key: &Path, given: &str) -> PathBuf {
    match given.trim() {
        "" => key.with_file_name(VOTES_DEFAULT),
        given => PathBuf::from(given),
    }
}

pub struct AbPanel {
    /// The open store, under which the files are remembered.
    store: PathBuf,
    key_input: Entity<InputState>,
    votes_input: Entity<InputState>,
    note: Entity<InputState>,
    sheet: Option<AbSheet>,
    votes: Votes,
    /// The votes a failed write left only in memory, to be written again.
    unsaved: Votes,
    votes_path: Option<PathBuf>,
    /// The item shown.
    at: usize,
    message: Option<String>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _tasks: Vec<Task<()>>,
}

impl AbPanel {
    pub fn new(store: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let key_input = input("key file (ab-key.tsv)", window, cx);
        let votes_input = input("votes (default: beside key)", window, cx);
        let note = input("note on this item (optional)", window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&key_input, window, open_on_enter),
            cx.subscribe_in(&votes_input, window, open_on_enter),
            cx.subscribe(&note, |this, input, event, cx| {
                if let InputEvent::Change = event {
                    let text = input.read(cx).value().to_string();
                    this.set_note(&text, cx);
                }
            }),
        ];
        let key = remembered(&store, KEY_FILE).filter(|k| !k.is_empty());
        let votes = remembered(&store, VOTES_FILE).unwrap_or_default();
        if let Some(key) = &key {
            set(&key_input, key, window, cx);
            set(&votes_input, &votes, window, cx);
        }
        let mut panel = AbPanel {
            store,
            key_input,
            votes_input,
            note,
            sheet: None,
            votes: Votes::default(),
            unsaved: Votes::default(),
            votes_path: None,
            at: 0,
            message: None,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
            _tasks: Vec::new(),
        };
        if key.is_some() {
            panel.open(window, cx);
        }
        panel
    }

    /// Reads the sheet and the votes so far; the first item without a vote
    /// is shown, its note in the note field.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key_text = self.key_input.read(cx).value().trim().to_owned();
        let votes_text = self.votes_input.read(cx).value().to_string();
        if key_text.is_empty() {
            return;
        }
        let key = PathBuf::from(&key_text);
        let path = votes_path(&key, &votes_text);
        let read = AbSheet::read(&key).and_then(|sheet| Ok((sheet, Votes::read(&path)?)));
        match read {
            Ok((sheet, votes)) => {
                self.at = sheet.first_open(&votes).unwrap_or(0);
                self.message = Some(format!("votes go to {}", path.display()));
                self.sheet = Some(sheet);
                self.votes = votes;
                self.unsaved = Votes::default();
                self.votes_path = Some(path);
                let saved = remember(&self.store, KEY_FILE, &key_text)
                    .and_then(|_| remember(&self.store, VOTES_FILE, votes_text.trim()));
                if let Err(error) = saved {
                    self.message = Some(format!("settings not saved: {error}"));
                }
            }
            Err(error) => {
                self.sheet = None;
                self.message = Some(error);
            }
        }
        // the item shown is the first open, or where the sheet was left
        if self.sheet.is_some() {
            self.show(window, cx);
        }
        cx.notify();
    }

    /// Takes the keys: the letters vote at once, without a click first.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    fn save(&mut self) {
        let (Some(sheet), Some(path)) = (&self.sheet, &self.votes_path) else {
            return;
        };
        match self.votes.write(path, sheet) {
            Ok(()) => self.unsaved = Votes::default(),
            // kept in memory and written with the next vote, not dropped
            Err(error) => self.message = Some(format!("{error} (the votes not written are kept)")),
        }
    }

    /// The votes as the file holds them now: one edited by hand while the
    /// window is open keeps its changes when the next vote is written, and a
    /// vote whose write failed stays over them.
    fn reread(&mut self) {
        if let Some(Ok(votes)) = self.votes_path.as_deref().map(Votes::read) {
            self.votes = votes.with_held(&self.unsaved);
        }
    }

    fn current_id(&self) -> Option<String> {
        Some(self.sheet.as_ref()?.items.get(self.at)?.id.clone())
    }

    fn vote(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.current_id() else {
            return;
        };
        self.reread();
        self.votes.set_choice(&id, choice.clone());
        self.unsaved.set_choice(&id, choice);
        self.save();
        self.go_open(window, cx);
    }

    fn set_note(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(id) = self.current_id() else {
            return;
        };
        // a note put back when another item is shown is no change
        if self.votes.note(&id) != text {
            self.reread();
            self.votes.set_note(&id, text);
            self.unsaved.set_note(&id, text);
            self.save();
            cx.notify();
        }
    }

    /// The item shown set up again: its note in the note field.
    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.current_id().map(|id| self.votes.note(&id).to_owned());
        set(&self.note, &note.unwrap_or_default(), window, cx);
    }

    fn go(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = &self.sheet else {
            return;
        };
        self.at = at.min(sheet.items.len().saturating_sub(1));
        self.show(window, cx);
        cx.notify();
    }

    /// The next item without a vote after the one shown, from the start
    /// again; the one shown when all have votes.
    fn go_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = &self.sheet else {
            return;
        };
        let n = sheet.items.len();
        let next = (1..=n)
            .map(|step| (self.at + step) % n)
            .find(|&ix| sheet.items[ix].choice(&self.votes).is_none());
        self.go(next.unwrap_or(self.at), window, cx);
    }

    /// Keys type in a text field, and in any input of the view, not here.
    fn typing(&self, window: &Window, cx: &Context<Self>) -> bool {
        [&self.key_input, &self.votes_input, &self.note]
            .iter()
            .any(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let typing = self.typing(window, cx);
        let options = self
            .sheet
            .as_ref()
            .and_then(|s| s.items.get(self.at))
            .map_or(0, |i| i.options.len());
        let stroke = &event.keystroke;
        if typing || stroke.modifiers.control || stroke.modifiers.alt {
            return;
        }
        match key_action(&stroke.key, stroke.key_char.as_deref(), options) {
            Some(KeyAction::Vote(choice)) => self.vote(choice, window, cx),
            Some(KeyAction::Next) => self.go(self.at + 1, window, cx),
            Some(KeyAction::Previous) => self.go(self.at.saturating_sub(1), window, cx),
            Some(KeyAction::NextOpen) => self.go_open(window, cx),
            None => return,
        }
        cx.stop_propagation();
    }
}

fn open_on_enter(
    this: &mut AbPanel,
    _: &Entity<InputState>,
    event: &InputEvent,
    window: &mut Window,
    cx: &mut Context<AbPanel>,
) {
    if let InputEvent::PressEnter { .. } = event {
        this.open(window, cx);
    }
}

fn set(entity: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App) {
    entity.update(cx, |input, cx| {
        input.set_value(value.to_owned(), window, cx)
    });
}

impl AbPanel {
    /// `Browse...` on the key or votes field: one file, its path put in the field.
    fn browse(&mut self, key: bool, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let text = path.display().to_string();
            this.update_in(cx, |this, window, cx| {
                let input = if key {
                    this.key_input.clone()
                } else {
                    this.votes_input.clone()
                };
                set(&input, &text, window, cx);
                cx.notify();
            })
            .ok();
        });
        self._tasks.push(task);
    }
}

impl Render for AbPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let done = self
            .sheet
            .as_ref()
            .map(|s| (s.voted(&self.votes), s.items.len()));
        v_flex()
            .id("ab-panel")
            .size_full()
            .text_sm()
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.on_key(event, window, cx)
                }),
            )
            // before the children: a click on a field then focuses the field
            // (it lost the focus to the panel when this ran after them)
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| this.focus.focus(window, cx)))
            .child(self.render_files(cx))
            .when_some(done, |panel, (voted, total)| {
                let revealed = voted == total;
                panel
                    .child(self.render_card(revealed, cx))
                    .when(revealed, |panel| panel.child(self.render_tally(cx)))
            })
            .overflow_y_scroll()
    }
}

impl AbPanel {
    fn render_files(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .items_center()
            .flex_wrap()
            .border_b_1()
            .border_color(border)
            .child(
                h_flex()
                    .gap_1()
                    .flex_1()
                    .min_w(px(220.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.key_input).small()),
                    )
                    .child(
                        Button::new("ab-browse-key")
                            .label("Browse...")
                            .small()
                            .ghost()
                            .on_click(
                                cx.listener(|this, _, window, cx| this.browse(true, window, cx)),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_1()
                    .min_w(px(220.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.votes_input).small()),
                    )
                    .child(
                        Button::new("ab-browse-votes")
                            .label("Browse...")
                            .small()
                            .ghost()
                            .on_click(
                                cx.listener(|this, _, window, cx| this.browse(false, window, cx)),
                            ),
                    ),
            )
            .child(
                Button::new("ab-open")
                    .label("Open")
                    .small()
                    .on_click(cx.listener(|this, _, window, cx| this.open(window, cx))),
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

    /// The item shown: where it is, how it is used, its options by letter;
    /// once every item has a vote, the variants of each option too.
    fn render_card(&self, revealed: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(item) = self.sheet.as_ref().and_then(|s| s.items.get(self.at)) else {
            return div().into_any_element();
        };
        let (muted, secondary) = (cx.theme().muted_foreground, cx.theme().secondary);
        let chosen = self.votes.choice(&item.id).cloned();
        let options: Vec<_> = item
            .options
            .iter()
            .enumerate()
            .map(|(ix, option)| {
                let picked = chosen == Some(Choice::Letter(option.letter.clone()));
                render_option(ix, option, picked, revealed, cx)
            })
            .collect();
        let steps = self.render_steps(item.block(), cx);
        let choice_button = |id: &'static str, label: &'static str, choice: Choice| {
            let selected = chosen.as_ref() == Some(&choice);
            Button::new(id)
                .label(label)
                .small()
                .ghost()
                .selected(selected)
                .on_click(
                    cx.listener(move |this, _, window, cx| this.vote(choice.clone(), window, cx)),
                )
        };
        v_flex()
            .gap_3()
            .p_4()
            .max_w(px(900.))
            .child(steps)
            .child(
                h_flex()
                    .gap_2()
                    .child(div().font_family("monospace").child(item.item.clone()))
                    .child(div().text_color(muted).child(format!("({})", item.ty))),
            )
            .when(!item.use_line.is_empty(), |card| {
                card.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(secondary)
                        .font_family("monospace")
                        .child(item.use_line.clone()),
                )
            })
            .children(options)
            .child(
                h_flex()
                    .gap_2()
                    .child(choice_button("ab-bad", "All bad (0)", Choice::Bad))
                    .child(choice_button("ab-unclear", "Unclear (?)", Choice::Unclear))
                    .child(div().flex_1().child(Input::new(&self.note).small())),
            )
            .child(div().text_color(muted).child(
                "keys: a-z or 1-9 pick an option, 0 all bad, ? unclear, \
                 ←/→ move, Enter the next without a vote",
            ))
            .into_any_element()
    }

    /// Where the item shown is among them, and the buttons to move.
    fn render_steps(&self, block: String, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let total = self.sheet.as_ref().map_or(0, |s| s.items.len());
        let voted = self.sheet.as_ref().map_or(0, |s| s.voted(&self.votes));
        let step = |id: &'static str, label: &'static str, forward: bool| {
            Button::new(id)
                .label(label)
                .small()
                .ghost()
                .on_click(cx.listener(move |this, _, window, cx| {
                    let at = match forward {
                        true => this.at + 1,
                        false => this.at.saturating_sub(1),
                    };
                    this.go(at, window, cx)
                }))
        };
        h_flex()
            .gap_3()
            .items_center()
            .child(step("ab-previous", "←", false))
            .child(format!("{} of {total}", self.at + 1))
            .child(step("ab-next", "→", true))
            .child(div().text_color(muted).child(format!("{voted} voted")))
            .child(div().text_color(muted).child(block))
    }

    fn render_tally(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let Some(sheet) = &self.sheet else {
            return v_flex();
        };
        let t = tally(sheet, &self.votes);
        v_flex()
            .gap_1()
            .p_4()
            .child(div().font_weight(FontWeight::BOLD).child("Tally"))
            .children(tally_lines(&t).into_iter().map(|line| div().child(line)))
            .child(
                div()
                    .text_color(muted)
                    .child("a variant credited with a shared option wins with the others"),
            )
    }
}

/// One option of the item shown: its letter and name, and once every item
/// has a vote the variants that proposed it.
fn render_option(
    ix: usize,
    option: &AbOption,
    picked: bool,
    revealed: bool,
    cx: &mut Context<AbPanel>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (muted, accent) = (theme.muted_foreground, theme.accent);
    let border = if picked { theme.primary } else { theme.border };
    let choice = Choice::Letter(option.letter.clone());
    h_flex()
        .id(("ab-option", ix))
        .gap_3()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(border)
        .when(picked, |d| d.bg(accent))
        .hover(|d| d.bg(accent))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, window, cx| this.vote(choice.clone(), window, cx)))
        .child(div().w(px(24.)).flex_none().child(option.letter.clone()))
        .child(div().font_family("monospace").child(option.name.clone()))
        .when(!option.comment.is_empty(), |d| {
            d.child(
                div()
                    .text_color(muted)
                    .child(format!("// {}", option.comment)),
            )
        })
        .when(revealed, |d| {
            d.child(div().flex_1())
                .child(div().text_color(muted).child(option.labels.join(", ")))
        })
}

/// The tally as `ab-tally` prints it, in lines.
fn tally_lines(t: &AbTally) -> Vec<String> {
    let pct = |n: usize, of: usize| match of {
        0 => "-".to_owned(),
        // rounded as the script's `%.0f` rounds
        _ => format!("{} %", (n * 200 + of) / (2 * of)),
    };
    let mut lines = vec![
        format!("Voted {} of {}", t.voted, t.total),
        format!(
            "Picked a name: {} ({}); shared option picks: {}",
            t.picked,
            pct(t.picked, t.voted),
            t.shared_votes
        ),
        format!("All bad: {} · unclear: {}", t.bad, t.unclear),
    ];
    for l in &t.labels {
        lines.push(format!(
            "{}: wins {} ({} of picks; sole {}, shared {})",
            l.label,
            l.wins,
            pct(l.wins, t.picked),
            l.sole,
            l.shared
        ));
    }
    for g in &t.groups {
        let wins: Vec<String> = g.wins.iter().map(|(l, n)| format!("{l} {n}")).collect();
        lines.push(format!(
            "{}: {} items, {} voted, bad {}, unclear {}; {}",
            g.group,
            g.items,
            g.voted,
            g.bad,
            g.unclear,
            wins.join(", ")
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    // not `super::*`: gpui's `test` attribute would shadow the standard one
    use super::{Choice, KeyAction, Path, PathBuf, Votes, key_action, votes_path};

    #[test]
    fn keys_pick_only_the_options_the_item_has() {
        let vote = |l: &str| Some(KeyAction::Vote(Choice::Letter(l.into())));
        let cases = [
            ("a", Some("a"), 3, vote("A")),
            ("c", Some("c"), 3, vote("C")),
            ("d", Some("d"), 3, None),
            ("2", Some("2"), 3, vote("B")),
            ("4", Some("4"), 3, None),
            ("0", Some("0"), 3, Some(KeyAction::Vote(Choice::Bad))),
            ("/", Some("?"), 3, Some(KeyAction::Vote(Choice::Unclear))),
            ("/", Some("/"), 3, None),
            ("right", None, 3, Some(KeyAction::Next)),
            ("left", None, 3, Some(KeyAction::Previous)),
            ("enter", None, 3, Some(KeyAction::NextOpen)),
            ("f5", None, 3, None),
        ];
        for (key, typed, options, want) in cases {
            assert_eq!(key_action(key, typed, options), want, "{key} {typed:?}");
        }
    }

    #[test]
    fn the_note_field_takes_the_note_of_the_item_shown() {
        let cases = [
            (
                "id\tchoice\tnote\n1\tB\tseen at the panel\n",
                "1",
                "seen at the panel",
            ),
            ("id\tchoice\tnote\n1\tB\tseen at the panel\n", "2", ""),
            ("id\tchoice\n", "1", ""),
        ];
        for (votes, id, want) in cases {
            assert_eq!(Votes::parse(votes).note(id), want, "{votes:?} {id}");
        }
        // what a failed write left in memory wins over the file's
        let mut held = Votes::default();
        held.set_note("1", "typed");
        let merged = Votes::parse("id\tchoice\tnote\n1\tB\told\n2\tA\tkept\n").with_held(&held);
        assert_eq!((merged.note("1"), merged.note("2")), ("typed", "kept"));
    }

    #[test]
    fn the_votes_sit_beside_the_key_unless_given() {
        let key = Path::new("/s/ab/ab-key.tsv");
        assert_eq!(votes_path(key, ""), PathBuf::from("/s/ab/ab-votes.tsv"));
        assert_eq!(votes_path(key, "  "), PathBuf::from("/s/ab/ab-votes.tsv"));
        assert_eq!(votes_path(key, "/v/mine.tsv"), PathBuf::from("/v/mine.tsv"));
    }
}
