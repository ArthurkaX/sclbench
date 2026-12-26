use super::*;

fn block_info(name: &str) -> crate::step7::BlockInfo {
    crate::step7::BlockInfo {
        name: name.into(),
        is_scl: false,
        language: None,
        family: String::new(),
        author: String::new(),
        version: String::new(),
    }
}

fn program_with(name: &str, parent: &str, folder: &str, blocks: &[&str]) -> ProgramBlocks {
    program_at(name, "", parent, folder, blocks)
}

fn program_at(
    name: &str,
    station: &str,
    cpu: &str,
    folder: &str,
    blocks: &[&str],
) -> ProgramBlocks {
    ProgramBlocks {
        program: ProgramRef {
            name: name.into(),
            parent: cpu.into(),
        },
        station: station.into(),
        cpu: cpu.into(),
        folder: Some(folder.into()),
        blocks: Some(blocks.iter().map(|b| block_info(b)).collect()),
        has_sources: true,
    }
}

#[test]
fn choose_refuses_duplicate_program_names_even_with_different_hit_counts() {
    let programs = vec![
        program_with("Alpha", "CPU1", "1", &["FB1", "FB2", "FB3"]),
        program_with("Alpha", "CPU2", "2", &["FB1"]),
    ];
    let order_blocks = ["FB1", "FB2", "FB3"].map(String::from);

    let with_name = choose(&programs, Some("Alpha"), None, &order_blocks).unwrap_err();
    assert!(
        with_name.contains("2 S7 programs named Alpha"),
        "{with_name}"
    );
    assert!(with_name.contains("--program-folder ID"), "{with_name}");
    assert!(
        with_name.contains("folder=1") && with_name.contains("folder=2"),
        "{with_name}"
    );
    assert!(
        with_name.contains("cpu=CPU1") && with_name.contains("cpu=CPU2"),
        "{with_name}"
    );

    let without_name = choose(&programs, None, None, &order_blocks).unwrap_err();
    assert!(
        without_name.contains("2 S7 programs named Alpha"),
        "{without_name}"
    );
    assert!(
        without_name.contains("--program-folder ID"),
        "{without_name}"
    );
    assert!(
        without_name.contains("folder=1") && without_name.contains("folder=2"),
        "{without_name}"
    );

    // Selecting by Blocks folder id chooses the exact program unambiguously.
    let (picked, hits) = choose(&programs, Some("Alpha"), Some("00000002"), &order_blocks).unwrap();
    assert_eq!(picked.cpu, "CPU2");
    assert_eq!(hits, 1);

    let distinct = vec![
        program_with("Alpha", "CPU1", "1", &["FB1", "FB2", "FB3"]),
        program_with("Beta", "CPU2", "2", &["FB1"]),
    ];
    let (picked, hits) = choose(&distinct, None, None, &order_blocks).unwrap();
    assert_eq!(picked.program.name, "Alpha");
    assert_eq!(hits, 3);
}

