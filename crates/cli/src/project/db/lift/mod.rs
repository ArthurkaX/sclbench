//! `sclbench project lift`: FCs and FBs compiled from S7-SCL lifted back to
//! SCL source (`sclbench_lift`), one block to stdout or every FC and FB of
//! the selection into a directory with a status line per block.

pub mod check;
use super::super::core::{
    interfaces::{declaration_texts, udt_texts_for_project_many},
    subblocks::{code_subblock, network_table},
};
use super::code::{
    program::Program,
    struct_actuals::{MemberName, formal_member_names, formal_views},
};
use crate::exit::Failure;
use sclbench_mc7::{DecodedCode, Interface};
use sclbench_s7p::{Block, BlockType, Language};
use std::{collections::BTreeMap, path::Path};

pub fn run(
    project: &Path,
    folder: Option<&str>,
    names_from: &[String],
    block: Option<&str>,
    out: Option<&Path>,
    report: Option<&Path>,
    model_report: Option<&Path>,
) -> Result<(), Failure> {
    let p = super::super::open(project)?;
    // Block numbers repeat across programs: FC1 of one would print, or
    // overwrite the file of, FC1 of another. Empty live folders are not
    // programs to choose between.
    let folder = super::super::program_id(&p, folder)?;
    let folder = Some(folder.as_str());
    let (blocks, applied) = super::super::named_blocks_in_used(&p, folder, names_from)?;
    if let Some(applied) = &applied {
        applied.print_pairs(|name| block.is_none_or(|block| name.eq_ignore_ascii_case(block)));
    }
    let udts = udt_texts_for_project_many(&p, folder, names_from)?;
    let names = super::super::program_names(project, &p, folder)?;
    let texts = declaration_texts(&blocks, &udts);
    let program = Program::new(&blocks, &udts, &texts, &names);
    let mut report = report.map(Report::create).transpose()?;
    let mut model = model_report.map(ModelReport::create).transpose()?;
    match (block, out) {
        (Some(name), None) => {
            let b = super::super::find_block(&blocks, name)
                .ok_or_else(|| Failure::input("block not found"))?;
            let lifted = lift_ast(b, &program);
            if let Some(report) = &mut report {
                report.line(b, &program, &lifted)?;
            }
            if let Some(model) = &mut model {
                model.line(b, &program)?;
            }
            match lifted {
                Ok(block) => out!("{block}"),
                Err(reason) => Err(Failure::unsupported(format!("{name}: {reason}"))),
            }
        }
        (None, Some(dir)) => lift_all(&program, dir, report.as_mut(), model.as_mut()),
        (Some(name), Some(dir)) => lift_one(&program, name, dir, report.as_mut(), model.as_mut()),
        (None, None) => Err(Failure::input(
            "give a block, or --out DIR to lift every FC and FB",
        )),
    }
}

/// Every FC and FB into `dir/FCn.scl`, `dir/FBn.scl`; a line per block
/// says what became of it.
/// `dir` must be empty or new: a file left by an earlier run would read as
/// a block this run lifted.
fn lift_all(
    program: &Program<'_>,
    dir: &Path,
    mut report: Option<&mut Report>,
    mut model: Option<&mut ModelReport>,
) -> Result<(), Failure> {
    let failure = |error: std::io::Error| Failure::input(format!("{}: {error}", dir.display()));
    std::fs::create_dir_all(dir).map_err(failure)?;
    if std::fs::read_dir(dir).map_err(failure)?.next().is_some() {
        return Err(Failure::input(format!(
            "{}: not empty; lift into an empty or new directory",
            dir.display()
        )));
    }
    let mut lifted = 0;
    let mut refused = 0;
    let targets = program.code_blocks().collect::<Vec<_>>();
    for (b, result) in targets.iter().zip(lift_each(&targets, program)) {
        let name = format!("{}{}", b.kind, b.number);
        if let Some(report) = &mut report {
            report.line(b, program, &result)?;
        }
        if let Some(model) = &mut model {
            model.line(b, program)?;
        }
        match result {
            Ok(block) => {
                let path = dir.join(format!("{name}.scl"));
                std::fs::write(&path, block.to_string())
                    .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
                lifted += 1;
                outln!("{name}\tlifted")?;
            }
            Err(reason) => {
                refused += 1;
                outln!("{name}\tunsupported\t{reason}")?;
            }
        }
    }
    outln!("total\t{lifted} lifted\t{refused} unsupported")
}

