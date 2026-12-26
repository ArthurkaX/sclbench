//! The program that imports a build in STEP 7: `s7daemon-cli import-build` over the 32-bit
//! session helper `s7com32.exe` beside it. It runs in the same scheduled task and transcript as
//! the old script: its log lines on stdout, then `sclb-import-done`, `import.json` in the
//! build's folder.

use super::super::guest::quote;
use std::path::{Path, PathBuf};

/// The console program of the import, and the helper it starts from beside itself.
pub const CLI: &str = "s7daemon-cli.exe";
pub const HELPER: &str = "s7com32.exe";

/// Where cargo puts each of them when built here: `target/<triple>/release`.
const TRIPLES: [(&str, &str); 2] = [
    (CLI, "x86_64-pc-windows-gnu"),
    (HELPER, "i686-pc-windows-gnu"),
];

/// The two programs on this host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub cli: PathBuf,
    pub helper: PathBuf,
}

impl Tools {
    pub fn files(&self) -> [&Path; 2] {
        [&self.cli, &self.helper]
    }
}

/// The two programs: in `setting` (`rust_tools` of vm.toml) when given, else beside this
/// program (the Windows pack), else where cargo built them beside its `target/<profile>`
/// (`exe_dir`, a build on the development host).
pub fn find(
    setting: Option<&Path>,
    exe_dir: Option<&Path>,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<Tools, String> {
    let both = |dir: &Path| Tools {
        cli: dir.join(CLI),
        helper: dir.join(HELPER),
    };
    let there = |t: &Tools| exists(&t.cli) && exists(&t.helper);
    if let Some(dir) = setting {
        let t = both(dir);
        return match there(&t) {
            true => Ok(t),
            false => Err(format!(
                "rust_tools {}: {CLI} and {HELPER} are not both there",
                dir.display()
            )),
        };
    }
    let mut looked = Vec::new();
    if let Some(dir) = exe_dir {
        let beside = both(dir);
        if there(&beside) {
            return Ok(beside);
        }
        looked.push(dir.display().to_string());
        if let Some(target) = dir.parent() {
            let built = |name: &str| {
                let triple = TRIPLES.iter().find(|(n, _)| *n == name).map(|(_, t)| *t);
                target
                    .join(triple.unwrap_or_default())
                    .join("release")
                    .join(name)
            };
            let t = Tools {
                cli: built(CLI),
                helper: built(HELPER),
            };
            if there(&t) {
                return Ok(t);
            }
            looked.push(format!("{}/<triple>/release", target.display()));
        }
    }
    Err(format!(
        "the STEP 7 steps need {CLI} and {HELPER}, not found (looked in {}); build them \
         (cargo build --release --target x86_64-pc-windows-gnu -p s7daemon --bins; \
         --target i686-pc-windows-gnu -p s7com --bins) or set rust_tools in vm.toml",
        looked.join(", ")
    ))
}

/// The folder of this program.
pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

/// What the import is asked, as guest paths (`robocopy_path`'d: no trailing `\`).
pub struct Ask<'a> {
    pub copy: &'a str,
    pub build: &'a str,
    pub original: &'a str,
    pub other: Option<&'a str>,
    pub other_program: Option<&'a str>,
    pub other_folder: Option<&'a str>,
    pub program_folder: Option<&'a str>,
    pub order_file: Option<&'a str>,
    pub no_restamp: bool,
}