#[test]
fn pick_side_program_distinguishes_cpus_and_stations_and_refuses_missing_cpu() {
    let two_cpus = [
        program_at("Alpha", "Station 1", "CPU1", "00000001", &["FC1"]),
        program_at("Alpha", "Station 1", "CPU2", "00000002", &["FC2"]),
    ];
    assert_eq!(
        pick_side_program(
            &two_cpus,
            "Alpha",
            "Station 1",
            "CPU1",
            "orig",
            "--program-folder"
        )
        .unwrap()
        .unwrap()
        .folder
        .as_deref(),
        Some("00000001")
    );
    assert_eq!(
        pick_side_program(
            &two_cpus,
            "Alpha",
            "Station 1",
            "CPU2",
            "orig",
            "--program-folder"
        )
        .unwrap()
        .unwrap()
        .folder
        .as_deref(),
        Some("00000002")
    );
    let reversed = [two_cpus[1].clone(), two_cpus[0].clone()];
    assert_eq!(
        pick_side_program(
            &reversed,
            "Alpha",
            "Station 1",
            "CPU1",
            "orig",
            "--program-folder"
        )
        .unwrap()
        .unwrap()
        .folder
        .as_deref(),
        Some("00000001")
    );

    // Two stations with identical CPU and program names are told apart by station.
    let two_stations = [
        program_at("Alpha", "Station A", "CPU1", "00000001", &["FC1"]),
        program_at("Alpha", "Station B", "CPU1", "00000002", &["FC2"]),
    ];
    assert_eq!(
        pick_side_program(
            &two_stations,
            "Alpha",
            "Station B",
            "CPU1",
            "orig",
            "--program-folder"
        )
        .unwrap()
        .unwrap()
        .folder
        .as_deref(),
        Some("00000002")
    );
    let amb = pick_side_program(
        &two_stations,
        "Alpha",
        "",
        "CPU1",
        "orig",
        "--program-folder",
    )
    .unwrap_err();
    assert!(
        amb.contains("Station A") && amb.contains("Station B"),
        "{amb}"
    );
    assert!(amb.contains("--program-folder"), "{amb}");

    // Without CPU, duplicate names are still refused.
    assert!(pick_side_program(&two_cpus, "Alpha", "", "", "orig", "--program-folder").is_err());
    // CPU with backslash is refused.
    assert!(
        pick_side_program(
            &two_cpus,
            "Alpha",
            "Station 1",
            r"A\B",
            "orig",
            "--program-folder"
        )
        .is_err()
    );
}

#[test]
fn duplicate_program_names_in_original_or_other_refuse_before_any_write() {
    let order = "FC2\tfc2.scl\r\n";

    let mut b = Build::new("dup-orig", order, &[("fc2.scl", FC6)]);
    let mut s7 = Studio::new(&["FC2"]);
    b.original(&mut s7, &["FC2"]);
    let orig_dir = b.root.join("orig");
    s7.projects.entry(orig_dir).or_default().push(program_with(
        "S7 Program",
        "CPU2",
        "2",
        &["FC2"],
    ));
    let ran = b.run(&mut s7);
    let err = ran.report.error.as_deref().unwrap_or_default();
    assert!(err.contains("2 S7 programs named S7 Program"), "{err}");
    assert!(err.contains("--program-folder ID"), "{err}");
    assert!(err.contains("folder=2"), "{err}");
    assert!(s7.calls.is_empty(), "{:?}", s7.calls);
    assert_eq!(ran.report.exit_code(), 2);

    let mut b = Build::new("dup-other", "FC2\tcopy-other\r\n", &[]);
    let mut s7 = Studio::new(&["FC2"]);
    b.other(&mut s7, &["FC2"]);
    let up_dir = b.root.join("up");
    s7.projects
        .entry(up_dir)
        .or_default()
        .push(program_with("S7 Program", "CPU2", "2", &["FC2"]));
    let ran = b.run(&mut s7);
    let err = ran.report.error.as_deref().unwrap_or_default();
    assert!(err.contains("2 S7 programs named S7 Program"), "{err}");
    assert!(err.contains("--other-folder ID"), "{err}");
    assert!(err.contains("folder=2"), "{err}");
    assert!(s7.calls.is_empty(), "{:?}", s7.calls);
    assert_eq!(ran.report.exit_code(), 2);
}

fn empty_program(name: &str, parent: &str) -> ProgramBlocks {
    ProgramBlocks {
        program: ProgramRef {
            name: name.into(),
            parent: parent.into(),
        },
        station: String::new(),
        cpu: parent.into(),
        folder: None,
        blocks: None,
        has_sources: false,
    }
}

