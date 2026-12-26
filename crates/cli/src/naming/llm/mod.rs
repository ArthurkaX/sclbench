//! `sclbench name`: a language model names the variables, the global DB members and the symbols.
//! The units of work (a block, a group of symbols) go in waves up the call graph, a wave on
//! several threads. Every name the model gives passes the checks of `propose` and lands as a proposal
//! of source `llm`; the run is one line of the ledger. Two ways to ask: `--agent DIR`, a conversation
//! with tools over a folder of the project's texts, and the default, one request per unit with the
//! context of `context --json`. See [`config::FORMAT`] for the settings file.

pub mod agent;
mod budget;
mod cache;
pub mod chat;
pub mod config;
mod pool;
mod prompt;
mod proposer;
mod reply;
mod report;
mod single;
mod tools;
mod units;
mod wire;

use crate::{exit::Failure, project::view::ProjectView};
use chat::{Chat, Link, Policy};
use proposer::Proposer;
use report::{Outcome, Totals};
use sclbench_db::{NameSource, NameStatus};
use std::{
    collections::BTreeSet,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

/// What `name` is asked for.
pub struct Ask<'a> {
    /// Only these blocks (`FB10`, `DB5`, `SYMBOLS`), when any.
    pub blocks: &'a [String],
    pub folder: Option<&'a str>,
    pub config: Option<&'a Path>,
    pub model: Option<&'a str>,
    pub jobs: Option<usize>,
    pub dry_run: bool,
    pub replace: bool,
    pub no_cache: bool,
    pub json: bool,
    /// The folder `sclbench export` made: the model reads it with tools. None: one request per unit.
    pub agent: Option<&'a Path>,
    /// The most turns of a small unit's conversation; a larger one gets more ([`agent::turn_limit`]).
    pub max_turns: usize,
}

/// What a run shares: the model, the cache, the settings of a request.
pub(crate) struct Env<'a> {
    link: Link<'a>,
    jobs: usize,
    budget: usize,
    style: &'a str,
    dry_run: bool,
    max_turns: usize,
    /// Names the run in the session ids of its conversations.
    run: String,
    /// For the agent mode: the folder and how it is brought up to date after names are stored.
    folder: Option<(&'a Path, &'a dyn agent::Workspace)>,
}

impl Env<'_> {
    /// The id of one unit's conversation: the same for all its requests, never shared with another
    /// unit or run, so a provider can keep the prefix of the conversation in its cache.
    fn session_id(&self, label: &str) -> String {
        format!("sclbench-{}-{}", self.run, label.replace(' ', "_"))
    }
}

/// `sclbench name`: the settings are read, the code's destination is told, the run is made.
pub fn run(path: &Path, ask: &Ask<'_>) -> Result<(), Failure> {
    let mut config = config::load(ask.config).map_err(Failure::input)?;
    if let Some(model) = ask.model {
        config.model = model.to_owned();
        config.fallback_model = config.fallback_model.filter(|f| f != model);
    }
    if let Some(jobs) = ask.jobs {
        config.jobs = jobs.max(1);
    }
    let key = config.api_key().map_err(Failure::input)?;
    eprintln!(
        "note: the code of the project goes to {}{}",
        config.host(),
        if config.is_plain_http() {
            " over plain HTTP (no TLS): the key and the code can be read on the way"
        } else {
            ""
        }
    );
    let http = chat::Http::new(
        &config.base_url,
        key,
        Duration::from_secs(config.timeout_s),
        config.session_headers.clone(),
    );
    run_with(path, ask, &config, &http, &|d| std::thread::sleep(d))
}

/// [`run`] over any [`Chat`] and any pause: the tests' door.
pub(crate) fn run_with(
    path: &Path,
    ask: &Ask<'_>,
    config: &config::LlmConfig,
    chat: &dyn Chat,
    sleep: &(dyn Fn(Duration) + Sync),
) -> Result<(), Failure> {
    let started = Instant::now();
    let cache = match ask.no_cache {
        true => None,
        false => cache::default_dir().map(|d| cache::Cache::new(&d)),
    };
    let export = ask.agent.map(agent::Export);
    let workspace: &dyn agent::Workspace = match &export {
        Some(e) => e,
        None => &agent::Static,
    };
    let limit = Mutex::new(None);
    let env = Env {
        link: Link {
            chat,
            cache: cache.as_ref(),
            policy: Policy {
                model: &config.model,
                fallback: config.fallback_model.as_deref(),
                attempts: config.attempts,
                max_tokens: config.max_tokens,
                pause: Duration::from_secs(2),
                version: prompt::VERSION,
            },
            sleep,
            limit: &limit,
            session: None,
        },
        jobs: config.jobs,
        budget: config.budget_chars,
        style: &config.style,
        dry_run: ask.dry_run,
        max_turns: ask.max_turns,
        run: format!(
            "{:x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis())
        ),
        folder: ask.agent.map(|dir| (dir, workspace)),
    };
    let replaced = replaceable(path, ask)?;
    let mut view = open_view(path, &replaced)?;
    let waves = units::waves(&view, ask.blocks, ask.folder);
    if waves.is_empty() {
        return outln!("nothing to name: every variable asked for has a name or a proposal");
    }
    let proposer = Mutex::new(Proposer::new(path, ask.replace)?);
    let outcomes = run_waves(
        &env, path, ask, &replaced, &mut view, &waves, &proposer, &limit,
    )?;
    let stopped = limit.lock().ok().and_then(|l| l.clone());
    finish(path, ask, config, &outcomes, started, stopped.as_deref())
}

