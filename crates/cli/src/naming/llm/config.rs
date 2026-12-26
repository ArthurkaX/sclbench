//! The model settings file, `~/.config/sclbench/llm.toml`: local and never committed, as the
//! endpoint, the key file and the model do not belong in the repository. A flat `key = value` file
//! (strings, whole numbers, `#` comments); an unknown key is an error, so a typo is not a silent
//! default.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// The format, for `--help` and for the error of a missing file.
pub const FORMAT: &str = r#"llm.toml (default ~/.config/sclbench/llm.toml, on Windows %APPDATA%\sclbench\llm.toml; --config FILE), a flat file:
  base_url      = "https://llm.example/v1"      # an OpenAI-compatible server: POST <base_url>/chat/completions
  model         = "provider/model"
  # optional, with their defaults:
  api_key_file   = "~/.config/sclbench/llm.key" # (on Windows "~\\" or a full path) the key alone in the file, sent as a Bearer token;
                                                # left out for a local server (Ollama, LM Studio) that takes none: no Authorization header
  fallback_model = "provider/other-model"       # used when `model` fails every attempt of a request
  jobs           = 4                            # requests at once
  timeout_s      = 180                          # per request
  max_tokens     = 16000                        # per reply: a reasoning model spends part of it thinking
  attempts       = 3                            # per model: a 429, a 5xx, a timeout or a bad reply is tried again after 2, 4, 8 s
  budget_chars   = 60000                        # the largest context of one request; the rest is cut, least important first
  style          = "Comments in Russian."       # added to the prompt: language of comments, abbreviations allowed
  session_headers = ["x-session-id"]            # headers each request carries with one id per conversation (a unit), for a provider
                                                # that wants a session to cache the prefix; a single string is taken too"#;

#[derive(Debug, Clone, PartialEq)]
pub struct LlmConfig {
    pub base_url: String,
    /// `None` for a server that takes no key.
    pub api_key_file: Option<PathBuf>,
    pub model: String,
    pub fallback_model: Option<String>,
    pub jobs: usize,
    pub timeout_s: u64,
    pub max_tokens: u32,
    pub attempts: u32,
    pub budget_chars: usize,
    pub style: String,
    /// Names of the headers that carry the conversation's id.
    pub session_headers: Vec<String>,
}

impl LlmConfig {
    /// The host the project's code is sent to (`llm.example:8080`).
    pub fn host(&self) -> String {
        let rest = self
            .base_url
            .split_once("://")
            .map_or(self.base_url.as_str(), |(_, rest)| rest);
        rest.split('/').next().unwrap_or(rest).to_owned()
    }

    /// Whether the code travels without TLS.
    pub fn is_plain_http(&self) -> bool {
        self.base_url.to_ascii_lowercase().starts_with("http://")
    }

    /// The key, read from its file; empty when no file is named (a local server needs none).
    /// A named file that cannot be read is an error, not a silent run without a key.
    pub fn api_key(&self) -> Result<String, String> {
        let Some(file) = &self.api_key_file else {
            return Ok(String::new());
        };
        let key = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(key.trim().to_owned())
    }
}

pub fn default_path() -> Option<PathBuf> {
    crate::project::platform::config_dir().map(|d| d.join("llm.toml"))
}

pub fn load(path: Option<&Path>) -> Result<LlmConfig, String> {
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => default_path().ok_or("no home folder: give --config FILE")?,
    };
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("{}: {e}\n\n{FORMAT}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// One value: a quoted string (a basic one takes `\"`, `\\`, `\n`; a literal one nothing) or a whole
/// number; what follows it is a comment.
fn value(text: &str) -> Result<String, String> {
    let text = text.trim();
    let Some(quote) = text.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
        let number = text.split('#').next().unwrap_or("").trim();
        return number
            .parse::<u64>()
            .map(|_| number.to_owned())
            .map_err(|_| format!("`{text}` is neither a quoted string nor a number"));
    };
    let mut out = String::new();
    let mut chars = text[1..].chars();
    while let Some(c) = chars.next() {
        match (c, quote) {
            (c, q) if c == q => return Ok(out),
            ('\\', '"') => match chars.next() {
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => break,
            },
            (c, _) => out.push(c),
        }
    }
    Err(format!("`{text}`: the string is not closed"))
}

/// `["a", "b"]` (a comment may follow) as its strings joined by a newline.
fn list(raw: &str) -> Result<String, String> {
    let inner = raw
        .trim()
        .strip_prefix('[')
        .and_then(|r| r.split_once(']'))
        .ok_or("a list is [\"a\", \"b\"]")?
        .0;
    let items: Result<Vec<String>, String> = inner
        .split(',')
        .filter(|i| !i.trim().is_empty())
        .map(value)
        .collect();
    Ok(items?.join("\n"))
}

fn number<T: std::str::FromStr>(key: &str, value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("{key}: `{value}` is not a whole number"))
}

fn expand_home(path: &str) -> PathBuf {
    crate::project::platform::expand_home(path)
}

