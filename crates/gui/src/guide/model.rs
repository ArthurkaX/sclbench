//! Step 4, option A: the settings of the built-in model as a form. The file
//! is the command line's `llm.toml` (format: `sclbench name --help`); the key
//! goes into a file of its own, mode 0600, which `llm.toml` names, and is never
//! read back into the form. A save changes only the keys of the form: every
//! other line of an existing file (`jobs`, `fallback_model`, comments) stays.

use sclbench_cli::naming::llm::chat::{Chat, ChatError, Http, Message, Request};
use sclbench_cli::naming::llm::config;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the form shows of a file already there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stored {
    /// A key file is there, with a key in it.
    pub key_saved: bool,
    pub base_url: String,
    pub model: String,
    /// The key file `llm.toml` names, as written there.
    pub key_file: String,
    /// The language of the comments, when `style` says it in the words the
    /// form writes.
    pub language: String,
    /// Another `style` than the form's: kept unless a language is typed.
    pub other_style: bool,
}

/// The value of `key = value` in `text`: a quoted string or a bare word, a
/// trailing comment dropped. A basic string's escapes (`\\`, `\"`, `\n`,
/// `\t`) are read back as [`quoted`] writes them.
fn field(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (k, v) = line.trim().split_once('=')?;
        if k.trim() != key {
            return None;
        }
        let v = v.trim();
        let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''));
        Some(match quote {
            // a literal string (`'...'`) takes no escapes
            Some('\'') => {
                let inner = &v[1..];
                inner.split_once('\'').map_or(inner, |(s, _)| s).to_owned()
            }
            Some(_) => unescape(basic_string(&v[1..])),
            None => v.split('#').next().unwrap_or("").trim().to_owned(),
        })
    })
}

/// The text of a basic string after its opening quote: up to the first quote
/// that is not escaped (`\"`), as some writers leave the closing one off.
fn basic_string(rest: &str) -> &str {
    let mut escaped = false;
    for (at, c) in rest.char_indices() {
        match (escaped, c) {
            (false, '"') => return &rest[..at],
            (false, '\\') => escaped = true,
            _ => escaped = false,
        }
    }
    rest
}

/// A basic TOML string's escapes read back: the ones [`quoted`] can write,
/// and the other common ones; an escape this does not know stays as it is.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

const STYLE_HEAD: &str = "Comments in ";

/// The `style` line the form writes for a language.
fn style_of(language: &str) -> String {
    format!("{STYLE_HEAD}{}.", language.trim().trim_end_matches('.'))
}

/// The language a `style` of the form's words names.
fn language_of(style: &str) -> Option<String> {
    let rest = style.trim().strip_prefix(STYLE_HEAD)?.strip_suffix('.')?;
    (!rest.is_empty() && !rest.contains('.')).then(|| rest.to_owned())
}

/// Reads the form's fields out of the text of an `llm.toml`, however
/// incomplete it is.
fn read(text: &str) -> Stored {
    let style = field(text, "style").unwrap_or_default();
    let language = language_of(&style);
    Stored {
        key_saved: false,
        base_url: field(text, "base_url").unwrap_or_default(),
        model: field(text, "model").unwrap_or_default(),
        key_file: field(text, "api_key_file").unwrap_or_default(),
        other_style: language.is_none() && !style.is_empty(),
        language: language.unwrap_or_default(),
    }
}

