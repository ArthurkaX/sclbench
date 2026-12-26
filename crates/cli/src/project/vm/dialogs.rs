//! The windows of the interactive session, read from the lines `NAME [PID]: TITLE` of
//! `hygiene::windows_script`, and which of them stops a job. A window of a STEP 7 or PLCSIM process
//! left open does: on 12-07 the "Communication Settings" of `SCSDialogX`, left by a stalled smoke
//! test, failed every AWL batch of the next import ("An error occurred during start of the
//! application") for 30 minutes, until that process was stopped. The process decides, not the
//! window's class: a modal dialog (`#32770`) of one of them blocks as its main window does.

/// Known to be there in a session where jobs run; never a cause. From the window list of the
/// stalled smoke test of 12-07, beside the dialog that was the cause: Windows' text input host, and
/// the console of the PowerShell that runs the job or the list itself; and the desktop itself
/// ("Program Manager"), which a list of every titled window holds.
const HARMLESS: [&str; 3] = ["textinputhost", "powershell", "explorer"];
/// The title of STEP 7's dialog when it finds no licence key (12-05 and 12-08, an import hung on
/// it in S7kafapx). Closing it does not help: the next job opens it again. A restart of the VM
/// brought the key back both times; its "Activate" would spend a trial key.
const NO_LICENCE: &str = "Automation License Management";
/// PLCSIM: a smoke test has its window open by right, so after a stall it is the last suspect.
const PLCSIM: &str = "s7wsvapx";

#[derive(Debug, PartialEq, Eq)]
pub struct Window {
    pub process: String,
    pub pid: u32,
    pub title: String,
}

/// A crash box of one of the job's processes, as `hygiene::crash_windows_script` lists it:
/// `NAME [PID] [CLASS]: TITLE | BODY` (`BODY` the text of the dialog's static children).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crash {
    pub process: String,
    pub pid: u32,
    pub class: String,
    pub title: String,
    pub body: String,
}

impl Crash {
    pub fn text(&self) -> String {
        match self.body.is_empty() {
            true => format!(
                "{} [{}] [{}]: {}",
                self.process, self.pid, self.class, self.title
            ),
            false => format!(
                "{} [{}] [{}]: {} | {}",
                self.process, self.pid, self.class, self.title, self.body
            ),
        }
    }
}

/// The title of a pre-VC8 CRT's abort box (`R6010`): `Microsoft Visual C++ Runtime Library`.
const RUNTIME_LIBRARY: &str = "Microsoft Visual C++ Runtime Library";
/// Our STEP 7 helpers and the daemon a `WerFault` box may name.
const CRASH_PROCESSES: [&str; 6] = [
    "s7com32",
    "s7daemon-cli",
    "s7kafapx",
    "s7sclapx",
    "s7tgtopx",
    "s7wsvapx",
];

impl std::fmt::Display for Window {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} [{}]: {}", self.process, self.pid, self.title)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Harmless,
    /// Not known: shown, never refused for.
    Unknown,
    Blocking,
}

/// `s7…apx` are STEP 7's applications (the editors) and PLCSIM, `s7tgtopx` its fourth leftover of
/// `hygiene::PROCESSES`; `s7elonls64` is
/// the editor helper the import stops; `SCSDialogX` is the communication settings dialog.
pub fn kind(window: &Window) -> Kind {
    let name = window.process.to_ascii_lowercase();
    let step7 = (name.starts_with("s7") && name.ends_with("apx"))
        || ["s7tgtopx", "s7elonls64", "scsdialogx"].contains(&name.as_str());
    match () {
        () if step7 => Kind::Blocking,
        () if HARMLESS.contains(&name.as_str()) => Kind::Harmless,
        () => Kind::Unknown,
    }
}

