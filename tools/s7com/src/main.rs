//! `s7com32.exe`: STEP 7's COM session for a whole run. Started by s7daemon beside it, it reads
//! commands as JSON lines on stdin and answers on stdout (`s7com::protocol`) until `quit` or the
//! end of its input. Built for i686-pc-windows-gnu WITHOUT a manifest: such a process sees
//! Windows 6.2, as STEP 7's own programs do, and SIMATIC Manager then shows a change at once
//! (com-probe-1210.md E6). Never here: UnattendedServerMode (the session shares the user's editor
//! process, the setting would silence the user's dialogs), `Projects.Remove` (it deletes the
//! project from disk).

#[cfg(windows)]
mod helper;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        helper::run()
    }
    #[cfg(not(windows))]
    {
        eprintln!("s7com32 drives STEP 7's 32-bit COM servers: it runs on Windows only");
        std::process::ExitCode::from(2)
    }
}
