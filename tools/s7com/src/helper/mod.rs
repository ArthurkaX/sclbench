//! The helper's loop: commands read on a thread of their own, answered on the main thread, which
//! is the COM apartment (STA) and takes its window messages while it waits for the next command,
//! so a program broadcasting a message to every window is not kept waiting by an idle session.

mod com;
mod editor_hold;
mod editors;
mod online;
mod project;
mod read;
mod smoke;
mod win;
mod write;

use project::Session;
use s7com::protocol::{self, Hello, Op, Progress, Reply, Request};
use serde_json::Value;
use std::io::{BufRead as _, Write as _};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::SystemInformation::{GetVersionExW, OSVERSIONINFOW};

/// The Windows version this process is shown: 6.2 without a manifest, as STEP 7's programs see.
fn seen_os() -> String {
    // SAFETY: the struct's size set as the API wants
    unsafe {
        let mut v: OSVERSIONINFOW = std::mem::zeroed();
        v.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
        if GetVersionExW(&mut v) == 0 {
            return "?".into();
        }
        format!("{}.{}", v.dwMajorVersion, v.dwMinorVersion)
    }
}

fn hello() -> Hello {
    Hello {
        protocol: protocol::PROTOCOL,
        version: env!("CARGO_PKG_VERSION").into(),
        pointer_bits: usize::BITS,
        os: seen_os(),
    }
}

/// One line out, at once: the daemon reads them as they come.
fn send(reply: &Reply) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", reply.encode());
    let _ = out.flush();
}

fn json<T: serde::Serialize>(r: Result<T, String>) -> Result<Value, String> {
    r.and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
}

/// A command and its answer.
fn answer(s: &mut Session, id: u64, op: Op) -> Result<Value, String> {
    let mut progress = |p: Progress| send(&Reply::progress(id, p));
    match op {
        Op::Hello => json(Ok(hello())),
        Op::Open { project, add } => json(s.open(&project, add)),
        Op::ListProject { project } => json(s.list_project(&project)),
        Op::Meta => json(read::meta(s)),
        Op::Generate { out, only } => {
            s.log.set_folder(&out)?;
            json(read::generate_texts(
                s,
                only.as_deref(),
                &out,
                &mut progress,
            ))
        }
        Op::EditorText { editor } => json(Ok(editors::editor_text(editor, &s.log))),
        Op::StopEditors { all } => json(Ok(editors::stop_editors(all, &s.log))),
        Op::ResolveProgram {
            project,
            program,
            station,
            cpu,
        } => json(match project {
            None => s
                .program(&s7com::protocol::Program {
                    name: program,
                    parent: String::new(),
                    station,
                    cpu,
                })
                .map(|_| "ok"),
            Some(path) => write::resolve_other(s, &path, &program, &station, &cpu).map(|_| "ok"),
        }),
        Op::Edit {
            program,
            name,
            kind,
        } => json(read::edit(s, &program, &name, kind)),
        Op::OnlineList {
            program,
            no_compare,
            only,
        } => json(online::online_list(
            s,
            program.as_ref(),
            no_compare,
            only.as_deref().unwrap_or(&[]),
        )),
        Op::OnlineUpload {
            program,
            blocks,
            into,
        } => json(online::online_upload(s, program.as_ref(), &blocks, &into)),
        Op::PlcsimStop => json(Ok(smoke::stop(s))),
        Op::PlcsimStart => json(smoke::start(s)),
        Op::PlcsimConnect => json(smoke::connect(s)),
        Op::PlcsimSetState { state } => json(smoke::set_state(s, &state)),
        Op::PlcsimGetState => json(smoke::get_state(s)),
        Op::PlcsimSetScanMode { mode } => json(smoke::set_scan_mode(s, mode)),
        Op::PlcsimCombo { index } => json(smoke::combo(s, index)),
        Op::PlcsimSimatic => json(smoke::simatic(s)),
        Op::PlcsimOpenProject { project } => json(smoke::open_project(s, &project)),
        Op::PlcsimPickProgram { program_path } => json(smoke::pick_program(s, &program_path)),
        Op::PlcsimTemplate { template } => json(smoke::template(s, &template, &mut progress)),
        Op::PlcsimReopen => json(smoke::reopen(s)),
        Op::PlcsimClose => json(Ok(smoke::close(s))),
        Op::PlcsimModule => json(smoke::module(s)),
        Op::PlcsimModuleState => json(smoke::module_state(s)),
        Op::PlcsimOnlineBlocks => json(smoke::online_blocks(s)),
        Op::PlcsimSysData => json(smoke::sys_data(s, &mut progress)),
        Op::PlcsimBlockNames => json(smoke::block_names(s)),
        Op::PlcsimDownload { block } => json(smoke::download(s, &block)),
        Op::PlcsimDiag {
            project,
            program_path,
            out,
        } => json(smoke::diag(s, &project, &program_path, &out)),
        Op::CleanTempSources => json(write::clean_temp_sources(s, &mut progress)),
        Op::Quit => json(Ok("bye")),
        op => on_program(s, op, &mut progress),
    }
}

