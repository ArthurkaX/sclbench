//! The reply cache of `name`: one file per request under `$XDG_CACHE_HOME/sclbench/llm/` (else
//! `~/.cache/sclbench/llm/`; on Windows `%LOCALAPPDATA%\sclbench\cache\llm\`), named by sha256 of the model, the prompt version and the messages. A
//! run repeated over an unchanged project asks nothing. Only a reply that passed its parser is
//! kept; a file that cannot be read or written is a miss, not an error.

use super::wire::{Message, Reply, Tool, ToolCall};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub struct Cache {
    dir: PathBuf,
}

/// Where the cache lives by default.
pub fn default_dir() -> Option<PathBuf> {
    crate::project::platform::cache_dir().map(|d| d.join("llm"))
}

/// The key of a request: hex sha256 over its model, the prompt version and every message.
pub fn key(model: &str, version: &str, messages: &[Message], tools: &[Tool]) -> String {
    let mut hash = Sha256::new();
    for part in [model, version] {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    for message in messages {
        hash.update(message.role.as_bytes());
        hash.update([0]);
        hash.update(message.content.as_bytes());
        hash.update([0]);
        hash.update(message.to_json().to_string().as_bytes());
        hash.update([0]);
    }
    for tool in tools {
        hash.update(tool.name.as_bytes());
        hash.update(tool.parameters.to_string().as_bytes());
        hash.update([0]);
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

impl Cache {
    pub fn new(dir: &Path) -> Self {
        Cache {
            dir: dir.to_owned(),
        }
    }

    pub fn get(&self, key: &str) -> Option<Reply> {
        let text = std::fs::read_to_string(self.dir.join(format!("{key}.json"))).ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        Some(Reply {
            content: value["content"].as_str()?.to_owned(),
            tool_calls: value["tool_calls"]
                .as_array()
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .filter_map(|c| {
                    Some(ToolCall {
                        id: c["id"].as_str()?.to_owned(),
                        name: c["name"].as_str()?.to_owned(),
                        arguments: c["arguments"].as_str()?.to_owned(),
                    })
                })
                .collect(),
            prompt_tokens: value["prompt_tokens"].as_u64().unwrap_or(0),
            completion_tokens: value["completion_tokens"].as_u64().unwrap_or(0),
            cached_tokens: value["cached_tokens"].as_u64().unwrap_or(0),
        })
    }

    pub fn put(&self, key: &str, reply: &Reply) {
        let value = serde_json::json!({
            "content": reply.content,
            "tool_calls": reply.tool_calls.iter().map(|c| serde_json::json!({
                "id": c.id, "name": c.name, "arguments": c.arguments})).collect::<Vec<_>>(),
            "prompt_tokens": reply.prompt_tokens,
            "completion_tokens": reply.completion_tokens,
            "cached_tokens": reply.cached_tokens,
        });
        if std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        // written whole and renamed: an interrupted run leaves no half file for the next one to read
        let tmp = self.dir.join(format!("{key}.tmp{}", std::process::id()));
        if std::fs::write(&tmp, value.to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, self.dir.join(format!("{key}.json")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(content: &str) -> Message {
        Message::user(content)
    }

    #[test]
    fn the_key_follows_model_version_and_text() {
        let base = key("m", "v1", &[message("a")], &[]);
        assert_eq!(base, key("m", "v1", &[message("a")], &[]));
        assert_eq!(base.len(), 64);
        for other in [
            key("n", "v1", &[message("a")], &[]),
            key("m", "v2", &[message("a")], &[]),
            key("m", "v1", &[message("b")], &[]),
            key("m", "v1", &[message("a"), message("")], &[]),
        ] {
            assert_ne!(base, other);
        }
    }

    #[test]
    fn a_reply_comes_back_and_a_missing_one_is_a_miss() {
        let dir = std::env::temp_dir().join(format!("sclbench-cache-{}", std::process::id()));
        let cache = Cache::new(&dir);
        assert!(cache.get("k").is_none());
        let reply = Reply {
            content: "{\"names\":[]}".into(),
            tool_calls: vec![ToolCall {
                id: "c1".into(),
                name: "done".into(),
                arguments: "{}".into(),
            }],
            prompt_tokens: 7,
            completion_tokens: 3,
            cached_tokens: 2,
        };
        cache.put("k", &reply);
        assert_eq!(cache.get("k"), Some(reply));
        std::fs::write(dir.join("bad.json"), "{").unwrap();
        assert!(cache.get("bad").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
