//! `s7daemon-cli tia list | blocks [--pid N] [--program ID] | export --into NEW_DIR [--pid N] [--program ID] [NAME...] | sync [--pid N] [--program ID]`

use crate::step7::tia::client::TiaClient;
use crate::step7::tia::create;
use crate::step7::tia::protocol::ExportOutcome;
use crate::step7::tia::select::{pick_process, pick_program};
use crate::step7::tia::sync;
use std::path::Path;

pub const USAGE: &str = "usage: s7daemon-cli tia list [--json]
       s7daemon-cli tia blocks [--pid N] [--program ID] [--json]
       s7daemon-cli tia export --into NEW_DIR [--pid N] [--program ID] [--json] [NAME...]
       s7daemon-cli tia sync [--pid N] [--program ID] [--json]
       s7daemon-cli tia create --build DIR --into NEW_DIR [--device ORDER/VERSION] [--name N] [--pid P] [--keep-numbers] [--json]";

pub enum CliErr {
    Usage(String),
    Run(String),
}

pub fn main(args: &[String]) -> i32 {
    match run(args) {
        Ok(code) => code,
        Err(CliErr::Usage(msg)) => {
            eprintln!("{msg}");
            2
        }
        Err(CliErr::Run(msg)) => {
            eprintln!("{msg}");
            1
        }
    }
}

pub struct ParsedArgs {
    pub sub: String,
    pub pid: Option<u32>,
    pub program: Option<String>,
    pub into: Option<String>,
    pub build: Option<String>,
    pub device: Option<String>,
    pub name: Option<String>,
    pub as_json: bool,
    pub keep_numbers: bool,
    pub names: Vec<String>,
}

pub fn parse_sub_args(args: &[String]) -> Result<ParsedArgs, String> {
    let sub = args.first().map(String::as_str).unwrap_or("");
    let mut pid: Option<u32> = None;
    let mut program: Option<String> = None;
    let mut into: Option<String> = None;
    let mut build: Option<String> = None;
    let mut device: Option<String> = None;
    let mut name: Option<String> = None;
    let mut as_json = false;
    let mut keep_numbers = false;
    let mut names: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                i += 1;
                let v = args.get(i).ok_or("--pid needs a value")?;
                pid = Some(v.parse().map_err(|_| format!("invalid --pid: {v}"))?);
            }
            "--program" => {
                i += 1;
                program = Some(args.get(i).ok_or("--program needs a value")?.clone());
            }
            "--into" => {
                i += 1;
                into = Some(args.get(i).ok_or("--into needs a value")?.clone());
            }
            "--build" => {
                i += 1;
                build = Some(args.get(i).ok_or("--build needs a value")?.clone());
            }
            "--device" => {
                i += 1;
                device = Some(args.get(i).ok_or("--device needs a value")?.clone());
            }
            "--name" => {
                i += 1;
                name = Some(args.get(i).ok_or("--name needs a value")?.clone());
            }
            "--json" => as_json = true,
            "--keep-numbers" => keep_numbers = true,
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option {flag}\n{USAGE}"));
            }
            pos => names.push(pos.to_string()),
        }
        i += 1;
    }

    match sub {
        "list" | "blocks" | "sync" => Ok(ParsedArgs {
            sub: sub.to_string(),
            pid,
            program,
            into,
            build,
            device,
            name,
            as_json,
            keep_numbers,
            names,
        }),
        "export" => {
            if into.is_none() {
                return Err(format!("--into is required\n{USAGE}"));
            }
            Ok(ParsedArgs {
                sub: sub.to_string(),
                pid,
                program,
                into,
                build,
                device,
                name,
                as_json,
                keep_numbers,
                names,
            })
        }
        "create" => {
            if build.is_none() {
                return Err(format!("--build is required\n{USAGE}"));
            }
            if into.is_none() {
                return Err(format!("--into is required\n{USAGE}"));
            }
            Ok(ParsedArgs {
                sub: sub.to_string(),
                pid,
                program,
                into,
                build,
                device,
                name,
                as_json,
                keep_numbers,
                names,
            })
        }
        _ => Err(USAGE.to_string()),
    }
}

fn run(args: &[String]) -> Result<i32, CliErr> {
    let a = parse_sub_args(args).map_err(CliErr::Usage)?;

    match a.sub.as_str() {
        "list" => cmd_list(a.as_json).map_err(CliErr::Run),
        "blocks" => cmd_blocks(a.pid, a.program.as_deref(), a.as_json).map_err(CliErr::Run),
        "export" => {
            let dir = a.into.unwrap_or_default();
            cmd_export(a.pid, a.program.as_deref(), &dir, &a.names, a.as_json).map_err(CliErr::Run)
        }
        "sync" => cmd_sync(a.pid, a.program.as_deref(), a.as_json).map_err(CliErr::Run),
        "create" => {
            let build = a.build.unwrap_or_default();
            let into = a.into.unwrap_or_default();
            let device = a.device.as_deref();
            let name = a.name.unwrap_or_else(|| "Project".to_string());
            cmd_create(
                a.pid,
                &build,
                &into,
                device,
                &name,
                a.keep_numbers,
                a.as_json,
            )
            .map_err(CliErr::Run)
        }
        _ => Err(CliErr::Usage(USAGE.to_string())),
    }
}

