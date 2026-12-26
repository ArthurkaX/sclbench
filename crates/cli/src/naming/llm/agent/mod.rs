//! The agent mode: a conversation per unit, over a folder of the project's texts. The model reads
//! with `list_dir`, `read_file` and `grep`, proposes with `propose` (a dry run first, as it likes)
//! and ends with `done`. Its names pass the checks of `propose`; what is refused comes back as the
//! tool's answer. After names are stored the folder is brought up to date through [`Workspace`],
//! so the model sees its own and its neighbours' names.

use super::{
    Env,
    chat::{self, Link, Message, Reply, ToolCall},
    prompt,
    proposer::{Checked, Gate},
    reply::Item,
    report::Outcome,
    tools::{self, Sandbox},
    units::Unit,
};
use crate::exit::Failure;
mod first;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Mutex,
};

/// Turns left at which a model with variables still unnamed is told to propose what it has.
const WRAP_TURNS: usize = 4;
/// Variables per extra turn of a unit, and the most turns a unit gets that way.
const VARS_PER_TURN: usize = 3;
const TURNS_CAP: usize = 80;

/// The turns of one unit's conversation: `max_turns` for a small unit, one more per
/// [`VARS_PER_TURN`] variables, at most [`TURNS_CAP`] (or `max_turns` when larger). A batch of
/// about ten names with a read or two before it costs some three turns, so about a third of a turn
/// per variable; the flag is the floor for the reading every unit does whatever its size. In a
/// measured run the units that hit a flat limit of 30 held 50 to 190 variables: a unit of the
/// largest size `units` makes (120) now gets 70. The cap bounds a unit that reads without end;
/// the token cap stays behind it.
pub(super) fn turn_limit(max_turns: usize, vars: usize) -> usize {
    (max_turns + vars / VARS_PER_TURN).min(TURNS_CAP.max(max_turns))
}

/// What is still unnamed in the store, by (program, block): the variables a second pass asks for.
pub(super) type StillUnnamed = BTreeMap<(String, String), BTreeSet<String>>;

/// The folder the model reads, and how it follows the store. `refresh` runs after names are stored.
pub trait Workspace: Sync {
    fn refresh(&self, store: &Path) -> Result<(), String>;
}

/// A folder that does not change with the store (a `sclbench view`, which shows accepted names
/// only): the model's names are not in it.
pub struct Static;

/// An `sclbench export` folder: redrawn from the store after each batch of stored names, so the
/// model's later reads show them as `// proposed #ID`.
pub struct Export<'a>(pub &'a Path);

impl Workspace for Export<'_> {
    fn refresh(&self, store: &Path) -> Result<(), String> {
        crate::project::export::refresh(store, self.0)
            .map(|_| ())
            .map_err(|_| "export refresh failed".to_owned())
    }
}

impl Workspace for Static {
    fn refresh(&self, _store: &Path) -> Result<(), String> {
        Ok(())
    }
}

/// The tokens one unit's conversation may spend before it is stopped.
const UNIT_TOKENS: u64 = 1_500_000;
/// Tool outputs older than this many messages are dropped from what is sent again.
const KEEP_RECENT: usize = 8;
/// The most variables `done` lists when some are still unnamed.
const LEFT_LISTED: usize = 60;

/// One wave: a conversation per unit on `env.jobs` threads, then a second pass, in a fresh
/// conversation, of each unit that ended at the turn limit with variables left. The second pass asks
/// for what `unnamed` (the store, read again; given the blocks) still holds unnamed of the unit, and
/// is run once; a failure to read the store skips it. A dry run stores nothing, so a second pass would ask the same again: it has none;
/// nor has a run a usage limit stopped.
pub(super) fn wave<G: Gate + Send>(
    env: &Env<'_>,
    store: &Path,
    units: &[Unit],
    proposer: &Mutex<G>,
    unnamed: &dyn Fn(&[String]) -> Result<StillUnnamed, Failure>,
) -> Vec<Outcome> {
    let pass = |units: Vec<&Unit>, second: bool| {
        super::pool::map(env.jobs, units, &|u: &Unit| {
            converse(env, store, u, proposer, second)
        })
    };
    let mut done = pass(units.iter().collect(), false);
    let stopped = env.link.limit.lock().map_or(true, |l| l.is_some());
    let again: Vec<&Unit> = units
        .iter()
        .filter(|u| {
            done.iter()
                .any(|o| o.label == u.label && o.ended_at_limit && o.left > 0)
        })
        .collect();
    if env.dry_run || stopped || again.is_empty() {
        return done;
    }
    let blocks: BTreeSet<String> = again.iter().map(|u| u.block.clone()).collect();
    // the names of the first pass are stored: a store that cannot be read again costs the second
    // pass, not the run
    let still = match unnamed(&blocks.into_iter().collect::<Vec<_>>()) {
        Ok(still) => still,
        Err(f) => {
            eprintln!("note: no second pass: {}", f.message());
            return done;
        }
    };
    let retry = second_pass_units(&again, &still);
    if !retry.is_empty() {
        eprintln!("second pass: {} units ended at the turn limit", retry.len());
        done.extend(pass(retry.iter().collect(), true));
    }
    done
}

