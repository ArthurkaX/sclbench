//! File reads only replace changed, unsourced data blocks in an explicit export.
//! Every refusal stays in the original GenerateSource request.
use super::*;
use crate::s7p_read::ProgramSnap;
use std::fs;

pub(in crate::ops) struct Batch<'a> {
    project: &'a ProjectRef,
    local: usize,
    total: usize,
    warning: Option<String>,
    reasons: Vec<String>,
}

impl<'a> Batch<'a> {
    pub(super) fn new(project: &'a ProjectRef) -> Self {
        Self {
            project,
            local: 0,
            total: 0,
            warning: None,
            reasons: Vec::new(),
        }
    }

    pub(in crate::ops) fn no_snapshot(&mut self, count: usize) {
        self.total = count;
        self.warning = Some("no project file snapshot".into());
    }

    pub(in crate::ops) fn read(
        &mut self,
        sync: &SyncDir,
        s7: &mut dyn Step7,
        snap: &ProjectSnap,
        plcs: &[String],
        fetch: &mut Vec<Wanted>,
        files: &mut BTreeMap<Key, File>,
    ) {
        self.total = fetch.iter().filter(|w| w.kind == WantedKind::Block).count();
        let mut requests = BTreeMap::new();
        for (index, w) in fetch.iter().enumerate() {
            if w.kind != WantedKind::Block
                || !(w.name.starts_with("DB") || w.name.starts_with("UDT"))
            {
                continue;
            }
            let Some((pos, p)) = unique_program(snap, &w.program) else {
                self.reasons.push(format!("{}: ambiguous program", w.name));
                continue;
            };
            let Some(folder) = p.folder.as_deref().map(sclbench_s7p::normalize_folder_id) else {
                self.reasons.push(format!("{}: no file snapshot", w.name));
                continue;
            };
            if folder.len() != 8
                || !folder.bytes().all(|b| b.is_ascii_hexdigit())
                || blocks::parse_block(&w.name).as_ref() != Some(&w.name)
            {
                self.reasons
                    .push(format!("{}: invalid folder or block", w.name));
                continue;
            }
            requests.insert(
                index,
                Request {
                    folder,
                    plc: &plcs[pos],
                    program: p,
                    name: &w.name,
                },
            );
        }
        if requests.is_empty() {
            return;
        }
        let mut results = match self.run(sync, requests.values()) {
            Ok(results) => results,
            Err(e) => {
                self.warning = Some(e);
                return;
            }
        };
        let after = results
            .values()
            .any(Result::is_ok)
            .then(|| s7.reread())
            .flatten();
        let mut done = BTreeSet::new();
        for (index, req) in requests {
            let k = key(req.plc, req.name);
            match req.checked(&mut results, after.as_ref()) {
                Ok(file) => {
                    files.insert(k, file);
                    done.insert(index);
                }
                Err(e) => self.reasons.push(format!("{k}: {e}")),
            }
        }
        self.local = done.len();
        let mut keep = (0..fetch.len()).map(|index| !done.contains(&index));
        fetch.retain(|_| keep.next().unwrap());
    }