fn cmd_list(as_json: bool) -> Result<i32, String> {
    let mut client = TiaClient::spawn_beside_exe().map_err(|e| e.to_string())?;
    let procs = client.processes().map_err(|e| e.to_string())?;
    client.quit();
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&procs).map_err(|e| e.to_string())?
        );
    } else if procs.is_empty() {
        println!("no TIA Portal process is running");
    } else {
        for p in procs {
            let proj = if p.project_path.is_empty() {
                "(no project)"
            } else {
                p.project_path.as_str()
            };
            println!("pid {}  {}  {}", p.pid, p.mode, proj);
        }
    }
    Ok(0)
}

fn attach_and_pick(
    pid: Option<u32>,
    program: Option<&str>,
) -> Result<(TiaClient, String), crate::step7::tia::protocol::TiaError> {
    // List processes in a short-lived helper so its newest-version Openness load never blocks attaching to an older TIA.
    let procs = {
        let mut lister = TiaClient::spawn_beside_exe()?;
        let p = lister.processes()?;
        lister.quit();
        p
    };
    let proc_info = pick_process(&procs, pid)?.clone();
    let chosen = proc_info.pid;
    eprintln!(
        "TIA Portal (pid {chosen}) will ask for Openness permission; click \"Yes\" to allow."
    );
    let mut client = TiaClient::spawn_beside_exe()?;
    client.attach(chosen)?;
    let progs = client.programs()?;
    let picked = pick_program(&progs, program)?;
    let target = if let Some(w) = program {
        w.to_string()
    } else if picked.id.is_empty() {
        picked.name.clone()
    } else {
        picked.id.clone()
    };
    Ok((client, target))
}

fn cmd_blocks(pid: Option<u32>, program: Option<&str>, as_json: bool) -> Result<i32, String> {
    let (mut client, target) = attach_and_pick(pid, program).map_err(|e| e.to_string())?;
    let blocks = client.blocks(&target).map_err(|e| e.to_string())?;
    client.quit();
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&blocks).map_err(|e| e.to_string())?
        );
    } else {
        for b in blocks {
            let kh = if b.know_how { " [protected]" } else { "" };
            let con = if b.consistent { "" } else { " [inconsistent]" };
            println!(
                "{:<24} {:<10} {:<6} {}{kh}{con}",
                b.name, b.kind, b.language, b.folder
            );
        }
    }
    Ok(0)
}

fn cmd_export(
    pid: Option<u32>,
    program: Option<&str>,
    dir: &str,
    names: &[String],
    as_json: bool,
) -> Result<i32, String> {
    let (mut client, target) = attach_and_pick(pid, program).map_err(|e| e.to_string())?;
    let outcomes = client
        .export(&target, names, dir, &mut |p| {
            eprint!(
                "\rexport {}/{}: {}",
                p.done,
                p.total,
                p.item.as_deref().unwrap_or("")
            );
        })
        .map_err(|e| e.to_string())?;
    eprintln!();
    client.quit();

    let (written, protected, failed) = tally(&outcomes);
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&outcomes).map_err(|e| e.to_string())?
        );
    } else {
        for o in &outcomes {
            if o.know_how {
                println!("PROTECTED  {} ({})", o.name, o.kind);
            } else if let Some(err) = &o.error {
                println!("FAILED     {}: {err}", o.name);
            } else if let Some(file) = &o.ok {
                println!("OK         {} -> {file}", o.name);
            }
        }
        println!("written {written}, protected {protected}, failed {failed}");
    }
    Ok(if failed > 0 { 1 } else { 0 })
}