/// The units to run once more, each cut to its variables still unnamed; a unit with none left
/// (named meanwhile, or by another unit of the block) is not run.
fn second_pass_units(units: &[&Unit], still: &StillUnnamed) -> Vec<Unit> {
    units
        .iter()
        .filter_map(|u| {
            let left = still.get(&(u.program.clone(), u.block.clone()))?;
            let vars: Vec<String> = u
                .vars
                .iter()
                .filter(|v| left.contains(*v))
                .cloned()
                .collect();
            (!vars.is_empty()).then(|| Unit {
                vars,
                ..(*u).clone()
            })
        })
        .collect()
}

/// The conversation of one unit; `second`: the unit's second pass.
pub(super) fn converse<G: Gate>(
    env: &Env<'_>,
    store: &Path,
    unit: &Unit,
    proposer: &Mutex<G>,
    second: bool,
) -> Outcome {
    let mut outcome = Outcome {
        label: match second {
            true => format!("{} (pass 2)", unit.label),
            false => unit.label.clone(),
        },
        model: env.link.policy.model.to_owned(),
        second_pass: second,
        ..Outcome::default()
    };
    let Some((dir, workspace)) = env.folder else {
        outcome.failed = Some("no folder to read".into());
        return outcome;
    };
    let sandbox = match Sandbox::new(dir) {
        Ok(s) => s,
        Err(why) => {
            outcome.failed = Some(why);
            return outcome;
        }
    };
    // the label of a second pass is its own: a conversation of its own at the provider too
    let sid = env.session_id(&outcome.label);
    let mut session = Session {
        link: Link {
            session: Some(&sid),
            ..env.link
        },
        env,
        store,
        unit,
        proposer,
        workspace,
        sandbox,
        proposed: BTreeMap::new(),
        trial_only: BTreeSet::new(),
        refused: BTreeMap::new(),
        stored: Vec::new(),
        told_leftovers: false,
        told_wrap_up: false,
        limit: turn_limit(env.max_turns, unit.vars.len()),
        second,
    };
    let result = session.run(&mut outcome);
    outcome.left = session.left().len();
    outcome.proposed = session.proposed.into_values().collect();
    outcome.refused = session.refused.into_values().collect();
    outcome.ids = session.stored;
    if let Err(why) = result {
        // names stored before the failure stay; the unit is told as failed only when none were
        if outcome.proposed.is_empty() {
            outcome.failed = Some(why);
        } else {
            outcome
                .refused
                .push((format!("{} (conversation)", unit.label), why));
        }
    }
    outcome
}

struct Session<'a, 'e, G> {
    env: &'a Env<'e>,
    store: &'a Path,
    unit: &'a Unit,
    link: Link<'a>,
    proposer: &'a Mutex<G>,
    workspace: &'a dyn Workspace,
    sandbox: Sandbox,
    /// The names that passed, by variable: the last word of the model on each. A dry run of the
    /// model's own stores nothing, so its names are not here unless the whole run is a dry run.
    proposed: BTreeMap<String, Checked>,
    /// Variables whose name passed a dry run of the model's and was not stored after it.
    trial_only: BTreeSet<String>,
    refused: BTreeMap<String, (String, String)>,
    stored: Vec<i64>,
    /// `done` was answered once with the variables still unnamed, or the wrap-up listed them.
    told_leftovers: bool,
    /// The wrap-up was sent: once a unit.
    told_wrap_up: bool,
    /// The most turns of this conversation ([`turn_limit`]).
    limit: usize,
    /// The unit's second pass: a conversation before ran out of turns on it.
    second: bool,
}

