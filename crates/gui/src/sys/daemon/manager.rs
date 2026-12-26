//! Step 1 from SIMATIC Manager (the link spec, scenarios 1 and 2, sketch 2.1): the card offering the projects open in
//! the Manager, drawn from what s7daemon last said and from which project files are on disk, and
//! what a click on one opens. No window here: the card is a value, each answer has its test.

use super::status::Seen;
use crate::sys::text::beside;
use sclbench_link::{Hello, Program, Project, mismatch};
use std::path::{Path, PathBuf};

/// What a click on a project of the Manager opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// No project file beside the folder: one is made there, as for a folder chosen.
    Fresh { folder: PathBuf },
    /// The project file beside the folder was made before: it opens, nothing is imported.
    Exists { store: PathBuf },
    /// A working copy written from `sclb` (its sync folder's `s7sync.ini` says so): that opens.
    WorkingCopy { sclb: PathBuf },
}

/// What `q` opens, `exists` telling which files are there; none when the Manager gave no folder.
pub fn decide(q: &Project, exists: &dyn Fn(&Path) -> bool) -> Option<Kind> {
    let folder = PathBuf::from(q.path.as_deref()?);
    // a link to a project file that is gone (moved, another drive) is no link
    if let Some(sclb) = q.sclb.as_deref().map(PathBuf::from).filter(|s| exists(s)) {
        return Some(Kind::WorkingCopy { sclb });
    }
    let store = beside(&folder);
    Some(match exists(&store) {
        true => Kind::Exists { store },
        false => Kind::Fresh { folder },
    })
}

/// A project taken from SIMATIC Manager, for step 1 once it is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FromManager {
    /// The program selected in the Manager's tree.
    pub program: Option<Program>,
    /// A project file was made from it (not one opened that was there).
    pub made: bool,
}

/// One project of the Manager on the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Its place in the daemon's list, which the click hands back.
    pub index: usize,
    pub name: String,
    /// `D:\S7\Plant_A   program S7-Programm(1) (selected)`.
    pub place: String,
    /// What the click does; the last line why it cannot, when `ready` is false.
    pub lines: Vec<String>,
    pub ready: bool,
}

/// The card of the welcome screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Card {
    /// Nothing to take: why, and whether `Start s7daemon` can help.
    Grey { why: String, start: bool },
    /// The active project first, the others under it as `[use]`.
    Ready { first: Offer, others: Vec<Offer> },
}

const ONLINE: &str =
    "online view: the project file reads the project folder (offline blocks), not the CPU";

/// The welcome screen's card for `seen`; `ours` is this program's hello.
pub fn card(seen: &Seen, ours: &Hello, exists: &dyn Fn(&Path) -> bool) -> Card {
    let (projects, start) = match grey(seen, ours) {
        Ok(projects) => (projects, false),
        Err((why, start)) => return Card::Grey { why, start },
    };
    let mut offers: Vec<Offer> = (projects.iter().enumerate())
        .map(|(index, q)| offer(index, q, exists))
        .collect();
    // the Manager's active window first; the others keep the daemon's order
    if let Some(at) = projects.iter().position(|q| q.active) {
        let active = offers.remove(at);
        offers.insert(0, active);
    }
    let mut offers = offers.into_iter();
    match offers.next() {
        Some(first) => Card::Ready {
            first,
            others: offers.collect(),
        },
        None => Card::Grey {
            why: "SIMATIC Manager has no project open".into(),
            start,
        },
    }
}

/// The projects of `seen`, or why there are none to take.
fn grey<'a>(seen: &'a Seen, ours: &Hello) -> Result<&'a [Project], (String, bool)> {
    match seen {
        Seen::NotRunning { can_start } => Err(("s7daemon is not running".into(), *can_start)),
        Seen::Failed(why) => Err((format!("s7daemon does not answer: {why}"), false)),
        Seen::Other(theirs) => Err((mismatch(ours, theirs), false)),
        Seen::Up { projects, .. } if !projects.manager => {
            Err(("SIMATIC Manager is not open".into(), false))
        }
        Seen::Up { projects, .. } => Ok(&projects.projects),
    }
}

