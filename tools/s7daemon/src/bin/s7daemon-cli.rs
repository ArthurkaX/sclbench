//! s7daemon's command line as a console program (stdout and exit code for agents and scripts):
//! `s7daemon-cli export|import|compare|status|commit --project PATH …`, `write-build …`, `import-build …`, `--detect`.

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--detect") {
        s7daemon::desktop::win::detect_report();
        return;
    }
    std::process::exit(s7daemon::desktop::win::cli(&args));
}

#[cfg(not(windows))]
fn main() {
    // the parts that need no Windows work here too: status and commit of a sync folder
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(cmd) = (args.first()).filter(|a| *a == "write-build" || *a == "import-build") {
        eprintln!("{cmd} writes into STEP 7: it runs on Windows only");
        std::process::exit(2);
    }
    let guard = s7daemon::ops::NoGuard;
    let setup = s7daemon::step7::ComSetup::default();
    let tools = s7daemon::cli::Tools::beside_exe("git");
    std::process::exit(s7daemon::cli::main(&args, &setup, &tools, &guard));
}