impl<G: Gate> Session<'_, '_, G> {
    fn run(&mut self, outcome: &mut Outcome) -> Result<(), String> {
        let tools = tools::definitions();
        let mut messages = vec![
            prompt::system_agent(self.env.style),
            Message::user(self.first_message()),
        ];
        for turn in 1..=self.limit {
            outcome.turns = turn;
            if outcome.usage.prompt_tokens + outcome.usage.completion_tokens > UNIT_TOKENS {
                return Err(format!("stopped after {} tokens", UNIT_TOKENS));
            }
            let sent = thin(&messages);
            let answer = chat::ask(
                &self.link,
                &sent,
                &tools,
                &|r: &Reply| match r.content.trim().is_empty() && r.tool_calls.is_empty() {
                    true => Err("empty turn".to_owned()),
                    false => Ok(r.clone()),
                },
                &mut outcome.usage,
            )?;
            let reply = answer.value;
            messages.push(Message::assistant_turn(&reply));
            if reply.tool_calls.is_empty() {
                return Ok(());
            }
            let mut done = false;
            let mut answers = Vec::new();
            for call in &reply.tool_calls {
                let mut result = self.call(call);
                if call.name == "done" {
                    match self.leftovers_note() {
                        Some(note) => result = note,
                        None => done = true,
                    }
                }
                if std::env::var_os("SCLBENCH_LLM_TRACE").is_some() {
                    // debugging aid for a live run: what the model asked and what it got
                    let cut: String = result.chars().take(300).collect();
                    eprintln!(
                        "[{}] {} {} -> {cut}",
                        self.unit.block, call.name, call.arguments
                    );
                }
                answers.push((call.id.as_str(), result));
            }
            if done {
                return Ok(());
            }
            // the last answer of the turn tells where the unit stands: a model that does not know
            // its limit read to the end of it in most units of a measured run
            if let Some((_, last)) = answers.last_mut() {
                *last += &self.standing(turn);
            }
            for (id, result) in answers {
                messages.push(Message::tool(id, result));
            }
        }
        outcome.ended_at_limit = true;
        Ok(())
    }

    /// The unit's text out of the folder, with the turn limit and, for a second pass, why it runs.
    fn first_message(&self) -> String {
        let mut text = first::message(dir_of(self.env), self.unit);
        text += &format!(
            "\n\nTurns: at most {} for this unit; the tool answers of each turn end with the turn \
             and the variables still unnamed.",
            self.limit
        );
        if self.second {
            text += " A conversation before this one ran out of turns on this unit; to_name lists \
                     only what it left. Propose a name as soon as the evidence supports it.";
        }
        text
    }

    /// The variables of the unit with no name stored (a dry run of the model's stores none).
    fn left(&self) -> Vec<&str> {
        self.unit
            .vars
            .iter()
            .filter(|v| !self.proposed.contains_key(*v))
            .map(String::as_str)
            .collect()
    }

    /// The line after the last tool answer of `turn`; when few turns are left and variables are
    /// unnamed, once, the wrap-up with their list. It fires whatever was stored before: in a
    /// measured run most units at the limit had stored some names and left most of the rest.
    fn standing(&mut self, turn: usize) -> String {
        let left = self.left();
        let mut text = format!(
            "\nturn {turn} of {}; {} of {} variables still unnamed",
            self.limit,
            left.len(),
            self.unit.vars.len()
        );
        let rest = self.limit - turn;
        let wrap = rest > 0 && rest <= WRAP_TURNS && !left.is_empty() && !self.told_wrap_up;
        if wrap {
            text += &format!(
                "\nturns left: {rest}. Still unnamed: {}. Call propose now, with dry_run false, \
                 with every name the code you have read supports, then done; leave out a variable \
                 the code does not show.",
                self.listed(&left)
            );
            self.told_wrap_up = true;
            // the list was given: a done after it ends the unit
            self.told_leftovers = true;
        }
        text
    }

    /// What `done` is answered with while variables of the unit have no proposal: once, the list
    /// of them; a second `done` ends the unit with them left as they are.
    fn leftovers_note(&mut self) -> Option<String> {
        if self.told_leftovers {
            return None;
        }
        let left = self.left();
        if left.is_empty() {
            return None;
        }
        let note = format!(
            "still unnamed: {}; name those the code shows, or call done again to leave them",
            self.listed(&left)
        );
        self.told_leftovers = true;
        Some(note)
    }

    /// `left` for the model: the first [`LEFT_LISTED`], how many more, and those that passed a dry
    /// run only.
    fn listed(&self, left: &[&str]) -> String {
        let shown: Vec<&str> = left.iter().copied().take(LEFT_LISTED).collect();
        let more = left.len() - shown.len();
        let tail = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        let tried: Vec<&str> = left
            .iter()
            .copied()
            .filter(|v| self.trial_only.contains(*v))
            .collect();
        let tried = match tried.is_empty() {
            true => String::new(),
            false => format!(
                "; {} passed a dry run only, which stores nothing: propose them with dry_run false",
                tried.join(", ")
            ),
        };
        format!("{}{tail}{tried}", shown.join(", "))
    }

