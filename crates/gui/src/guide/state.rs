//! The state of each step from plain facts: what the project file's status
//! says, how far the reconstruction is, which command of the guide is going.

use super::{JobKind, Standing, Step, StepId};
use crate::sys::text::plural;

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
}

/// The six steps as they stand.
pub fn steps(facts: &Facts) -> Vec<Step> {
    StepId::ALL
        .iter()
        .map(|&id| {
            let (standing, detail) = match id {
                StepId::Project => project(facts),
                StepId::Symbols => symbols(facts),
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

fn symbols(f: &Facts) -> (Standing, String) {
    if f.job == Some(JobKind::Io) {
        return (Standing::Running, "reading the IO list".into());
    }
    if f.job == Some(JobKind::Docs) {
        return (Standing::Running, "keeping the documents".into());
    }
    if !f.project_file {
        return (Standing::Blocked, NEEDS_FILE.into());
    }
    match f.symbols {
        None => (Standing::Running, "reading the project file".into()),
        Some(symbols) if symbols > 0 || f.io_lists > 0 || f.documents > 0 => {
            let table = match symbols {
                0 => "no symbol table".to_owned(),
                n => plural(n, "named symbol"),
            };
            let lists = match f.io_lists {
                0 => String::new(),
                n => format!(", {}", plural(n, "IO list")),
            };
            let docs = match f.documents {
                0 => String::new(),
                n => format!(", {}", plural(n, "document")),
            };
            (Standing::Done, format!("{table}{lists}{docs}"))
        }
        Some(_) => (
            Standing::NeedsYou,
            "optional: no symbol table; an IO list helps the names".into(),
        ),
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
    if f.built {
        (Standing::Done, "sources written".into())
    } else {
        (Standing::NeedsYou, "write the sources for STEP 7".into())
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

    fn steps_detail(facts: &Facts, at: usize) -> String {
        steps(facts)[at].detail.clone()
    }
}
