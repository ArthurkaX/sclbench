//! STEP 7's COM session in one 32-bit process for a whole run: `s7com32.exe` (the binary, Windows
//! only) holds `Simatic.Simatic` and the project open and takes commands as JSON lines. Here the
//! conversation's types ([`protocol`]), the daemon's side of it ([`client`]) and the helper's
//! decisions that need no Windows ([`rules`]).

pub mod client;
pub mod protocol;
pub mod rules;

#[cfg(test)]
mod never {
    /// The helper's code, read as text: it runs only on Windows, its rules are checked everywhere.
    const HELPER: [(&str, &str); 9] = [
        ("com.rs", include_str!("helper/com.rs")),
        ("editors.rs", include_str!("helper/editors.rs")),
        ("mod.rs", include_str!("helper/mod.rs")),
        ("project.rs", include_str!("helper/project.rs")),
        ("read.rs", include_str!("helper/read.rs")),
        ("online.rs", include_str!("helper/online.rs")),
        ("smoke.rs", include_str!("helper/smoke.rs")),
        ("win.rs", include_str!("helper/win.rs")),
        ("write.rs", include_str!("helper/write.rs")),
    ];

    fn helper(file: &str) -> &'static str {
        HELPER
            .iter()
            .find(|(name, _)| *name == file)
            .unwrap_or_else(|| panic!("no helper {file}"))
            .1
    }

    /// A function's whole text, from its signature to the closing brace at column 0.
    fn body<'a>(code: &'a str, signature: &str) -> &'a str {
        let at = code
            .find(signature)
            .unwrap_or_else(|| panic!("no {signature}"));
        let rest = &code[at..];
        let end = rest[1..].find("\n}").map_or(rest.len(), |i| i + 2);
        &rest[..end]
    }

    /// UnattendedServerMode silences the dialogs of the user's own editor process, and
    /// `Projects.Remove` deletes the project from the disk; no property is put at all.
    #[test]
    fn unattended_mode_and_project_removal() {
        for (file, code) in HELPER {
            assert!(!code.contains("\"UnattendedServerMode\""), "{file}");
            assert!(!code.contains("DISPATCH_PROPERTYPUT"), "{file}");
            for line in code.lines() {
                assert!(
                    !(line.contains("Projects") && line.contains("Remove")),
                    "{file}: {line}"
                );
            }
        }
    }

    /// The online listing does not take a failed or empty `OnlineBlocks` read for a CPU without
    /// blocks; `online_upload` (a wanted subset of blocks) keeps per-block answers.
    #[test]
    fn an_empty_online_listing_is_no_connection() {
        let code = helper("online.rs");
        let list = body(code, "pub fn online_list(");
        assert!(list.contains("items_result()"), "COM error not passed on");
        assert!(list.contains("NO_CPU_BLOCKS"), "empty list accepted");
        let upload = body(code, "pub fn online_upload(");
        assert!(
            !upload.contains("NO_CPU_BLOCKS"),
            "upload is a wanted subset"
        );
    }

    /// The online commands read the CPU and never write to it: no download, start, stop,
    /// reset, compress, delete, property put or time/password call exists anywhere in the
    /// helper besides `smoke.rs`, where only PLCSIM's guarded commands may call them.
    #[test]
    fn helper_never_writes_to_a_cpu() {
        for member in [
            "Download",
            "NewStart",
            "Restart",
            "Stop",
            "Reset",
            "Compress",
            "SetPGInterface",
            "DoVerb",
            "WriteToPlcMemoryCard",
        ] {
            for (file, code) in HELPER {
                if file == "smoke.rs" {
                    continue;
                }
                assert!(
                    !code.contains(&format!("\"{member}\"")),
                    "{file} names {member}"
                );
            }
        }
        for member in ["SetState", "SetScanMode", "StartPLCSim", "Connect"] {
            for (file, code) in HELPER {
                if file == "smoke.rs" {
                    continue;
                }
                assert!(
                    !code.contains(&format!("\"{member}\"")),
                    "{file} names {member}"
                );
            }
        }
        let online = helper("online.rs");
        assert_eq!(online.matches("\"Upload\"").count(), 1);
        assert!(online.contains("\"Upload\", vec![Variant::int(1)]"));
        assert!(
            !online.contains("\"Remove\""),
            "an online block Remove deletes it from the CPU"
        );
        assert!(
            online.contains("call_ref_i32(\"CompareOnlineOfflineEx\""),
            "the compare is the read of STEP 7's answer"
        );
    }

    /// The command loop waits for the stdin reader's event rather than a timed pump: a command
    /// waited up to 50 ms for the next line before, while window messages are still taken.
    #[test]
    fn next_line_is_woken_by_stdin_not_a_timer() {
        let next = body(helper("mod.rs"), "fn next_line");
        assert!(next.contains("wake.wait()"), "{next}");
        assert!(!next.contains("Duration::from_millis"), "{next}");
        let win = helper("win.rs");
        assert!(win.contains("MsgWaitForMultipleObjects(1"), "{win}");
        assert!(win.contains("SetEvent("), "{win}");
    }

    /// PLCSIM's write commands are reached only through [`require_plcsim`](smoke.rs), whose
    /// proof checks the S7ProSim object, its connection, a PLCSIM process in this session and
    /// the picked PLCSIM interface first.
    #[test]
    fn plcsim_writes_take_the_proof_first() {
        let smoke = helper("smoke.rs");
        assert_eq!(smoke.matches("\"Download\"").count(), 1);
        assert_eq!(smoke.matches("\"SetState\"").count(), 1);
        assert_eq!(smoke.matches("\"SetScanMode\"").count(), 1);
        assert_eq!(smoke.matches("\"StartPLCSim\"").count(), 1);
        assert_eq!(smoke.matches("\"Connect\"").count(), 1);
        let proof = body(smoke, "impl PlcsimProof");
        assert!(proof.contains("\"Download\""), "{proof}");
        assert!(proof.contains("\"SetState\""), "{proof}");
        let require = body(smoke, "fn require_plcsim");
        let ok = require.find("Ok(PlcsimProof").unwrap();
        for check in [
            ".prosim",
            ".connected",
            "plcsim_running()",
            "plcsim_logdev",
            "is_plcsim_interface",
            "GetState",
        ] {
            let at = require.find(check).unwrap_or_else(|| panic!("no {check}"));
            assert!(at < ok, "{check} is checked before the proof");
        }
        for (signature, risky) in [
            ("pub fn set_state", [".set_state("].as_slice()),
            ("pub fn set_scan_mode", ["\"SetScanMode\""].as_slice()),
            ("pub fn sys_data", [".download("].as_slice()),
            ("pub fn download", [".download("].as_slice()),
        ] {
            let f = body(smoke, signature);
            let checked = f
                .find("require_plcsim")
                .unwrap_or_else(|| panic!("{signature} checks first"));
            for r in risky {
                let at = f.find(r).unwrap_or_else(|| panic!("{signature} has {r}"));
                assert!(checked < at, "{signature}: {r} after the proof");
            }
        }
    }

    /// Stopping PLCSIM is TerminateProcess on a PID of `s7wsvapx.exe` in this very session;
    /// no shell command kills processes.
    #[test]
    fn plcsim_stops_only_its_own_processes() {
        let smoke = helper("smoke.rs");
        assert_eq!(smoke.matches("TerminateProcess(owned.0, 1)").count(), 1);
        assert_eq!(
            smoke
                .matches("OpenProcess(PROCESS_TERMINATE, 0, pid)")
                .count(),
            1
        );
        let stop = body(smoke, "pub fn stop");
        assert!(stop.find("own_plcsim_pids").unwrap() < stop.find("TerminateProcess").unwrap());
        assert!(smoke.contains(
            "p.exe.eq_ignore_ascii_case(PLCSIM_EXE) && win::session_of(p.pid) == Some(session)"
        ));
        for (file, code) in HELPER {
            for kill in ["TerminateProcess", "OpenProcess"] {
                // editors.rs already ends its own editor processes by PID; no other helper may
                if !matches!(file, "smoke.rs" | "editors.rs") {
                    assert!(!code.contains(kill), "{file} has {kill}");
                }
            }
            let lower = code.to_ascii_lowercase();
            for kill in ["taskkill", "pkill", "killall", "stop-process"] {
                assert!(!lower.contains(kill), "{file} has {kill}");
            }
        }
    }

    /// The read commands only read: no member that changes a project is called there.
    #[test]
    fn reads_only_read() {
        let read = helper("read.rs");
        for member in [
            "\"Remove\"",
            "\"Add\"",
            "\"Compile\"",
            "\"Copy\"",
            "\"Import\"",
        ] {
            assert!(!read.contains(member), "read.rs calls {member}");
        }
    }
}