#[allow(clippy::too_many_arguments)]
fn run_waves(
    env: &Env<'_>,
    path: &Path,
    ask: &Ask<'_>,
    replaced: &BTreeSet<i64>,
    view: &mut ProjectView,
    waves: &[Vec<units::Unit>],
    proposer: &Mutex<Proposer<'_>>,
    limit: &Mutex<Option<String>>,
) -> Result<Vec<Outcome>, Failure> {
    let mut outcomes: Vec<Outcome> = Vec::new();
    let mut fresh = true;
    for (n, wave) in waves.iter().enumerate() {
        eprintln!("wave {}/{}: {} units", n + 1, waves.len(), wave.len());
        if !fresh {
            *view = open_view(path, replaced)?;
        }
        let unnamed = |blocks: &[String]| still_unnamed(path, replaced, blocks, ask.folder);
        let mut done = match env.folder {
            Some(_) => agent::wave(env, path, wave, proposer, &unnamed),
            None => single::wave(env, path, view, wave, proposer),
        };
        done.retain(|o| {
            !(o.usage.requests == 0
                && o.failed
                    .as_deref()
                    .is_some_and(|f| f.starts_with("stopped:")))
        });
        for outcome in &done {
            report::print_unit(outcome, ask.dry_run)?;
        }
        fresh = ask.dry_run || done.iter().all(|o| o.ids.is_empty());
        outcomes.extend(done);
        if limit.lock().is_ok_and(|l| l.is_some()) {
            break;
        }
    }
    Ok(outcomes)
}

/// What the store holds unnamed of `blocks` now, as the units would ask for it: what a second pass of
/// the agent mode asks for.
fn still_unnamed(
    path: &Path,
    hidden: &BTreeSet<i64>,
    blocks: &[String],
    folder: Option<&str>,
) -> Result<agent::StillUnnamed, Failure> {
    let view = open_view(path, hidden)?;
    let mut still = agent::StillUnnamed::new();
    for unit in units::waves(&view, blocks, folder).into_iter().flatten() {
        still
            .entry((unit.program, unit.block))
            .or_default()
            .extend(unit.vars);
    }
    Ok(still)
}

/// The proposals `--replace` takes the place of, hidden from the views the model reads: the model
/// sees the variable as it is, positional.
fn replaceable(path: &Path, ask: &Ask<'_>) -> Result<BTreeSet<i64>, Failure> {
    if !ask.replace {
        return Ok(BTreeSet::new());
    }
    let rows = crate::naming::open(path)?
        .names(Some(NameStatus::Proposed))
        .map_err(crate::naming::failure)?;
    Ok(rows
        .iter()
        .filter(|r| matches!(r.source, NameSource::Agent | NameSource::Llm))
        .map(|r| r.id)
        .collect())
}

/// The project under the accepted names and the proposals waiting, but those in `hidden`.
fn open_view(path: &Path, hidden: &BTreeSet<i64>) -> Result<ProjectView, Failure> {
    match hidden.is_empty() {
        true => ProjectView::open_proposed(path),
        false => {
            let mut ids = crate::project::names::with_proposals(path).map_err(Failure::input)?;
            ids.retain(|id| !hidden.contains(id));
            ProjectView::open_as(path, Some(&ids))
        }
    }
    .map_err(Failure::input)
}

/// The summary, the ledger line, the exit code.
fn finish(
    path: &Path,
    ask: &Ask<'_>,
    config: &config::LlmConfig,
    outcomes: &[Outcome],
    started: Instant,
    stopped: Option<&str>,
) -> Result<(), Failure> {
    let totals = Totals::of(outcomes);
    let seconds = report::seconds(started);
    let mut summary = totals.summary(&config.model, seconds, ask.dry_run);
    if let Some(who) = stopped {
        summary += &format!("; {who}");
    }
    match ask.json {
        true => outln!("{}", json_report(outcomes, &totals, &config.model, seconds))?,
        false => outln!("{summary}")?,
    }
    if !ask.dry_run {
        let mode = if ask.agent.is_some() {
            "agent"
        } else {
            "single"
        };
        let args = format!(
            "model={} mode={mode} jobs={} replace={}",
            config.model, config.jobs, ask.replace
        );
        report::record(path, &args, outcomes, &totals, &summary)?;
    }
    if let Some(who) = stopped {
        return Err(Failure::input(who.to_owned()));
    }
    match totals.failed {
        0 => Ok(()),
        n => Err(Failure::input(format!(
            "{n} units failed (see the failed lines above)"
        ))),
    }
}

fn json_report(
    outcomes: &[Outcome],
    totals: &Totals,
    model: &str,
    seconds: f64,
) -> serde_json::Value {
    let units: Vec<_> = outcomes
        .iter()
        .map(|o| {
            serde_json::json!({
                "unit": o.label, "failed": o.failed,
                "proposed": o.proposed.iter().map(|c| serde_json::json!({
                    "block": c.var.block, "var": c.var.var, "name": c.name,
                    "comment": c.comment, "why": c.why})).collect::<Vec<_>>(),
                "ids": o.ids,
                "refused": o.refused.iter().map(|(l, w)| serde_json::json!({"name": l, "why": w})).collect::<Vec<_>>(),
                "requests": o.usage.requests, "cached": o.usage.cached, "turns": o.turns,
                "ended_at_limit": o.ended_at_limit, "left": o.left, "second_pass": o.second_pass,
            })
        })
        .collect();
    serde_json::json!({
        "model": model, "seconds": seconds, "units": units,
        "proposed": totals.proposed, "refused": totals.refused, "failed": totals.failed,
        "requests": totals.usage.requests, "cached": totals.usage.cached,
        "prompt_tokens": totals.usage.prompt_tokens, "completion_tokens": totals.usage.completion_tokens,
        "cached_tokens": totals.usage.cached_tokens,
        "at_limit": totals.at_limit, "left_at_limit": totals.left_at_limit,
        "second_passes": totals.second_passes,
    })
}