/// The launcher's line that runs `s7daemon-cli import-build` (`cli` its guest path): its
/// output and errors into the transcript line by line, read as UTF-8 (the console's code page
/// would garble a name that is not ASCII); the console may be missing, which is no error.
pub fn line(cli: &str, ask: &Ask) -> Result<String, String> {
    let mut args = format!(
        "import-build --project {} --build {} --original {}",
        quote(ask.copy)?,
        quote(ask.build)?,
        quote(ask.original)?
    );
    if let Some(other) = ask.other {
        args += &format!(" --other {}", quote(other)?);
    }
    if let Some(program) = ask.other_program {
        args += &format!(" --other-program {}", quote(program)?);
    }
    if let Some(folder) = ask.other_folder {
        args += &format!(" --other-folder {}", quote(folder)?);
    }
    if let Some(folder) = ask.program_folder {
        args += &format!(" --program-folder {}", quote(folder)?);
    }
    if let Some(order) = ask.order_file {
        args += &format!(" --order-file {}", quote(order)?);
    }
    if ask.no_restamp {
        args += " --no-restamp";
    }
    Ok(format!(
        "try {{ [Console]::OutputEncoding=[Text.Encoding]::UTF8 }} catch {{ }}\r\n\
         try {{ & {} {args} 2>&1 | ForEach-Object {{ \"$_\" }} }} catch {{ \"EXC $_\"; $_.ScriptStackTrace }}",
        quote(cli)?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn the_programs_are_found_where_they_are_built_or_packed() {
        let files =
            |list: &[&str]| -> BTreeSet<PathBuf> { list.iter().map(PathBuf::from).collect() };
        let packed = files(&["/p/s7daemon-cli.exe", "/p/s7com32.exe"]);
        let built = files(&[
            "/t/x86_64-pc-windows-gnu/release/s7daemon-cli.exe",
            "/t/i686-pc-windows-gnu/release/s7com32.exe",
        ]);
        let found = find(None, Some(Path::new("/p")), &|p| packed.contains(p)).unwrap();
        assert_eq!(found.cli, Path::new("/p/s7daemon-cli.exe"));
        let found = find(None, Some(Path::new("/t/release")), &|p| built.contains(p)).unwrap();
        assert_eq!(
            found.files(),
            [
                Path::new("/t/x86_64-pc-windows-gnu/release/s7daemon-cli.exe"),
                Path::new("/t/i686-pc-windows-gnu/release/s7com32.exe")
            ]
        );
        // the setting is the only place looked at when given
        let err = find(Some(Path::new("/s")), Some(Path::new("/p")), &|p| {
            packed.contains(p)
        });
        assert!(err.unwrap_err().contains("rust_tools /s"));
        assert!(find(Some(Path::new("/p")), None, &|p| packed.contains(p)).is_ok());
        // one of the two is not enough
        let half = files(&["/p/s7daemon-cli.exe"]);
        let err = find(None, Some(Path::new("/p")), &|p| half.contains(p)).unwrap_err();
        assert!(
            err.contains("not found") && err.contains("rust_tools"),
            "{err}"
        );
    }

    #[test]
    fn the_launchers_line() {
        let ask = Ask {
            copy: r"C:\w\imp\aimp",
            build: r"C:\w\imp\abld\00000001",
            original: r"C:\S7Proj\it's",
            other: Some(r"C:\S7Proj\up"),
            other_program: Some("S7 Program(2)"),
            other_folder: None,
            program_folder: None,
            order_file: None,
            no_restamp: false,
        };
        let text = line(r"C:\w\imp\step7c\s7daemon-cli.exe", &ask).unwrap();
        assert!(
            text.contains(r"& 'C:\w\imp\step7c\s7daemon-cli.exe' import-build --project 'C:\w\imp\aimp' --build 'C:\w\imp\abld\00000001' --original 'C:\S7Proj\it''s' --other 'C:\S7Proj\up' --other-program 'S7 Program(2)' 2>&1 | ForEach-Object"),
            "{text}"
        );
        assert!(!text.contains("--no-restamp"), "{text}");
        // the encoding is set apart: a missing console does not stop the import
        assert!(
            text.starts_with("try { [Console]::OutputEncoding"),
            "{text}"
        );
        let ask = Ask {
            other: None,
            other_program: None,
            other_folder: None,
            order_file: Some("patch.txt"),
            no_restamp: true,
            ..ask
        };
        let text = line("x.exe", &ask).unwrap();
        assert!(
            text.contains(
                "--original 'C:\\S7Proj\\it''s' --order-file 'patch.txt' --no-restamp 2>&1"
            ),
            "{text}"
        );
    }
}