/// A TOML basic string.
fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `existing` with the lines of `edits` (key, value) replaced and the missing
/// ones appended; nothing else of it changes. A value of `None` leaves its
/// key as it is; an empty one removes the key's line.
fn merge(existing: &str, edits: &[(&str, Option<String>)]) -> String {
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();
    for (key, value) in edits {
        let Some(value) = value else { continue };
        let at = lines.iter().position(|l| {
            l.trim()
                .split_once('=')
                .is_some_and(|(k, _)| k.trim() == *key)
        });
        match (value.is_empty(), at) {
            (true, Some(i)) => {
                lines.remove(i);
            }
            (true, None) => {}
            (false, at) => match at {
                Some(i) => lines[i] = format!("{key} = {}", quoted(value)),
                None => lines.push(format!("{key} = {}", quoted(value))),
            },
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// What the user typed into the form.
#[derive(Clone, Debug, Default)]
pub(crate) struct Typed {
    pub base_url: String,
    pub model: String,
    /// Empty: the key already saved stays.
    pub key: String,
    pub language: String,
}

const KEY_NAME: &str = "llm.key";
const CONFIG_NAME: &str = "llm.toml";

/// The `llm.toml` text after saving `typed` over `existing`, and the key
/// file to write (`None` when no key is typed). A key typed with none named yet
/// names `dir`'s own file; no key typed and none named leaves the line out: a
/// local server takes none. A cleared language takes the form's `style` away; one the
/// form did not write (`other_style`) stays until a language replaces it.
fn plan(existing: &str, typed: &Typed, dir: &Path) -> (String, Option<PathBuf>) {
    let stored = read(existing);
    let typed_key = !typed.key.trim().is_empty();
    let key_file = match stored.key_file.is_empty() {
        true => typed_key.then(|| dir.join(KEY_NAME)),
        false => Some(crate::platform::expand_home(&stored.key_file)),
    };
    let typed_language = typed.language.trim();
    let style = match (typed_language.is_empty(), stored.other_style) {
        (false, _) => style_of(typed_language),
        // a style of the file's own stays; it is not the form's to clear
        (true, true) => field(existing, "style").unwrap_or_default(),
        // the form's own style goes with the language of the field
        (true, false) => String::new(),
    };
    let text = merge(
        existing,
        &[
            ("base_url", Some(typed.base_url.trim().to_owned())),
            ("model", Some(typed.model.trim().to_owned())),
            (
                "api_key_file",
                key_file
                    .as_ref()
                    .filter(|_| stored.key_file.is_empty())
                    .map(|f| f.display().to_string()),
            ),
            ("style", Some(style)),
        ],
    );
    (text, key_file)
}

/// The key saved in the key file `llm.toml` of `dir` names, for a test that
/// the user typed no key for.
fn stored_key(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(CONFIG_NAME)).ok()?;
    let file = crate::platform::expand_home(&field(&text, "api_key_file")?);
    let key = std::fs::read_to_string(file).ok()?;
    Some(key.trim().to_owned()).filter(|k| !k.is_empty())
}

/// Why the settings cannot be saved, if they cannot: the command line's own
/// reading of the text, which needs a URL and a model. The key is optional: a
/// local server (Ollama, LM Studio) takes none.
fn check(text: &str) -> Result<(), String> {
    config::parse(text)
        .map(drop)
        .map_err(|e| e.lines().next().unwrap_or("").to_owned())
}

/// Writes `text` into `path` through a temporary file beside it, mode 0600
/// where the system has modes: a key never sits readable, not even for a
/// moment. The temporary name is the target's own plus this process's id, so
/// that two writes at once (`llm.toml` and `llm.key`) do not share one.
fn write_private(path: &Path, text: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp).map_err(fail)?;
    std::io::Write::write_all(&mut file, text.as_bytes()).map_err(fail)?;
    drop(file);
    std::fs::rename(&tmp, path).map_err(fail)
}

/// Saves the form into `dir`: the key file (when a key was typed), then
/// `llm.toml`. The key file's path, if the settings name one. An empty key
/// file is no key, as [`load`] and [`key_for_test`] read it.
pub(crate) fn save(dir: &Path, typed: &Typed) -> Result<Option<PathBuf>, String> {
    let path = dir.join(CONFIG_NAME);
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let (text, key_file) = plan(&existing, typed, dir);
    check(&text)?;
    if let (Some(file), false) = (&key_file, typed.key.trim().is_empty()) {
        write_private(file, &format!("{}\n", typed.key.trim()))?;
    }
    write_private(&path, &text)?;
    Ok(key_file)
}

/// The host the code goes to and how, for the line under the URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Destination {
    pub host: String,
    pub plain_http: bool,
}

/// `None` for a text that is no http(s) URL.
pub(crate) fn destination(url: &str) -> Option<Destination> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let rest = match (lower.starts_with("https://"), lower.starts_with("http://")) {
        (true, _) => &url[8..],
        (_, true) => &url[7..],
        _ => return None,
    };
    let host = rest.split('/').next().unwrap_or("");
    (!host.is_empty()).then(|| Destination {
        host: host.to_owned(),
        plain_http: lower.starts_with("http://"),
    })
}

/// The form's fields as the settings in `dir` have them: empty where there
/// are none.
pub(crate) fn load(dir: &Path) -> Stored {
    let text = std::fs::read_to_string(dir.join(CONFIG_NAME)).unwrap_or_default();
    Stored {
        key_saved: stored_key(dir).is_some(),
        ..read(&text)
    }
}

/// The key to test with: the one typed, else the one saved, else none (empty:
/// the test then sends no `Authorization` header, as a local server wants).
pub(crate) fn key_for_test(dir: Option<&Path>, typed: &str) -> String {
    match typed.is_empty() {
        false => typed.to_owned(),
        true => dir.and_then(stored_key).unwrap_or_default(),
    }
}

