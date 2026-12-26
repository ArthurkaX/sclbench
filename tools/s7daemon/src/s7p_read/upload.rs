//! A prepared upload project on disk (a STEP 7 project folder with its `.s7p`), read-only:
//! which folder a picked `.s7p` belongs to, which S7 program holds its blocks, and the target
//! the quick window hands the tray to compare and take from (`upload =` in `s7sync.ini`).

use super::{ProgramBlocks, program_blocks};
use crate::desktop::selection::ProgramRef;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One S7 program of the upload with its Blocks folder and how many blocks it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadProgram {
    pub program: ProgramRef,
    /// The program's Blocks folder id in the upload project.
    pub folder: Option<String>,
    pub blocks: usize,
}

impl UploadProgram {
    /// The chooser row: name, CPU (when known), folder id and the number of blocks.
    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if !self.program.parent.is_empty() {
            parts.push(self.program.parent.clone());
        }
        if let Some(folder) = &self.folder {
            parts.push(folder.clone());
        }
        parts.push(format!(
            "{} block{}",
            self.blocks,
            if self.blocks == 1 { "" } else { "s" }
        ));
        format!("{} ({})", self.program.name, parts.join(", "))
    }
}

/// What the upload programs say for a project program: one matched or chosen from the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadPick {
    Ready(UploadProgram),
    Choose(Vec<UploadProgram>),
}

/// Whether `dir` is a STEP 7 project folder (it holds a `.s7p`).
pub fn is_upload_project(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("s7p"))
        })
    })
}

/// The upload project folder of a picked `.s7p` (the file's folder) or of a picked folder
/// (itself, when it holds a `.s7p`).
pub fn upload_folder_of(picked: &Path) -> Result<PathBuf, String> {
    if picked.is_dir() {
        if is_upload_project(picked) {
            return Ok(picked.to_path_buf());
        }
        return Err(format!(
            "{} holds no .s7p: not a STEP 7 project folder",
            picked.display()
        ));
    }
    if picked.is_file()
        && picked
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("s7p"))
    {
        let parent = picked
            .parent()
            .ok_or_else(|| format!("{} names no folder", picked.display()))?;
        if is_upload_project(parent) {
            return Ok(parent.to_path_buf());
        }
        return Err(format!(
            "{} holds no .s7p: not a STEP 7 project folder",
            parent.display()
        ));
    }
    Err(format!(
        "{} is not a STEP 7 project (.s7p)",
        picked.display()
    ))
}

/// The programs of the upload folder that hold blocks (a program without a Blocks folder or
/// with none is left out).
pub fn block_programs(programs: Vec<ProgramBlocks>) -> Vec<UploadProgram> {
    programs
        .into_iter()
        .filter_map(|p| {
            let blocks = p.blocks?;
            let count = blocks.len();
            (count > 0).then_some(UploadProgram {
                program: p.program,
                folder: p.folder,
                blocks: count,
            })
        })
        .collect()
}

/// Every S7 program of the upload folder `dir` that holds blocks.
pub fn upload_programs(dir: &Path) -> Result<Vec<UploadProgram>, String> {
    if !is_upload_project(dir) {
        return Err(format!(
            "{} holds no .s7p: not a STEP 7 project folder",
            dir.display()
        ));
    }
    let programs = block_programs(program_blocks(dir)?);
    if programs.is_empty() {
        return Err(format!(
            "{} has no blocks in any S7 program: nothing to compare",
            dir.display()
        ));
    }
    Ok(programs)
}

/// Chooses the upload program for `project_program`: the only one, or the one named like the
/// project's program (then on the same CPU); otherwise the list to choose from.
pub fn pick_upload_program(
    project_program: &ProgramRef,
    programs: Vec<UploadProgram>,
) -> UploadPick {
    if programs.len() == 1 {
        return UploadPick::Ready(programs.into_iter().next().unwrap_or_default());
    }
    let named: Vec<&UploadProgram> = programs
        .iter()
        .filter(|p| p.program.name.eq_ignore_ascii_case(&project_program.name))
        .collect();
    if named.len() == 1 {
        return UploadPick::Ready(named[0].clone());
    }
    if named.len() > 1 {
        let same_parent: Vec<&UploadProgram> = named
            .iter()
            .filter(|p| {
                p.program
                    .parent
                    .eq_ignore_ascii_case(&project_program.parent)
            })
            .copied()
            .collect();
        if same_parent.len() == 1 {
            return UploadPick::Ready(same_parent[0].clone());
        }
    }
    UploadPick::Choose(programs)
}

