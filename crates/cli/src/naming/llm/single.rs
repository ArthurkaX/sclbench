//! One request per unit: the unit's `context --json` goes to the model with the rules, the answer is
//! checked as `propose` checks it, and the names refused go back to the model once with the reasons.

use super::{
    Env, budget,
    chat::{self, Link, Message},
    prompt,
    proposer::Proposer,
    reply::{self, Item},
    report::Outcome,
    units::{Kind, Unit},
};
use crate::{
    exit::Failure,
    project::{
        context,
        globals::Symbol,
        view::{LiftedBlocks, ProgramView, ProjectView},
    },
};
use sclbench_db::NameRow;
use std::{collections::BTreeMap, path::Path, sync::Mutex};

/// A unit with its first request built.
struct Asked<'u> {
    unit: &'u Unit,
    messages: Vec<Message>,
}

/// Names one wave of units (they do not call each other): requests in parallel, answers checked and
/// stored unit by unit, the refused asked again in parallel once.
pub(super) fn wave(
    env: &Env<'_>,
    path: &Path,
    view: &ProjectView,
    units: &[Unit],
    proposer: &Mutex<Proposer<'_>>,
) -> Vec<Outcome> {
    let waiting = waiting_rows(path);
    let mut symbols: BTreeMap<String, Vec<Symbol>> = BTreeMap::new();
    let lifted = LiftedBlocks::default();
    let mut outcomes: Vec<Outcome> = Vec::new();
    let mut asked = Vec::new();
    for unit in units {
        let built = request(env, path, view, unit, &waiting, &mut symbols, &lifted);
        match built {
            Ok(messages) => asked.push(Asked { unit, messages }),
            Err(f) => outcomes.push(failed(unit, f.message())),
        }
    }
    let first = ask_all(env, asked, |a| a.messages.clone());
    let mut again = Vec::new();
    for (a, answer) in first {
        match settle(env, proposer, a.unit, answer, false) {
            Settled::Done(o) => outcomes.push(o),
            Settled::Retry(o, items, content, refused) => {
                let mut messages = a.messages.clone();
                messages.push(Message::assistant(content));
                messages.push(prompt::refusals(&refused));
                again.push((a, o, items, messages));
            }
        }
    }
    let second = pool_second(env, again);
    for (a, mut o, answer) in second {
        match answer {
            Ok((items, usage)) => {
                o.usage.add(usage);
                let before = std::mem::take(&mut o.refused);
                let mut done = settle_items(env, proposer, a.unit, &items, o);
                // a variable the model left out of its second answer stays refused
                for (label, why) in before {
                    let left_out = !items
                        .iter()
                        .any(|i| label.starts_with(&format!("{} {} →", a.unit.block, i.var)));
                    if left_out {
                        done.refused.push((label, why));
                    }
                }
                outcomes.push(done);
            }
            Err((_, usage)) => {
                // the first answer's good names are stored; the refusals stay refused
                o.usage.add(usage);
                outcomes.push(o);
            }
        }
    }
    outcomes
}

fn failed(unit: &Unit, why: String) -> Outcome {
    Outcome {
        label: unit.label.clone(),
        failed: Some(why),
        ..Outcome::default()
    }
}

fn waiting_rows(path: &Path) -> Vec<NameRow> {
    crate::naming::open(path)
        .and_then(|s| {
            s.names(Some(sclbench_db::NameStatus::Proposed))
                .map_err(crate::naming::failure)
        })
        .unwrap_or_default()
}

/// The first messages of a unit: the rules and its context cut to the budget.
fn request(
    env: &Env<'_>,
    path: &Path,
    view: &ProjectView,
    unit: &Unit,
    waiting: &[NameRow],
    symbols: &mut BTreeMap<String, Vec<Symbol>>,
    lifted: &LiftedBlocks,
) -> Result<Vec<Message>, Failure> {
    let program = view
        .programs
        .iter()
        .find(|p| p.id() == unit.program)
        .ok_or_else(|| Failure::input(format!("{}: no such block folder", unit.program)))?;
    let mut value = match unit.kind {
        Kind::Block => context::block_value(path, view, program, &unit.block)?,
        Kind::Symbols => symbol_group(program, unit, waiting, symbols, lifted)?,
    };
    let cut = budget::fit(&mut value, env.budget);
    Ok(vec![
        prompt::system(env.style),
        prompt::request(&unit.block, &unit.vars, &cut, &value),
    ])
}

/// `{"block": "SYMBOLS", "symbols": [the context of each symbol]}`.
fn symbol_group(
    program: &ProgramView,
    unit: &Unit,
    waiting: &[NameRow],
    symbols: &mut BTreeMap<String, Vec<Symbol>>,
    lifted: &LiftedBlocks,
) -> Result<serde_json::Value, Failure> {
    let all = symbols
        .entry(program.id().to_owned())
        .or_insert_with(|| program.symbols());
    let mut group = Vec::new();
    for symbol in all.iter().filter(|s| unit.vars.contains(&s.variable.var)) {
        let uses = program.symbol_uses_in(symbol, lifted);
        group.push(context::symbol_value(
            program,
            symbol.clone(),
            uses,
            waiting,
        )?);
    }
    Ok(serde_json::json!({"block": unit.block, "symbols": group}))
}

