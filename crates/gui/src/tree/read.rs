//! What the tree shows, read from the project: the S7 programs from the
//! stored STEP 7 tables ([`sclbench_s7p::S7Program`]), each tied to the
//! block folder the project view opened, and the sources of each.

use super::{BlockInfo, BlockKey, ProgramInfo, ProjectInfo, SourceInfo, SourceList};
use sclbench_cli::project::view::ProjectView;
use sclbench_s7p::{Project, S7Program};
use std::path::Path;

/// The names STEP 7 stores are in the code page of the PC that wrote them;
/// the command line reads folder names and sources as Windows-1251 too.
const ENCODING: &str = "windows-1251";

/// One block folder of the project view, as the tree needs it.
pub struct Folder {
    pub id: String,
    pub name: String,
    pub blocks: Vec<BlockInfo>,
}

/// One S7 program and what reading its sources gave.
pub struct Program {
    pub program: S7Program,
    pub sources: Result<Vec<SourceInfo>, String>,
}

/// The tree's data of `view`; `project` is the same project's tables, none
/// when they did not open again.
pub fn read(view: &ProjectView, project: Option<&Project>) -> ProjectInfo {
    let folders = folders(view);
    let programs = match project {
        Some(project) => (project.programs().into_iter())
            .map(|program| Program {
                sources: sources(project, &program),
                program,
            })
            .collect(),
        None => Vec::new(),
    };
    let name = (project.and_then(Project::file_name))
        .or_else(|| stem(&view.path))
        .unwrap_or_else(|| view.path.display().to_string());
    assemble(name, folders, programs)
}

fn folders(view: &ProjectView) -> Vec<Folder> {
    (view.programs.iter().enumerate())
        .map(|(program, p)| Folder {
            id: p.id().to_owned(),
            name: p.name.clone(),
            blocks: (p.entries().enumerate())
                .map(|(entry, e)| BlockInfo {
                    key: BlockKey { program, entry },
                    kind: e.kind,
                    name: e.name.clone(),
                    symbol: p.block_symbol(e),
                    language: e.language,
                })
                .collect(),
        })
        .collect()
}

fn sources(project: &Project, program: &S7Program) -> Result<Vec<SourceInfo>, String> {
    let sources = project.sources(program).map_err(|e| e.to_string())?;
    Ok(sources
        .into_iter()
        .map(|s| SourceInfo {
            name: text(&s.name),
            extension: s.extension(),
            path: s.path,
        })
        .collect())
}

/// The programs of `programs` with the folders each claims, then each
/// folder no program claims as a program of its own (an oracle run's copy
/// has no program table; a project may keep a folder its program lost).
pub fn assemble(name: String, folders: Vec<Folder>, programs: Vec<Program>) -> ProjectInfo {
    let mut folders: Vec<Option<Folder>> = folders.into_iter().map(Some).collect();
    let mut out = Vec::new();
    for Program { program, sources } in programs {
        let view = (program.blocks.as_ref()).and_then(|id| {
            folders
                .iter()
                .position(|f| f.as_ref().is_some_and(|f| &f.id == id))
        });
        let folder = view.and_then(|ix| folders[ix].take());
        let placement = (program.placement.as_ref()).map(|p| (text(&p.station), text(&p.cpu)));
        let sources = match (sources, &program.sources) {
            (_, None) => {
                SourceList::Missing("the store keeps no source folder for this program".into())
            }
            (Ok(list), Some(_)) => SourceList::Listed(list),
            (Err(error), Some(_)) => {
                SourceList::Missing(format!("the source folder does not read: {error}"))
            }
        };
        out.push(ProgramInfo {
            id: format!("s7-{}", program.id),
            name: text(&program.name),
            placement,
            view,
            blocks_name: (folder.as_ref()).map_or_else(|| "Blocks".into(), |f| f.name.clone()),
            blocks: folder.map(|f| f.blocks).unwrap_or_default(),
            sources,
        });
    }
    for (ix, folder) in folders.into_iter().enumerate() {
        let Some(folder) = folder else { continue };
        out.push(ProgramInfo {
            id: format!("bf-{}", folder.id),
            name: format!("Block folder {}", folder.id),
            placement: None,
            view: Some(ix),
            blocks_name: folder.name,
            blocks: folder.blocks,
            sources: SourceList::Missing(
                "no S7 program of the project claims this block folder, so it has no sources"
                    .into(),
            ),
        });
    }
    ProjectInfo {
        name,
        programs: out,
    }
}