/// The upload program choice for a picked upload folder: resolves the project's program (the
/// window's selection when given, else its only program with blocks) and then the upload's.
pub struct ResolvedUpload {
    pub project_program: ProgramRef,
    pub pick: UploadPick,
}

pub fn resolve_upload_target(
    project_dir: &Path,
    project_program: Option<&ProgramRef>,
    upload: &Path,
) -> Result<ResolvedUpload, String> {
    let project_program = match project_program {
        Some(p) => p.clone(),
        None => project_program_with_blocks(project_dir)?,
    };
    let programs = upload_programs(upload)?;
    let pick = pick_upload_program(&project_program, programs);
    Ok(ResolvedUpload {
        project_program,
        pick,
    })
}

/// Every S7 program of the project `dir` that holds blocks, in project order.
pub fn project_programs(dir: &Path) -> Result<Vec<UploadProgram>, String> {
    Ok(block_programs(program_blocks(dir)?))
}

fn project_program_with_blocks(project_dir: &Path) -> Result<ProgramRef, String> {
    match project_programs(project_dir)?.as_slice() {
        [one] => Ok(one.program.clone()),
        [] => Err("the project has no S7 program with blocks".into()),
        _ => Err(
            "the project has several S7 programs: select the block in one of them in STEP 7".into(),
        ),
    }
}

/// A chosen upload target as the quick window hands it to the tray (`WM_CHOOSE`'s message and
/// `WM_ONLINE_UPLOAD`): both program refs, the upload folder and its chosen program's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadChoice {
    pub upload: String,
    pub folder: Option<String>,
    pub program: String,
    pub parent: String,
    pub project_program: String,
    pub project_parent: String,
}

impl UploadChoice {
    pub fn new(
        upload: &Path,
        project_program: &ProgramRef,
        upload_program: &UploadProgram,
    ) -> Self {
        Self {
            upload: upload.display().to_string(),
            folder: upload_program.folder.clone(),
            program: upload_program.program.name.clone(),
            parent: upload_program.program.parent.clone(),
            project_program: project_program.name.clone(),
            project_parent: project_program.parent.clone(),
        }
    }

    pub fn encode(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|e| format!("upload choice: {e}"))
    }

    pub fn decode(text: &str) -> Result<Self, String> {
        serde_json::from_str(text.trim()).map_err(|e| format!("upload choice: {e}"))
    }

    pub fn upload_path(&self) -> PathBuf {
        PathBuf::from(&self.upload)
    }

    pub fn upload_program(&self) -> ProgramRef {
        ProgramRef {
            name: self.program.clone(),
            parent: self.parent.clone(),
        }
    }

    pub fn project_program(&self) -> ProgramRef {
        ProgramRef {
            name: self.project_program.clone(),
            parent: self.project_parent.clone(),
        }
    }
}