type Answer = Result<chat::Answer<Vec<Item>>, String>;

/// Asks every unit's messages on `env.jobs` threads: the answer and the spend with each.
fn ask_all<'u>(
    env: &Env<'_>,
    asked: Vec<Asked<'u>>,
    messages: impl Fn(&Asked<'u>) -> Vec<Message> + Sync,
) -> Vec<(Asked<'u>, (Answer, chat::Usage))> {
    let work = |a: Asked<'u>| {
        let mut usage = chat::Usage::default();
        let sid = env.session_id(&a.unit.label);
        let answer = chat::ask(
            &Link {
                session: Some(&sid),
                ..env.link
            },
            &messages(&a),
            &[],
            &|r| reply::parse(&r.content),
            &mut usage,
        );
        (a, (answer, usage))
    };
    super::pool::map(env.jobs, asked, &work)
}

enum Settled {
    Done(Outcome),
    /// Some names were refused: the outcome so far, the items, the model's text, what to tell it.
    Retry(Outcome, Vec<Item>, String, Vec<(String, String)>),
}

/// Checks and stores the answer of a unit; the refused names, when this is the first answer.
fn settle(
    env: &Env<'_>,
    proposer: &Mutex<Proposer<'_>>,
    unit: &Unit,
    answer: (Answer, chat::Usage),
    second: bool,
) -> Settled {
    let (answer, usage) = answer;
    let mut outcome = Outcome {
        label: unit.label.clone(),
        usage,
        ..Outcome::default()
    };
    let answer = match answer {
        Ok(answer) => answer,
        Err(why) => {
            outcome.failed = Some(why);
            return Settled::Done(outcome);
        }
    };
    outcome.model = answer.model.clone();
    let items = restrict(unit, answer.value);
    let outcome = settle_items(env, proposer, unit, &items, outcome);
    match (second, outcome.refused.is_empty()) {
        (false, false) => {
            let refused = outcome.refused.clone();
            Settled::Retry(outcome, items, answer.content, refused)
        }
        _ => Settled::Done(outcome),
    }
}

/// Only the variables asked for, or listed as unused: a name for another is the model's slip.
pub(super) fn restrict(unit: &Unit, items: Vec<Item>) -> Vec<Item> {
    let asked = |item: &Item| {
        let key = crate::symbols::symbol_key(&item.var);
        unit.vars
            .iter()
            .chain(&unit.unused)
            .any(|v| v.eq_ignore_ascii_case(&item.var) || key.as_deref().is_some_and(|k| k == v))
    };
    items.into_iter().filter(asked).collect()
}

/// Checks `items`, stores what passed (a dry run stores nothing), and puts the result in `outcome`;
/// refusals already in it are replaced by these.
fn settle_items(
    env: &Env<'_>,
    proposer: &Mutex<Proposer<'_>>,
    unit: &Unit,
    items: &[Item],
    mut outcome: Outcome,
) -> Outcome {
    let Ok(mut proposer) = proposer.lock() else {
        outcome.failed = Some("the checks are unavailable".into());
        return outcome;
    };
    let (passed, refused) = match env.dry_run {
        true => proposer.trial(unit, items),
        false => proposer.check_all(unit, items),
    };
    outcome.refused = refused
        .into_iter()
        .map(|(item, why)| (format!("{} {} → {}", unit.block, item.var, item.name), why))
        .collect();
    if !env.dry_run && !passed.is_empty() {
        match proposer.store(&passed) {
            Ok(ids) => outcome.ids.extend(ids),
            Err(f) => {
                outcome.failed = Some(f.message());
                return outcome;
            }
        }
    }
    outcome.proposed.extend(passed);
    outcome
}

type Second<'u> = (
    Asked<'u>,
    Outcome,
    Result<(Vec<Item>, chat::Usage), (String, chat::Usage)>,
);

/// The second request of the units with refusals, in parallel.
fn pool_second<'u>(
    env: &Env<'_>,
    again: Vec<(Asked<'u>, Outcome, Vec<Item>, Vec<Message>)>,
) -> Vec<Second<'u>> {
    let work = |(a, o, _items, messages): (Asked<'u>, Outcome, Vec<Item>, Vec<Message>)| {
        let mut usage = chat::Usage::default();
        let sid = env.session_id(&a.unit.label);
        let got = chat::ask(
            &Link {
                session: Some(&sid),
                ..env.link
            },
            &messages,
            &[],
            &|r| reply::parse(&r.content),
            &mut usage,
        );
        let got = match got {
            Ok(answer) => Ok((restrict(a.unit, answer.value), usage)),
            Err(why) => Err((why, usage)),
        };
        (a, o, got)
    };
    super::pool::map(env.jobs, again, &work)
}
