//! The tools of the agent mode that read: `list_dir`, `read_file` and `grep`, over one folder and
//! nothing outside it. A path is relative to the folder; `..`, an absolute path and a link that
//! leads out are refused. Output is limited, with a hint how to ask for the rest.

use super::chat::Tool;
use std::path::{Component, Path, PathBuf};

const LIST_MAX: usize = 300;
pub const READ_DEFAULT: usize = 300;
const READ_MAX: usize = 600;
const READ_CHARS: usize = 30_000;
const GREP_MAX: usize = 80;
const GREP_LINE: usize = 240;

pub struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    pub fn new(dir: &Path) -> Result<Self, String> {
        let root = dir
            .canonicalize()
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        match root.is_dir() {
            true => Ok(Sandbox { root }),
            false => Err(format!("{}: not a folder", dir.display())),
        }
    }

    /// `rel` under the root, with links resolved, or why not.
    fn resolve(&self, rel: &str) -> Result<PathBuf, String> {
        let path = Path::new(rel.trim());
        if path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(format!(
                "{rel}: a path inside the folder, without `..` and not absolute"
            ));
        }
        let full = self
            .root
            .join(path)
            .canonicalize()
            .map_err(|_| format!("{rel}: no such file or folder"))?;
        match full.starts_with(&self.root) {
            true => Ok(full),
            false => Err(format!("{rel}: outside the folder")),
        }
    }

    /// The entries of a folder, folders with a `/`, sorted.
    pub fn list_dir(&self, rel: &str) -> Result<String, String> {
        let dir = self.resolve(rel)?;
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .map_err(|e| format!("{rel}: {e}"))?
            .filter_map(Result::ok)
            .map(|e| {
                let mut name = e.file_name().to_string_lossy().into_owned();
                if e.path().is_dir() {
                    name.push('/');
                }
                name
            })
            .collect();
        names.sort();
        let total = names.len();
        names.truncate(LIST_MAX);
        let mut text = names.join("\n");
        if total > LIST_MAX {
            text += &format!(
                "\n... {} more entries (use grep, or list a subfolder)",
                total - LIST_MAX
            );
        }
        Ok(text)
    }

    /// Lines `offset` (from 1) to `offset + limit` of a file, numbered.
    pub fn read_file(&self, rel: &str, offset: usize, limit: usize) -> Result<String, String> {
        let file = self.resolve(rel)?;
        let bytes = std::fs::read(&file).map_err(|e| format!("{rel}: {e}"))?;
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.lines().collect();
        let first = offset.max(1);
        let limit = limit.clamp(1, READ_MAX);
        let mut out = String::new();
        let mut shown = 0;
        for (n, line) in lines.iter().enumerate().skip(first - 1).take(limit) {
            if out.len() + line.len() > READ_CHARS {
                break;
            }
            out += &format!("{}\t{line}\n", n + 1);
            shown += 1;
        }
        let next = first + shown;
        if next <= lines.len() {
            out += &format!(
                "... {} more lines of {} (read_file with offset={next})\n",
                lines.len() + 1 - next,
                lines.len()
            );
        } else if lines.is_empty() {
            out = "(empty file)\n".to_owned();
        }
        Ok(out)
    }

    /// The lines under `rel` matching `pattern` (Rust regex syntax), `path:line:text`.
    pub fn grep(&self, pattern: &str, rel: &str) -> Result<String, String> {
        let re = regex::Regex::new(pattern).map_err(|e| format!("pattern: {e}"))?;
        let start = self.resolve(if rel.trim().is_empty() { "." } else { rel })?;
        let mut files = Vec::new();
        self.collect(&start, &mut files);
        files.sort();
        let mut out = Vec::new();
        let mut more = false;
        'files: for file in &files {
            let Ok(bytes) = std::fs::read(file) else {
                continue;
            };
            let name = file
                .strip_prefix(&self.root)
                .unwrap_or(file)
                .display()
                .to_string()
                // the model is told paths with `/`; Windows prints `\`
                .replace('\\', "/");
            for (n, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
                if !re.is_match(line) {
                    continue;
                }
                if out.len() == GREP_MAX {
                    more = true;
                    break 'files;
                }
                let line: String = line.trim().chars().take(GREP_LINE).collect();
                out.push(format!("{name}:{}:{line}", n + 1));
            }
        }
        if out.is_empty() {
            return Ok("no match".to_owned());
        }
        let mut text = out.join("\n");
        if more {
            text += &format!("\n... more than {GREP_MAX} matches (narrow the pattern or the path)");
        }
        Ok(text)
    }

    /// The files under `path` that stay inside the root: a link is followed only when it does not
    /// leave it.
    fn collect(&self, path: &Path, files: &mut Vec<PathBuf>) {
        let Ok(real) = path.canonicalize() else {
            return;
        };
        if !real.starts_with(&self.root) {
            return;
        }
        if real.is_file() {
            files.push(real);
            return;
        }
        let Ok(entries) = std::fs::read_dir(&real) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            // a link back into the folder would be walked twice and one up forever: links are skipped
            if entry.file_type().is_ok_and(|t| !t.is_symlink()) {
                self.collect(&entry.path(), files);
            }
        }
    }
}

fn object(properties: serde_json::Value, required: &[&str]) -> serde_json::Value {
    serde_json::json!({"type": "object", "properties": properties, "required": required})
}