/// Folds every run of white space into one blank (the script already does this before printing a
/// box; a parser given a raw multi-line box text reads it whole too).
fn one_blank(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_crash_line(line: &str) -> Option<Crash> {
    let (process, rest) = line.trim().split_once(" [")?;
    let (pid, rest) = rest.split_once("] [")?;
    let (class, rest) = rest.split_once("]: ")?;
    let (title, body) = rest.split_once(" | ").unwrap_or((rest, ""));
    Some(Crash {
        process: process.to_string(),
        pid: pid.parse().ok()?,
        class: class.to_string(),
        title: one_blank(title),
        body: one_blank(body),
    })
}

/// The crash windows of a crash-list answer. A line without the list's shape continues the
/// previous box's body, so a multi-line box text is read whole rather than cut at its first line.
pub fn parse_crash(list: &str) -> Vec<Crash> {
    let mut found: Vec<Crash> = vec![];
    for line in list.lines() {
        if let Some(crash) = parse_crash_line(line) {
            found.push(crash);
        } else if let Some(last) = found.last_mut() {
            let more = one_blank(line);
            if !more.is_empty() {
                if !last.body.is_empty() {
                    last.body.push(' ');
                }
                last.body.push_str(&more);
            }
        }
    }
    found
}

/// The crash box that ends the job: a `#32770` dialog titled `Microsoft Visual C++ Runtime
/// Library` (the list holds only the job's own processes), or a `WerFault` window naming one of
/// our helpers. Any other dialog is handled as before.
pub fn crash_dialog(list: &str) -> Option<Crash> {
    parse_crash(list).into_iter().find(|crash| {
        let name = crash.process.to_ascii_lowercase();
        let words = format!("{} {}", crash.title, crash.body).to_ascii_lowercase();
        match name == "werfault" {
            true => CRASH_PROCESSES.iter().any(|p| words.contains(p)),
            false => {
                CRASH_PROCESSES.contains(&name.as_str())
                    && crash.class == "#32770"
                    && crash.title.contains(RUNTIME_LIBRARY)
            }
        }
    })
}

pub fn parse(list: &str) -> Vec<Window> {
    list.lines()
        .filter_map(|line| {
            let (process, rest) = line.trim().split_once(" [")?;
            let (pid, title) = rest.split_once("]:")?;
            Some(Window {
                process: process.to_string(),
                pid: pid.parse().ok()?,
                title: title.trim().to_string(),
            })
        })
        .collect()
}

/// The window saying STEP 7 found no licence key, if one is open.
pub fn no_licence(list: &str) -> Option<Window> {
    parse(list)
        .into_iter()
        .find(|w| kind(w) == Kind::Blocking && w.title.starts_with(NO_LICENCE))
}

/// What to do about [`no_licence`]'s window.
pub fn licence_advice(window: &Window) -> String {
    format!(
        "STEP 7 found no licence key ({window}): restart the VM, which brought the key back \
         before; do not activate a trial key in that window"
    )
}

pub fn blocking(list: &str) -> Vec<Window> {
    let mut windows = parse(list);
    windows.retain(|w| kind(w) == Kind::Blocking);
    windows
}

pub fn lines(windows: &[Window]) -> String {
    windows
        .iter()
        .map(|w| format!("  {w}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the windows say of a stalled job. A blocking window is named as the likely cause (other
/// than PLCSIM's first). Without one no modal window may be claimed: on 12-07 a smoke test stalled
/// with `TextInputHost` alone listed, its script past `stop PLCSIM` and never at its `done` line.
pub fn diagnosis(list: &str) -> String {
    if let Some(window) = no_licence(list) {
        return format!("{}.", licence_advice(&window));
    }
    let windows = parse(list);
    let rank = |w: &Window| match kind(w) {
        Kind::Harmless => 0,
        Kind::Unknown => 1,
        Kind::Blocking if w.process.eq_ignore_ascii_case(PLCSIM) => 2,
        Kind::Blocking => 3,
    };
    let top = windows.iter().map(rank).max().unwrap_or(0);
    let named = windows
        .iter()
        .filter(|w| rank(w) == top)
        .map(Window::to_string)
        .collect::<Vec<_>>()
        .join("; ");
    let hang = "No window of STEP 7 or PLCSIM is listed: the script itself may hang.";
    match top {
        0 => hang.to_string(),
        1 => format!("{hang} A window not known, possibly the cause: {named}"),
        _ => format!("A hidden modal window is the usual cause. Likely cause: {named}"),
    }
}

/// The text of a stall, from the log's length and last line and the window list (or why there is
/// none).
pub fn stall_text(
    len: u64,
    minutes: u64,
    last_line: &str,
    windows: &Result<String, String>,
) -> String {
    let shown = match windows {
        Err(e) => format!("({e})"),
        Ok(list) => {
            let listed = match list.trim() {
                "" => "(no windows)",
                list => list,
            };
            format!("{listed}\n{}", diagnosis(list))
        }
    };
    format!(
        "the log stopped growing at {len} bytes for {minutes} min.\n\
         Last line of the log: {last_line}\nWindows of the session:\n{shown}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const STALLED: &str = "powershell [72]: C:\\Windows\\SysWOW64\\WindowsPowerShell\\v1.0\\powershell.exe\r\n\
                           SCSDialogX [5664]: Communication Settings\r\n\
                           TextInputHost [9096]: Microsoft Text Input Application\r\n";

    #[test]
    fn windows_are_classed_by_their_process() {
        let cases = [
            ("SCSDialogX", Kind::Blocking),
            ("s7tgtopx", Kind::Blocking),
            ("S7kafapx", Kind::Blocking),
            ("s7sclapx", Kind::Blocking),
            ("s7wsvapx", Kind::Blocking),
            ("s7elonls64", Kind::Blocking),
            ("TextInputHost", Kind::Harmless),
            ("powershell", Kind::Harmless),
            ("explorer", Kind::Harmless),
            ("notepad", Kind::Unknown),
        ];
        for (process, expected) in cases {
            let window = &parse(&format!("{process} [1]: t"))[0];
            assert_eq!(kind(window), expected, "{process}");
        }
    }

    #[test]
    fn lines_of_the_list() {
        let windows = parse(STALLED);
        assert_eq!(windows.len(), 3);
        assert_eq!(
            windows[1].to_string(),
            "SCSDialogX [5664]: Communication Settings"
        );
        // a title with brackets stays whole; what is no window line is none
        assert_eq!(parse("a [2]: x [3]: y")[0].title, "x [3]: y");
        assert!(parse("(no windows)\nthe window list of dev wrote nothing").is_empty());
        assert_eq!(blocking(STALLED).len(), 1);
    }

    #[test]
    fn what_the_windows_say_of_a_stall() {
        let usual = "A hidden modal window is the usual cause. Likely cause: ";
        let hang = "No window of STEP 7 or PLCSIM is listed: the script itself may hang.";
        assert_eq!(
            diagnosis(STALLED),
            format!("{usual}SCSDialogX [5664]: Communication Settings")
        );
        // PLCSIM's window is expected in a smoke test: a dialog beside it comes first
        assert_eq!(
            diagnosis("s7wsvapx [1]: PLCSIM\ns7tgtopx [2]: Download\nfoo [3]: x"),
            format!("{usual}s7tgtopx [2]: Download")
        );
        assert_eq!(
            diagnosis("foo [3]: x\ns7wsvapx [1]: PLCSIM"),
            format!("{usual}s7wsvapx [1]: PLCSIM")
        );
        assert_eq!(
            diagnosis("foo [3]: Licence\nTextInputHost [9]: x"),
            format!("{hang} A window not known, possibly the cause: foo [3]: Licence")
        );
        // 12-08: the dialog is S7kafapx's, not its main window
        let licence = "S7kafapx [8800]: Automation License Management - STEP 7\n\
                       explorer [5788]: Program Manager";
        assert_eq!(
            diagnosis(licence),
            "STEP 7 found no licence key (S7kafapx [8800]: Automation License Management - \
             STEP 7): restart the VM, which brought the key back before; do not activate a \
             trial key in that window."
        );
        assert!(no_licence(STALLED).is_none());
        for quiet in [
            "TextInputHost [9]: x",
            "",
            "(no windows)",
            "explorer [5788]: Program Manager",
        ] {
            assert_eq!(diagnosis(quiet), hang);
        }
    }

    #[test]
    fn a_runtime_library_box_is_a_crash_and_other_dialogs_are_not() {
        let box_line = "s7com32 [4242] [#32770]: Microsoft Visual C++ Runtime Library | \
                        Runtime Error! Program: C:\\Step7\\s7com32.exe abnormal program termination";
        let crash = crash_dialog(box_line).expect("the runtime library box");
        assert_eq!((crash.process.as_str(), crash.pid), ("s7com32", 4242));
        assert_eq!(crash.class, "#32770");
        assert!(
            crash.body.contains("abnormal program termination"),
            "{}",
            crash.body
        );
        assert!(
            crash
                .text()
                .contains("Microsoft Visual C++ Runtime Library")
        );
        // a STEP 7 dialog of another kind is not a crash
        assert_eq!(
            crash_dialog("s7kafapx [77] [#32770]: Automation License Management - STEP 7 | x"),
            None
        );
        assert_eq!(
            crash_dialog("notepad [9] [#32770]: Microsoft Visual C++ Runtime Library | x"),
            None
        );
        // WerFault naming one of our helpers
        let fault = crash_dialog(
            "WerFault [900] [#32770]: Microsoft Windows | s7com32.exe is not responding",
        )
        .expect("WerFault for s7com32");
        assert_eq!(fault.process, "WerFault");
        assert_eq!(
            crash_dialog(
                "WerFault [900] [#32770]: Microsoft Windows | notepad.exe stopped working"
            ),
            None
        );
        // a line with only the list's shape is no crash
        assert!(crash_dialog("s7com32 [1] [#32770]: other | ").is_none());
        assert_eq!(
            parse_crash("a [2] [#32770]: t | body | more")[0].body,
            "body | more"
        );
    }

    #[test]
    fn a_crash_box_whose_text_spans_lines_is_read_whole() {
        let multi = "s7com32 [4242] [#32770]: Microsoft Visual C++ Runtime Library | Runtime Error!\n\nProgram: C:\\Step7\\s7com32.exe\n\nabnormal program termination";
        let crash = crash_dialog(multi).expect("the runtime library box");
        assert_eq!(crash.title, "Microsoft Visual C++ Runtime Library");
        assert_eq!(
            crash.body,
            "Runtime Error! Program: C:\\Step7\\s7com32.exe abnormal program termination"
        );
        assert!(crash.text().contains("abnormal program termination"));
        // the process name may be on a lost line of a WerFault window too
        let fault = "WerFault [900] [#32770]: Microsoft Windows | a window failed\n\nProgram: C:\\Step7\\s7com32.exe stopped";
        assert_eq!(crash_dialog(fault).unwrap().process, "WerFault");
        // title and body runs of white space fold to one blank
        let spaced =
            parse_crash("s7com32 [1] [#32770]: Microsoft  Visual\tC++\tRuntime Library | a\n b\tc")
                [0]
            .clone();
        assert_eq!(spaced.title, "Microsoft Visual C++ Runtime Library");
        assert_eq!(spaced.body, "a b c");
    }

    #[test]
    fn the_text_of_a_stall_without_a_window() {
        let list = Ok("TextInputHost [9096]: Microsoft Text Input Application\r\n".into());
        let text = stall_text(1267, 10, "05:40:35 OK  stop PLCSIM : 1 stopped", &list);
        assert_eq!(
            text,
            "the log stopped growing at 1267 bytes for 10 min.\n\
             Last line of the log: 05:40:35 OK  stop PLCSIM : 1 stopped\n\
             Windows of the session:\n\
             TextInputHost [9096]: Microsoft Text Input Application\n\
             No window of STEP 7 or PLCSIM is listed: the script itself may hang."
        );
        assert!(!text.contains("modal"));
        let failed = stall_text(0, 10, "(no log)", &Err("cannot list".into()));
        assert!(failed.ends_with("\n(cannot list)"), "{failed}");
    }
}