/// Block `name` alone into `dir/FCn.scl`, `dir/FBn.scl`, with its one status
/// line: the form of `--out` for one block, for a script that lifts a few.
fn lift_one(
    program: &Program<'_>,
    name: &str,
    dir: &Path,
    mut report: Option<&mut Report>,
    mut model: Option<&mut ModelReport>,
) -> Result<(), Failure> {
    let b = program
        .block_called(name)
        .ok_or_else(|| Failure::input(format!("{name}: no such block")))?;
    let failure = |error: std::io::Error| Failure::input(format!("{}: {error}", dir.display()));
    std::fs::create_dir_all(dir).map_err(failure)?;
    let entry = format!("{}{}", b.kind, b.number);
    // a file of an earlier run is no block this run lifted: it goes, and a
    // refusal leaves none
    let path = dir.join(format!("{entry}.scl"));
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(failure(error));
        }
        _ => {}
    }
    let lifted = lift_ast(b, program);
    if let Some(report) = &mut report {
        report.line(b, program, &lifted)?;
    }
    if let Some(model) = &mut model {
        model.line(b, program)?;
    }
    match lifted {
        Ok(block) => {
            std::fs::write(&path, block.to_string())
                .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
            outln!("{entry}\tlifted")?;
            outln!("total\t1 lifted\t0 unsupported")?;
            Ok(())
        }
        Err(reason) => {
            outln!("{entry}\tunsupported\t{reason}")?;
            outln!("total\t0 lifted\t1 unsupported")
        }
    }
}

/// Each of `blocks` lifted, in their order, on as many threads as the
/// machine has: the blocks are independent, and a project of a few
/// hundred took minutes on one.
pub(in crate::project) fn lift_each(
    blocks: &[&Block],
    program: &Program<'_>,
) -> Vec<Result<sclbench_lift::Block, Refusal>> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(blocks.len())
        .max(1);
    let next = AtomicUsize::new(0);
    let mut results = (0..blocks.len()).map(|_| None).collect::<Vec<_>>();
    std::thread::scope(|scope| {
        let workers = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(b) = blocks.get(at) else {
                            return done;
                        };
                        done.push((at, lift_ast(b, program)));
                    }
                })
            })
            .collect::<Vec<_>>();
        for worker in workers {
            // A panic in the lifter is a broken invariant: it goes on
            // as it would have on one thread.
            let done = worker
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            for (at, result) in done {
                results[at] = Some(result);
            }
        }
    });
    // Every index below the length was taken by one worker.
    results
        .into_iter()
        .map(|result| result.expect("every block lifted"))
        .collect()
}

/// FC or FB `b` lifted, before it is printed, or why it is not. The FCs
/// it calls and the FBs it instantiates come from the same selection.
///
/// A block not marked SCL is still tried: it can be SCL's output saved from
/// the STL editor or an upload from a CPU, where the language flag is not
/// SCL. It is kept when its lifted body has statements, the code's SCL
/// evidence; a body that is empty proves nothing and is refused as
/// [`Refusal::NotScl`], as is a block not marked SCL that does not lift.
pub(in crate::project) fn lift_ast(
    b: &Block,
    program: &Program<'_>,
) -> Result<sclbench_lift::Block, Refusal> {
    let lifted = lift_checked(b, program).map_err(|cause| not_scl(b.language, cause))?;
    if b.language != Language::Scl && lifted.body.is_empty() {
        return Err(Refusal::NotScl {
            language: b.language,
        });
    }
    Ok(lifted)
}