#[test]
fn empty_duplicate_without_blocks_does_not_block_choose_original_or_other() {
    let programs = vec![
        empty_program("Alpha", "CPU2"),
        program_with("Alpha", "CPU1", "1", &["FB1", "FB2"]),
    ];
    let order_blocks = ["FB1"].map(String::from);
    let (picked, hits) = choose(&programs, Some("Alpha"), None, &order_blocks).unwrap();
    assert_eq!(picked.program.parent, "CPU1");
    assert_eq!(hits, 1);

    let mut b = Build::new("empty-dup-orig", "FC2\tfc2.scl\r\n", &[("fc2.scl", FC6)]);
    let mut s7 = Studio::new(&["FC2"]);
    b.original(&mut s7, &["FC2"]);
    let orig_dir = b.root.join("orig");
    s7.projects
        .entry(orig_dir)
        .or_default()
        .push(empty_program("S7 Program", "CPU2"));
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.error, None, "{:?}", ran.raw_log);

    let mut b = Build::new("empty-dup-other", "FC2\tcopy-other\r\n", &[]);
    let mut s7 = Studio::new(&["FC2"]);
    b.other(&mut s7, &["FC2"]);
    let up_dir = b.root.join("up");
    s7.projects
        .entry(up_dir)
        .or_default()
        .push(empty_program("S7 Program", "CPU2"));
    let ran = b.run(&mut s7);
    assert_eq!(ran.report.error, None, "{:?}", ran.raw_log);
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RecordedCall {
    op: &'static str,
    station: String,
    cpu: String,
    from_station: String,
    from_cpu: String,
}

struct RecordingStep7 {
    target_programs: Vec<ProgramBlocks>,
    projects: BTreeMap<PathBuf, Vec<ProgramBlocks>>,
    log_paths: BTreeMap<Option<PathBuf>, Vec<(String, String)>>,
    active_location: Option<(ProgramRef, String, String)>,
    side_locations: BTreeMap<(PathBuf, String), (String, String)>,
    calls: Vec<RecordedCall>,
}

impl RecordingStep7 {
    fn loc(&self, p: &ProgramRef) -> (String, String) {
        match &self.active_location {
            Some((t, st, cpu)) if t == p => (st.clone(), cpu.clone()),
            _ => (String::new(), String::new()),
        }
    }

    fn record(&mut self, op: &'static str, p: &ProgramRef) {
        let (station, cpu) = self.loc(p);
        self.calls.push(RecordedCall {
            op,
            station,
            cpu,
            from_station: String::new(),
            from_cpu: String::new(),
        });
    }

    fn has_write(&self) -> bool {
        self.calls.iter().any(|c| {
            matches!(
                c.op,
                "write_symbols" | "add_source" | "compile_source" | "remove_blocks" | "copy_blocks"
            )
        })
    }
}