fn offer(index: usize, q: &Project, exists: &dyn Fn(&Path) -> bool) -> Offer {
    let mut place = q.path.clone().unwrap_or_default();
    if let Some(program) = &q.program {
        place = format!("{place}   program {} (selected)", program.name);
    }
    let mut lines = Vec::new();
    let kind = decide(q, exists);
    lines.push(match &kind {
        Some(Kind::Fresh { .. }) => "no project file yet: one will be made beside it".into(),
        Some(Kind::Exists { store }) => {
            format!("project file {} exists: opens it", store.display())
        }
        Some(Kind::WorkingCopy { sclb }) => format!(
            "this is the working copy {} written from {}: opens {}",
            q.name,
            file_name(sclb),
            file_name(sclb)
        ),
        None => "SIMATIC Manager's title names no folder for it: open it with Open STEP 7 \
                 project..."
            .into(),
    });
    if q.online && kind.is_some() {
        lines.push(ONLINE.into());
    }
    Offer {
        index,
        name: q.name.clone(),
        place: place.trim().to_owned(),
        lines,
        ready: kind.is_some(),
    }
}

/// The offers of step 1's "Offline project (optional)": every project of the Manager but this
/// project file's own original (`original`, its folder) and its working copies (linked to
/// `store`); none when the daemon has nothing to offer.
pub fn offline_offers(seen: &Seen, store: &Path, original: Option<&str>) -> Vec<Offer> {
    let Seen::Up { projects, .. } = seen else {
        return Vec::new();
    };
    let ours = |q: &Project| {
        let mine = |p: &Option<String>, here: &str| p.as_deref().is_some_and(|p| same(p, here));
        original.is_some_and(|o| mine(&q.path, o)) || mine(&q.sclb, &store.to_string_lossy())
    };
    (projects.projects.iter().enumerate())
        .filter(|(_, q)| q.path.is_some() && !ours(q))
        .map(|(index, q)| {
            let mut lines = vec![format!(
                "imports {} as the offline project: compared with this upload block by block",
                q.path.as_deref().unwrap_or_default()
            )];
            if q.online {
                lines.push(ONLINE.into());
            }
            Offer {
                index,
                name: q.name.clone(),
                place: q.path.clone().unwrap_or_default(),
                lines,
                ready: true,
            }
        })
        .collect()
}

/// The program of the project view the Manager's selection is in: by its name, and of several
/// so named by the station or CPU above it (`programs`: name and placement, the tree's order).
pub fn pick_program(
    programs: &[(String, Option<(String, String)>)],
    want: &Program,
) -> Option<usize> {
    let named: Vec<usize> = (programs.iter().enumerate())
        .filter(|(_, (name, _))| name.trim() == want.name.trim())
        .map(|(i, _)| i)
        .collect();
    match named.as_slice() {
        [only] => Some(*only),
        _ => named.into_iter().find(|&i| {
            programs[i]
                .1
                .as_ref()
                .is_some_and(|(station, cpu)| *station == want.parent || *cpu == want.parent)
        }),
    }
}

/// Windows paths: case and separators do not count.
pub fn same(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(a) == norm(b)
}

