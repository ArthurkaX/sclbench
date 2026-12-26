//! git, run as a program (`git` on PATH, or the setting): hidden on Windows, its output read.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct Git {
    pub program: String,
    pub dir: PathBuf,
}

/// The identity of commits s7daemon makes itself (the base ref), and of the user's commits when
/// git has none configured.
const NAME: &str = "s7daemon";
const EMAIL: &str = "s7daemon@localhost";

impl Git {
    pub fn new(program: &str, dir: &Path) -> Git {
        Git {
            program: if program.is_empty() {
                "git".into()
            } else {
                program.into()
            },
            dir: dir.to_path_buf(),
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(&self.program);
        c.arg("-C").arg(&self.dir).args(args);
        c.env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        c
    }

    /// Runs git; its stdout, or an error with its stderr.
    pub fn run(&self, args: &[&str]) -> Result<String, String> {
        self.run_with(args, &[], None)
    }

    /// Runs git with environment variables and stdin.
    pub fn run_with(
        &self,
        args: &[&str],
        env: &[(&str, &str)],
        stdin: Option<&[u8]>,
    ) -> Result<String, String> {
        let bytes = self.run_bytes(args, env, stdin)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn run_bytes(
        &self,
        args: &[&str],
        env: &[(&str, &str)],
        stdin: Option<&[u8]>,
    ) -> Result<Vec<u8>, String> {
        let mut c = self.command(args);
        c.envs(env.iter().copied());
        c.stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        let mut child = c
            .spawn()
            .map_err(|e| format!("{}: {e} (is git installed and on PATH?)", self.program))?;
        // stdin from a thread: git may fill its stdout before it has read all of it
        let writer = match (stdin, child.stdin.take()) {
            (Some(data), Some(mut pipe)) => {
                let data = data.to_vec();
                Some(std::thread::spawn(move || {
                    let _ = pipe.write_all(&data);
                }))
            }
            _ => None,
        };
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if let Some(w) = writer {
            let _ = w.join();
        }
        if out.status.success() {
            Ok(out.stdout)
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            Err(format!(
                "git {}: {}",
                args.first().copied().unwrap_or(""),
                err.trim()
            ))
        }
    }

    pub fn is_repo(&self) -> bool {
        self.dir.join(".git").exists()
    }

    /// `-c user.name=… -c user.email=…` when git has no identity configured.
    fn identity(&self) -> Vec<String> {
        let has = |key: &str| {
            self.run(&["config", key])
                .is_ok_and(|v| !v.trim().is_empty())
        };
        if has("user.name") && has("user.email") {
            Vec::new()
        } else {
            vec![
                "-c".into(),
                format!("user.name={NAME}"),
                "-c".into(),
                format!("user.email={EMAIL}"),
            ]
        }
    }

    /// `git add -A` and a commit; `None` when there was nothing to commit.
    pub fn commit_all(&self, message: &str) -> Result<Option<String>, String> {
        self.run(&["add", "-A"])?;
        if self.run(&["status", "--porcelain"])?.trim().is_empty() {
            return Ok(None);
        }
        let mut args: Vec<String> = self.identity();
        args.extend(["commit".into(), "-q".into(), "-m".into(), message.into()]);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.run(&refs)?;
        Ok(Some(
            self.run(&["rev-parse", "--short", "HEAD"])?
                .trim()
                .to_string(),
        ))
    }

    pub fn branch(&self) -> String {
        self.run(&["symbolic-ref", "--short", "-q", "HEAD"])
            .map(|b| b.trim().to_string())
            .unwrap_or_else(|_| "(detached)".into())
    }

    /// The commit a ref names, if it exists.
    pub fn resolve(&self, reference: &str) -> Option<String> {
        self.run(&[
            "rev-parse",
            "-q",
            "--verify",
            &format!("{reference}^{{commit}}"),
        ])
        .ok()
        .map(|s| s.trim().to_string())
    }

    /// The files under `prefix` of a commit: path → content.
    pub fn read_tree(&self, commit: &str, prefix: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
        let list = self.run(&["ls-tree", "-r", "-z", "--full-tree", commit, "--", prefix])?;
        let mut entries: Vec<(String, String)> = Vec::new();
        for rec in list.split('\0').filter(|r| !r.is_empty()) {
            // "<mode> <type> <hash>\t<path>"
            let (meta, path) = rec
                .split_once('\t')
                .ok_or_else(|| format!("git ls-tree: {rec:?}"))?;
            let mut m = meta.split(' ');
            let (_, kind, hash) = (m.next(), m.next(), m.next());
            if kind == Some("blob") {
                entries.push((path.to_string(), hash.unwrap_or_default().to_string()));
            }
        }
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let input: String = entries.iter().map(|(_, h)| format!("{h}\n")).collect();
        let out = self.run_bytes(&["cat-file", "--batch"], &[], Some(input.as_bytes()))?;
        let mut rest = &out[..];
        let mut files = Vec::new();
        for (path, hash) in entries {
            // "<hash> blob <size>\n<content>\n"
            let nl = rest
                .iter()
                .position(|&b| b == b'\n')
                .ok_or("git cat-file: short output")?;
            let head = String::from_utf8_lossy(&rest[..nl]).into_owned();
            let size: usize = head
                .rsplit(' ')
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| format!("git cat-file: {head:?} for {hash}"))?;
            let body = rest
                .get(nl + 1..nl + 1 + size)
                .ok_or("git cat-file: short output")?;
            files.push((path, body.to_vec()));
            rest = rest.get(nl + 2 + size..).unwrap_or(&[]);
        }
        Ok(files)
    }

    /// A new commit on `reference` whose tree is the ref's old tree with `set` written and `remove`
    /// taken away (paths with `/`); its parent the old commit. Through a scratch index, so the
    /// user's index and working tree stay as they are.
    pub fn update_ref_tree(
        &self,
        reference: &str,
        scratch: &Path,
        set: &[(String, Vec<u8>)],
        remove: &[String],
        message: &str,
    ) -> Result<String, String> {
        std::fs::create_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
        let index = scratch.join("index");
        let index_s = index.display().to_string();
        let env = [("GIT_INDEX_FILE", index_s.as_str())];
        let old = self.resolve(reference);
        match &old {
            Some(c) => self.run_with(&["read-tree", c], &env, None)?,
            None => self.run_with(&["read-tree", "--empty"], &env, None)?,
        };
        let mut info = String::new();
        if !set.is_empty() {
            // the contents as blobs, from files: one git for all
            let blobs = scratch.join("blobs");
            let _ = std::fs::remove_dir_all(&blobs);
            std::fs::create_dir_all(&blobs).map_err(|e| e.to_string())?;
            let mut paths = String::new();
            for (i, (_, bytes)) in set.iter().enumerate() {
                let f = blobs.join(i.to_string());
                std::fs::write(&f, bytes).map_err(|e| format!("{}: {e}", f.display()))?;
                paths += &format!("{}\n", f.display());
            }
            let hashes = self.run_with(
                &["hash-object", "-w", "--no-filters", "--stdin-paths"],
                &[],
                Some(paths.as_bytes()),
            )?;
            let _ = std::fs::remove_dir_all(&blobs);
            let hashes: Vec<&str> = hashes.lines().collect();
            if hashes.len() != set.len() {
                return Err("git hash-object: fewer hashes than files".into());
            }
            for ((path, _), hash) in set.iter().zip(hashes) {
                info += &format!("100644 {hash}\t{path}\n");
            }
        }
        for path in remove {
            info += &format!("0 {}\t{path}\n", "0".repeat(40));
        }
        if !info.is_empty() {
            self.run_with(
                &["update-index", "--index-info"],
                &env,
                Some(info.as_bytes()),
            )?;
        }
        let tree = self
            .run_with(&["write-tree"], &env, None)?
            .trim()
            .to_string();
        let ident = [
            ("GIT_AUTHOR_NAME", NAME),
            ("GIT_AUTHOR_EMAIL", EMAIL),
            ("GIT_COMMITTER_NAME", NAME),
            ("GIT_COMMITTER_EMAIL", EMAIL),
        ];
        let mut args = vec!["commit-tree", tree.as_str(), "-m", message];
        if let Some(c) = &old {
            args.extend(["-p", c.as_str()]);
        }
        let commit = self.run_with(&args, &ident, None)?.trim().to_string();
        self.run(&["update-ref", reference, &commit])?;
        let _ = std::fs::remove_file(&index);
        Ok(commit)
    }
}
