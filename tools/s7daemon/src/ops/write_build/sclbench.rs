//! The `sclbench` commands of a write: the copy laid out from the `.sclb` (`project restore`),
//! the import recorded in its ledger (`runs add`), the copy compared with the original or with
//! the copy of the project before a patch (`verify`, `--expect-changed`). Only their JSON and exit codes are read; the commands are sclbench's own.

use crate::ops::sclbench_exe::{Ran, Sclbench, why};
use serde_json::Value;
use std::path::Path;

/// `sclbench project restore --json`: where the copy came from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restored {
    pub files: u64,
    /// The folder the `.sclb`'s project was imported from (the original, on the PC that made
    /// the `.sclb`).
    pub imported_from: Option<String>,
}

/// What the run needs of sclbench.
pub trait Cli {
    fn restore(&mut self, sclb: &Path, dir: &Path) -> Result<Restored, String>;
    /// `runs SCLB add --from import.json --note …`: the run's id in the ledger.
    fn record(&mut self, sclb: &Path, import_json: &Path, note: &str) -> Result<String, String>;
    /// `verify ORIG COPY --json [--record SCLB] [--expect-changed B1,B2]`: its JSON (exit 1, a
    /// difference, is still an answer).
    fn verify(
        &mut self,
        orig: &Path,
        copy: &Path,
        record: Option<&Path>,
        expect: &[String],
    ) -> Result<Value, String>;
}