impl Default for UploadProgram {
    fn default() -> Self {
        Self {
            program: ProgramRef {
                name: String::new(),
                parent: String::new(),
            },
            folder: None,
            blocks: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(name: &str, parent: &str, folder: &str, blocks: usize) -> UploadProgram {
        UploadProgram {
            program: ProgramRef {
                name: name.into(),
                parent: parent.into(),
            },
            folder: Some(folder.into()),
            blocks,
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "s7daemon-upload-test-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_picked_s7p_or_its_folder_resolves_to_the_project_folder() {
        let root = temp("folder");
        let project = root.join("upl_PLC1");
        std::fs::create_dir_all(&project).unwrap();
        let s7p = project.join("upl_PLC1.s7p");
        std::fs::write(&s7p, b"project").unwrap();
        assert_eq!(upload_folder_of(&s7p).unwrap(), project);
        assert_eq!(upload_folder_of(&project).unwrap(), project);
        assert!(upload_folder_of(&root).is_err());
        assert!(upload_folder_of(&root.join("missing.s7p")).is_err());
        let txt = root.join("file.txt");
        std::fs::write(&txt, b"x").unwrap();
        assert!(upload_folder_of(&txt).is_err());
        assert_eq!(crate::util::folder_name(&project), "upl_PLC1");
        assert_eq!(
            crate::util::folder_name(Path::new(r"C:\S7Case\upl_PLC1")),
            "upl_PLC1"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn upload_programs_only_count_programs_with_blocks() {
        let p = |name: &str, n: Option<usize>, folder: Option<&str>| ProgramBlocks {
            program: ProgramRef {
                name: name.into(),
                parent: "CPU1".into(),
            },
            station: String::new(),
            cpu: "CPU1".into(),
            blocks: n.map(|n| {
                (0..n)
                    .map(|i| crate::step7::BlockInfo {
                        name: format!("FC{i}"),
                        is_scl: false,
                        language: None,
                        family: String::new(),
                        author: String::new(),
                        version: String::new(),
                    })
                    .collect()
            }),
            folder: folder.map(str::to_string),
            has_sources: false,
        };
        let got = block_programs(vec![
            p("Empty", Some(0), Some("1")),
            p("NoFolder", None, None),
            p("Full", Some(2), Some("2")),
            p("One", Some(1), Some("3")),
        ]);
        assert_eq!(
            got,
            vec![
                program("Full", "CPU1", "2", 2),
                program("One", "CPU1", "3", 1)
            ]
        );
    }

    #[test]
    fn one_program_or_the_name_matches_and_the_rest_asks() {
        let project = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let only = vec![program("Other", "CPU 2", "1", 5)];
        assert_eq!(
            pick_upload_program(&project, only.clone()),
            UploadPick::Ready(only[0].clone())
        );
        let two = vec![
            program("S7 Program", "CPU 2", "1", 5),
            program("Other", "CPU 1", "2", 6),
        ];
        assert_eq!(
            pick_upload_program(&project, two.clone()),
            UploadPick::Ready(two[0].clone())
        );
        let same_name_two_cpus = vec![
            program("S7 Program", "CPU 1", "1", 5),
            program("S7 Program", "CPU 2", "2", 6),
        ];
        assert_eq!(
            pick_upload_program(&project, same_name_two_cpus.clone()),
            UploadPick::Ready(same_name_two_cpus[0].clone())
        );
        let none_named = vec![
            program("Other", "CPU 1", "1", 5),
            program("Third", "CPU 2", "2", 6),
        ];
        assert_eq!(
            pick_upload_program(&project, none_named.clone()),
            UploadPick::Choose(none_named)
        );
        let same_name_same_parent = vec![
            program("S7 Program", "CPU 1", "1", 5),
            program("S7 Program", "CPU 1", "2", 6),
        ];
        assert_eq!(
            pick_upload_program(&project, same_name_same_parent.clone()),
            UploadPick::Choose(same_name_same_parent)
        );
    }

    #[test]
    fn the_choice_round_trips_through_json_and_its_words() {
        let project_program = ProgramRef {
            name: "S7 Program".into(),
            parent: "CPU 1".into(),
        };
        let up = program("S7 Program", "CPU 1", "00000002", 12);
        assert_eq!(up.label(), "S7 Program (CPU 1, 00000002, 12 blocks)");
        let choice = UploadChoice::new(Path::new(r"C:\S7Case\upl_PLC1"), &project_program, &up);
        let text = choice.encode().unwrap();
        assert_eq!(UploadChoice::decode(&text), Ok(choice));
        let decoded = UploadChoice::decode(&text).unwrap();
        assert_eq!(decoded.upload_path(), PathBuf::from(r"C:\S7Case\upl_PLC1"));
        assert_eq!(decoded.upload_program(), up.program);
        assert_eq!(decoded.project_program(), project_program);
        assert!(UploadChoice::decode("not json").is_err());
    }
}