fn text(bytes: &[u8]) -> String {
    let text = sclbench_awl::decode(bytes, ENCODING)
        .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned());
    text.replace('\0', "").trim().to_owned()
}

/// A source's text as the editor shows it.
pub fn source_text(project: &Project, source: &SourceInfo) -> Result<String, String> {
    let bytes = project
        .files
        .read(&source.path)
        .map_err(|e| e.to_string())?;
    Ok(sclbench_awl::decode(&bytes, ENCODING)
        .unwrap_or_else(|_| String::from_utf8_lossy(&bytes).into_owned()))
}

fn stem(path: &Path) -> Option<String> {
    Some(path.file_stem()?.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sclbench_cli::project::view::Language;
    use sclbench_s7p::{BlockType, Placement};
    use std::path::PathBuf;

    fn folder(program: usize, id: &str, names: &[&str]) -> Folder {
        Folder {
            id: id.into(),
            name: "Blocks".into(),
            blocks: (names.iter().enumerate())
                .map(|(entry, name)| BlockInfo {
                    key: BlockKey { program, entry },
                    kind: BlockType::Fc,
                    name: (*name).into(),
                    symbol: None,
                    language: Language::Scl,
                })
                .collect(),
        }
    }

    fn program(id: u32, blocks: Option<&str>, sources: bool) -> Program {
        Program {
            program: S7Program {
                id,
                name: format!("Program {id}").into_bytes(),
                blocks: blocks.map(str::to_owned),
                sources: sources.then(|| PathBuf::from(format!("s7asrcom/{id:08x}"))),
                placement: Some(Placement {
                    station: b"Station".to_vec(),
                    cpu: format!("CPU {id}").into_bytes(),
                }),
            },
            sources: Ok(Vec::new()),
        }
    }

    #[test]
    fn programs_take_their_folders_and_the_rest_stand_alone() {
        let folders = vec![
            folder(0, "0000000d", &["FC1"]),
            folder(1, "0000000e", &["FC2"]),
            folder(2, "00000015", &["FC3", "FC4"]),
        ];
        let programs = vec![
            program(7, Some("0000000d"), true),
            program(11, Some("00000015"), false),
            program(12, None, false),
        ];
        let info = assemble("Plant".into(), folders, programs);
        let shown: Vec<_> = (info.programs.iter())
            .map(|p| (p.id.as_str(), p.view, p.blocks.len()))
            .collect();
        assert_eq!(
            shown,
            [
                ("s7-7", Some(0), 1),
                ("s7-11", Some(2), 2),
                ("s7-12", None, 0),
                ("bf-0000000e", Some(1), 1),
            ]
        );
        assert_eq!(
            info.programs[1].placement,
            Some(("Station".into(), "CPU 11".into()))
        );
        assert!(matches!(&info.programs[0].sources, SourceList::Listed(l) if l.is_empty()));
        assert!(matches!(&info.programs[1].sources, SourceList::Missing(_)));
        assert!(matches!(&info.programs[3].sources, SourceList::Missing(_)));
    }

    #[test]
    fn a_source_folder_that_does_not_read_says_why() {
        let mut p = program(7, Some("00000001"), true);
        p.sources = Err("broken table".into());
        let info = assemble("P".into(), vec![folder(0, "00000001", &[])], vec![p]);
        let SourceList::Missing(why) = &info.programs[0].sources else {
            panic!("listed");
        };
        assert!(why.contains("broken table"), "{why}");
    }

    #[test]
    fn names_read_in_the_projects_code_page() {
        assert_eq!(text(b"Line \xc0\0\0  "), "Line \u{410}");
    }
}
