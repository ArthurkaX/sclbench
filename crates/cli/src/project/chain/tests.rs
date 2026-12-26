//! The chain driven by doubles of both sides: a build that writes a folder,
//! a verification that says what it is told, a VM that writes the summaries
//! its scripts write. Each can fail at a step.

use super::*;

const ORIG_GUEST: &str = "C:\\sim\\orig";
const NEW_GUEST: &str = "C:\\sim\\new";
const BUFFER: &str = "</EVENT_ID/>\r\nEvent 1 of 1 Event ID 16# 4302 \r\nMode transition from STARTUP to RUN\r\n04:39:18.961 PM\t11/30/2026\r\n";

fn outcome(verdict: Verdict, summary: &str) -> Outcome {
    Outcome {
        verdict,
        summary: summary.to_owned(),
        args: String::new(),
        items: Vec::new(),
    }
}

#[derive(Default)]
struct FakeLocal {
    fail: Option<Step>,
    verify: Option<Verdict>,
    calls: Vec<Step>,
    stl_sources: Vec<bool>,
    retry_stl_sources: Vec<bool>,
}

impl LocalSide for FakeLocal {
    fn build(&mut self, ask: &BuildAsk<'_>) -> Result<Outcome, String> {
        self.calls.push(Step::Build);
        self.stl_sources.push(ask.stl_sources);
        self.retry_stl_sources.push(ask.retry_stl_sources);
        if self.fail == Some(Step::Build) {
            return Err("build broke".into());
        }
        fs::create_dir_all(ask.out.join("00000001")).map_err(|e| e.to_string())?;
        Ok(outcome(Verdict::Ok, "2 lifted to SCL"))
    }

    fn verify(&mut self, ask: &VerifyAsk<'_>) -> Result<Outcome, String> {
        self.calls.push(Step::Verify);
        assert!(ask.imported.is_dir());
        Ok(outcome(
            self.verify.unwrap_or(Verdict::Ok),
            "code equal 2/2",
        ))
    }
}

struct FakeVm {
    fail: Option<Step>,
    /// The `import.json` an import writes; `None` is a clean import.
    import_json: Option<String>,
    /// The import fails before writing a summary, with this message.
    import_error: Option<String>,
    /// The rebuild's buffer.
    buffer: String,
    calls: Vec<Step>,
    /// The guest name of each import and the template and interface of each
    /// smoke test asked.
    names: Vec<String>,
    smokes: Vec<(Option<String>, Option<u32>)>,
}

impl Default for FakeVm {
    fn default() -> Self {
        Self {
            fail: None,
            import_json: None,
            import_error: None,
            buffer: BUFFER.to_owned(),
            names: Vec::new(),
            smokes: Vec::new(),
            calls: Vec::new(),
        }
    }
}

fn put(path: &Path, text: &str) -> Result<PathBuf, String> {
    fs::write(path, text).map_err(|e| e.to_string())?;
    Ok(path.to_owned())
}

impl VmSide for FakeVm {
    fn import(&mut self, ask: &ImportAsk<'_>) -> Result<Imported, String> {
        self.calls.push(Step::Import);
        if self.fail == Some(Step::Import) {
            return Err("the guest agent does not answer".into());
        }
        if let Some(message) = &self.import_error {
            return Err(message.clone());
        }
        assert!(ask.build.is_dir() && ask.original == ORIG_GUEST);
        self.names.push(ask.name.to_owned());
        let host = ask.out.join("project");
        fs::create_dir_all(&host).map_err(|e| e.to_string())?;
        let json = self.import_json.as_deref().unwrap_or(
            r#"{"kind":"import","compiled":2,"failed":0,"kept":1,"build":"X:\\out\\00000001",
            "blocks":[{"item":"FC1","outcome":"compiled"}]}"#,
        );
        Ok(Imported {
            summary: put(&ask.out.join("import.json"), json)?,
            guest: NEW_GUEST.to_owned(),
            host: Some(host),
        })
    }

    fn smoke(&mut self, ask: &SmokeAsk<'_>) -> Result<Smoked, String> {
        let out = ask.out;
        (self.smokes).push((ask.template.map(str::to_owned), ask.iface));
        let step = match ask.project {
            ORIG_GUEST => Step::SmokeOrig,
            _ => Step::SmokeNew,
        };
        self.calls.push(step);
        if self.fail == Some(step) {
            return Err("PLCSIM did not start".into());
        }
        let json = r#"{"kind":"smoke","download":{"ok":5,"failed":0},"state_end":"RUN_P",
            "steps":[{"item":"run","outcome":"ok","note":"RUN_P"}]}"#;
        let buffer = match step {
            Step::SmokeOrig => BUFFER,
            _ => &self.buffer,
        };
        Ok(Smoked {
            summary: put(&out.join("LOG.json"), json)?,
            diag: Some(put(&out.join("LOG.diag.txt"), buffer)?),
        })
    }
}