/// `cause` as the answer for a block written in `language`.
fn not_scl(language: Language, cause: Refusal) -> Refusal {
    match language {
        Language::Scl => cause,
        language => Refusal::NotScl { language },
    }
}

fn lift_checked(b: &Block, program: &Program<'_>) -> Result<sclbench_lift::Block, Refusal> {
    let s = code_subblock(b).ok_or(Refusal::Block("block has no code subblock"))?;
    let mut interface = program.declared_interface(b, s);
    let mut lifted = lift_with(b, &interface, program)?;
    let renames = formal_member_names(&lifted, &interface, program);
    if !renames.is_empty() {
        for rename in &renames {
            interface.rename_member(&rename.root, &rename.position, &rename.name);
        }
        lifted = lift_with(b, &interface, program)?;
    }
    formal_views(&mut lifted, &interface, program);
    comment(&mut lifted, b, program, &renames);
    Ok(lifted)
}

/// The names the members of `b`'s STRUCTs take from the formals they are
/// passed to whole ([`formal_member_names`]); none when `b` does not lift.
pub(in crate::project) fn formal_names(b: &Block, program: &Program<'_>) -> Vec<MemberName> {
    let Some(s) = code_subblock(b) else {
        return Vec::new();
    };
    let interface = program.declared_interface(b, s);
    lift_with(b, &interface, program)
        .map(|lifted| formal_member_names(&lifted, &interface, program))
        .unwrap_or_default()
}

/// Block `b` decoded against `interface` and lifted once.
fn lift_with(
    b: &Block,
    interface: &Interface,
    program: &Program<'_>,
) -> Result<sclbench_lift::Block, Refusal> {
    let entry = match b.kind {
        BlockType::Fc => sclbench_lift::lift_fc,
        BlockType::Fb => sclbench_lift::lift_fb,
        _ => return Err(Refusal::Block("only FCs and FBs are lifted")),
    };
    let number =
        u16::try_from(b.number).map_err(|_| Refusal::Block("block number out of range"))?;
    let machine = decode(b, interface)?;
    entry(number, &machine, interface, program).map_err(Refusal::Lifter)
}

/// The machine code of `b` as the lifter reads it, and its interface.
fn decoded(b: &Block, program: &Program<'_>) -> Result<(DecodedCode, Interface), Refusal> {
    let s = code_subblock(b).ok_or(Refusal::Block("block has no code subblock"))?;
    let interface = program.declared_interface(b, s);
    Ok((decode(b, &interface)?, interface))
}

/// The machine code of `b` decoded against `interface`.
fn decode(b: &Block, interface: &Interface) -> Result<DecodedCode, Refusal> {
    let s = code_subblock(b).ok_or(Refusal::Block("block has no code subblock"))?;
    let table = network_table(b, s);
    Ok(sclbench_mc7::decode_machine(
        &s.code,
        interface,
        table.as_ref(),
    ))
}

/// `--report FILE`: a JSON line per block with what the lifter read of
/// `Scl_CreateDebugInfo` (`verdict`, the `signs` it rests on, by offset)
/// and whether the lifted source says the option (`pragma`, null when not
/// lifted), and where the jumps of the body's templates differ from the
/// code's when that refused the block (`jumps`, null otherwise). Scripts tabulate the signs
/// against the options of oracle sources; the lifted text does not change.
struct Report {
    path: std::path::PathBuf,
    file: std::io::BufWriter<std::fs::File>,
}

impl Report {
    fn create(path: &Path) -> Result<Report, Failure> {
        let file = std::fs::File::create(path)
            .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
        Ok(Report {
            path: path.to_owned(),
            file: std::io::BufWriter::new(file),
        })
    }

