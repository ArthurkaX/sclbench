//! Exit codes and fallible stdout output for commands.
//!
//! Commands return a [`Failure`]; only this module prints it and ends the
//! process, with the codes documented in `sclbench --help`.

use std::io::{ErrorKind, Write};

/// `print!` that returns `Result<(), Failure>`; `main.rs` brings both
/// macros into the crate with `#[macro_use] mod exit`.
macro_rules! out { ($($arg:tt)*) => { $crate::exit::write_out(format_args!($($arg)*)) } }

/// `println!` that returns `Result<(), Failure>`.
macro_rules! outln {
    () => { $crate::exit::write_out(format_args!("\n")) };
    ($($arg:tt)*) => { $crate::exit::write_out(format_args!("{}\n", format_args!($($arg)*))) };
}

/// Exit code 1: an input could not be read, or the item asked for is absent.
const INPUT: i32 = 1;
/// Exit code 2: the inputs carry parse diagnostics.
const DIAGNOSTICS: i32 = 2;
/// Exit code 3: `project lift` met code it does not lift.
const UNSUPPORTED: i32 = 3;

/// Why a command stopped: the exit code and the line(s) for stderr, if the
/// command has not reported the reason itself.
pub struct Failure {
    code: i32,
    message: Option<String>,
}

impl Failure {
    /// stdout was closed by the reader (`sclbench ... | head`): a normal
    /// end for a command line tool.
    pub fn closed_output() -> Self {
        Self {
            code: 0,
            message: None,
        }
    }

    pub fn input(message: impl Into<String>) -> Self {
        Self {
            code: INPUT,
            message: Some(message.into()),
        }
    }

    /// The command already wrote its reasons to stderr.
    pub fn input_reported() -> Self {
        Self {
            code: INPUT,
            message: None,
        }
    }

    pub fn diagnostics(message: impl Into<String>) -> Self {
        Self {
            code: DIAGNOSTICS,
            message: Some(message.into()),
        }
    }

    /// The reason, for a front end that shows it instead of exiting.
    pub fn message(&self) -> String {
        self.message.clone().unwrap_or_default()
    }

    /// The block is valid but the lifter refuses it, with the reason.
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self {
            code: UNSUPPORTED,
            message: Some(message.into()),
        }
    }

    /// The command already wrote its diagnostics to stderr.
    pub fn diagnostics_reported() -> Self {
        Self {
            code: DIAGNOSTICS,
            message: None,
        }
    }

    fn exit(self) -> ! {
        if let Some(message) = self.message {
            eprintln!("{message}");
        }
        std::process::exit(self.code)
    }
}

/// Writes to stdout. A reader that closed it ends the command as a
/// success ([`Failure::closed_output`]); any other write error is an
/// input failure.
pub fn write_out(args: std::fmt::Arguments) -> Result<(), Failure> {
    match std::io::stdout().lock().write_fmt(args) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Err(Failure::closed_output()),
        Err(error) => Err(Failure::input(format!("cannot write to stdout: {error}"))),
    }
}

/// Runs a command and ends the process with its exit code.
pub fn run_guarded(run: fn() -> Result<(), Failure>) {
    if let Err(failure) = run() {
        failure.exit()
    }
}