/// An empty work folder of its own for each test.
fn work(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sclbench-chain-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

/// A new store beside the work folder.
fn ledger(dir: &Path) -> PathBuf {
    let path = dir.with_extension("sclb");
    let _ = fs::remove_file(&path);
    if let Err(e) = Store::create(&path) {
        panic!("{}: {e}", path.display());
    }
    path
}

/// The store's runs, newest first.
fn runs_of(store: &Path) -> Vec<sclbench_db::Run> {
    match Store::open(store).and_then(|s| s.runs()) {
        Ok(runs) => runs,
        Err(e) => panic!("{}: {e}", store.display()),
    }
}

fn cleanup(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_file(dir.with_extension("sclb"));
}

fn options(dir: &Path) -> Options {
    Options {
        work: Some(dir.to_owned()),
        original_guest: Some(ORIG_GUEST.to_owned()),
        ..Options::default()
    }
}

fn go(store: &Path, options: &Options, local: &mut FakeLocal, vm: &mut FakeVm) -> Chain {
    let sides = Sides { local, vm };
    match run_with(store, options, sides) {
        Ok(chain) => chain,
        Err(failure) => panic!("the chain runs: {}", failure.message()),
    }
}

fn steps(chain: &Chain) -> Vec<(Step, Verdict)> {
    chain.ran.iter().map(|r| (r.step, r.verdict)).collect()
}

#[test]
fn a_chain_runs_every_step_and_records_each() {
    let dir = work("all");
    let store = ledger(&dir);
    let chain = go(
        &store,
        &options(&dir),
        &mut FakeLocal::default(),
        &mut FakeVm::default(),
    );
    assert_eq!(chain.stopped, None);
    assert_eq!(steps(&chain), Step::ALL.map(|s| (s, Verdict::Ok)).to_vec());
    assert_eq!(chain.verdict(), Verdict::Ok);
    let runs = runs_of(&store);
    let kinds: Vec<_> = runs.iter().rev().map(|r| r.kind.code()).collect();
    assert_eq!(
        kinds,
        ["build", "import", "verify", "smoke", "smoke", "compare"]
    );
    for (run, step) in runs.iter().rev().zip(Step::ALL) {
        let head = format!("chain={} step={}", chain.id, step.code());
        assert!(run.args.starts_with(&head), "{}", run.args);
    }
    // the import names its program, for the report's badges
    let import = runs.iter().find(|r| r.kind.code() == "import");
    assert!(import.is_some_and(|r| r.args.ends_with(" plc=00000001")));
    assert_eq!(
        runs[0].summary,
        "diag buffers equal without time stamps, 1 events"
    );
    assert!(dir.join("compare.txt").is_file() && dir.join("chain.json").is_file());
    cleanup(&dir);
}

#[test]
fn the_first_failed_step_stops_the_chain_with_a_failed_run() {
    let dir = work("stop");
    let store = ledger(&dir);
    let (mut local, mut vm) = (FakeLocal::default(), FakeVm::default());
    vm.fail = Some(Step::Import);
    let chain = go(&store, &options(&dir), &mut local, &mut vm);
    assert_eq!(
        steps(&chain),
        [(Step::Build, Verdict::Ok), (Step::Import, Verdict::Failed)]
    );
    let stop = chain.stopped.clone().expect("stopped");
    assert_eq!(
        (stop.step, stop.reason.as_str()),
        (Step::Import, "the guest agent does not answer")
    );
    assert_eq!(local.calls, [Step::Build]);
    let runs = runs_of(&store);
    assert_eq!(
        (runs.len(), runs[0].verdict, stop.run),
        (2, Verdict::Failed, Some(runs[0].id))
    );
    assert_eq!(chain.verdict(), Verdict::Failed);
    cleanup(&dir);
}

#[test]
fn a_crash_import_reason_and_stopped_at_reach_the_ledger() {
    let dir = work("crash-ledger");
    let store = ledger(&dir);
    let crash = "the helper showed a crash box: s7com32 [4242] [#32770]: Microsoft Visual C++ Runtime Library | Runtime Error! Program: ... abnormal program termination\nthe import stopped: s7com32.exe ended during compile_sources: the pipe closed; stopped at DB1078";
    let mut vm = FakeVm {
        import_error: Some(crash.into()),
        ..FakeVm::default()
    };
    let chain = go(&store, &options(&dir), &mut FakeLocal::default(), &mut vm);
    assert_eq!(
        steps(&chain),
        [(Step::Build, Verdict::Ok), (Step::Import, Verdict::Failed)]
    );
    let stop = chain.stopped.clone().expect("stopped");
    assert_eq!(stop.step, Step::Import);
    let runs = runs_of(&store);
    let run = runs
        .iter()
        .find(|r| r.kind.code() == "import" && r.args.starts_with(&format!("chain={} ", chain.id)))
        .expect("import in ledger");
    assert_eq!(run.verdict, Verdict::Failed);
    assert!(
        run.summary.contains("Microsoft Visual C++ Runtime Library")
            && run.summary.contains("abnormal program termination")
            && run.summary.contains("stopped at DB1078"),
        "{}",
        run.summary
    );
    cleanup(&dir);
}

#[test]
fn an_import_with_an_error_is_a_failed_step_and_stops_the_chain() {
    let dir = work("import-error");
    let store = ledger(&dir);
    let mut vm = FakeVm {
        import_json: Some(
            r#"{"kind":"import","finished":"2026-12-07T00:00:00Z","compiled":2,"failed":1,"kept":0,"build":"X:\\out\\00000001","error":"s7com32.exe ended during compile_sources: the pipe closed; stopped at DB1078"}"#
                .into(),
        ),
        ..FakeVm::default()
    };
    let chain = go(&store, &options(&dir), &mut FakeLocal::default(), &mut vm);
    assert_eq!(
        steps(&chain),
        [(Step::Build, Verdict::Ok), (Step::Import, Verdict::Failed)]
    );
    let stop = chain.stopped.clone().expect("stopped");
    assert_eq!(stop.step, Step::Import);
    assert!(stop.reason.contains("stopped at DB1078"), "{}", stop.reason);
    assert_eq!(chain.verdict(), Verdict::Failed);
    cleanup(&dir);
}

#[test]
fn a_resumed_chain_takes_what_the_earlier_steps_left() {
    let dir = work("resume");
    let store = ledger(&dir);
    let mut vm = FakeVm {
        fail: Some(Step::SmokeNew),
        ..FakeVm::default()
    };
    let first = go(&store, &options(&dir), &mut FakeLocal::default(), &mut vm);
    assert_eq!(first.stopped.map(|s| s.step), Some(Step::SmokeNew));
    let (mut local, mut vm) = (FakeLocal::default(), FakeVm::default());
    let again = Options {
        from: Some(Step::SmokeNew),
        original_guest: None,
        ..options(&dir)
    };
    let second = go(&store, &again, &mut local, &mut vm);
    assert_eq!(second.id, first.id);
    assert_eq!(
        steps(&second),
        [(Step::SmokeNew, Verdict::Ok), (Step::Compare, Verdict::Ok)]
    );
    assert!(local.calls.is_empty());
    assert_eq!(vm.calls, [Step::SmokeNew]);
    cleanup(&dir);
}

#[test]
fn an_import_made_outside_resumes_the_chain_at_verify() {
    let dir = work("outside");
    let store = ledger(&dir);
    let mut vm = FakeVm {
        fail: Some(Step::Import),
        ..FakeVm::default()
    };
    let first = go(&store, &options(&dir), &mut FakeLocal::default(), &mut vm);
    let imported = dir.join("by-hand");
    fs::create_dir_all(&imported).expect("dir");
    let again = Options {
        from: Some(Step::Verify),
        imported: Some(imported),
        imported_guest: Some(NEW_GUEST.to_owned()),
        ..options(&dir)
    };
    let mut local = FakeLocal {
        verify: Some(Verdict::Differs),
        ..FakeLocal::default()
    };
    let second = go(&store, &again, &mut local, &mut FakeVm::default());
    assert_eq!(second.id, first.id);
    let ran: Vec<_> = second.ran.iter().map(|r| r.step).collect();
    assert_eq!(ran, &Step::ALL[2..]);
    assert_eq!((second.verdict(), second.stopped), (Verdict::Differs, None));
    cleanup(&dir);
}

#[test]
fn a_step_lacking_its_input_does_not_run_and_records_nothing() {
    let dir = work("lacking");
    let store = ledger(&dir);
    let only = Options {
        only: Some(Step::Compare),
        ..options(&dir)
    };
    let chain = go(
        &store,
        &only,
        &mut FakeLocal::default(),
        &mut FakeVm::default(),
    );
    let stop = chain.stopped.expect("stopped");
    assert_eq!((stop.step, stop.run), (Step::Compare, None));
    assert!(stop.reason.contains("--from smoke-orig"), "{}", stop.reason);
    assert!(runs_of(&store).is_empty());
    // a new work folder: the first one kept the guest path given above
    let _ = fs::remove_dir_all(&dir);
    let none = Options {
        original_guest: None,
        ..options(&dir)
    };
    let chain = go(
        &store,
        &none,
        &mut FakeLocal::default(),
        &mut FakeVm::default(),
    );
    let stop = chain.stopped.expect("stopped");
    assert_eq!((stop.step, stop.run), (Step::Import, None));
    assert!(stop.reason.contains("--original-guest"), "{}", stop.reason);
    cleanup(&dir);
}

#[test]
fn buffers_apart_make_the_chain_differ() {
    let dir = work("differ");
    let store = ledger(&dir);
    let mut vm = FakeVm {
        buffer: BUFFER.replace("STARTUP to RUN", "RUN to STOP"),
        ..FakeVm::default()
    };
    let chain = go(&store, &options(&dir), &mut FakeLocal::default(), &mut vm);
    assert_eq!(
        chain.ran.last().map(|r| (r.step, r.verdict)),
        Some((Step::Compare, Verdict::Differs))
    );
    assert_eq!(chain.verdict(), Verdict::Differs);
    let compare = fs::read_to_string(dir.join("compare.txt")).expect("compare.txt");
    assert!(
        compare.starts_with("event 1\tdiffers\tline 2: "),
        "{compare}"
    );
    cleanup(&dir);
}

#[test]
fn a_new_build_forgets_the_import_made_from_the_old_one() {
    let dir = work("rebuild");
    let store = ledger(&dir);
    go(
        &store,
        &options(&dir),
        &mut FakeLocal::default(),
        &mut FakeVm::default(),
    );
    let build = Options {
        only: Some(Step::Build),
        ..options(&dir)
    };
    go(
        &store,
        &build,
        &mut FakeLocal::default(),
        &mut FakeVm::default(),
    );
    let verify = Options {
        only: Some(Step::Verify),
        ..options(&dir)
    };
    let chain = go(
        &store,
        &verify,
        &mut FakeLocal::default(),
        &mut FakeVm::default(),
    );
    assert_eq!(chain.stopped.map(|s| s.run), Some(None));
    // the original's smoke test does not depend on the build
    let compare = Options {
        only: Some(Step::SmokeNew),
        imported_guest: Some(NEW_GUEST.to_owned()),
        ..options(&dir)
    };
    let chain = go(
        &store,
        &compare,
        &mut FakeLocal::default(),
        &mut FakeVm::default(),
    );
    assert_eq!(steps(&chain), [(Step::SmokeNew, Verdict::Ok)]);
    let compare = Options {
        only: Some(Step::Compare),
        ..options(&dir)
    };
    let chain = go(
        &store,
        &compare,
        &mut FakeLocal::default(),
        &mut FakeVm::default(),
    );
    assert_eq!(steps(&chain), [(Step::Compare, Verdict::Ok)]);
    cleanup(&dir);
}

#[test]
fn an_import_made_outside_does_not_go_with_the_build() {
    let dir = work("refused");
    let store = ledger(&dir);
    let both = Options {
        imported: Some(dir.clone()),
        ..options(&dir)
    };
    let sides = Sides {
        local: &mut FakeLocal::default(),
        vm: &mut FakeVm::default(),
    };
    assert!(run_with(&store, &both, sides).is_err());
    cleanup(&dir);
}

#[test]
fn a_work_folder_belongs_to_one_store() {
    let dir = work("store");
    let store = ledger(&dir);
    go(
        &store,
        &options(&dir),
        &mut FakeLocal::default(),
        &mut FakeVm::default(),
    );
    let sides = Sides {
        local: &mut FakeLocal::default(),
        vm: &mut FakeVm::default(),
    };
    let other = run_with(Path::new("/plant/q.sclb"), &options(&dir), sides);
    let theirs = format!("holds the chain of {}", store.display());
    assert!(other.is_err_and(|f| f.message().contains(&theirs)));
    cleanup(&dir);
}

#[test]
fn the_plan_and_the_stamp() {
    let from = Options {
        from: Some(Step::SmokeOrig),
        ..Options::default()
    };
    assert_eq!(
        plan(&from),
        [Step::SmokeOrig, Step::SmokeNew, Step::Compare]
    );
    assert_eq!(plan(&Options::default()), Step::ALL);
    assert!(Step::Compare.depends_on(Step::Build) && !Step::SmokeOrig.depends_on(Step::Build));
    assert_eq!(stamp(0), "19700101T000000.000Z");
    assert_eq!(stamp(1_796_062_500_123), "20261130T181500.123Z");
    assert_eq!(stamp(951_868_799_999), "20000229T235959.999Z");
    let first = chain_id();
    assert_ne!(new_id(&first), first);
}

#[test]
fn two_builds_in_a_row_are_two_chains() {
    let dir = work("ids");
    let store = ledger(&dir);
    let only_build = Options {
        only: Some(Step::Build),
        ..options(&dir)
    };
    let mut local = FakeLocal::default();
    let first = go(&store, &only_build, &mut local, &mut FakeVm::default());
    let second = go(&store, &only_build, &mut local, &mut FakeVm::default());
    assert_ne!(first.id, second.id);
    cleanup(&dir);
}

#[test]
fn hand_made_smokes_feed_the_comparison() {
    let dir = work("hand");
    let store = ledger(&dir);
    assert!(fs::create_dir_all(&dir).is_ok());
    let (orig, new) = (dir.join("orig.diag.txt"), dir.join("new.diag.txt"));
    assert!(fs::write(&orig, BUFFER).is_ok() && fs::write(&new, BUFFER).is_ok());
    let given = Options {
        only: Some(Step::Compare),
        diag_orig: Some(orig.clone()),
        diag_new: Some(new.clone()),
        ..options(&dir)
    };
    let mut vm = FakeVm::default();
    let chain = go(&store, &given, &mut FakeLocal::default(), &mut vm);
    assert_eq!(steps(&chain), [(Step::Compare, Verdict::Ok)]);
    assert!(vm.calls.is_empty());
    assert_eq!(runs_of(&store)[0].kind, RunKind::Compare);
    // a buffer given with the step that makes it would be forgotten
    for from in [Step::SmokeOrig, Step::Build] {
        let refused = Options {
            from: Some(from),
            diag_orig: Some(orig.clone()),
            ..options(&dir)
        };
        let sides = Sides {
            local: &mut FakeLocal::default(),
            vm: &mut FakeVm::default(),
        };
        let err = run_with(&store, &refused, sides).err();
        assert!(err.is_some_and(|f| f.message().contains("--diag-orig")));
    }
    let new_only = Options {
        from: Some(Step::SmokeNew),
        diag_new: Some(new),
        ..options(&dir)
    };
    let sides = Sides {
        local: &mut FakeLocal::default(),
        vm: &mut FakeVm::default(),
    };
    assert!(run_with(&store, &new_only, sides).is_err());
    cleanup(&dir);
}

#[test]
fn the_smoke_settings_and_the_guest_name_reach_the_vm() {
    let dir = work("settings");
    let store = ledger(&dir);
    let set = Options {
        template: Some("C:\\sim\\host".into()),
        iface: Some(1),
        ..options(&dir)
    };
    let mut vm = FakeVm::default();
    go(&store, &set, &mut FakeLocal::default(), &mut vm);
    let host = (Some("C:\\sim\\host".to_owned()), Some(1));
    assert_eq!(vm.smokes, [host.clone(), host.clone()]);
    assert_eq!(vm.names, [vm::guest_name(&store)]);
    // kept for a resumed chain
    let again = Options {
        only: Some(Step::SmokeNew),
        ..options(&dir)
    };
    let mut vm = FakeVm::default();
    go(&store, &again, &mut FakeLocal::default(), &mut vm);
    assert_eq!(vm.smokes, [host]);
    cleanup(&dir);
}

fn recorded(step: Step) -> work::StepRun {
    work::StepRun {
        run: 1,
        verdict: "ok".into(),
        summary: String::new(),
        seconds: 0,
    }
    .tap(step)
}

trait Tap {
    fn tap(self, step: Step) -> Self;
}
impl Tap for work::StepRun {
    fn tap(mut self, step: Step) -> Self {
        self.run = step as i64 + 1;
        self
    }
}

fn finished_state() -> State {
    let mut state = State::new("c1".into(), "p.sclb".into());
    state.original_guest = Some("C:\\orig".into());
    state.template = Some("T".into());
    state.iface = Some(1);
    for step in Step::ALL {
        state.runs.insert(step, recorded(step));
    }
    state.outputs.imported = Some("/old".into());
    state.outputs.imported_guest = Some("C:\\old".into());
    state.outputs.diag_orig = Some("/o.txt".into());
    state.outputs.diag_new = Some("/n.txt".into());
    state
}

#[test]
fn a_new_imported_without_its_guest_forgets_the_old_guest_and_what_came_of_it() {
    let mut state = finished_state();
    let options = Options {
        imported: Some("/new".into()),
        ..Options::default()
    };
    take_options(&mut state, &options);
    assert_eq!(state.outputs.imported, Some("/new".into()));
    assert_eq!(state.outputs.imported_guest, None);
    assert_eq!(state.outputs.diag_new, None);
    assert!(!state.runs.contains_key(&Step::Verify));
    assert!(!state.runs.contains_key(&Step::SmokeNew));
    assert!(!state.runs.contains_key(&Step::Compare));
    // the original's smoke test does not depend on it
    assert!(state.outputs.diag_orig.is_some());
    assert!(state.runs.contains_key(&Step::SmokeOrig));
    assert!(missing(Step::SmokeNew, &state).is_some());
}

#[test]
fn a_new_imported_with_its_guest_keeps_the_guest_given() {
    let mut state = finished_state();
    let options = Options {
        imported: Some("/new".into()),
        imported_guest: Some("C:\\new".into()),
        ..Options::default()
    };
    take_options(&mut state, &options);
    assert_eq!(state.outputs.imported_guest, Some("C:\\new".into()));
}

#[test]
fn another_original_template_or_iface_forgets_the_original_smoke() {
    let changes = [
        Options {
            original_guest: Some("C:\\other".into()),
            ..Options::default()
        },
        Options {
            template: Some("T2".into()),
            ..Options::default()
        },
        Options {
            iface: Some(2),
            ..Options::default()
        },
    ];
    for options in changes {
        let mut state = finished_state();
        take_options(&mut state, &options);
        assert_eq!(state.outputs.diag_orig, None);
        assert!(!state.runs.contains_key(&Step::SmokeOrig));
        assert!(missing(Step::Compare, &state).is_some());
    }
}

#[test]
fn the_same_settings_again_forget_nothing() {
    let mut state = finished_state();
    let before = state.clone();
    let options = Options {
        original_guest: Some("C:\\orig".into()),
        template: Some("T".into()),
        iface: Some(1),
        imported: Some("/old".into()),
        ..Options::default()
    };
    take_options(&mut state, &options);
    assert_eq!(state, before);
}

#[test]
fn chain_build_passes_stl_sources() {
    let dir = work("stl-sources");
    let store = ledger(&dir);
    let options = Options {
        only: Some(Step::Build),
        stl_sources: true,
        retry_stl_sources: true,
        ..options(&dir)
    };
    let mut local = FakeLocal::default();
    let chain = go(&store, &options, &mut local, &mut FakeVm::default());
    assert_eq!(chain.stopped, None);
    assert_eq!(local.stl_sources, [true]);
    assert_eq!(local.retry_stl_sources, [true]);
    cleanup(&dir);
}