fn cmd_sync(pid: Option<u32>, program: Option<&str>, as_json: bool) -> Result<i32, String> {
    let res = sync::sync_live(
        pid,
        program,
        "git",
        &mut |msg| eprintln!("{msg}"),
        &mut |p| {
            eprint!(
                "\rexport {}/{}: {}",
                p.done,
                p.total,
                p.item.as_deref().unwrap_or("")
            );
        },
    )
    .map_err(|e| e.to_string())?;
    let p = &res.plan;
    if as_json {
        let val = serde_json::json!({
            "sync_root": res.sync_root.to_string_lossy(),
            "view": res.view_rel,
            "committed": res.committed,
            "added": p.added,
            "changed": p.changed,
            "removed": p.removed,
            "unchanged": p.unchanged,
            "restored": p.restored,
            "protected": p.protected,
            "failed": p.failed.iter().map(|(n, e)| serde_json::json!({"name": n, "error": e})).collect::<Vec<_>>(),
            "kept_edited": p.kept_edited,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?
        );
    } else {
        let restored = if p.restored > 0 {
            format!(", restored {}", p.restored)
        } else {
            String::new()
        };
        println!(
            "added {}, changed {}, removed {}, unchanged {}{restored}, protected {}, failed {}",
            p.added,
            p.changed,
            p.removed,
            p.unchanged,
            p.protected.len(),
            p.failed.len()
        );
        for name in &p.protected {
            println!("protected: {name}");
        }
        for (name, err) in &p.failed {
            println!("failed: {name}: {err}");
        }
        for file in &p.kept_edited {
            println!("kept, edited on disk: {}/{file}", res.view_rel);
        }
    }
    Ok(if p.has_errors() { 1 } else { 0 })
}

fn cmd_create(
    pid: Option<u32>,
    build_dir: &str,
    into: &str,
    device: Option<&str>,
    name: &str,
    keep_numbers: bool,
    as_json: bool,
) -> Result<i32, String> {
    let mut plan = create::inspect_build(Path::new(build_dir))?;
    if keep_numbers {
        plan.renames.clear();
    }
    let device = match device {
        Some(d) if !d.trim().is_empty() => d.trim().to_string(),
        _ => plan.device.clone().ok_or_else(|| {
            "no CPU device given: pass --device ORDER/VERSION or add tia-device.txt to the build folder".to_string()
        })?,
    };
    let (res, log_path) = create::run_create(
        pid,
        &plan,
        Path::new(into),
        &device,
        name,
        &mut |chosen| {
            eprintln!(
                "TIA Portal (pid {chosen}) will ask for Openness permission; click \"Yes\" to allow."
            );
        },
        &mut |p| {
            eprint!(
                "\rimport {}/{}: {}",
                p.done,
                p.total,
                p.item.as_deref().unwrap_or("")
            );
        },
    )
    .map_err(|e| e.to_string())?;
    eprintln!();

    let ok_blocks = res.blocks.iter().filter(|b| b.ok).count();
    let failed_blocks = res.blocks.len() - ok_blocks;
    let success = res.error.is_none() && res.errors == 0 && failed_blocks == 0;
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&res).map_err(|e| e.to_string())?
        );
    } else {
        if !res.project_path.is_empty() {
            println!("project    {}", res.project_path);
        }
        if let Some(err) = &res.error {
            println!("FAILED     {err}");
            if err.contains(&device)
                || err.to_ascii_lowercase().contains("device")
                || err.to_ascii_lowercase().contains("ordernumber")
            {
                println!("hint: pass --device ORDER/VERSION to choose a CPU TIA Portal supports");
            }
        }
        for b in &res.blocks {
            if b.ok {
                println!("OK         {}", b.name);
            } else {
                println!(
                    "FAILED     {}: {}",
                    b.name,
                    b.error.as_deref().unwrap_or("import failed")
                );
            }
        }
        for f in &res.tag_failures {
            println!("TAG FAILED {}: {}", f.name, f.error);
        }
        for f in &res.tag_comment_failures {
            println!("TAG COMMENT FAILED {}: {}", f.name, f.error);
        }
        for line in &res.languages {
            println!("{line}");
        }
        let mut tech_lines = String::new();
        crate::step7::tia::tech_objects::write_log_lines(&mut tech_lines, &res.tech_objects);
        print!("{tech_lines}");
        let mut param_lines = String::new();
        crate::step7::tia::tech_params::write_log_lines(&mut param_lines, &res.tech_params);
        print!("{param_lines}");
        let mut ob_lines = String::new();
        crate::step7::tia::ob_attributes::write_log_lines(&mut ob_lines, &res.ob_attributes);
        print!("{ob_lines}");
        for m in &res.messages {
            if m.path.is_empty() {
                println!("COMPILE    : {}", m.description);
            } else {
                println!("COMPILE {}: {}", m.path, m.description);
            }
        }
        println!("{}", create::summary_line(&res, log_path.as_deref()));
        if let Some(line) = create::rename_counts_line(&res) {
            println!("{line}");
        }
        for line in create::rename_refusal_lines(&res) {
            println!("{line}");
        }
        if let Some(text) = create::graphic_text(&plan.graphic, &device, &res.renames) {
            println!("{text}");
        }
    }
    Ok(if success { 0 } else { 1 })
}

fn tally(outcomes: &[ExportOutcome]) -> (usize, usize, usize) {
    let mut written = 0;
    let mut protected = 0;
    let mut failed = 0;
    for o in outcomes {
        if o.know_how {
            protected += 1;
        } else if o.error.is_some() {
            failed += 1;
        } else {
            written += 1;
        }
    }
    (written, protected, failed)
}