    fn line(
        &mut self,
        b: &Block,
        program: &Program<'_>,
        lifted: &Result<sclbench_lift::Block, Refusal>,
    ) -> Result<(), Failure> {
        use std::io::Write;
        let evidence = decoded(b, program)
            .ok()
            .map(|(machine, iface)| sclbench_lift::debug_evidence(&machine, &iface));
        // The lifter's own signs have no offset: they are read of the body.
        let lifter_signs = lifted.iter().flat_map(|block| &block.debug_signs);
        let signs = evidence
            .iter()
            .flat_map(|e| &e.signs)
            .map(|found| serde_json::json!({"sign": found.sign.name(), "offset": found.offset}))
            .chain(
                lifter_signs.map(|sign| serde_json::json!({"sign": sign.name(), "offset": null})),
            );
        let line = serde_json::json!({
            "block": format!("{}{}", b.kind, b.number),
            "status": if lifted.is_ok() { "lifted" } else { "unsupported" },
            "verdict": evidence.as_ref().map(|e| verdict_name(e.verdict)),
            "signs": signs.collect::<Vec<_>>(),
            "pragma": lifted.as_ref().ok().map(|block| block.options.debug_info),
            "jumps": match lifted {
                Err(Refusal::Lifter(sclbench_lift::Unsupported {
                    reason: sclbench_lift::Reason::Jumps { detail },
                    ..
                })) => Some(detail.as_str()),
                _ => None,
            },
        });
        writeln!(self.file, "{line}")
            .map_err(|error| Failure::input(format!("{}: {error}", self.path.display())))
    }
}

/// `--model-report FILE`: a JSON line per FC and FB with the forward model's
/// verdict on each basic block (`sclbench_lift::model_fc`): `equal`,
/// `differs` with the first step that differs and the statements, or
/// `outside` with what the model does not cover. A block that does not lift
/// has no model. The lifted text does not change.
struct ModelReport {
    path: std::path::PathBuf,
    file: std::io::BufWriter<std::fs::File>,
}

impl ModelReport {
    fn create(path: &Path) -> Result<ModelReport, Failure> {
        let file = std::fs::File::create(path)
            .map_err(|error| Failure::input(format!("{}: {error}", path.display())))?;
        Ok(ModelReport {
            path: path.to_owned(),
            file: std::io::BufWriter::new(file),
        })
    }

    fn line(&mut self, b: &Block, program: &Program<'_>) -> Result<(), Failure> {
        use std::io::Write;
        let line = serde_json::json!({
            "block": format!("{}{}", b.kind, b.number),
            "model": model_json(b, program),
        });
        writeln!(self.file, "{line}")
            .map_err(|error| Failure::input(format!("{}: {error}", self.path.display())))
    }
}

fn model_json(b: &Block, program: &Program<'_>) -> serde_json::Value {
    use sclbench_lift::ModelVerdict;
    let entry = match b.kind {
        BlockType::Fc => sclbench_lift::model_fc,
        BlockType::Fb => sclbench_lift::model_fb,
        _ => return serde_json::Value::Null,
    };
    let Ok(number) = u16::try_from(b.number) else {
        return serde_json::Value::Null;
    };
    let Ok((machine, iface)) = decoded(b, program) else {
        return serde_json::Value::Null;
    };
    let Ok(report) = entry(number, &machine, &iface, program) else {
        return serde_json::Value::Null;
    };
    let blocks = report.blocks.iter().map(|block| match &block.verdict {
        ModelVerdict::Equal => serde_json::json!({"offset": block.offset, "verdict": "equal"}),
        ModelVerdict::Differs {
            at,
            expected,
            actual,
            source,
            expected_all,
            actual_all,
        } => serde_json::json!({
            "offset": block.offset, "verdict": "differs", "at": at,
            "expected": expected, "actual": actual, "source": source,
            "expected_all": expected_all, "actual_all": actual_all,
        }),
        ModelVerdict::Outside { reason } => {
            serde_json::json!({"offset": block.offset, "verdict": "outside", "reason": reason})
        }
    });
    let options = report.options;
    serde_json::json!({
        "options": {
            "ok_flag": options.ok_flag,
            "array_limits": options.array_limits,
            "debug_info": options.debug_info,
            "unoptimized": options.unoptimized,
        },
        "in_slice": report.in_slice(),
        "blocks": blocks.collect::<Vec<_>>(),
    })
}

