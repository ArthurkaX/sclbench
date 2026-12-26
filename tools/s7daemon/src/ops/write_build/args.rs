//! `s7daemon-cli write-build`: the tray's write without the tray (agents, scripts, a test).

use super::{FIRST_ORDER, Request, folder_name};
use std::path::PathBuf;

pub const USAGE: &str =
    "usage: s7daemon-cli write-build --sclb PLANT.sclb --build DIR (--copy-to DIR | --into PROJECT)
  --copy-to DIR         a new copy of the original, laid out from the .sclb
  --into PROJECT        a project there: your copy of the original (order.txt, verify equal first)
                        or the copy this .sclb wrote before (--order patch.txt)
  [--plc PLC]           the program folder under the build (default PLC)
  [--name NAME]         the copy's name (default: the folder's name)
  [--original DIR]      the original project: a block that fails to compile gets its original back
                        (default: the folder the .sclb was imported from, when it is here)
  [--order FILE]        order.txt (default) or patch.txt (sclbench build --patch, with --into)
  [--no-verify]         no sclbench verify after the import
  [--text]              text in place of JSON
Exit code 0: written, every block compiled (blocks of a copy that differ from the original: a
warning); 1: refused, failed, a block missing, or a patch not changing exactly what it wrote;
2: usage.";

/// The request and whether the report is text.
pub fn parse(args: &[String]) -> Result<(Request, bool), String> {
    let mut it = args.iter();
    let (mut sclb, mut build, mut copy_to, mut into) = (None, None, None, None);
    let mut r = Request {
        sclb: PathBuf::new(),
        build: PathBuf::new(),
        plc: "PLC".into(),
        copy_to: PathBuf::new(),
        existing: false,
        name: String::new(),
        order: FIRST_ORDER.into(),
        verify: true,
        original: None,
    };
    let mut text = false;
    while let Some(flag) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--sclb" => sclb = Some(value()?),
            "--build" => build = Some(value()?),
            "--copy-to" => copy_to = Some(value()?),
            "--into" => into = Some(value()?),
            "--plc" => r.plc = value()?,
            "--name" => r.name = value()?,
            "--original" => r.original = Some(value()?.into()),
            "--order" => r.order = value()?,
            "--no-verify" => r.verify = false,
            "--text" => text = true,
            other => return Err(format!("unknown option {other:?}")),
        }
    }
    r.sclb = sclb.ok_or("--sclb is needed")?.into();
    r.build = build.ok_or("--build is needed")?.into();
    let target = match (copy_to, into) {
        (Some(_), Some(_)) => return Err("--copy-to or --into, not both".into()),
        (None, None) => return Err("--copy-to or --into is needed".into()),
        (Some(dir), None) => dir,
        (None, Some(dir)) => {
            r.existing = true;
            dir
        }
    };
    r.copy_to = target.into();
    if r.name.is_empty() {
        r.name = folder_name(&r.copy_to.display().to_string());
    }
    Ok((r, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn the_options() {
        let (r, text) = parse(&args(
            r"--sclb D:\a.sclb --build D:\b --copy-to D:\S7\A_R\ --original D:\S7\A --no-verify",
        ))
        .unwrap();
        assert_eq!(r.name, "A_R");
        assert_eq!(
            (r.plc.as_str(), r.order.as_str(), r.verify, text),
            ("PLC", "order.txt", false, false)
        );
        assert_eq!(r.original, Some(PathBuf::from(r"D:\S7\A")));
        let (r, text) = parse(&args(
            "--sclb a --build b --copy-to c --name N --plc P2 --text",
        ))
        .unwrap();
        assert_eq!((r.name.as_str(), r.plc.as_str(), text), ("N", "P2", true));
        let (r, _) = parse(&args(
            r"--sclb a --build b --into D:\S7\A_R --order patch.txt",
        ))
        .unwrap();
        assert_eq!((r.name.as_str(), r.existing), ("A_R", true));
        assert_eq!(r.mode(), super::super::Mode::Patch);
        let table = [
            ("--build b --copy-to c", "--sclb is needed"),
            ("--sclb a --copy-to c", "--build is needed"),
            ("--sclb a --build b", "--copy-to or --into is needed"),
            (
                "--sclb a --build b --copy-to c --into d",
                "--copy-to or --into, not both",
            ),
            ("--sclb a --build", "--build needs a value"),
            ("--sclb a --force", "unknown option \"--force\""),
        ];
        for (line, want) in table {
            assert_eq!(parse(&args(line)).unwrap_err(), want, "{line}");
        }
    }
}