/// A tiny request to the endpoint: does it answer, with this key and model.
/// The text of the answer (or why not) for the form. A short wait: the form
/// should not hang on a wrong address.
pub(crate) fn test_connection(
    base_url: &str,
    model: &str,
    key: &str,
    timeout: Duration,
) -> Result<String, String> {
    let http = Http::new(base_url.trim(), key.trim().to_owned(), timeout, Vec::new());
    let messages = [Message::user("Reply with the single word ok.")];
    let request = Request {
        model: model.trim(),
        messages: &messages,
        max_tokens: 16,
        tools: &[],
        session: None,
        timeout_factor: 1,
    };
    match http.complete(&request) {
        Ok(reply) => Ok(format!(
            "the server answered ({} tokens in, {} out)",
            reply.prompt_tokens, reply.completion_tokens
        )),
        Err(
            ChatError::Retry(why)
            | ChatError::Timeout(why)
            | ChatError::Fatal(why)
            | ChatError::Limit(why)
            | ChatError::Stop(why),
        ) => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sclbench-model-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn typed(url: &str) -> Typed {
        Typed {
            base_url: url.into(),
            model: "p/m".into(),
            key: "sk-secret".into(),
            language: "German".into(),
        }
    }

    #[test]
    fn a_file_is_read_leniently_into_the_form() {
        let text = "# mine\nbase_url = \"https://llm.example/v1\" # note\nmodel = 'p/m'\n\
                    api_key_file = \"~/.config/sclbench/llm.key\"\nstyle = \"Comments in Polish.\"\njobs = 2\n";
        let s = read(text);
        assert_eq!(
            (s.base_url.as_str(), s.model.as_str(), s.language.as_str()),
            ("https://llm.example/v1", "p/m", "Polish")
        );
        assert_eq!(s.key_file, "~/.config/sclbench/llm.key");
        assert!(!s.other_style);
        let other = read("style = \"Short comments, no abbreviations.\"\n");
        assert!(other.other_style && other.language.is_empty());
        assert_eq!(read(""), Stored::default());
    }

    #[test]
    fn a_save_keeps_every_line_it_does_not_edit() {
        let old = "# my settings\nbase_url = \"https://old/v1\"\njobs = 2\nmodel = \"a/b\"\n\
                   fallback_model = \"c/d\"\napi_key_file = \"/k/key\"\nstyle = \"Short.\"\n";
        let dir = scratch("keep");
        let mut t = typed("https://new.example/v1");
        t.language = String::new();
        let (text, key_file) = plan(old, &t, &dir);
        assert_eq!(key_file, Some(PathBuf::from("/k/key")));
        // a style of the file's own is not the form's: it stays
        let want = "# my settings\nbase_url = \"https://new.example/v1\"\njobs = 2\nmodel = \"p/m\"\n\
                    fallback_model = \"c/d\"\napi_key_file = \"/k/key\"\nstyle = \"Short.\"\n";
        assert_eq!(text, want);
        // a language typed replaces the style; one not typed keeps it
        let (text, _) = plan(old, &typed("https://new.example/v1"), &dir);
        assert!(text.contains("style = \"Comments in German.\"") && text.contains("jobs = 2"));
        // clearing the form's own language takes its style line away
        let own = "base_url = \"https://old/v1\"\nmodel = \"a/b\"\njobs = 2\n\
                   style = \"Comments in Polish.\"\n";
        let (text, _) = plan(own, &t, &dir);
        assert!(!text.contains("style"), "{text}");
        assert!(text.contains("jobs = 2") && text.contains("model = \"p/m\""));
        assert_eq!(config::parse(&text).unwrap().style, "");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A path written as a TOML basic string reads back as it was typed: a
    /// Windows path's backslashes are not doubled in the form.
    #[test]
    fn a_quoted_path_reads_back_as_it_was_written() {
        let path = r"C:\Users\ann\My Keys\llm.key";
        let text = format!(
            "base_url = \"https://llm.example/v1\"\nmodel = \"p/m\"\napi_key_file = {}\n",
            quoted(path)
        );
        assert!(text.contains(r"C:\\Users\\ann"), "{text}");
        assert_eq!(field(&text, "api_key_file").as_deref(), Some(path));
        let dir = scratch("winpath");
        let (text, key_file) = plan(&text, &typed("https://llm.example/v1"), &dir);
        assert_eq!(read(&text).key_file, path);
        assert_eq!(key_file.unwrap().display().to_string(), path);
        // a quote of its own
        let text = format!("model = {}\n", quoted(r#"a\"b"#));
        assert_eq!(field(&text, "model").as_deref(), Some(r#"a\"b"#));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_file_names_its_key_file_and_the_key_is_private() {
        let dir = scratch("new");
        let key_file = save(&dir, &typed("https://llm.example/v1/"))
            .unwrap()
            .unwrap();
        assert_eq!(key_file, dir.join(KEY_NAME));
        let text = std::fs::read_to_string(dir.join(CONFIG_NAME)).unwrap();
        assert!(!text.contains("sk-secret"), "{text}");
        let loaded = config::parse(&text).unwrap();
        assert_eq!(loaded.model, "p/m");
        assert_eq!(loaded.api_key_file.as_deref(), Some(key_file.as_path()));
        assert_eq!(loaded.style, "Comments in German.");
        assert_eq!(loaded.api_key().unwrap(), "sk-secret");
        assert_eq!(stored_key(&dir).as_deref(), Some("sk-secret"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&key_file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // no key typed: the saved one stays; no saved one and none typed: refused
        let mut again = typed("https://llm.example/v1");
        again.key = String::new();
        save(&dir, &again).unwrap();
        assert_eq!(
            config::load(Some(&dir.join(CONFIG_NAME)))
                .unwrap()
                .api_key()
                .unwrap(),
            "sk-secret"
        );
        // an empty key file is no key, as `load` reads it: still saved, a local server needs none
        std::fs::write(&key_file, "\n").unwrap();
        save(&dir, &again).unwrap();
        assert_eq!(stored_key(&dir), None);
        assert_eq!(key_for_test(Some(&dir), ""), "");
        std::fs::write(&key_file, "sk-secret\n").unwrap();
        save(&dir, &again).unwrap();
        assert_eq!(key_for_test(Some(&dir), ""), "sk-secret");
        assert_eq!(key_for_test(Some(&dir), "typed"), "typed");
        let mut bad = typed("ftp://x");
        bad.key = "k".into();
        assert!(save(&dir, &bad).unwrap_err().contains("http"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A local server (Ollama, LM Studio) takes no key: a URL and a model are enough to pass
    /// `check`, nothing is written for a key, and the file `sclbench name` reads has none named.
    #[test]
    fn settings_without_a_key_are_saved() {
        let dir = scratch("nokey");
        let mut t = typed("http://localhost:11434/v1");
        t.key = String::new();
        assert_eq!(save(&dir, &t).unwrap(), None);
        let text = std::fs::read_to_string(dir.join(CONFIG_NAME)).unwrap();
        assert!(!text.contains("api_key_file"), "{text}");
        assert!(!dir.join(KEY_NAME).exists());
        let loaded = config::load(Some(&dir.join(CONFIG_NAME))).unwrap();
        assert_eq!(loaded.api_key_file, None);
        assert_eq!(loaded.api_key().unwrap(), "");
        assert!(!load(&dir).key_saved);
        // a key typed later is stored privately and named
        t.key = "sk-late".into();
        let file = save(&dir, &t).unwrap().unwrap();
        assert_eq!(file, dir.join(KEY_NAME));
        assert_eq!(stored_key(&dir).as_deref(), Some("sk-late"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_destination_names_the_host_and_plain_http() {
        let d = destination("https://llm.example:8443/v1").unwrap();
        assert_eq!((d.host.as_str(), d.plain_http), ("llm.example:8443", false));
        assert!(destination("HTTP://10.0.0.1/v1").unwrap().plain_http);
        assert_eq!(destination("llm.example"), None);
        assert_eq!(destination("https://"), None);
    }

    /// One answer from a server of this process; what it was asked.
    fn fake_server(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let (status, body) = (status.to_owned(), body.to_owned());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap();
                seen.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&seen).into_owned();
                if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                    let length = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if rest.len() >= length {
                        break;
                    }
                }
            }
            let reply = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&seen).into_owned()
        });
        (url, handle)
    }

    #[test]
    fn a_connection_test_reports_the_answer_or_the_refusal() {
        let ok = r#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":9,"completion_tokens":1}}"#;
        let (url, server) = fake_server("200 OK", ok);
        let said = test_connection(&url, "p/m", "sk-1", Duration::from_secs(5)).unwrap();
        assert!(said.contains("9 tokens in"), "{said}");
        let seen = server.join().unwrap();
        assert!(seen.starts_with("POST /v1/chat/completions"), "{seen}");
        assert!(seen.to_lowercase().contains("authorization: bearer sk-1"));
        let (url, server) = fake_server("401 Unauthorized", "{\"error\":\"bad key\"}");
        let why = test_connection(&url, "p/m", "nope", Duration::from_secs(5)).unwrap_err();
        assert!(why.contains("401"), "{why}");
        server.join().unwrap();
        // nothing listens: refused at once, not after the timeout
        let why = test_connection("http://127.0.0.1:1/v1", "p/m", "k", Duration::from_secs(5))
            .unwrap_err();
        assert!(!why.is_empty());
    }
}