fn verdict_name(verdict: sclbench_lift::DebugVerdict) -> &'static str {
    match verdict {
        sclbench_lift::DebugVerdict::Shown => "shown",
        sclbench_lift::DebugVerdict::Absent => "absent",
        sclbench_lift::DebugVerdict::Unknown => "unknown",
        sclbench_lift::DebugVerdict::Indexed => "indexed",
    }
}

/// Gives the declarations of `lifted` the layer's comments on `b`'s
/// variables, found by the path the declarations show (`recipe.speed`).
fn comment(
    lifted: &mut sclbench_lift::Block,
    b: &Block,
    program: &Program<'_>,
    formal: &[MemberName],
) {
    let Some(comments) = program.comments(&format!("{}{}", b.kind, b.number)) else {
        return;
    };
    let Some(variables) =
        super::super::variables::block_variables(b, program.udts, program.layer(), formal)
    else {
        return;
    };
    let by_path = variables
        .iter()
        .filter_map(|v| Some((v.name.as_str(), comments.get(&v.var)?.as_str())))
        .collect::<BTreeMap<_, _>>();
    let sections = [
        &mut lifted.inputs,
        &mut lifted.outputs,
        &mut lifted.in_outs,
        &mut lifted.statics,
        &mut lifted.temps,
    ];
    for decls in sections {
        comment_decls(decls, "", &by_path);
    }
}

fn comment_decls(
    decls: &mut [sclbench_lift::VarDecl],
    parent: &str,
    comments: &BTreeMap<&str, &str>,
) {
    for decl in decls.iter_mut() {
        let path = match parent {
            "" => decl.name.clone(),
            parent => format!("{parent}.{}", decl.name),
        };
        decl.comment = comments.get(path.as_str()).map(|c| (*c).to_owned());
        if let sclbench_lift::DeclType::Struct { members, .. } = &mut decl.ty {
            comment_decls(members, &path, comments);
        }
    }
}

/// Why a block is not lifted: before the lifter sees it, or the lifter's
/// own answer.
pub enum Refusal {
    Block(&'static str),
    Lifter(sclbench_lift::Unsupported),
    /// The block is not marked SCL and does not lift: native STL, LAD or FBD,
    /// outside the lifter's scope.
    NotScl {
        language: Language,
    },
}

impl Refusal {
    /// In words for an engineer (the window shows this).
    pub fn explain(&self) -> String {
        match self {
            Refusal::Block(why) => (*why).to_owned(),
            Refusal::Lifter(unsupported) => unsupported.explain(),
            Refusal::NotScl { language } => {
                format!("not written in SCL ({})", refusal_name(*language))
            }
        }
    }
}

/// As reports and scripts read it: the lifter's reason by name.
impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Block(why) => f.write_str(why),
            Refusal::Lifter(unsupported) => unsupported.fmt(f),
            Refusal::NotScl { language } => {
                write!(f, "NotScl {{ language: {} }}", refusal_name(*language))
            }
        }
    }
}

/// The editor as a refusal names it, which reports and the lift gate
/// compare: LAD and FBD are named like STL and SCL.
fn refusal_name(language: Language) -> String {
    format!("{language:?}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refusal for a block written in each editor: SCL keeps its cause,
    /// every other language is named, whatever the cause was.
    #[test]
    fn refusal_names_the_language() {
        let table = [
            (4, "only FCs and FBs are lifted"),
            (1, "NotScl { language: Stl }"),
            (5, "NotScl { language: Db }"),
            (2, "NotScl { language: Lad }"),
            (3, "NotScl { language: Fbd }"),
            (31, "NotScl { language: Other(31) }"),
        ];
        for (code, shown) in table {
            let refusal = not_scl(
                Language::from_code(code),
                Refusal::Block("only FCs and FBs are lifted"),
            );
            assert_eq!(refusal.to_string(), shown, "language {code}");
        }
    }
}