impl Step7 for RecordingStep7 {
    fn snapshot(&mut self, _out: &Path) -> Result<Option<crate::s7p_read::ProjectSnap>, String> {
        Ok(None)
    }
    fn generate(
        &mut self,
        only: Option<&[crate::step7::Wanted]>,
        out: &Path,
    ) -> Result<crate::step7::Generated, String> {
        let _ = std::fs::create_dir_all(out);
        let mut blocks = Vec::new();
        for w in only.into_iter().flatten() {
            self.record("generate", &w.program);
            let f = out.join(format!("{}.awl", w.name));
            let _ = std::fs::write(
                &f,
                format!("FUNCTION {} : VOID\nBEGIN\nEND_FUNCTION\n", w.name),
            );
            blocks.push(crate::step7::GenBlock {
                program: 0,
                block: w.name.clone(),
                symbol: None,
                result: Ok(f),
            });
        }
        Ok(crate::step7::Generated {
            programs: vec![],
            blocks,
            sources: vec![],
            symbols: vec![],
        })
    }
    fn write(
        &mut self,
        _program: &ProgramRef,
        _block: &str,
        _source: &Path,
        _out: &Path,
    ) -> Result<String, String> {
        Ok("ok".into())
    }
    fn write_source(
        &mut self,
        _program: &ProgramRef,
        _name: &str,
        _source: &Path,
        _out: &Path,
    ) -> Result<String, String> {
        Ok("ok".into())
    }
    fn write_symbols(
        &mut self,
        program: &ProgramRef,
        _file: &Path,
        _flag: crate::symbols::ImportFlag,
        _out: &Path,
    ) -> Result<String, String> {
        self.record("write_symbols", program);
        Ok("symbols imported (mode 2, returned 0): ok".into())
    }
    fn copy_block(
        &mut self,
        _program: &ProgramRef,
        _block: &str,
        _from: Option<&Path>,
        _out: &Path,
    ) -> Result<String, String> {
        Ok("ok".into())
    }
    fn programs(
        &mut self,
        project: Option<&Path>,
        _out: &Path,
    ) -> Result<Vec<ProgramBlocks>, String> {
        match project {
            None => Ok(self.target_programs.clone()),
            Some(p) => Ok(self.projects.get(p).cloned().unwrap_or_default()),
        }
    }
    fn set_program_location(&mut self, program: &ProgramRef, station: &str, cpu: &str) {
        self.active_location = if cpu.is_empty() {
            None
        } else {
            Some((program.clone(), station.to_owned(), cpu.to_owned()))
        };
    }
    fn set_side_location(&mut self, project: &Path, program: &str, station: &str, cpu: &str) {
        let key = (project.to_path_buf(), program.to_owned());
        if cpu.is_empty() {
            self.side_locations.remove(&key);
        } else {
            self.side_locations
                .insert(key, (station.to_owned(), cpu.to_owned()));
        }
    }
    fn resolve_program(
        &mut self,
        project: Option<&Path>,
        program: &str,
        station: &str,
        cpu: &str,
    ) -> Result<(), String> {
        self.calls.push(RecordedCall {
            op: "resolve_program",
            station: station.to_owned(),
            cpu: cpu.to_owned(),
            from_station: String::new(),
            from_cpu: String::new(),
        });
        let key = project.map(Path::to_path_buf);
        if let Some(entries) = self.log_paths.get(&key) {
            let where_ = match project {
                None => "the project".to_string(),
                Some(p) => p.display().to_string(),
            };
            s7com::rules::select_by_location(
                entries.iter().map(|(n, lp)| (n.as_str(), lp.as_str())),
                &where_,
                program,
                station,
                cpu,
            )?;
        }
        Ok(())
    }
    fn copy_blocks(
        &mut self,
        program: &ProgramRef,
        from: BlockFrom,
        blocks: &[String],
        _out: &Path,
    ) -> Result<Vec<Result<String, String>>, String> {
        let (station, cpu) = self.loc(program);
        let (from_station, from_cpu) = match from {
            BlockFrom::Library => (String::new(), String::new()),
            BlockFrom::Project { station, cpu, .. } => (station.to_owned(), cpu.to_owned()),
        };
        self.calls.push(RecordedCall {
            op: "copy_blocks",
            station,
            cpu,
            from_station,
            from_cpu,
        });
        Ok(blocks.iter().map(|b| Ok(format!("{b} copied"))).collect())
    }
    fn remove_blocks(
        &mut self,
        program: &ProgramRef,
        _blocks: &[String],
        _out: &Path,
    ) -> Result<(), String> {
        self.record("remove_blocks", program);
        Ok(())
    }
    fn add_source(
        &mut self,
        program: &ProgramRef,
        _name: &str,
        _file: &Path,
        _out: &Path,
    ) -> Result<(), String> {
        self.record("add_source", program);
        Ok(())
    }
    fn compile_source(
        &mut self,
        program: &ProgramRef,
        _name: &str,
        _fresh: bool,
        _out: &Path,
    ) -> Result<(), String> {
        self.record("compile_source", program);
        Ok(())
    }
    fn original_ready(&mut self, _project: &Path, _out: &Path) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn run_carries_station_and_cpu_to_every_call_for_ambiguous_projects_both_orders() {
    for reverse in [false, true] {
        let order = "FC2\tfc2.scl\r\nFC3\tcopy-other\r\nFC4\tgenerate\r\n";
        let b = Build::new(&format!("amb-run-{reverse}"), order, &[("fc2.scl", FC6)]);
        std::fs::write(b.req.build.join("Symbols.sdf"), "sym\n").unwrap();
        let orig_dir = b.root.join("orig");
        let up_dir = b.root.join("up");
        std::fs::create_dir_all(&orig_dir).unwrap();
        std::fs::create_dir_all(&up_dir).unwrap();

        let mut target_programs = vec![
            program_at(
                "Shared",
                "Station A",
                "CPU1",
                "00000001",
                &["FC2", "FC3", "FC4"],
            ),
            program_at(
                "Shared",
                "Station B",
                "CPU1",
                "00000002",
                &["FC2", "FC3", "FC4"],
            ),
        ];
        let mut orig_programs = vec![
            program_at("Shared", "Station A", "CPU1", "00000001", &["FC2", "FC4"]),
            program_at("Shared", "Station B", "CPU1", "00000002", &["FC2", "FC4"]),
        ];
        let mut other_programs = vec![
            program_at("Shared", "UpSt A", "CPU9", "00000011", &["FC3"]),
            program_at("Shared", "UpSt B", "CPU9", "00000012", &["FC3"]),
        ];
        if reverse {
            target_programs.reverse();
            orig_programs.reverse();
            other_programs.reverse();
        }
        let mut projects = BTreeMap::new();
        projects.insert(orig_dir.clone(), orig_programs);
        projects.insert(up_dir.clone(), other_programs);

        let mut log_paths = BTreeMap::new();
        log_paths.insert(
            None,
            vec![
                ("Shared".into(), r"P\Station A\CPU1\Shared".into()),
                ("Shared".into(), r"P\Station B\CPU1\Shared".into()),
            ],
        );
        log_paths.insert(
            Some(orig_dir.clone()),
            vec![
                ("Shared".into(), r"P\Station A\CPU1\Shared".into()),
                ("Shared".into(), r"P\Station B\CPU1\Shared".into()),
            ],
        );
        log_paths.insert(
            Some(up_dir.clone()),
            vec![
                ("Shared".into(), r"U\UpSt A\CPU9\Shared".into()),
                ("Shared".into(), r"U\UpSt B\CPU9\Shared".into()),
            ],
        );

        let mut s7 = RecordingStep7 {
            target_programs,
            projects,
            log_paths,
            active_location: None,
            side_locations: BTreeMap::new(),
            calls: Vec::new(),
        };
        let mut req = ImportRequest::new(b.req.project.clone(), b.req.build.clone());
        req.program = Some("Shared".into());
        req.program_folder = Some("00000002".into());
        req.original = Some(orig_dir);
        req.other = Some(up_dir);
        req.other_folder = Some("00000012".into());

        let report = run(&req, &mut s7);
        assert_eq!(report.error, None, "reverse={reverse}: {:?}", s7.calls);

        // Every write/generate call carries Station B / CPU1 (never Station A).
        for c in &s7.calls {
            if c.op == "resolve_program" {
                continue;
            }
            assert_eq!(c.station, "Station B", "reverse={reverse}: {c:?}");
            assert_eq!(c.cpu, "CPU1", "reverse={reverse}: {c:?}");
            if !c.from_cpu.is_empty() {
                assert!(
                    (c.from_station == "Station B" && c.from_cpu == "CPU1")
                        || (c.from_station == "UpSt B" && c.from_cpu == "CPU9"),
                    "reverse={reverse}: {c:?}"
                );
            }
        }
        assert!(s7.calls.iter().any(|c| c.op == "write_symbols"));
        assert!(s7.calls.iter().any(|c| c.op == "add_source"));
        assert!(s7.calls.iter().any(|c| c.op == "compile_source"));
        assert!(s7.calls.iter().any(|c| c.op == "generate"));
        assert!(
            s7.calls
                .iter()
                .any(|c| c.op == "copy_blocks" && c.from_station == "UpSt B")
        );
        assert!(
            s7.calls
                .iter()
                .any(|c| c.op == "copy_blocks" && c.from_station == "Station B")
        );
    }
}

#[test]
fn run_sends_no_station_or_cpu_for_unique_program_even_with_short_log_path() {
    let order = "FC2\tfc2.scl\r\nFC4\tgenerate\r\n";
    let b = Build::new("unique-short-lp", order, &[("fc2.scl", FC6)]);
    std::fs::write(b.req.build.join("Symbols.sdf"), "sym\n").unwrap();
    let orig_dir = b.root.join("orig");
    std::fs::create_dir_all(&orig_dir).unwrap();

    let mut projects = BTreeMap::new();
    projects.insert(
        orig_dir.clone(),
        vec![program_at(
            "Only",
            "Station A",
            "CPU1",
            "00000001",
            &["FC2", "FC4"],
        )],
    );
    let mut log_paths = BTreeMap::new();
    log_paths.insert(None, vec![("Only".into(), "Only".into())]);
    log_paths.insert(Some(orig_dir.clone()), vec![("Only".into(), "Only".into())]);

    let mut s7 = RecordingStep7 {
        target_programs: vec![program_at(
            "Only",
            "Station A",
            "CPU1",
            "00000001",
            &["FC2", "FC4"],
        )],
        projects,
        log_paths,
        active_location: None,
        side_locations: BTreeMap::new(),
        calls: Vec::new(),
    };
    let mut req = ImportRequest::new(b.req.project.clone(), b.req.build.clone());
    req.program = Some("Only".into());
    req.original = Some(orig_dir);

    let report = run(&req, &mut s7);
    assert_eq!(report.error, None);
    for c in &s7.calls {
        assert_ne!(c.op, "resolve_program", "unexpected resolve: {c:?}");
        assert!(c.station.is_empty() && c.cpu.is_empty(), "{c:?}");
        assert!(c.from_station.is_empty() && c.from_cpu.is_empty(), "{c:?}");
    }
}

#[test]
fn run_refuses_ambiguous_short_log_path_before_any_write() {
    let order = "FC2\tfc2.scl\r\n";
    let b = Build::new("amb-short-lp", order, &[("fc2.scl", FC6)]);
    let orig_dir = b.root.join("orig");
    std::fs::create_dir_all(&orig_dir).unwrap();

    let mut projects = BTreeMap::new();
    projects.insert(
        orig_dir.clone(),
        vec![
            program_at("Shared", "Station A", "CPU1", "00000001", &["FC2"]),
            program_at("Shared", "Station B", "CPU1", "00000002", &["FC2"]),
        ],
    );
    let mut log_paths = BTreeMap::new();
    log_paths.insert(
        None,
        vec![
            ("Shared".into(), r"P\Station A\CPU1\Shared".into()),
            ("Shared".into(), r"P\Station B\CPU1\Shared".into()),
        ],
    );
    // Staged original returned short LogPath without station/CPU.
    log_paths.insert(
        Some(orig_dir.clone()),
        vec![
            ("Shared".into(), "Shared".into()),
            ("Shared".into(), "Shared".into()),
        ],
    );

    let mut s7 = RecordingStep7 {
        target_programs: vec![
            program_at("Shared", "Station A", "CPU1", "00000001", &["FC2"]),
            program_at("Shared", "Station B", "CPU1", "00000002", &["FC2"]),
        ],
        projects,
        log_paths,
        active_location: None,
        side_locations: BTreeMap::new(),
        calls: Vec::new(),
    };
    let mut req = ImportRequest::new(b.req.project.clone(), b.req.build.clone());
    req.program = Some("Shared".into());
    req.program_folder = Some("00000002".into());
    req.original = Some(orig_dir);

    let report = run(&req, &mut s7);
    let err = report.error.as_deref().unwrap_or_default();
    assert!(err.contains("no station/CPU in LogPath"), "{err}");
    assert!(
        !s7.has_write(),
        "write occurred before refusal: {:?}",
        s7.calls
    );
}