    /// The tool's answer as text; a mistake of the model is an answer too.
    fn call(&mut self, call: &ToolCall) -> String {
        let args: serde_json::Value = match call.arguments.trim() {
            "" => serde_json::json!({}),
            text => match serde_json::from_str(text) {
                Ok(v) => v,
                Err(e) => return format!("error: the arguments are no JSON: {e}"),
            },
        };
        let text = |key: &str| args[key].as_str().unwrap_or("").to_owned();
        let number = |key: &str, default: usize| {
            args[key]
                .as_u64()
                .map_or(default, |n| usize::try_from(n).unwrap_or(default))
        };
        let result = match call.name.as_str() {
            "list_dir" => self.sandbox.list_dir(&text("path")),
            "read_file" => self.sandbox.read_file(
                &text("path"),
                number("offset", 1),
                number("limit", tools::READ_DEFAULT),
            ),
            "grep" => self.sandbox.grep(&text("pattern"), &text("path")),
            "propose" => self.propose(&args),
            "done" => Ok("ok".to_owned()),
            other => Err(format!(
                "no tool {other}: list_dir, read_file, grep, propose, done"
            )),
        };
        result.unwrap_or_else(|why| format!("error: {why}"))
    }

    /// `propose`: the entries checked, and stored unless a dry run.
    fn propose(&mut self, args: &serde_json::Value) -> Result<String, String> {
        let entries = args["entries"]
            .as_array()
            .ok_or("entries: an array of {var, name, comment, why}")?;
        let dry = args["dry_run"].as_bool().unwrap_or(false) || self.env.dry_run;
        let items: Vec<Item> = entries
            .iter()
            .filter_map(|e| item_of(e, self.unit))
            .collect();
        let mut lines = Vec::new();
        let (asked, stray): (Vec<Item>, Vec<Item>) = items
            .into_iter()
            .partition(|i| !super::single::restrict(self.unit, vec![i.clone()]).is_empty());
        for item in &stray {
            lines.push(format!(
                "refused\t{} → {}\tnot one of the variables you were asked to name",
                item.var, item.name
            ));
        }
        let mut proposer = self
            .proposer
            .lock()
            .map_err(|_| "the checks are unavailable")?;
        let (passed, refused) = match dry {
            true => proposer.trial(self.unit, &asked),
            false => proposer.check_all(self.unit, &asked),
        };
        for c in &passed {
            lines.push(format!("ok\t{} → {}", c.var.var, c.name));
        }
        for (item, why) in &refused {
            lines.push(format!("refused\t{} → {}\t{why}", item.var, item.name));
        }
        let mut stored = 0;
        if !dry && !passed.is_empty() {
            self.stored
                .extend(proposer.store(&passed).map_err(|f| f.message())?);
            stored = passed.len();
        }
        // refreshed under the lock: one refresh at a time, and none between a store and it
        let tail = match (dry, stored) {
            (true, _) => "dry run: nothing stored".to_owned(),
            (false, n) => {
                let note = self
                    .workspace
                    .refresh(self.store)
                    .err()
                    .map(|e| format!("; the export was not refreshed: {e}"));
                format!("{n} stored{}", note.unwrap_or_default())
            }
        };
        drop(proposer);
        // a model that tried its names and called done stored none of them (16 units of a
        // holdout run): they are leftovers, and done tells it so
        match dry && !self.env.dry_run {
            true => {
                self.trial_only
                    .extend(passed.iter().map(|c| c.var.var.clone()));
                self.remember(Vec::new(), &refused);
            }
            false => {
                for c in &passed {
                    self.trial_only.remove(&c.var.var);
                }
                self.remember(passed, &refused);
            }
        }
        lines.push(tail);
        Ok(lines.join("\n"))
    }

    fn remember(&mut self, passed: Vec<Checked>, refused: &[(&Item, String)]) {
        for (item, why) in refused {
            let label = format!("{} {} → {}", self.unit.block, item.var, item.name);
            self.refused.insert(item.var.clone(), (label, why.clone()));
        }
        for c in passed {
            self.refused.remove(&c.var.var);
            self.proposed.insert(c.var.var.clone(), c);
        }
    }
}

/// An entry of the model's `propose` call; the block is the unit's.
fn item_of(entry: &serde_json::Value, unit: &Unit) -> Option<Item> {
    let text = |key: &str| entry[key].as_str().map(|s| s.trim().to_owned());
    Some(Item {
        block: unit.block.clone(),
        var: text("var").filter(|v| !v.is_empty())?,
        name: text("name").filter(|v| !v.is_empty())?,
        why: text("why").unwrap_or_default(),
        comment: text("comment").unwrap_or_default(),
        data_type: text("type").filter(|t| !t.is_empty()),
    })
}