fn json(ran: &Ran, what: &str) -> Result<Value, String> {
    serde_json::from_str(ran.stdout.trim()).map_err(|e| {
        format!(
            "sclbench {what}: its output is not JSON ({e}); {}",
            why(ran, what)
        )
    })
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

impl Cli for Sclbench {
    fn restore(&mut self, sclb: &Path, dir: &Path) -> Result<Restored, String> {
        let ran = self.run(&["project", "restore", &text(sclb), &text(dir), "--json"])?;
        if ran.code != Some(0) {
            return Err(why(&ran, "project restore"));
        }
        let v = json(&ran, "project restore")?;
        Ok(Restored {
            files: v["files"].as_u64().unwrap_or(0),
            imported_from: v["imported_from"].as_str().map(str::to_string),
        })
    }

    fn record(&mut self, sclb: &Path, import_json: &Path, note: &str) -> Result<String, String> {
        let (sclb, from) = (text(sclb), text(import_json));
        let ran = self.run(&["runs", &sclb, "add", "--from", &from, "--note", note])?;
        if ran.code != Some(0) {
            return Err(why(&ran, "runs add"));
        }
        // `run\tID\tVERDICT\tSUMMARY`
        ran.stdout
            .lines()
            .find_map(|l| l.strip_prefix("run\t"))
            .and_then(|rest| rest.split('\t').next())
            .map(str::to_string)
            .ok_or_else(|| format!("sclbench runs add: no run id in {:?}", ran.stdout.trim()))
    }

    fn verify(
        &mut self,
        orig: &Path,
        copy: &Path,
        record: Option<&Path>,
        expect: &[String],
    ) -> Result<Value, String> {
        let (orig, copy) = (text(orig), text(copy));
        let mut args = vec!["verify".to_string(), orig, copy, "--json".into()];
        if let Some(sclb) = record {
            args.extend(["--record".into(), text(sclb)]);
        }
        if !expect.is_empty() {
            args.extend(["--expect-changed".into(), expect.join(",")]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let ran = self.run(&args)?;
        match ran.code {
            Some(0 | 1) => json(&ran, "verify"),
            _ => Err(why(&ran, "verify")),
        }
    }
}

/// `verify`'s counts for the card: `440 equal · 4 notes · 2 differ`, and the blocks that differ.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verified {
    pub equal: u64,
    pub total: u64,
    /// Equal with a note (`differs` empty, notes said).
    pub notes: u64,
    pub differ: Vec<String>,
    pub missing: Vec<String>,
    /// The blocks expected to change (`--expect-changed`).
    pub expected: Vec<String>,
    /// verify's own verdict: every block equal, or with `--expect-changed` exactly those changed.
    pub passes: bool,
}

impl Verified {
    pub fn of(v: &Value) -> Verified {
        let s = &v["summary"];
        let n = |k: &str| s[k].as_u64().unwrap_or(0);
        let blocks = v["blocks"].as_array().cloned().unwrap_or_default();
        let named = |status: &str| -> Vec<String> {
            blocks
                .iter()
                .filter(|b| b["status"] == status)
                .filter_map(|b| b["block"].as_str().map(str::to_string))
                .collect()
        };
        let notes = blocks
            .iter()
            .filter(|b| b["status"] == "equal")
            .filter(|b| b["notes"].as_array().is_some_and(|a| !a.is_empty()))
            .count() as u64;
        let (differ, missing) = (named("differs"), named("missing"));
        let strings = |v: &Value| -> Vec<String> {
            (v.as_array().into_iter().flatten())
                .filter_map(|b| b.as_str().map(str::to_string))
                .collect()
        };
        let expected = strings(&v["expected_changed"]["expected"]);
        let passes = v["passes"]
            .as_bool()
            .unwrap_or(differ.is_empty() && missing.is_empty());
        Verified {
            equal: n("code_equal") + n("data_equal"),
            total: n("code_total") + n("data_total"),
            notes,
            differ,
            missing,
            expected,
            passes,
        }
    }

    /// The blocks that differ, are missing or extra: what a write changed.
    pub fn changed(v: &Value) -> Vec<String> {
        (v["blocks"].as_array().into_iter().flatten())
            .filter(|b| b["status"] != "equal")
            .filter_map(|b| b["block"].as_str().map(str::to_string))
            .collect()
    }

    pub fn line(&self) -> String {
        let mut parts = vec![format!("{} of {} equal", self.equal, self.total)];
        if !self.expected.is_empty() {
            parts.insert(
                0,
                format!(
                    "{} changed as written ({})",
                    self.expected.len(),
                    self.expected.join(" ")
                ),
            );
        }
        if self.notes > 0 {
            parts.push(format!("{} notes", self.notes));
        }
        // a block expected to change is said once, above
        let differ = (self.differ.iter())
            .filter(|d| !self.expected.contains(d))
            .count();
        if differ > 0 {
            parts.push(format!("{differ} differ"));
        }
        if !self.missing.is_empty() {
            parts.push(format!("{} missing", self.missing.len()));
        }
        parts.join(" · ")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;

    /// A `sclbench` that logs its arguments and answers as the real one does.
    pub(crate) fn fake_cli(dir: &Path, verify_exit: i32) -> PathBuf {
        let exe = dir.join("sclbench");
        let script = format!(
            r#"#!/bin/sh
echo "$@" >> "{log}"
case "$1 $2" in
  "project restore")
    if [ -e "$4" ] && [ -n "$(ls -A "$4")" ]; then echo "error: $4 is not empty" >&2; exit 2; fi
    mkdir -p "$4" && echo s7p > "$4/plant.s7p"
    echo '{{"dir":"'"$4"'","files":3,"bytes":10,"imported_from":"/plant/orig","imported_at":"x"}}' ;;
  *)
    if [ "$3" = add ]; then printf 'run\t17\tpassed\tcompiled 2\n'; exit 0; fi
    if [ "$1" = verify ]; then
      echo '{{"summary":{{"code_equal":2,"code_total":3,"data_equal":1,"data_total":1}},"blocks":[{{"block":"FC1","status":"equal","notes":["x"]}},{{"block":"FC2","status":"differs","notes":[]}}]}}'
      exit {verify_exit}
    fi
    echo "error: unknown $1" >&2; exit 2 ;;
esac
"#,
            log = dir.join("cli.log").display()
        );
        std::fs::write(&exe, script).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        // a test thread forking meanwhile holds the script's write handle until its exec: the
        // exec fails with ETXTBSY (26) until then
        for _ in 0..200 {
            match std::process::Command::new(&exe).arg("probe").output() {
                Err(e) if e.raw_os_error() == Some(26) => {
                    std::thread::sleep(std::time::Duration::from_millis(10))
                }
                _ => break,
            }
        }
        let _ = std::fs::remove_file(dir.join("cli.log"));
        exe
    }

    #[test]
    fn the_commands_and_their_answers() {
        let tmp = super::super::test_dir("wb-cli");
        let mut cli = Sclbench {
            exe: fake_cli(&tmp, 1),
        };
        let sclb = tmp.join("plant.sclb");
        let copy = tmp.join("copy");
        let r = cli.restore(&sclb, &copy).unwrap();
        assert_eq!(r.imported_from.as_deref(), Some("/plant/orig"));
        let again = cli.restore(&sclb, &copy).unwrap_err();
        assert!(again.contains("is not empty"), "{again}");
        let id = cli.record(&sclb, &tmp.join("import.json"), "note").unwrap();
        assert_eq!(id, "17");
        // exit 1: a difference, still an answer
        let v = Verified::of(&cli.verify(&sclb, &copy, Some(&sclb), &[]).unwrap());
        assert_eq!(v.line(), "3 of 4 equal · 1 notes · 1 differ");
        assert_eq!(v.differ, ["FC2"]);
        let log = std::fs::read_to_string(tmp.join("cli.log")).unwrap();
        let s = sclb.display();
        assert!(log.contains(&format!(
            "verify {s} {} --json --record {s}",
            copy.display()
        )));
        let expect = ["FB5".to_string(), "DB3".to_string()];
        cli.verify(&tmp.join("before"), &copy, None, &expect)
            .unwrap();
        let log = std::fs::read_to_string(tmp.join("cli.log")).unwrap();
        assert!(log.contains(&format!(
            "verify {} {} --json --expect-changed FB5,DB3",
            tmp.join("before").display(),
            copy.display()
        )));
    }

    #[test]
    fn a_failing_command_says_its_error() {
        let tmp = super::super::test_dir("wb-cli-fail");
        let mut cli = Sclbench {
            exe: fake_cli(&tmp, 2),
        };
        let err = cli
            .verify(&tmp.join("a"), &tmp.join("b"), None, &[])
            .unwrap_err();
        assert!(err.starts_with("sclbench verify ended with 2"), "{err}");
        let missing = Sclbench {
            exe: tmp.join("absent"),
        }
        .run(&["x"])
        .err()
        .unwrap();
        assert!(missing.contains("absent"), "{missing}");
    }
}
