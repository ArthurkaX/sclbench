//! `s7daemon-cli import-build`: the import of a build into a copy of a project, the entry
//! `sclbench vm import` and chain run. Each log line on stdout,
//! then `sclb-import-done`; exit 0 done, 1 a block failed, 2 stopped (or a usage error).

use super::{DONE_MARK, ImportRequest};
use std::path::PathBuf;

pub const USAGE: &str = "usage: s7daemon-cli import-build --project COPY --build PLC
  [--original ORIG]            a failed source's block and the generated ones back from it
  [--other UPLOAD]             a merged build's other project (only read; on a mapped
                               or network drive copied locally for STEP 7)
  [--other-program P]          the S7 program's name in it
  [--other-folder ID]          the S7 program's Blocks folder id in UPLOAD (for duplicate names)
  [--program P]                the S7 program's name in COPY
  [--program-folder ID]        the S7 program's Blocks folder id in COPY (for duplicate names)
  [--order-file F]             order.txt (default) or patch.txt
  [--log FILE]                 default: import.log in PLC
  [--batch-bytes N]            the most bytes of sources one batch compiles (default 4 MB)
  [--source-per-block]         each block compiled in a batch gets its own source too
  [--remove-first]             each block removed before its source compiles (its users then
                               get time stamp conflicts);
                               by default a source compiles over its block, which keeps the
                               stamp of an interface left as it was
  [--no-restamp]               do not compile kept blocks still in a time stamp conflict again
                               from STEP 7's generated source (on by default; a block that
                               comes out other goes back from the original)
  [--restamp]                  the default (kept for scripts)";

/// The request the arguments after `import-build` give.
pub fn parse(args: &[String]) -> Result<ImportRequest, String> {
    let mut req = ImportRequest::new(PathBuf::new(), PathBuf::new());
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--project" => req.project = value()?.into(),
            "--build" => req.build = value()?.into(),
            "--original" => req.original = Some(value()?.into()),
            "--other" => req.other = Some(value()?.into()),
            "--other-program" => req.other_program = Some(value()?),
            "--other-folder" => req.other_folder = Some(value()?),
            "--program" => req.program = Some(value()?),
            "--program-folder" => req.program_folder = Some(value()?),
            "--order-file" => req.order_file = value()?,
            "--log" => req.log = Some(value()?.into()),
            "--batch-bytes" => {
                let v = value()?;
                req.batch_bytes = (v.parse().ok())
                    .filter(|n| *n > 0)
                    .ok_or_else(|| format!("--batch-bytes {v}: a number of bytes"))?;
            }
            "--source-per-block" => req.source_per_block = true,
            "--restamp" => req.restamp = true,
            "--no-restamp" => req.restamp = false,
            "--remove-first" => req.compile_over = false,
            other => return Err(format!("unknown option {other}")),
        }
    }
    if req.project.as_os_str().is_empty() || req.build.as_os_str().is_empty() {
        return Err("--project and --build are needed".into());
    }
    if req.other_program.is_some() && req.other.is_none() {
        return Err("--other-program goes with --other".into());
    }
    if req.other_folder.is_some() && req.other.is_none() {
        return Err("--other-folder goes with --other".into());
    }
    Ok(req)
}

/// The whole command: the import through `s7`, its lines on stdout, the exit code.
pub fn main(args: &[String], s7: &mut dyn crate::step7::Step7) -> i32 {
    let mut req = match parse(args) {
        Ok(req) => req,
        Err(e) => {
            eprintln!("s7daemon: {e}\n{USAGE}");
            return 2;
        }
    };
    req.echo = true;
    req.step7_dir = super::step7_dir();
    let report = super::run(&req, s7);
    if let Some(e) = &report.error
        && report.blocks.is_empty()
    {
        eprintln!("s7daemon: {e}");
    }
    println!("{DONE_MARK}");
    report.exit_code()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn the_options() {
        let r = parse(&args(
            "--project C:\\p\\copy --build C:\\b\\plc1 --original C:\\p\\orig --other C:\\p\\up --other-program S7_Up --order-file patch.txt --batch-bytes 60000 --source-per-block --no-restamp",
        ))
        .unwrap();
        assert_eq!(r.project, PathBuf::from("C:\\p\\copy"));
        assert_eq!(r.original, Some(PathBuf::from("C:\\p\\orig")));
        assert_eq!(r.other_program.as_deref(), Some("S7_Up"));
        assert_eq!(r.order_file, "patch.txt");
        assert_eq!(r.batch_bytes, 60000);
        assert!(r.source_per_block);
        assert!(!r.restamp);
        assert!(ImportRequest::new(PathBuf::new(), PathBuf::new()).restamp);
        assert!(
            parse(&args("--project x --build y --restamp"))
                .unwrap()
                .restamp
        );
        let table = [
            ("--project x", "--project and --build are needed"),
            (
                "--project x --build y --other-program P",
                "--other-program goes with --other",
            ),
            (
                "--project x --build y --batch-bytes 0",
                "--batch-bytes 0: a number of bytes",
            ),
            ("--project x --build y --nope", "unknown option --nope"),
            ("--project", "--project needs a value"),
        ];
        for (line, want) in table {
            assert_eq!(parse(&args(line)).unwrap_err(), want, "{line}");
        }
    }
}