/// A command on a program's folders: the writes and the batch steps of an import.
fn on_program(
    s: &mut Session,
    op: Op,
    progress: &mut dyn FnMut(Progress),
) -> Result<Value, String> {
    match op {
        Op::WriteBlock {
            program,
            block,
            file,
            out,
            precheck,
        } => json(write::write_block(
            s, &program, &block, &file, &out, precheck,
        )),
        Op::WriteSource {
            program,
            name,
            file,
            out,
        } => json(write::write_source(s, &program, &name, &file, &out)),
        Op::RemoveSources { program, names } => {
            json(write::remove_sources(s, &program, &names, progress))
        }
        Op::ImportSymbols {
            program,
            file,
            mode,
            out,
        } => json(write::import_symbols(s, &program, &file, mode, &out)),
        Op::CopyBlocks {
            program,
            blocks,
            from,
            from_program,
            from_station,
            from_cpu,
        } => json(write::copy_blocks(
            s,
            &program,
            &blocks,
            from.as_deref(),
            from_program.as_deref(),
            from_station.as_deref(),
            from_cpu.as_deref(),
            progress,
        )),
        Op::AddSources { program, sources } => json(write::add_sources(s, &program, &sources)),
        Op::CompileSources {
            program,
            names,
            out,
        } => json(write::compile_sources(s, &program, &names, &out, progress)),
        Op::RemoveBlocks { program, names } => {
            json(write::remove_blocks(s, &program, &names, progress))
        }
        Op::GenerateBlocks {
            program,
            blocks,
            out,
        } => json(write::generate_blocks(s, &program, &blocks, &out, progress)),
        Op::ListBlocks { program } => json(write::list_blocks(s, &program)),
        Op::BlockInfo { program, blocks } => {
            json(write::block_info(s, &program, blocks.as_deref()))
        }
        other => Err(format!("{} is no command on a program", other.name())),
    }
}

/// The next line of input, the thread's messages taken while none has come; `None`: the end.
fn next_line(lines: &Receiver<String>, wake: &win::Wake) -> Option<String> {
    loop {
        match lines.try_recv() {
            Ok(line) => return Some(line),
            Err(TryRecvError::Disconnected) => return None,
            Err(TryRecvError::Empty) => {
                wake.wait();
                win::pump(Duration::ZERO);
            }
        }
    }
}

fn serve(lines: &Receiver<String>, wake: &win::Wake) {
    let mut s = Session::default();
    while let Some(line) = next_line(lines, wake) {
        if line.trim().is_empty() {
            continue;
        }
        let req = match Request::decode(&line) {
            Ok(r) => r,
            Err(e) => {
                send(&Reply::err(Request::id_of(&line), e.to_string()));
                continue;
            }
        };
        let quit = matches!(req.op, Op::Quit);
        let reply = match answer(&mut s, req.id, req.op) {
            Ok(v) => Reply {
                id: req.id,
                body: protocol::Body::Ok(v),
            },
            Err(e) => Reply::err(req.id, e),
        };
        send(&reply);
        if quit {
            break;
        }
    }
    // the session's COM references released here, before the apartment ends
}

pub fn run() -> ExitCode {
    let Some(wake) = win::Wake::new() else {
        eprintln!("CreateEventW failed");
        return ExitCode::from(1);
    };
    let (tx, lines) = channel();
    let reader_wake = Arc::clone(&wake);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(l) = line else { break };
            if tx.send(l).is_err() {
                break;
            }
            reader_wake.signal();
        }
        reader_wake.signal();
    });
    // SAFETY: once, on the thread that makes every COM call of the session
    let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
    if hr < 0 {
        eprintln!("CoInitializeEx failed: 0x{:08x}", hr as u32);
        return ExitCode::from(1);
    }
    serve(&lines, &wake);
    // SAFETY: paired with the CoInitializeEx above
    unsafe { CoUninitialize() };
    ExitCode::SUCCESS
}