pub fn parse(text: &str) -> Result<LlmConfig, String> {
    let mut map = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, raw) = line
            .split_once('=')
            .ok_or_else(|| format!("line {}: expected key = value", n + 1))?;
        let parsed = match raw.trim().starts_with('[') {
            true => list(raw).map_err(|e| format!("line {}: {e}", n + 1))?,
            false => value(raw).map_err(|e| format!("line {}: {e}", n + 1))?,
        };
        map.insert(key.trim().to_owned(), parsed);
    }
    let mut take = |key: &str| map.remove(key);
    let need = |v: Option<String>, key: &str| v.ok_or(format!("missing `{key}`\n\n{FORMAT}"));
    let base_url = need(take("base_url"), "base_url")?
        .trim_end_matches('/')
        .to_owned();
    let api_key_file = take("api_key_file")
        .filter(|f| !f.trim().is_empty())
        .map(|f| expand_home(&f));
    let model = need(take("model"), "model")?;
    let fallback_model = take("fallback_model").filter(|m| !m.is_empty() && *m != model);
    let jobs = take("jobs").map_or(Ok(4), |v| number("jobs", &v))?;
    let timeout_s = take("timeout_s").map_or(Ok(180), |v| number("timeout_s", &v))?;
    let max_tokens = take("max_tokens").map_or(Ok(16000), |v| number("max_tokens", &v))?;
    let attempts = take("attempts").map_or(Ok(3), |v| number("attempts", &v))?;
    let budget_chars = take("budget_chars").map_or(Ok(60_000), |v| number("budget_chars", &v))?;
    let style = take("style").unwrap_or_default();
    let session_headers: Vec<String> = [take("session_headers"), take("session_header")]
        .into_iter()
        .flatten()
        .flat_map(|v| v.lines().map(str::to_owned).collect::<Vec<_>>())
        .filter(|h| !h.is_empty())
        .collect();
    if let Some(extra) = map.keys().next() {
        return Err(format!("unknown key `{extra}`\n\n{FORMAT}"));
    }
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        return Err("base_url: http:// or https://".into());
    }
    Ok(LlmConfig {
        base_url,
        api_key_file,
        model,
        fallback_model,
        jobs: jobs.max(1),
        timeout_s,
        max_tokens,
        attempts: attempts.max(1),
        budget_chars,
        style,
        session_headers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: &str =
        "base_url = \"https://llm.example/v1/\"\napi_key_file = '~/k'\nmodel = \"p/m\"\n";

    #[test]
    fn session_headers_come_as_a_list_or_a_string() {
        let list = parse(&format!(
            "{MIN}session_headers = [\"x-a\", \"x-b\"] # both\n"
        ))
        .unwrap();
        assert_eq!(list.session_headers, ["x-a", "x-b"]);
        let one = parse(&format!("{MIN}session_header = \"x-c\"\n")).unwrap();
        assert_eq!(one.session_headers, ["x-c"]);
        assert!(parse(MIN).unwrap().session_headers.is_empty());
    }

    #[test]
    fn the_defaults_and_the_host() {
        let c = parse(MIN).unwrap();
        assert_eq!(c.base_url, "https://llm.example/v1");
        assert_eq!((c.jobs, c.attempts, c.max_tokens), (4, 3, 16000));
        assert_eq!(c.host(), "llm.example");
        assert!(!c.is_plain_http());
        let file = c.api_key_file.as_deref().unwrap();
        assert!(file.ends_with("k") && file.is_absolute());
        let plain = parse(&MIN.replace("https://llm.example", "http://10.0.0.1:8080")).unwrap();
        assert_eq!(plain.host(), "10.0.0.1:8080");
        assert!(plain.is_plain_http());
    }

    /// A local server takes no key: the file may be left out (or empty), and then there is none to read.
    #[test]
    fn the_key_file_is_optional() {
        let text = "base_url = \"http://localhost:11434/v1\"\nmodel = \"m\"\n";
        let c = parse(text).unwrap();
        assert_eq!(c.api_key_file, None);
        assert_eq!(c.api_key().unwrap(), "");
        let empty = parse(&format!("{text}api_key_file = \"\"\n")).unwrap();
        assert_eq!(empty.api_key_file, None);
        // a file that is named must be readable
        let named = parse(&format!(
            "{text}api_key_file = \"/nonexistent/sclbench.key\"\n"
        ))
        .unwrap();
        assert!(named.api_key().is_err());
    }

    #[test]
    fn keys_values_and_mistakes() {
        let text = format!(
            "{MIN}jobs = 2 # two\nfallback_model = \"p/f\" # next\nstyle = \"a \\\"b\\\"\\nc\"\n"
        );
        let c = parse(&text).unwrap();
        assert_eq!(
            (c.jobs, c.fallback_model.as_deref(), c.style.as_str()),
            (2, Some("p/f"), "a \"b\"\nc")
        );
        // the fallback that is the model itself is no fallback
        let same = parse(&format!("{MIN}fallback_model = \"p/m\"\n")).unwrap();
        assert_eq!(same.fallback_model, None);
        for (text, part) in [
            (format!("{MIN}jobz = 2\n"), "unknown key `jobz`"),
            ("model = \"m\"\n".to_owned(), "missing `base_url`"),
            (format!("{MIN}jobs = two\n"), "neither a quoted string"),
            (format!("{MIN}style = \"open\n"), "not closed"),
            (MIN.replace("https://", "ftp://"), "http:// or https://"),
        ] {
            let error = parse(&text).unwrap_err();
            assert!(error.contains(part), "{error}");
        }
    }
}
