//! What goes over the wire: messages, tools, the reply, the trait one call of the server is behind.

/// A call of a tool the model asked for: `arguments` is the JSON text the model wrote.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// A tool offered to the model: its name, what it does and its parameters as a JSON schema.
#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub role: &'static str,
    pub content: String,
    /// On an assistant message: the tools it called.
    pub tool_calls: Vec<ToolCall>,
    /// On a `tool` message: the call it answers.
    pub tool_call_id: Option<String>,
}

impl Message {
    fn with(role: &'static str, content: impl Into<String>) -> Self {
        Message {
            role,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }
    pub fn system(content: impl Into<String>) -> Self {
        Self::with("system", content)
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self::with("user", content)
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Self::with("assistant", content)
    }
    /// The assistant's turn as the server gave it: text, calls or both.
    pub fn assistant_turn(reply: &Reply) -> Self {
        Message {
            tool_calls: reply.tool_calls.clone(),
            ..Self::with("assistant", reply.content.clone())
        }
    }
    /// The result of tool call `id`.
    pub fn tool(id: &str, content: impl Into<String>) -> Self {
        Message {
            tool_call_id: Some(id.to_owned()),
            ..Self::with("tool", content)
        }
    }

    /// The message as the chat API takes it.
    pub fn to_json(&self) -> serde_json::Value {
        let mut value = serde_json::json!({"role": self.role, "content": self.content});
        if !self.tool_calls.is_empty() {
            value["tool_calls"] = self
                .tool_calls
                .iter()
                .map(|c| {
                    serde_json::json!({"id": c.id, "type": "function",
                        "function": {"name": c.name, "arguments": c.arguments}})
                })
                .collect();
        }
        if let Some(id) = &self.tool_call_id {
            value["tool_call_id"] = id.clone().into();
        }
        value
    }
}

pub struct Request<'a> {
    pub model: &'a str,
    pub messages: &'a [Message],
    pub max_tokens: u32,
    /// The tools the model may call; none asks for a JSON answer instead.
    pub tools: &'a [Tool],
    /// The id of the conversation this request belongs to (sent when the settings name headers).
    pub session: Option<&'a str>,
    /// The request timeout is the configured one times this: a request that timed out is sent
    /// again with a longer one, as a long prompt or a long reasoning may need more.
    pub timeout_factor: u32,
}

/// What the server answered: `message.content` only (a reasoning model's thinking is not kept).
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    /// The part of `prompt_tokens` the server served from its prompt cache, 0 when it does not say.
    pub cached_tokens: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatError {
    /// A 429, a 5xx, a timeout, a broken connection: the same request may pass later.
    Retry(String),
    /// The server did not answer in time: tried once more with a longer timeout, then the
    /// fallback model, not the same wait again.
    Timeout(String),
    /// Refused as it stands (a 400, a 401): another try of it changes nothing.
    Fatal(String),
    /// A 429 whose body says the account reached a usage limit (session, quota, week): another
    /// try, or another model of the same provider, meets the same wall.
    Limit(String),
    /// A refusal that is a mistake of the settings (a missing session id): the whole run stops.
    Stop(String),
}

pub trait Chat: Sync {
    fn complete(&self, request: &Request<'_>) -> Result<Reply, ChatError>;
}