fn file_name(path: &Path) -> String {
    // a path of the daemon is Windows' own: its last part after either separator
    let text = path.to_string_lossy();
    text.rsplit(['\\', '/']).next().unwrap_or(&text).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_link::{DAEMON, GUI, Projects};

    fn card_of(seen: &Seen, exists: &dyn Fn(&Path) -> bool) -> Card {
        card(seen, &Hello::new(GUI, "0.3.0", 0), exists)
    }

    fn project(name: &str, active: bool) -> Project {
        Project {
            name: name.into(),
            path: Some(format!("/s7/{name}")),
            active,
            quiet: true,
            ..Project::default()
        }
    }

    fn up(projects: Vec<Project>) -> Seen {
        Seen::Up {
            hello: Hello::new(DAEMON, "0.3.0", 0),
            projects: Projects {
                manager: true,
                projects,
                running: None,
            },
        }
    }

    /// The files on disk in each case.
    fn on_disk(files: &'static [&'static str]) -> impl Fn(&Path) -> bool {
        move |p: &Path| files.iter().any(|f| Path::new(f) == p)
    }

    #[test]
    fn each_project_its_plan() {
        let fresh = project("Plant_A", true);
        let mut copy = project("Plant_A_R", true);
        copy.sclb = Some("/s7/Plant_A.sclb".into());
        let mut nameless = project("Plant_X", true);
        nameless.path = None;
        let table: [(&Project, &[&str], Option<Kind>); 6] = [
            // no project file yet: one beside the folder
            (
                &fresh,
                &[],
                Some(Kind::Fresh {
                    folder: "/s7/Plant_A".into(),
                }),
            ),
            // made before: opens it
            (
                &fresh,
                &["/s7/Plant_A.sclb"],
                Some(Kind::Exists {
                    store: "/s7/Plant_A.sclb".into(),
                }),
            ),
            // a working copy: the project file it was written from
            (
                &copy,
                &["/s7/Plant_A.sclb"],
                Some(Kind::WorkingCopy {
                    sclb: "/s7/Plant_A.sclb".into(),
                }),
            ),
            // ... and its own project file is not what it opens
            (
                &copy,
                &["/s7/Plant_A.sclb", "/s7/Plant_A_R.sclb"],
                Some(Kind::WorkingCopy {
                    sclb: "/s7/Plant_A.sclb".into(),
                }),
            ),
            // a link to a file gone is no link
            (
                &copy,
                &[],
                Some(Kind::Fresh {
                    folder: "/s7/Plant_A_R".into(),
                }),
            ),
            (&nameless, &[], None),
        ];
        for (q, files, kind) in table {
            assert_eq!(decide(q, &on_disk(files)), kind, "{} {files:?}", q.name);
        }
    }

    #[test]
    fn each_answer_its_card() {
        let mut a = project("Plant_A", true);
        a.program = Some(Program {
            name: "S7-Programm(1)".into(),
            parent: "CPU 315-2 DP".into(),
        });
        let none: &[&str] = &[];
        let Card::Ready { first, others } = card_of(&up(vec![a.clone()]), &on_disk(none)) else {
            panic!("not ready")
        };
        assert_eq!(first.name, "Plant_A");
        assert_eq!(
            first.place,
            "/s7/Plant_A   program S7-Programm(1) (selected)"
        );
        assert_eq!(
            first.lines,
            ["no project file yet: one will be made beside it"]
        );
        assert!(first.ready && others.is_empty());

        let made = on_disk(&["/s7/Plant_A.sclb"]);
        let Card::Ready { first, .. } = card_of(&up(vec![a.clone()]), &made) else {
            panic!("not ready")
        };
        assert_eq!(
            first.lines,
            ["project file /s7/Plant_A.sclb exists: opens it"]
        );

        let mut copy = project("Plant_A_R", true);
        copy.sclb = Some("/s7/Plant_A.sclb".into());
        let Card::Ready { first, .. } = card_of(&up(vec![copy]), &made) else {
            panic!("not ready")
        };
        assert_eq!(
            first.lines,
            ["this is the working copy Plant_A_R written from Plant_A.sclb: opens Plant_A.sclb"]
        );

        let mut online = a.clone();
        online.online = true;
        let Card::Ready { first, .. } = card_of(&up(vec![online]), &on_disk(none)) else {
            panic!("not ready")
        };
        assert_eq!(first.lines[1], ONLINE);

        // two projects: the active one first, whatever the daemon's order
        let b = project("Plant_B", false);
        a.active = false;
        let mut c = project("Plant_C", true);
        c.path = None;
        let Card::Ready { first, others } = card_of(&up(vec![a, b, c]), &on_disk(none)) else {
            panic!("not ready")
        };
        assert_eq!((first.index, first.name.as_str()), (2, "Plant_C"));
        assert!(!first.ready);
        assert!(first.lines[0].starts_with("SIMATIC Manager's title names no folder"));
        let rest: Vec<_> = others.iter().map(|o| (o.index, o.name.as_str())).collect();
        assert_eq!(rest, [(0, "Plant_A"), (1, "Plant_B")]);
    }

    #[test]
    fn greyed_with_the_reason() {
        let none = on_disk(&[]);
        let table = [
            (
                Seen::NotRunning { can_start: true },
                "s7daemon is not running",
                true,
            ),
            (
                Seen::NotRunning { can_start: false },
                "s7daemon is not running",
                false,
            ),
            (
                Seen::Failed("the connection was closed".into()),
                "s7daemon does not answer: the connection was closed",
                false,
            ),
            (
                Seen::Up {
                    hello: Hello::new(DAEMON, "0.3.0", 0),
                    projects: Projects::default(),
                },
                "SIMATIC Manager is not open",
                false,
            ),
            (up(Vec::new()), "SIMATIC Manager has no project open", false),
        ];
        for (seen, why, start) in table {
            assert_eq!(
                card_of(&seen, &none),
                Card::Grey {
                    why: why.into(),
                    start
                },
                "{seen:?}"
            );
        }
        let other = Hello {
            proto: 0,
            ..Hello::new(DAEMON, "0.2", 0)
        };
        let Card::Grey { why, start } = card_of(&Seen::Other(other), &none) else {
            panic!("not grey")
        };
        assert!(why.contains("update both from one pack"), "{why}");
        assert!(!start);
    }

    #[test]
    fn offline_offers_leave_out_this_project() {
        let mut copy = project("Plant_A_R", false);
        copy.sclb = Some("/s7/Plant_A.sclb".into());
        let mut off = project("Plant_A_off", true);
        off.online = true;
        let seen = up(vec![project("Plant_A", false), copy, off]);
        let offers = offline_offers(&seen, Path::new("/s7/Plant_A.sclb"), Some("/S7/plant_a/"));
        let names: Vec<_> = offers.iter().map(|o| (o.index, o.name.as_str())).collect();
        assert_eq!(names, [(2, "Plant_A_off")]);
        assert_eq!(offers[0].lines[1], ONLINE);
        assert!(
            offline_offers(&Seen::NotRunning { can_start: true }, Path::new("/x"), None).is_empty()
        );
    }

    #[test]
    fn the_selected_program_by_name_then_place() {
        let at = |station: &str, cpu: &str| Some((station.to_owned(), cpu.to_owned()));
        let programs = [
            (
                "S7-Programm(1)".to_owned(),
                at("SIMATIC 300(1)", "CPU 315-2 DP"),
            ),
            (
                "S7-Programm(1)".to_owned(),
                at("SIMATIC 400(1)", "CPU 416-2"),
            ),
            ("Lager".to_owned(), None),
        ];
        let want = |name: &str, parent: &str| Program {
            name: name.into(),
            parent: parent.into(),
        };
        let table = [
            (want("Lager", ""), Some(2)),
            (want("S7-Programm(1)", "CPU 416-2"), Some(1)),
            (want("S7-Programm(1)", "SIMATIC 300(1)"), Some(0)),
            (want("S7-Programm(1)", "elsewhere"), None),
            (want("Missing", "CPU 416-2"), None),
        ];
        for (program, ix) in table {
            assert_eq!(pick_program(&programs, &program), ix, "{program:?}");
        }
    }
}
