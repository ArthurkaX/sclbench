//! The state of each step from plain facts: what the project file's status
//! says, how far the reconstruction is, which command of the guide is going.

use super::{JobKind, Standing, Step, StepId};
use crate::sys::daemon::write::Card;
use crate::sys::text::plural;
use sclbench_cli::project::verify::accept::Overview as AcceptOverview;

/// How far the reconstruction of the FCs and FBs is.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Reconstruction {
    /// Reconstructed as SCL.
    pub done: usize,
    /// Written in STL, LAD or FBD: kept as they are.
    pub kept: usize,
    /// SCL not reconstructed yet: kept as they are.
    pub not_yet: usize,
    /// Still waiting for their turn.
    pub waiting: usize,
}

/// Names of a project file's variables and symbols, as `status` counts them.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Names {
    /// With neither a name nor a proposal.
    pub without: usize,
    /// Proposals waiting for the user.
    pub proposed: usize,
    pub accepted: usize,
    /// Rejected by the user, over all programs' proposals.
    pub rejected: usize,
    /// Proposals of an agent or a model (not of the IO list or the user),
    /// waiting or accepted: they say a naming run happened.
    pub by_agent: usize,
    /// Proposals of an agent or a model the user rejected: a step back to
    /// "needs you" says why.
    pub agent_rejected: usize,
}

/// What the steps are drawn from.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Facts {
    /// The window shows a project file (`.sclb`), not a bare STEP 7 folder.
    pub project_file: bool,
    /// Symbols with a name of their own (not shown under their address);
    /// `None` while the project file's numbers are read.
    pub symbols: Option<usize>,
    pub io_lists: usize,
    /// Manuals and descriptions kept as documents.
    pub documents: usize,
    /// Panels' backups and projects.
    pub panels: usize,
    pub offline_projects: usize,
    pub names: Option<Names>,
    pub reconstruction: Reconstruction,
    /// A naming run of the Workbench's panel is going.
    pub naming: bool,
    /// A naming run of the panel ended in this session.
    pub naming_ended: bool,
    /// The command of the guide going, if any.
    pub job: Option<JobKind>,
    /// The ledger holds a build that ended well.
    pub built: bool,
    /// Step 6's write into STEP 7 by s7daemon, as its card stands in this session.
    pub write: Card,
    /// The differing blocks after the last write and their stored decisions.
    pub accept: AcceptOverview,
}

/// Where step 6's write into STEP 7 stands, in the step's own line.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Write {
    /// The build before it, the request, or the write itself going on:
    /// `writing into STEP 7 · Step 3 of 6 · Copy aside`.
    Going(String),
    /// It ended: `written into Plant_R` when it went well, else what happened.
    Ended { ok: bool, line: String },
}

/// The write card as step 6's line; an idle card says nothing.
fn write_of(card: &Card) -> Option<Write> {
    const GOING: &str = "writing into STEP 7";
    let ended = |ok, line: String| Some(Write::Ended { ok, line });
    match card {
        Card::Idle => None,
        // `sent to s7daemon: the first of 2 programs (...)`: the words before the colon
        Card::Asking { what, .. } => {
            let what = what.split(':').next().unwrap_or_default();
            Some(Write::Going(format!("{GOING} · {what}")))
        }
        // the step's name and number do not hang on the time asked at
        Card::Running(r) => Some(Write::Going(format!(
            "{GOING} · {}",
            r.view(r.started).step
        ))),
        // nothing changed since the last write: nothing to do, not a failure
        Card::Refused(why) if sclbench_link::words::nothing_to_write(why) => {
            ended(true, "nothing changed since the last write".into())
        }
        Card::Refused(_) => ended(false, "the write into STEP 7 did not start".into()),
        Card::Lost { .. } => ended(false, "the end of the run was not seen".into()),
        Card::Done(w) => {
            let into = match w.name.as_str() {
                "" => String::new(),
                name => format!(" into {name}"),
            };
            match (w.ok, w.end.as_str()) {
                (true, _) => ended(true, format!("written{into}")),
                // written, some blocks not: the card lists them
                (false, "written") => ended(
                    false,
                    format!("written{into}, {} failed", plural(w.failed.len(), "block")),
                ),
                (false, end) => ended(false, format!("write{into} {end}")),
            }
        }
    }
}