    fn run<'b>(
        &self,
        sync: &SyncDir,
        requests: impl Iterator<Item = &'b Request<'b>>,
    ) -> Result<Results, String> {
        let exe = sync.sclbench.clone().ok_or("sclbench not found")?;
        let path = self.project.path.as_deref().ok_or("no project path")?;
        fs::create_dir_all(sync.scratch("")).map_err(|e| e.to_string())?;
        let scratch = sync.scratch(&format!("texts-{}", crate::util::unique()));
        fs::create_dir(&scratch).map_err(|e| e.to_string())?;
        let result = (|| {
            let list = scratch.join("wanted.txt");
            let dir = scratch.join("out");
            let mut entries = BTreeSet::new();
            for request in requests {
                if !entries.insert((request.folder.clone(), request.name.to_string())) {
                    return Err("ambiguous block folder".into());
                }
            }
            let input: String = entries
                .iter()
                .map(|(folder, name)| format!("{folder} {name}\n"))
                .collect();
            fs::write(&list, input).map_err(|e| e.to_string())?;
            let ran = sclbench_exe::Sclbench { exe }.run(&[
                "project",
                "stl",
                path,
                "--generate-source",
                list.to_str().ok_or("invalid path")?,
                "--out",
                dir.to_str().ok_or("invalid path")?,
            ])?;
            if ran.code != Some(0) {
                return Err(sclbench_exe::why(&ran, "project stl"));
            }
            let mut results = Results::new();
            for line in ran.stdout.lines() {
                let mut fields = line.splitn(3, '\t');
                let (Some(folder), Some(name), Some(status)) =
                    (fields.next(), fields.next(), fields.next())
                else {
                    return Err("invalid source status".into());
                };
                let id = (folder.to_owned(), name.to_owned());
                if !entries.remove(&id) {
                    return Err("unexpected source status".into());
                }
                let text = match status.parse::<usize>() {
                    Ok(len) => load(&dir.join(folder).join(format!("{name}.awl")), name, len),
                    Err(_) => Err(status.to_string()),
                };
                results.insert(id, text);
            }
            Ok(results)
        })();
        let _ = fs::remove_dir_all(scratch);
        result
    }

    pub(super) fn report(self, r: &mut Report) {
        let counts = format!(
            "{} from files, {} from STEP 7",
            self.local,
            self.total - self.local
        );
        r.summary += &format!("; texts: {counts}");
        r.facts.push(("texts", counts));
        if let Some(e) = self.warning {
            r.summary += &format!("; warning: {e}, using STEP 7");
        }
        if !self.reasons.is_empty() {
            r.facts.push(("texts_fallback", self.reasons.join("; ")))
        }
    }
}

type Results = BTreeMap<(String, String), Result<String, String>>;

struct Request<'a> {
    folder: String,
    plc: &'a str,
    program: &'a ProgramSnap,
    name: &'a str,
}

fn unique_program<'a>(
    snap: &'a ProjectSnap,
    program: &ProgramRef,
) -> Option<(usize, &'a ProgramSnap)> {
    let mut matches = snap
        .programs
        .iter()
        .enumerate()
        .filter(|(_, p)| &p.program == program);
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

impl Request<'_> {
    fn checked(&self, results: &mut Results, after: Option<&ProjectSnap>) -> Result<File, String> {
        let text = results
            .remove(&(self.folder.clone(), self.name.into()))
            .ok_or("missing source status")??;
        let b = self
            .program
            .blocks
            .get(self.name)
            .ok_or("missing initial stamp")?;
        let (_, next) = after
            .and_then(|a| unique_program(a, &self.program.program))
            .ok_or("cannot recheck project files")?;
        if b.stamp.is_empty()
            || next.folder != self.program.folder
            || next.blocks.get(self.name) != Some(b)
        {
            return Err("block changed while reading".into());
        }
        // The text also shows the names and types of the blocks it is
        // declared with.
        let types = |p: &'_ ProgramSnap| -> Vec<_> {
            let typed = |name: &str| ["FB", "SFB", "UDT"].iter().any(|k| name.starts_with(k));
            let named = p.blocks.iter().filter(|(name, _)| typed(name));
            named.map(|(n, b)| (n.clone(), b.clone())).collect()
        };
        if types(next) != types(self.program) {
            return Err("an FB or UDT changed while reading".into());
        }
        Ok(File {
            path: view_path(self.plc, &blocks::stem(self.name, b.symbol.as_deref())),
            text,
        })
    }
}

fn load(path: &Path, name: &str, len: usize) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let (head, end) = if let Some(number) = name.strip_prefix("DB") {
        (format!("DATA_BLOCK DB {number}\r\n"), "END_DATA_BLOCK")
    } else {
        (format!("TYPE UDT {}\r\n", &name[3..]), "END_TYPE")
    };
    if bytes.len() != len
        || !bytes.starts_with(head.as_bytes())
        || !bytes.ends_with(format!("\r\n{end}\r\n\r\n").as_bytes())
        || bytes.contains(&0)
    {
        return Err("incomplete or wrong source".into());
    }
    let text = normalize(&blocks::decode(&bytes));
    let body = if name.starts_with("DB") {
        text.split_once("\nBEGIN\n")
            .is_some_and(|(_, values)| values.lines().any(|line| line.contains(" := ")))
    } else {
        text.split_once("\n  STRUCT\n").is_some_and(|(_, fields)| {
            fields.contains("\n  END_STRUCT ;\n") && fields.contains(" : ")
        })
    };
    if !body {
        return Err("missing source body".into());
    }
    Ok(text)
}