/// The folder the conversation reads.
fn dir_of<'a>(env: &Env<'a>) -> &'a Path {
    env.folder.map_or(Path::new("."), |(dir, _)| dir)
}

/// The conversation as it is sent: the output of old tool calls is dropped, so a long conversation
/// does not carry every file it read.
pub(super) fn thin(messages: &[Message]) -> Vec<Message> {
    let keep_from = messages.len().saturating_sub(KEEP_RECENT);
    messages
        .iter()
        .enumerate()
        .map(
            |(n, m)| match m.role == "tool" && n < keep_from && m.content.len() > 200 {
                true => Message::tool(
                    m.tool_call_id.as_deref().unwrap_or(""),
                    format!(
                        "(earlier output of {} characters dropped; read it again if needed)",
                        m.content.len()
                    ),
                ),
                false => m.clone(),
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        exit::Failure,
        naming::llm::{
            chat::{Link, Policy, fake::Script},
            wire::ChatError,
        },
    };
    use sclbench_db::VarRef;
    use std::time::Duration;

    /// Passes every name but `Min`, which it refuses as a standard function; stores as ids 1, 2, ...
    struct Fake {
        stored: Mutex<Vec<String>>,
    }

    impl Gate for Fake {
        fn check_all<'i>(
            &mut self,
            unit: &Unit,
            items: &'i [Item],
        ) -> (Vec<Checked>, Vec<(&'i Item, String)>) {
            let (mut passed, mut refused) = (Vec::new(), Vec::new());
            for item in items {
                // a comment checked as a symbol's, the table's field
                let symbol = crate::project::view::Variable {
                    var: item.var.clone(),
                    section: crate::project::names::SYMBOL,
                    declared: item.var.clone(),
                    name: item.var.clone(),
                    ty: "BOOL".into(),
                    named_by: None,
                };
                let long = crate::project::name_check::comment_refusal(&item.comment, &symbol);
                if let Some(why) = long {
                    refused.push((item, why));
                    continue;
                }
                match item.name == "Min" {
                    true => refused.push((item, "a standard function".to_owned())),
                    false => passed.push(Checked {
                        var: VarRef {
                            program: unit.program.clone(),
                            block: unit.block.clone(),
                            var: item.var.clone(),
                        },
                        name: item.name.clone(),
                        comment: item.comment.clone(),
                        why: item.why.clone(),
                        data_type: String::new(),
                        replaced: Vec::new(),
                    }),
                }
            }
            (passed, refused)
        }
        fn trial<'i>(
            &mut self,
            unit: &Unit,
            items: &'i [Item],
        ) -> (Vec<Checked>, Vec<(&'i Item, String)>) {
            self.check_all(unit, items)
        }
        fn store(&self, checked: &[Checked]) -> Result<Vec<i64>, Failure> {
            let mut stored = self.stored.lock().unwrap();
            stored.extend(checked.iter().map(|c| c.name.clone()));
            Ok((0..checked.len() as i64).collect())
        }
    }

    fn turn(name: &str, args: &str) -> Result<Reply, ChatError> {
        Ok(Reply {
            content: String::new(),
            tool_calls: vec![ToolCall {
                id: format!("c-{name}"),
                name: name.into(),
                arguments: args.into(),
            }],
            prompt_tokens: 100,
            completion_tokens: 10,
            cached_tokens: 60,
        })
    }

    fn propose(entries: &[(&str, &str)]) -> Result<Reply, ChatError> {
        let list: Vec<_> = entries
            .iter()
            .map(|(v, n)| serde_json::json!({"var": v, "name": n, "comment": "c", "why": "w"}))
            .collect();
        turn("propose", &serde_json::json!({"entries": list}).to_string())
    }

    fn fb7(vars: &[&str]) -> Unit {
        Unit {
            program: "P".into(),
            block: "FB7".into(),
            label: "FB7".into(),
            kind: crate::naming::llm::units::Kind::Block,
            vars: vars.iter().map(|v| (*v).to_owned()).collect(),
            unused: Vec::new(),
        }
    }

    /// `body` over an [`Env`] that asks `answers`, `max_turns` long, in a folder of its own.
    fn with_env<R>(
        answers: Vec<Result<Reply, ChatError>>,
        max_turns: usize,
        dry_run: bool,
        body: impl FnOnce(&Env<'_>) -> R,
    ) -> (R, Script) {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("sclbench-agent-{}-{n}", std::process::id()));
        std::fs::create_dir_all(dir.join("blocks")).unwrap();
        std::fs::write(dir.join("blocks/FB7.scl"), "FUNCTION_BLOCK FB7\n").unwrap();
        let script = Script::new(answers);
        let sleep = |_: Duration| {};
        let limit = Mutex::new(None);
        let env = Env {
            link: Link {
                chat: &script,
                cache: None,
                policy: Policy {
                    model: "m",
                    fallback: None,
                    attempts: 1,
                    max_tokens: 100,
                    pause: Duration::ZERO,
                    version: "v",
                },
                sleep: &sleep,
                limit: &limit,
                session: None,
            },
            jobs: 1,
            budget: 1000,
            style: "",
            dry_run,
            max_turns,
            run: "t".into(),
            folder: Some((&dir, &Static)),
        };
        let got = body(&env);
        let _ = std::fs::remove_dir_all(&dir);
        (got, script)
    }

    fn fake() -> Mutex<Fake> {
        Mutex::new(Fake {
            stored: Mutex::default(),
        })
    }

    /// The conversation of unit FB7 (IN0, IN1, STAT1) over `answers`, `max_turns` long.
    fn converse_with(
        answers: Vec<Result<Reply, ChatError>>,
        max_turns: usize,
    ) -> (Outcome, Script, Fake) {
        let gate = fake();
        let unit = fb7(&["IN0", "IN1", "STAT1"]);
        let (outcome, script) = with_env(answers, max_turns, false, |env| {
            converse(env, Path::new("unused.sclb"), &unit, &gate, false)
        });
        (outcome, script, gate.into_inner().unwrap())
    }

    #[test]
    fn a_refusal_comes_back_and_done_with_leftovers_is_asked_once() {
        let (outcome, script, gate) = converse_with(
            vec![
                propose(&[("IN0", "Min"), ("IN1", "StartCmd"), ("OUT9", "Stray")]),
                turn("done", "{}"),
                propose(&[("IN0", "SpeedSp")]),
                turn("done", "{}"),
                turn("done", "{}"),
            ],
            30,
        );
        assert_eq!(outcome.failed, None);
        let told = script.last.lock().unwrap().clone();
        // what the model read after its first propose: the refusal, the stray one, the store
        assert!(
            told[1].contains("refused\tIN0 → Min\ta standard function"),
            "{}",
            told[1]
        );
        assert!(told[1].contains("refused\tOUT9 → Stray\tnot one of the variables"));
        assert!(told[1].contains("1 stored"));
        // the first done is answered with the list, the name given then is stored
        assert_eq!(
            told[2],
            "still unnamed: IN0, STAT1; name those the code shows, or call done again to leave them\n\
             turn 2 of 31; 2 of 3 variables still unnamed"
        );
        // the second done ends the unit with STAT1 left: nothing asks again
        assert_eq!(outcome.turns, 4);
        assert_eq!(script.asked.lock().unwrap().len(), 4);
        assert_eq!(*gate.stored.lock().unwrap(), ["StartCmd", "SpeedSp"]);
        let names: Vec<_> = outcome.proposed.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["SpeedSp", "StartCmd"]);
        assert!(outcome.refused.is_empty(), "{:?}", outcome.refused);
        assert_eq!(outcome.usage.cached_tokens, 4 * 60);
        assert_eq!(outcome.usage.prompt_tokens, 400);
    }

    #[test]
    fn an_unused_variable_is_listed_not_asked_and_may_be_named() {
        let gate = fake();
        let mut unit = fb7(&["IN0", "STAT1"]);
        unit.unused = vec!["STAT4".into(), "TEMP2".into()];
        let answers = vec![
            propose(&[("IN0", "A"), ("STAT4", "B")]),
            propose(&[("STAT1", "C")]),
            turn("done", "{}"),
        ];
        let (outcome, script) = with_env(answers, 30, false, |env| {
            converse(env, Path::new("unused.sclb"), &unit, &gate, false)
        });
        let told = script.last.lock().unwrap().clone();
        assert!(
            told[0].contains(r#"to_name: ["IN0","STAT1"]"#)
                && told[0].contains(r#"unused, not asked: ["STAT4","TEMP2"]"#),
            "{}",
            told[0]
        );
        // the unused one is stored, not counted: the limit and the count go by to_name
        assert!(told[1].contains("ok\tSTAT4 → B") && !told[1].contains("not one of"));
        assert!(told[1].ends_with("turn 1 of 30; 1 of 2 variables still unnamed"));
        // done with TEMP2 unnamed ends at once: no leftovers note
        assert_eq!((outcome.turns, outcome.left), (3, 0));
        assert_eq!(script.asked.lock().unwrap().len(), 3);
        assert_eq!(
            *gate.into_inner().unwrap().stored.lock().unwrap(),
            ["A", "B", "C"]
        );
    }

    #[test]
    fn a_comment_over_the_limit_is_refused_with_both_lengths_and_asked_again() {
        let long = "x".repeat(93);
        let entry = serde_json::json!({"entries": [
            {"var": "IN0", "name": "StartCmd", "comment": long, "why": "w"}
        ]});
        let (outcome, script, gate) = converse_with(
            vec![
                turn("propose", &entry.to_string()),
                propose(&[("IN0", "StartCmd")]),
                turn("done", "{}"),
                turn("done", "{}"),
            ],
            30,
        );
        let told = script.last.lock().unwrap().clone();
        assert!(
            told[1].contains(
                "refused\tIN0 → StartCmd\ta symbol's comment holds 80 characters, this one has \
                 93: give the name again with a shorter comment"
            ),
            "{}",
            told[1]
        );
        assert_eq!(*gate.stored.lock().unwrap(), ["StartCmd"]);
        assert!(outcome.refused.is_empty());
    }

    #[test]
    fn done_with_every_variable_named_ends_at_once() {
        let (outcome, script, _) = converse_with(
            vec![
                propose(&[("IN0", "A"), ("IN1", "B"), ("STAT1", "C")]),
                turn("done", "{}"),
            ],
            30,
        );
        assert_eq!((outcome.turns, outcome.proposed.len()), (2, 3));
        assert_eq!(script.asked.lock().unwrap().len(), 2);
    }

    #[test]
    fn names_of_a_dry_run_alone_are_leftovers_and_done_says_so() {
        let dry = serde_json::json!({"dry_run": true, "entries": [
            {"var": "IN0", "name": "A"}, {"var": "IN1", "name": "B"}, {"var": "STAT1", "name": "C"}
        ]});
        let (outcome, script, gate) = converse_with(
            vec![
                turn("propose", &dry.to_string()),
                turn("done", "{}"),
                propose(&[("IN0", "A"), ("IN1", "B")]),
                turn("done", "{}"),
            ],
            30,
        );
        let told = script.last.lock().unwrap().clone();
        assert!(told[1].contains("dry run: nothing stored"), "{}", told[1]);
        assert_eq!(
            told[2],
            "still unnamed: IN0, IN1, STAT1; IN0, IN1, STAT1 passed a dry run only, which stores \
             nothing: propose them with dry_run false; name those the code shows, or call done \
             again to leave them\nturn 2 of 31; 3 of 3 variables still unnamed"
        );
        // STAT1 was tried and never stored: neither stored nor counted
        assert_eq!(*gate.stored.lock().unwrap(), ["A", "B"]);
        let names: Vec<_> = outcome.proposed.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["A", "B"]);
    }

    #[test]
    fn every_turn_ends_with_the_turn_and_what_is_left() {
        let (outcome, script, _) = converse_with(
            vec![
                turn("list_dir", r#"{"path":"blocks"}"#),
                propose(&[("IN0", "A")]),
                propose(&[("IN1", "B"), ("STAT1", "C")]),
                turn("done", "{}"),
            ],
            30,
        );
        let told = script.last.lock().unwrap().clone();
        // the first message states the limit: 30 and one turn for 3 variables
        assert!(!outcome.ended_at_limit);
        assert!(told[1].ends_with("\nturn 1 of 31; 3 of 3 variables still unnamed"));
        assert!(told[2].ends_with("1 stored\nturn 2 of 31; 2 of 3 variables still unnamed"));
        assert!(told[3].ends_with("turn 3 of 31; 0 of 3 variables still unnamed"));
        assert_eq!((outcome.turns, outcome.left), (4, 0));
    }

    #[test]
    fn the_first_message_states_the_limit() {
        let gate = fake();
        let unit = fb7(&["IN0"]);
        let (_, script) = with_env(vec![turn("done", "{}")], 30, false, |env| {
            converse(env, Path::new("unused.sclb"), &unit, &gate, false)
        });
        let told = script.last.lock().unwrap().clone();
        assert!(
            told[0].contains("Turns: at most 30 for this unit"),
            "{}",
            told[0]
        );
        assert!(!told[0].contains("ran out of turns"));
    }

    #[test]
    fn the_wrap_up_lists_the_leftovers_once_though_names_were_stored() {
        // 8 and one for 3 variables: 9 turns; the wrap-up after turn 5, 4 turns left
        let mut answers = vec![propose(&[("IN0", "A")])];
        answers.extend((0..8).map(|_| turn("list_dir", r#"{"path":"blocks"}"#)));
        let (outcome, script, gate) = converse_with(answers, 8);
        let told = script.last.lock().unwrap().clone();
        let wrapped: Vec<usize> = (0..told.len())
            .filter(|n| told[*n].contains("turns left"))
            .collect();
        assert_eq!(wrapped, [5]);
        assert!(
            told[5].ends_with(
                "turn 5 of 9; 2 of 3 variables still unnamed\nturns left: 4. Still unnamed: IN1, \
                 STAT1. Call propose now, with dry_run false, with every name the code you have \
                 read supports, then done; leave out a variable the code does not show."
            ),
            "{}",
            told[5]
        );
        // the unit ran to its limit: told so, with what it left
        assert_eq!(*gate.stored.lock().unwrap(), ["A"]);
        assert!(outcome.ended_at_limit);
        assert_eq!((outcome.turns, outcome.left), (9, 2));
        assert_eq!(script.asked.lock().unwrap().len(), 9);
    }

    #[test]
    fn a_done_after_the_wrap_up_ends_the_unit() {
        let mut answers: Vec<_> = (0..2)
            .map(|_| turn("list_dir", r#"{"path":"blocks"}"#))
            .collect();
        answers.push(turn("done", "{}"));
        // 4 and one: the wrap-up after turn 1
        let (outcome, script, _) = converse_with(answers, 4);
        let told = script.last.lock().unwrap().clone();
        assert!(told[1].contains("turns left: 4"), "{}", told[1]);
        assert_eq!(outcome.turns, 3);
        assert!(!outcome.ended_at_limit);
        assert_eq!(outcome.left, 3);
    }

    #[test]
    fn the_limit_grows_with_the_unit() {
        assert_eq!(turn_limit(30, 0), 30);
        assert_eq!(turn_limit(30, 3), 31);
        assert_eq!(turn_limit(30, 60), 50);
        assert_eq!(turn_limit(30, 120), 70);
        assert_eq!(turn_limit(30, 400), 80);
        // a flag above the cap is kept
        assert_eq!(turn_limit(100, 400), 100);
    }

    #[test]
    fn a_unit_at_the_limit_runs_once_more_over_what_is_left() {
        let read = || turn("list_dir", r#"{"path":"blocks"}"#);
        // 2 turns and one for 3 variables; the second pass: 2 for 2
        let answers = vec![
            propose(&[("IN0", "A")]),
            read(),
            read(),
            propose(&[("IN1", "B")]),
            read(),
        ];
        let gate = fake();
        let units = [fb7(&["IN0", "IN1", "STAT1"])];
        let asked = Mutex::new(Vec::new());
        let unnamed = |blocks: &[String]| {
            asked.lock().unwrap().push(blocks.to_vec());
            let left: BTreeSet<String> = ["IN1".to_owned(), "STAT1".to_owned()].into();
            Ok(StillUnnamed::from([(("P".into(), "FB7".into()), left)]))
        };
        let (done, script) = with_env(answers, 2, false, |env| {
            wave(env, Path::new("unused.sclb"), &units, &gate, &unnamed)
        });
        assert_eq!(*asked.lock().unwrap(), [vec!["FB7".to_owned()]]);
        let labels: Vec<_> = done.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["FB7", "FB7 (pass 2)"]);
        assert!(!done[0].second_pass && done[1].second_pass);
        // the second pass asks for what is left, says why, and is not run again at its own limit
        let told = script.last.lock().unwrap().clone();
        assert!(
            told[3].contains(r#"to_name: ["IN1","STAT1"]"#),
            "{}",
            told[3]
        );
        assert!(told[3].contains("ran out of turns"));
        assert!(done[1].ended_at_limit);
        assert_eq!((done[1].left, done[1].turns), (1, 2));
        assert_eq!(
            *gate.into_inner().unwrap().stored.lock().unwrap(),
            ["A", "B"]
        );
        assert_eq!(script.asked.lock().unwrap().len(), 5);
    }

    #[test]
    fn a_dry_run_and_a_unit_with_nothing_left_have_no_second_pass() {
        let read = || turn("list_dir", r#"{"path":"blocks"}"#);
        let units = [fb7(&["IN0", "IN1", "STAT1"])];
        let never = |_: &[String]| -> Result<StillUnnamed, Failure> { panic!("not asked") };
        let gate = fake();
        let (done, _) = with_env(vec![read(), read(), read()], 2, true, |env| {
            wave(env, Path::new("unused.sclb"), &units, &gate, &never)
        });
        assert_eq!(done.len(), 1);
        assert!(done[0].ended_at_limit);
        // named meanwhile: the store holds nothing of the unit unnamed
        let none = |_: &[String]| Ok(StillUnnamed::new());
        let (done, script) = with_env(vec![read(), read(), read()], 2, false, |env| {
            wave(env, Path::new("unused.sclb"), &units, &gate, &none)
        });
        assert_eq!(done.len(), 1);
        assert_eq!(script.asked.lock().unwrap().len(), 3);
    }
}