/// The six steps as they stand.
pub fn steps(facts: &Facts) -> Vec<Step> {
    StepId::ALL
        .iter()
        .map(|&id| {
            let (standing, detail) = match id {
                StepId::Project => project(facts),
                StepId::Evidence => evidence(facts),
                StepId::Reconstruction => reconstruction(facts),
                StepId::Names => names(facts),
                StepId::Review => review(facts),
                StepId::Save => save(facts),
            };
            Step {
                id,
                standing,
                detail,
            }
        })
        .collect()
}

const NEEDS_FILE: &str = "needs the project file (step 1)";

fn project(f: &Facts) -> (Standing, String) {
    if f.project_file {
        (Standing::Done, "project file open".into())
    } else {
        (
            Standing::NeedsYou,
            "a STEP 7 folder, read only: create the project file".into(),
        )
    }
}

fn evidence(f: &Facts) -> (Standing, String) {
    let doing = match f.job {
        Some(JobKind::Io) => Some("reading the IO list"),
        Some(JobKind::Symbols) => Some("reading the symbol table"),
        Some(JobKind::Docs) => Some("keeping the documents"),
        Some(JobKind::Panel) => Some("keeping the panel"),
        Some(JobKind::PanelNames) => Some("proposing names from the panel"),
        _ => None,
    };
    if let Some(doing) = doing {
        return (Standing::Running, doing.into());
    }
    if !f.project_file {
        return (Standing::Blocked, NEEDS_FILE.into());
    }
    match f.symbols {
        None => (Standing::Running, "reading the project file".into()),
        Some(symbols) => {
            let given: Vec<String> = [
                (f.offline_projects, "offline project"),
                (f.panels, "panel"),
                (f.io_lists, "IO list"),
                (f.documents, "document"),
            ]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, what)| plural(n, what))
            .collect();
            if symbols == 0 && given.is_empty() {
                return (
                    Standing::NeedsYou,
                    "optional: no symbol table; an IO list or a panel helps the names".into(),
                );
            }
            let table = match symbols {
                0 => "no symbol table".to_owned(),
                n => plural(n, "named symbol"),
            };
            let all: Vec<String> = std::iter::once(table).chain(given).collect();
            (Standing::Done, all.join(", "))
        }
    }
}

fn reconstruction(f: &Facts) -> (Standing, String) {
    let r = f.reconstruction;
    let total = r.done + r.kept + r.not_yet + r.waiting;
    if r.waiting > 0 {
        let seen = total - r.waiting;
        return (
            Standing::Running,
            format!("{seen} of {}", plural(total, "block")),
        );
    }
    (
        Standing::Done,
        format!("{} as SCL, {} kept as they are", r.done, r.kept + r.not_yet),
    )
}

fn names(f: &Facts) -> (Standing, String) {
    if !f.project_file {
        return (Standing::Blocked, NEEDS_FILE.into());
    }
    if f.naming {
        return (Standing::Running, "names are being proposed".into());
    }
    match f.names {
        None => (Standing::Running, "reading the project file".into()),
        // proposals of the IO list do not make the step done: only a run of
        // the agent or the model does, or what it proposed
        Some(n) if n.without > 0 && n.by_agent == 0 => (
            Standing::NeedsYou,
            match (f.naming_ended, n.agent_rejected, n.without) {
                (true, _, n) => format!(
                    "the run ended without proposals: {} still without a name",
                    plural(n, "variable")
                ),
                (false, rejected @ 1.., n) => format!(
                    "the agent's {} rejected: {} still without a name",
                    plural(rejected, "proposal"),
                    plural(n, "variable")
                ),
                (false, _, 1) => "1 variable or symbol without a name".to_owned(),
                (false, _, n) => format!("{n} variables and symbols without a name"),
            },
        ),
        Some(n) if n.without > 0 => (
            Standing::Done,
            format!(
                "{} proposed by the agent or model, {} still without a name",
                n.by_agent,
                plural(n.without, "variable")
            ),
        ),
        Some(n) if n.by_agent > 0 => (
            Standing::Done,
            format!(
                "{} proposed by the agent or model, none without a name",
                n.by_agent
            ),
        ),
        Some(_) => (
            Standing::Done,
            "every variable and symbol has a name".into(),
        ),
    }
}