/// The five tools as the model sees them.
pub fn definitions() -> Vec<Tool> {
    vec![
        Tool {
            name: "list_dir",
            description: "List a folder of the project export (folders end with /). Path is relative to the export root; empty is the root.",
            parameters: object(serde_json::json!({"path": {"type": "string"}}), &[]),
        },
        Tool {
            name: "read_file",
            description: "Read a file of the export with line numbers. offset is the first line (from 1), limit the number of lines (default 300, at most 600).",
            parameters: object(
                serde_json::json!({"path": {"type": "string"}, "offset": {"type": "integer"}, "limit": {"type": "integer"}}),
                &["path"],
            ),
        },
        Tool {
            name: "grep",
            description: "Search the export with a regular expression (Rust syntax): path:line:text, at most 80 lines. path narrows the search to a file or a folder.",
            parameters: object(
                serde_json::json!({"pattern": {"type": "string"}, "path": {"type": "string"}}),
                &["pattern"],
            ),
        },
        Tool {
            name: "propose",
            description: "Propose names for the variables of your unit. Each entry: var (the positional name as listed), name, comment, why (the evidence), type (symbols only, optional). With dry_run true nothing is stored and every entry is checked; refused entries come back with the reason. With dry_run false the passing entries are stored and the refused come back, and the export is brought up to date.",
            parameters: object(
                serde_json::json!({
                    "entries": {"type": "array", "items": object(serde_json::json!({
                        "var": {"type": "string"}, "name": {"type": "string"},
                        "comment": {"type": "string"}, "why": {"type": "string"},
                        "type": {"type": "string"}}), &["var", "name", "comment", "why"])},
                    "dry_run": {"type": "boolean"}}),
                &["entries"],
            ),
        },
        Tool {
            name: "done",
            description: "Say that you are finished with this unit: every variable you could name honestly has been proposed.",
            parameters: object(serde_json::json!({"summary": {"type": "string"}}), &[]),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> (PathBuf, Sandbox) {
        let dir = std::env::temp_dir().join(format!(
            "sclbench-tools-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("blocks")).unwrap();
        std::fs::write(dir.join("INDEX.md"), "index\nsecond\n").unwrap();
        let text: String = (1..=10).map(|n| format!("line {n} STAT{n}\n")).collect();
        std::fs::write(dir.join("blocks/FB1.scl"), text).unwrap();
        let sandbox = Sandbox::new(&dir).unwrap();
        (dir, sandbox)
    }

    #[test]
    fn the_folder_is_listed_read_and_searched() {
        let (dir, sb) = folder();
        assert_eq!(sb.list_dir("").unwrap(), "INDEX.md\nblocks/");
        assert_eq!(sb.list_dir("blocks").unwrap(), "FB1.scl");
        let read = sb.read_file("blocks/FB1.scl", 3, 2).unwrap();
        assert_eq!(
            read,
            "3\tline 3 STAT3\n4\tline 4 STAT4\n... 6 more lines of 10 (read_file with offset=5)\n"
        );
        assert!(
            sb.read_file("blocks/FB1.scl", 9, 50)
                .unwrap()
                .ends_with("10\tline 10 STAT10\n")
        );
        assert_eq!(
            sb.grep("STAT1\\b", "").unwrap(),
            "blocks/FB1.scl:1:line 1 STAT1"
        );
        assert_eq!(
            sb.grep("STAT", "blocks/FB1.scl").unwrap().lines().count(),
            10
        );
        assert_eq!(sb.grep("nothing", "").unwrap(), "no match");
        assert!(sb.grep("(", "").unwrap_err().starts_with("pattern:"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn nothing_outside_the_folder_is_reachable() {
        let (dir, sb) = folder();
        for bad in ["../x", "blocks/../../x", "/etc/passwd", "..", "blocks/.."] {
            assert!(sb.read_file(bad, 1, 5).is_err(), "{bad}");
            assert!(sb.list_dir(bad).is_err(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    // Symbolic links need a privilege on Windows: the test is Unix only.
    #[cfg(unix)]
    #[test]
    fn links_out_of_the_folder_are_not_followed() {
        let (dir, sb) = folder();
        let outside = std::env::temp_dir().join(format!("sclbench-outside-{}", std::process::id()));
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "STAT secret\n").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("link")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), dir.join("blocks/leak.txt"))
            .unwrap();
        assert!(
            sb.read_file("link/secret.txt", 1, 5)
                .unwrap_err()
                .contains("outside")
        );
        assert!(
            sb.read_file("blocks/leak.txt", 1, 5)
                .unwrap_err()
                .contains("outside")
        );
        assert!(sb.list_dir("link").is_err());
        assert!(!sb.grep("secret", "").unwrap().contains("secret.txt"));
        assert!(sb.grep("secret", "link").is_err());
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(outside);
    }

    #[test]
    fn output_is_limited_with_a_hint() {
        let (dir, sb) = folder();
        let many: String = (0..200).map(|n| format!("STAT hit {n}\n")).collect();
        std::fs::write(dir.join("big.txt"), many).unwrap();
        let found = sb.grep("hit", "big.txt").unwrap();
        assert_eq!(found.lines().count(), GREP_MAX + 1);
        assert!(found.ends_with("(narrow the pattern or the path)"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