fn review(f: &Facts) -> (Standing, String) {
    if !f.project_file {
        return (Standing::Blocked, NEEDS_FILE.into());
    }
    match f.names {
        None => (Standing::Running, "reading the project file".into()),
        Some(n) if n.proposed > 0 => (
            Standing::NeedsYou,
            format!("{} wait for you", plural(n.proposed, "proposal")),
        ),
        Some(n) if n.accepted > 0 => (Standing::Done, format!("{} names accepted", n.accepted)),
        Some(_) => (Standing::Blocked, "no proposals yet (step 4)".into()),
    }
}

fn save(f: &Facts) -> (Standing, String) {
    if !f.project_file {
        return (Standing::Blocked, NEEDS_FILE.into());
    }
    // the write's build is its first part: the write's line says so
    let write = write_of(&f.write);
    if let Some(Write::Going(line)) = &write {
        return (Standing::Running, line.clone());
    }
    match f.job {
        Some(JobKind::Build) => return (Standing::Running, "writing the sources".into()),
        Some(JobKind::Report) => return (Standing::Running, "writing the report".into()),
        _ => {}
    }
    if f.reconstruction.waiting > 0 {
        return (
            Standing::Blocked,
            "waits for the reconstruction (step 3)".into(),
        );
    }
    let write_failed = matches!(&write, Some(Write::Ended { ok: false, .. }));
    if !write_failed {
        if let Some(problem) = &f.accept.problem {
            return (Standing::NeedsYou, problem.clone());
        }
        if !f.accept.missing.is_empty() || !f.accept.failed.is_empty() {
            let mut parts = Vec::new();
            if !f.accept.missing.is_empty() {
                parts.push(format!(
                    "{} missing",
                    plural(f.accept.missing.len(), "block")
                ));
            }
            if !f.accept.failed.is_empty() {
                parts.push(format!(
                    "{} failed",
                    plural(f.accept.failed.len(), "source")
                ));
            }
            return (Standing::NeedsYou, parts.join(", "));
        }
        let undecided = f.accept.undecided();
        let not_written = f.accept.kept_not_written;
        if undecided > 0 || not_written > 0 {
            let mut parts = Vec::new();
            if undecided > 0 {
                parts.push(match undecided {
                    1 => "1 block differs: compare and accept".to_owned(),
                    n => format!("{n} blocks differ: compare and accept"),
                });
            }
            if not_written > 0 {
                parts.push(format!(
                    "{} not written yet: write into STEP 7 again",
                    plural(not_written, "kept original")
                ));
            }
            return (Standing::NeedsYou, parts.join("; "));
        }
        if f.accept.total() > 0 {
            let mut done = Vec::new();
            if f.accept.accepted > 0 {
                done.push(format!("{} accepted", f.accept.accepted));
            }
            if f.accept.kept > 0 {
                done.push(format!("{} kept", plural(f.accept.kept, "original")));
            }
            if !done.is_empty() {
                let base = match (&write, f.built) {
                    (Some(Write::Ended { ok: true, line }), _) => line.clone(),
                    _ => "sources written".to_owned(),
                };
                return (Standing::Done, format!("{base}, {}", done.join(", ")));
            }
        }
        if f.accept.kept > 0 {
            let base = match (&write, f.built) {
                (Some(Write::Ended { ok: true, line }), _) => line.clone(),
                _ => "sources written".to_owned(),
            };
            return (
                Standing::Done,
                format!("{base}, {} kept", plural(f.accept.kept, "original")),
            );
        }
    }
    // a write's result holds while the sources it wrote are the last ones built
    match (&write, f.built) {
        (Some(Write::Ended { ok: true, line }), true) => (Standing::Done, line.clone()),
        (Some(Write::Ended { ok: false, line }), true) => (Standing::NeedsYou, line.clone()),
        (_, true) => (Standing::Done, "sources written".into()),
        (_, false) => (Standing::NeedsYou, "write the sources for STEP 7".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use Standing::*;

    fn opened() -> Facts {
        Facts {
            project_file: true,
            symbols: Some(120),
            io_lists: 0,
            documents: 0,
            names: Some(Names {
                without: 300,
                proposed: 0,
                accepted: 0,
                rejected: 0,
                by_agent: 0,
                agent_rejected: 0,
            }),
            reconstruction: Reconstruction {
                done: 90,
                kept: 30,
                not_yet: 5,
                waiting: 0,
            },
            ..Facts::default()
        }
    }

    fn standings(facts: &Facts) -> [Standing; 6] {
        let steps = steps(facts);
        std::array::from_fn(|i| steps[i].standing)
    }

    #[test]
    fn each_case_gives_the_standing_of_every_step() {
        let mut cases: Vec<(&str, Facts, [Standing; 6])> = Vec::new();
        cases.push((
            "fresh project file",
            opened(),
            [Done, Done, Done, NeedsYou, Blocked, NeedsYou],
        ));
        let mut folder = opened();
        folder.project_file = false;
        cases.push((
            "bare folder",
            folder,
            [NeedsYou, Blocked, Done, Blocked, Blocked, Blocked],
        ));
        let mut lifting = opened();
        lifting.reconstruction.waiting = 40;
        lifting.symbols = None;
        lifting.names = None;
        cases.push((
            "just opened",
            lifting,
            [Done, Running, Running, Running, Running, Blocked],
        ));
        let mut no_symbols = opened();
        no_symbols.symbols = Some(0);
        cases.push((
            "no symbol table",
            no_symbols.clone(),
            [Done, NeedsYou, Done, NeedsYou, Blocked, NeedsYou],
        ));
        no_symbols.io_lists = 1;
        cases.push((
            "an IO list only",
            no_symbols,
            [Done, Done, Done, NeedsYou, Blocked, NeedsYou],
        ));
        let mut io = opened();
        io.job = Some(JobKind::Io);
        cases.push((
            "IO list going",
            io,
            [Done, Running, Done, NeedsYou, Blocked, NeedsYou],
        ));
        let mut proposed = opened();
        proposed.names = Some(Names {
            without: 20,
            proposed: 280,
            accepted: 0,
            rejected: 0,
            by_agent: 280,
            agent_rejected: 0,
        });
        cases.push((
            "proposals wait",
            proposed,
            [Done, Done, Done, Done, NeedsYou, NeedsYou],
        ));
        let mut reviewed = opened();
        reviewed.names = Some(Names {
            without: 0,
            proposed: 0,
            accepted: 300,
            rejected: 0,
            by_agent: 300,
            agent_rejected: 0,
        });
        reviewed.built = true;
        cases.push(("all done", reviewed, [Done; 6]));
        let mut naming = opened();
        naming.naming = true;
        naming.job = Some(JobKind::Build);
        cases.push((
            "naming and a build going",
            naming,
            [Done, Done, Done, Running, Blocked, Running],
        ));
        // proposals of the IO list alone do not finish step 4; a run that
        // ended does, whatever it proposed
        let mut io_only = opened();
        io_only.names = Some(Names {
            without: 20,
            proposed: 280,
            accepted: 0,
            rejected: 0,
            by_agent: 0,
            agent_rejected: 0,
        });
        cases.push((
            "IO proposals only",
            io_only.clone(),
            [Done, Done, Done, NeedsYou, NeedsYou, NeedsYou],
        ));
        // a run that ended with no proposal is not "done": the step says so
        io_only.naming_ended = true;
        cases.push((
            "a run ended with none",
            io_only.clone(),
            [Done, Done, Done, NeedsYou, NeedsYou, NeedsYou],
        ));
        io_only.names = Some(Names {
            without: 20,
            proposed: 3,
            accepted: 0,
            rejected: 0,
            by_agent: 3,
            agent_rejected: 0,
        });
        cases.push((
            "a run ended with proposals",
            io_only,
            [Done, Done, Done, Done, NeedsYou, NeedsYou],
        ));
        for (what, facts, want) in cases {
            assert_eq!(standings(&facts), want, "{what}");
        }
    }

    #[test]
    fn details_say_what_stands() {
        let mut facts = opened();
        facts.reconstruction.waiting = 25;
        facts.io_lists = 2;
        let steps = steps(&facts);
        assert_eq!(steps[1].detail, "120 named symbols, 2 IO lists");
        let mut bare = opened();
        bare.symbols = Some(0);
        bare.io_lists = 1;
        assert_eq!(super::steps(&bare)[1].detail, "no symbol table, 1 IO list");
        let mut docs = opened();
        docs.symbols = Some(0);
        docs.documents = 2;
        assert_eq!(super::steps(&docs)[1].standing, Done);
        assert_eq!(
            super::steps(&docs)[1].detail,
            "no symbol table, 2 documents"
        );
        docs.panels = 1;
        docs.offline_projects = 1;
        assert_eq!(
            super::steps(&docs)[1].detail,
            "no symbol table, 1 offline project, 1 panel, 2 documents"
        );
        docs.job = Some(JobKind::Docs);
        assert_eq!(super::steps(&docs)[1].standing, Running);
        assert_eq!(steps[2].detail, "125 of 150 blocks");
        assert_eq!(steps[3].detail, "300 variables and symbols without a name");
        let mut agent = opened();
        agent.names = Some(Names {
            without: 12,
            proposed: 6,
            accepted: 0,
            rejected: 0,
            by_agent: 6,
            agent_rejected: 0,
        });
        assert_eq!(
            steps_detail(&agent, 3),
            "6 proposed by the agent or model, 12 variables still without a name"
        );
        assert_eq!(steps_detail(&agent, 4), "6 proposals wait for you");
        // every proposal of the agent rejected: back to "needs you", and why
        let mut rejected = agent.clone();
        rejected.names = Some(Names {
            proposed: 0,
            rejected: 6,
            by_agent: 0,
            agent_rejected: 6,
            ..agent.names.unwrap()
        });
        assert_eq!(super::steps(&rejected)[3].standing, NeedsYou);
        assert_eq!(
            steps_detail(&rejected, 3),
            "the agent's 6 proposals rejected: 12 variables still without a name"
        );
        assert_eq!(steps[5].detail, "waits for the reconstruction (step 3)");
        assert_eq!(super::super::first_open(&steps), StepId::Reconstruction);
        let done = Facts {
            reconstruction: Reconstruction {
                waiting: 0,
                ..facts.reconstruction
            },
            ..facts
        };
        assert_eq!(steps_detail(&done, 2), "90 as SCL, 35 kept as they are");
        assert_eq!(
            super::super::first_open(&super::steps(&done)),
            StepId::Names
        );
    }

    /// Step 6 follows the write into STEP 7: going while its build or the daemon works, then
    /// its result for as long as the sources it wrote are the last ones built.
    #[test]
    fn step_6_follows_the_write() {
        use crate::sys::daemon::write::Written;
        let save = |facts: &Facts| {
            let step = &steps(facts)[5];
            (step.standing, step.detail.clone())
        };
        let mut facts = opened();
        facts.built = true;
        let mut card = Card::Asking {
            what: "building the sources first".into(),
            copy: "Plant_R".into(),
            log: String::new(),
            plan: &sclbench_link::words::NEW_COPY,
        };
        facts.write = card.clone();
        facts.job = Some(JobKind::Build);
        assert_eq!(
            save(&facts),
            (
                Running,
                "writing into STEP 7 · building the sources first".into()
            )
        );
        facts.job = None;
        card = Card::Asking {
            what: "sent to s7daemon: the first of 2 programs (the others later)".into(),
            copy: "Plant_R".into(),
            log: String::new(),
            plan: &sclbench_link::words::NEW_COPY,
        };
        assert_eq!(
            write_of(&card),
            Some(Write::Going(
                "writing into STEP 7 · sent to s7daemon".into()
            ))
        );
        card.accepted("w1".into());
        let Card::Running(r) = &mut card else {
            panic!("not running")
        };
        r.steps.push(("checks".into(), "ok".into()));
        r.steps.push(("copy".into(), "ok".into()));
        facts.write = card.clone();
        assert_eq!(
            save(&facts),
            (
                Running,
                "writing into STEP 7 · Step 3 of 6 · Add to SIMATIC Manager".into()
            )
        );
        let done = |ok, end: &str, failed: &[&str]| {
            Card::Done(Written {
                ok,
                end: end.into(),
                name: "Plant_R".into(),
                failed: failed.iter().map(|b| b.to_string()).collect(),
                ..Written::default()
            })
        };
        facts.write = done(true, "written", &[]);
        assert_eq!(save(&facts), (Done, "written into Plant_R".into()));
        facts.write = done(false, "written", &["FC3", "FB7"]);
        assert_eq!(
            save(&facts),
            (NeedsYou, "written into Plant_R, 2 blocks failed".into())
        );
        facts.write = done(false, "failed", &[]);
        assert_eq!(save(&facts), (NeedsYou, "write into Plant_R failed".into()));
        // cancelled while the import ran: the copy is written, the rest skipped, not done
        facts.write = done(false, "cancelled", &[]);
        assert_eq!(
            save(&facts),
            (NeedsYou, "write into Plant_R cancelled".into())
        );
        facts.write = Card::Refused("busy".into());
        assert_eq!(
            save(&facts),
            (NeedsYou, "the write into STEP 7 did not start".into())
        );
        // a patch of nothing: nothing to write is no failure
        facts.write = Card::Refused(format!(
            "{}: nothing changed since the write it was cut against",
            sclbench_link::words::NOTHING_TO_PATCH
        ));
        assert_eq!(
            save(&facts),
            (Done, "nothing changed since the last write".into())
        );
        // names accepted since: the sources it wrote are not the last word any more
        facts.write = done(true, "written", &[]);
        facts.built = false;
        assert_eq!(
            save(&facts),
            (NeedsYou, "write the sources for STEP 7".into())
        );
        assert_eq!(write_of(&Card::Idle), None);
    }

    fn accept_facts(rows: Vec<sclbench_cli::project::verify::accept::BlockRow>) -> Facts {
        let accepted = rows
            .iter()
            .filter(|r| r.state == sclbench_cli::project::verify::accept::State::Accepted)
            .count();
        let mut facts = opened();
        facts.built = true;
        facts.names = Some(Names {
            without: 0,
            proposed: 0,
            accepted: 300,
            rejected: 0,
            by_agent: 300,
            agent_rejected: 0,
        });
        let kept = rows
            .iter()
            .filter(|r| r.state == sclbench_cli::project::verify::accept::State::Kept)
            .count();
        let kept_not_written = kept;
        facts.accept = sclbench_cli::project::verify::accept::Overview {
            copy: Some("/tmp/Plant_R".into()),
            folder: Some("00000001".into()),
            rows,
            accepted,
            kept,
            kept_not_written,
            missing: Vec::new(),
            failed: Vec::new(),
            problem: None,
        };
        facts
    }

    fn accept_row(
        block: &str,
        state: sclbench_cli::project::verify::accept::State,
        changed: bool,
    ) -> sclbench_cli::project::verify::accept::BlockRow {
        sclbench_cli::project::verify::accept::BlockRow {
            folder: "00000001".into(),
            block: block.into(),
            lines: 2,
            state,
            changed,
            hash: "abc".into(),
            detail: "differs MC5CODE".into(),
            reason: None,
            by: None,
            at: None,
            original_hash: "a".into(),
            new_hash: "b".into(),
            hash_version: 1,
            fields: "MC5CODE".into(),
            original_code: String::new(),
            new_code: String::new(),
        }
    }

    #[test]
    fn step_6_stands_on_the_stored_accept_decisions() {
        use sclbench_cli::project::verify::accept::State as AcceptState;
        let save = |facts: &Facts| {
            let step = &steps(facts)[5];
            (step.standing, step.detail.clone())
        };
        let undecided = accept_facts(vec![
            accept_row("FC100", AcceptState::ToDecide, false),
            accept_row("DB200", AcceptState::ToDecide, false),
        ]);
        assert_eq!(
            save(&undecided),
            (NeedsYou, "2 blocks differ: compare and accept".into())
        );
        let changed = accept_facts(vec![accept_row("FC100", AcceptState::ToDecide, true)]);
        assert_eq!(
            save(&changed),
            (NeedsYou, "1 block differs: compare and accept".into())
        );
        let decided = accept_facts(vec![
            accept_row("FC100", AcceptState::Accepted, false),
            accept_row("DB200", AcceptState::Accepted, false),
        ]);
        assert_eq!(save(&decided), (Done, "sources written, 2 accepted".into()));
        let edited = accept_facts(vec![
            accept_row("FC100", AcceptState::Edited, false),
            accept_row("DB200", AcceptState::Accepted, false),
        ]);
        assert_eq!(save(&edited), (Done, "sources written, 1 accepted".into()));
        let only_edited = accept_facts(vec![accept_row("FC100", AcceptState::Edited, false)]);
        assert_eq!(save(&only_edited), (Done, "sources written".into()));
        let mut gone = undecided.clone();
        gone.accept.rows.clear();
        gone.accept.problem = Some("the written copy is gone: /tmp/Plant_R".into());
        assert_eq!(
            save(&gone),
            (NeedsYou, "the written copy is gone: /tmp/Plant_R".into())
        );
        // a write card's line keeps the accepted tail
        let mut with_card = decided.clone();
        with_card.write = Card::Done(crate::sys::daemon::write::Written {
            ok: true,
            end: "written".into(),
            name: "Plant_R".into(),
            ..Default::default()
        });
        assert_eq!(
            save(&with_card),
            (Done, "written into Plant_R, 2 accepted".into())
        );
        // a missing block or a failed source keeps step 6 yellow, also with no
        // differing row at all and with every other difference accepted
        let mut missing = decided.clone();
        missing.accept.missing = vec!["FC101".into()];
        assert_eq!(save(&missing), (NeedsYou, "1 block missing".into()));
        let mut failed = decided.clone();
        failed.accept.failed = vec!["FC100".into(), "DB200".into()];
        assert_eq!(save(&failed), (NeedsYou, "2 sources failed".into()));
        let mut both = accept_facts(vec![accept_row("DB200", AcceptState::Accepted, false)]);
        both.accept.missing = vec!["FC101".into(), "FC102".into()];
        both.accept.failed = vec!["FC100".into()];
        assert_eq!(
            save(&both),
            (NeedsYou, "2 blocks missing, 1 source failed".into())
        );
        let mut none_differ = accept_facts(Vec::new());
        none_differ.accept.missing = vec!["FC101".into()];
        none_differ.accept.failed = vec!["FC100".into()];
        assert_eq!(
            save(&none_differ),
            (NeedsYou, "1 block missing, 1 source failed".into())
        );
    }

    #[test]
    fn a_kept_block_is_shown_as_original_kept_not_to_decide() {
        use sclbench_cli::project::verify::accept::State as AcceptState;
        assert_eq!(
            AcceptState::Kept.label(),
            "original kept, not in the copy yet"
        );
        let kept = accept_facts(vec![accept_row("FC100", AcceptState::Kept, false)]);
        assert_eq!(kept.accept.undecided(), 0);
        assert_eq!(kept.accept.kept_not_written, 1);
        assert_eq!(
            save(&kept),
            (
                NeedsYou,
                "1 kept original not written yet: write into STEP 7 again".into()
            )
        );
        let two = accept_facts(vec![
            accept_row("FC100", AcceptState::Kept, false),
            accept_row("FC101", AcceptState::Kept, false),
        ]);
        assert_eq!(
            save(&two),
            (
                NeedsYou,
                "2 kept originals not written yet: write into STEP 7 again".into()
            )
        );
        let mut both = accept_facts(vec![
            accept_row("FC100", AcceptState::Kept, false),
            accept_row("DB200", AcceptState::Accepted, false),
        ]);
        assert_eq!(
            save(&both),
            (
                NeedsYou,
                "1 kept original not written yet: write into STEP 7 again".into()
            )
        );
        let mixed = accept_facts(vec![
            accept_row("FC100", AcceptState::Kept, false),
            accept_row("FC101", AcceptState::Kept, false),
            accept_row("DB200", AcceptState::ToDecide, false),
        ]);
        assert_eq!(
            save(&mixed),
            (
                NeedsYou,
                "1 block differs: compare and accept; 2 kept originals not written yet: write into STEP 7 again".into()
            )
        );
        // kept without a differing row still says it in step 6, and is done
        let mut equal = accept_facts(Vec::new());
        equal.accept.kept = 1;
        equal.accept.kept_not_written = 0;
        assert_eq!(
            save(&equal),
            (Done, "sources written, 1 original kept".into())
        );
        let mut accepted_equal =
            accept_facts(vec![accept_row("DB200", AcceptState::Accepted, false)]);
        accepted_equal.accept.kept = 1;
        accepted_equal.accept.kept_not_written = 0;
        assert_eq!(
            save(&accepted_equal),
            (Done, "sources written, 1 accepted, 1 original kept".into())
        );
        let _ = &mut both;
    }

    fn steps_detail(facts: &Facts, at: usize) -> String {
        steps(facts)[at].detail.clone()
    }
}
