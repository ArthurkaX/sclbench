//! The model behind a trait, and what a request does around it: the cache, the tries with a pause
//! that doubles, the fallback model. [`Chat`] is one call to an OpenAI-compatible server; tests put
//! a fake one in its place.

use super::cache::{self, Cache};
pub use super::wire::{Chat, ChatError, Message, Reply, Request, Tool, ToolCall};
use std::{sync::Mutex, time::Duration};

/// How a request is tried.
#[derive(Clone, Copy)]
pub struct Policy<'a> {
    pub model: &'a str,
    pub fallback: Option<&'a str>,
    /// Tries per model.
    pub attempts: u32,
    pub max_tokens: u32,
    /// The pause after the first failed try; it doubles after each.
    pub pause: Duration,
    /// The version of the prompt, part of the cache key.
    pub version: &'a str,
}

/// The model, the cache and the way a request is tried: what every request of a run shares.
#[derive(Clone, Copy)]
pub struct Link<'a> {
    pub chat: &'a dyn Chat,
    pub cache: Option<&'a Cache>,
    pub policy: Policy<'a>,
    pub sleep: &'a (dyn Fn(Duration) + Sync),
    /// Set to the provider whose usage limit was reached: every later request is refused at once.
    pub limit: &'a Mutex<Option<String>>,
    /// The id of the conversation the requests belong to.
    pub session: Option<&'a str>,
}

/// The text a refused request carries when the run was stopped by a usage limit.
pub const STOPPED: &str = "stopped: usage limit of";

/// The provider of `model`: the part before the first `/`.
fn provider(model: &str) -> &str {
    model.split('/').next().unwrap_or(model)
}

/// Whether the body of a 429 says the account's usage limit is reached, not that requests come
/// too fast: only the second is cured by waiting a few seconds.
pub fn is_usage_limit(body: &str) -> bool {
    let b = body.to_lowercase();
    let usage = [
        "usage limit",
        "quota",
        "weekly limit",
        "monthly limit",
        "daily limit",
    ];
    if usage.iter().any(|w| b.contains(w)) {
        return true;
    }
    // a provider's cap on requests at once is a 429 too ("reached the concurrency limit", type
    // rate_limit_error): it passes with a pause, so the run goes on
    let transient = [
        "rate limit",
        "rate_limit",
        "concurrency",
        "too many requests",
    ];
    if transient.iter().any(|w| b.contains(w)) {
        return false;
    }
    b.contains("reached") && b.contains("limit")
}

/// What a run spent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Calls that reached the server.
    pub requests: u32,
    /// Answers taken from the cache.
    pub cached: u32,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    /// The part of `prompt_tokens` the server read from its prompt cache (when it says).
    pub cached_tokens: u64,
}

impl Usage {
    pub fn add(&mut self, other: Usage) {
        self.requests += other.requests;
        self.cached += other.cached;
        self.prompt_tokens += other.prompt_tokens;
        self.completion_tokens += other.completion_tokens;
        self.cached_tokens += other.cached_tokens;
    }
}

/// A reply that passed its parser, and which model gave it.
#[derive(Debug)]
pub struct Answer<T> {
    pub value: T,
    pub content: String,
    pub model: String,
}

/// Asks `messages` of the model, and of the fallback when the model fails every try. A reply the
/// cache holds costs nothing; a reply that `parse` refuses (garbage, a cut-off answer, empty
/// content) is a failed try like a 5xx. `Err` is the last reason of every model.
pub fn ask<T>(
    link: &Link<'_>,
    messages: &[Message],
    tools: &[Tool],
    parse: &dyn Fn(&Reply) -> Result<T, String>,
    usage: &mut Usage,
) -> Result<Answer<T>, String> {
    let mut reasons = Vec::new();
    let models: Vec<&str> = std::iter::once(link.policy.model)
        .chain(link.policy.fallback)
        .collect();
    for (at, model) in models.iter().copied().enumerate() {
        // the stop is read before each model, so a worker leaving the tries of one model for the
        // fallback finds the limit another worker reached meanwhile
        if let Some(who) = stopped(link.limit) {
            return Err(who);
        }
        let key = cache::key(model, link.policy.version, messages, tools);
        let cached = link.cache.and_then(|c| c.get(&key));
        if let Some((value, reply)) = cached.and_then(|r| Some((parse(&r).ok()?, r))) {
            usage.cached += 1;
            return Ok(Answer {
                value,
                content: reply.content,
                model: model.to_owned(),
            });
        }
        let has_other_provider = models[at + 1..]
            .iter()
            .any(|m| provider(m) != provider(model));
        if let Some(answer) = ask_model(
            link,
            model,
            &key,
            has_other_provider,
            messages,
            tools,
            parse,
            usage,
            &mut reasons,
        )? {
            return Ok(answer);
        }
    }
    Err(reasons.join("; "))
}

#[allow(clippy::too_many_arguments)]
fn ask_model<T>(
    link: &Link<'_>,
    model: &str,
    key: &str,
    has_other_provider: bool,
    messages: &[Message],
    tools: &[Tool],
    parse: &dyn Fn(&Reply) -> Result<T, String>,
    usage: &mut Usage,
    reasons: &mut Vec<String>,
) -> Result<Option<Answer<T>>, String> {
    let mut pause = link.policy.pause;
    let mut timeouts = 0;
    for attempt in 1..=link.policy.attempts {
        // every other worker's stop is seen at once, not after this worker's remaining tries
        if let Some(who) = stopped(link.limit) {
            return Err(who);
        }
        let request = Request {
            model,
            messages,
            max_tokens: link.policy.max_tokens,
            tools,
            session: link.session,
            timeout_factor: 1 << timeouts,
        };
        usage.requests += 1;
        let failure = match link.chat.complete(&request) {
            Ok(reply) => {
                usage.prompt_tokens += reply.prompt_tokens;
                usage.completion_tokens += reply.completion_tokens;
                usage.cached_tokens += reply.cached_tokens;
                match parse(&reply) {
                    Ok(value) => {
                        if let Some(cache) = link.cache {
                            cache.put(key, &reply);
                        }
                        return Ok(Some(Answer {
                            value,
                            content: reply.content,
                            model: model.to_owned(),
                        }));
                    }
                    Err(why) => format!("bad reply: {why}"),
                }
            }
            Err(ChatError::Fatal(why)) => {
                reasons.push(format!("{model}: {why}"));
                break;
            }
            Err(ChatError::Limit(why)) => {
                reasons.push(format!("{model}: {why}"));
                if !has_other_provider {
                    if let Ok(mut l) = link.limit.lock() {
                        *l = Some(format!("{STOPPED} {}", provider(model)));
                    }
                    return Err(reasons.join("; "));
                }
                break;
            }
            Err(ChatError::Stop(why)) => {
                let reason = format!("stopped: {why}");
                if let Ok(mut l) = link.limit.lock() {
                    *l = Some(reason.clone());
                }
                return Err(reason);
            }
            Err(ChatError::Timeout(why)) => {
                timeouts += 1;
                reasons.push(format!(
                    "{model}, try {attempt} ({}, timeout x{}): {why}",
                    size_of(messages),
                    1 << (timeouts - 1)
                ));
                if timeouts >= MAX_TIMEOUTS {
                    break;
                }
                continue;
            }
            Err(ChatError::Retry(why)) => {
                if why.starts_with("HTTP 429") {
                    pause = pause.max(BUSY_PAUSE);
                }
                why
            }
        };
        reasons.push(format!(
            "{model}, try {attempt} ({}): {failure}",
            size_of(messages)
        ));
        if attempt < link.policy.attempts {
            (link.sleep)(pause);
            pause *= 2;
        }
    }
    Ok(None)
}

/// The provider whose usage limit was reached, if a worker of the run met one.
fn stopped(limit: &Mutex<Option<String>>) -> Option<String> {
    limit.lock().ok().and_then(|l| l.clone())
}

/// Timeouts a model gets on one request (the second with a doubled limit) before the fallback.
const MAX_TIMEOUTS: u32 = 2;
/// The shortest pause after a 429.
const BUSY_PAUSE: Duration = Duration::from_secs(10);

/// What a failure line says of the request: with it a timeout can be told from a prompt too long.
fn size_of(messages: &[Message]) -> String {
    let chars: usize = messages.iter().map(|m| m.content.chars().count()).sum();
    format!("{} messages, {chars} chars", messages.len())
}

/// The server over HTTP(S): `POST {base_url}/chat/completions`.
pub struct Http {
    agent: ureq::Agent,
    url: String,
    key: String,
    session_headers: Vec<String>,
    timeout: Duration,
}

impl Http {
    pub fn new(
        base_url: &str,
        key: String,
        timeout: Duration,
        session_headers: Vec<String>,
    ) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build()
            .into();
        Http {
            agent,
            url: format!("{}/chat/completions", base_url.trim_end_matches('/')),
            key,
            session_headers,
            timeout,
        }
    }
}

/// The `Authorization` header of a key; none for an empty one, as a local server takes no key and
/// some refuse a bare `Bearer `.
fn authorization(key: &str) -> Option<String> {
    let key = key.trim();
    (!key.is_empty()).then(|| format!("Bearer {key}"))
}

impl Chat for Http {
    fn complete(&self, request: &Request<'_>) -> Result<Reply, ChatError> {
        let messages: Vec<_> = request.messages.iter().map(Message::to_json).collect();
        let mut body = serde_json::json!({
            "model": request.model,
            "messages": messages,
            "max_tokens": request.max_tokens,
        });
        match request.tools.is_empty() {
            true => body["response_format"] = serde_json::json!({"type": "json_object"}),
            false => body["tools"] = request.tools.iter().map(tool_json).collect(),
        }
        let mut post = self.agent.post(&self.url).content_type("application/json");
        if let Some(value) = authorization(&self.key) {
            post = post.header("Authorization", value);
        }
        for name in &self.session_headers {
            if let Some(id) = request.session {
                post = post.header(name.as_str(), id);
            }
        }
        let mut response = post
            .config()
            .timeout_global(Some(self.timeout * request.timeout_factor.max(1)))
            .build()
            .send(body.to_string())
            .map_err(transport_error)?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(transport_error)?;
        answer(status, &text)
    }
}

/// What a status and its body mean for the run.
///
/// A 408 (request timeout), 504 and 524 (gateway timeout) are timeouts, not refusals and not a
/// 5xx to wait out: the request was sent and the answer came too late. A longer client timeout
/// may not cure a slow gateway, but one try with the doubled limit costs less than spending every
/// attempt on pauses, and after [`MAX_TIMEOUTS`] the fallback model takes over.
fn answer(status: u16, text: &str) -> Result<Reply, ChatError> {
    match status {
        200..=299 => reply_of(text),
        408 | 504 | 524 => Err(ChatError::Timeout(format!("HTTP {status}: {}", head(text)))),
        429 if is_usage_limit(text) => {
            Err(ChatError::Limit(format!("HTTP {status}: {}", head(text))))
        }
        429 | 500..=599 => Err(ChatError::Retry(format!("HTTP {status}: {}", head(text)))),
        400 if text.contains("MissingSession") => Err(ChatError::Stop(format!(
            "HTTP 400, the server wants a session id (session_headers in llm.toml): {}",
            head(text)
        ))),
        _ => Err(ChatError::Fatal(format!("HTTP {status}: {}", head(text)))),
    }
}

/// A timeout is told from the other transport errors: it is answered by a longer wait.
fn transport_error(e: ureq::Error) -> ChatError {
    match e {
        ureq::Error::Timeout(_) => ChatError::Timeout(e.to_string()),
        _ => ChatError::Retry(e.to_string()),
    }
}

fn tool_json(tool: &Tool) -> serde_json::Value {
    serde_json::json!({"type": "function", "function": {
        "name": tool.name, "description": tool.description, "parameters": tool.parameters}})
}

fn head(text: &str) -> String {
    text.chars().take(200).collect()
}

/// `choices[0].message.content` and the token counts of an answer; a reasoning model's own
/// `reasoning` field is not read. Content cut off by the token limit comes back as it is: the parser
/// refuses it.
pub fn reply_of(text: &str) -> Result<Reply, ChatError> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| ChatError::Retry(format!("the server's answer is no JSON: {e}")))?;
    let message = &value["choices"][0]["message"];
    let tool_calls = tool_calls_of(message);
    // a turn that only calls tools has null or empty content
    let content = match (message["content"].as_str(), tool_calls.is_empty()) {
        (Some(content), _) => content,
        (None, false) => "",
        (None, true) => return Err(ChatError::Retry("the answer has no message content".into())),
    };
    Ok(Reply {
        content: content.to_owned(),
        tool_calls,
        prompt_tokens: value["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        completion_tokens: value["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        cached_tokens: cached_tokens_of(&value["usage"]),
    })
}

/// The cached part of the prompt: `prompt_tokens_details.cached_tokens` (OpenAI), or the
/// `prompt_cache_hit_tokens` some servers of the DeepSeek family send instead.
fn cached_tokens_of(usage: &serde_json::Value) -> u64 {
    usage["prompt_tokens_details"]["cached_tokens"]
        .as_u64()
        .or_else(|| usage["prompt_cache_hit_tokens"].as_u64())
        .unwrap_or(0)
}

/// `message.tool_calls`: `function.arguments` is a string of JSON.
fn tool_calls_of(message: &serde_json::Value) -> Vec<ToolCall> {
    let calls = message["tool_calls"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    calls
        .iter()
        .enumerate()
        .filter_map(|(n, call)| {
            let function = &call["function"];
            Some(ToolCall {
                id: call["id"]
                    .as_str()
                    .map_or_else(|| format!("call_{n}"), str::to_owned),
                name: function["name"].as_str()?.to_owned(),
                arguments: match &function["arguments"] {
                    serde_json::Value::String(text) => text.clone(),
                    serde_json::Value::Null => String::new(),
                    other => other.to_string(),
                },
            })
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::sync::Mutex;

    /// What runs between a recorded call and its answer; named, as `Box<dyn Fn>` twice over is
    /// the kind of type clippy asks to factor out.
    pub type During = Box<dyn Fn(&Script) + Send + Sync>;

    /// Answers from a script, one per call; the models asked are kept.
    pub struct Script {
        pub answers: Mutex<std::collections::VecDeque<Result<Reply, ChatError>>>,
        pub asked: Mutex<Vec<String>>,
        /// The last message of each request: what the model was told on that turn.
        pub last: Mutex<Vec<String>>,
        /// The timeout factor of each request.
        pub factors: Mutex<Vec<u32>>,
        /// Run after a call is recorded and before its answer is taken: a test sets the shared
        /// stop here, as another worker would while this one sleeps between two tries.
        pub during: Option<During>,
    }

    impl Script {
        pub fn new(answers: Vec<Result<Reply, ChatError>>) -> Self {
            Script {
                answers: Mutex::new(answers.into()),
                asked: Mutex::default(),
                last: Mutex::default(),
                factors: Mutex::default(),
                during: None,
            }
        }

        /// The same script, with `during` run between a recorded call and its answer.
        pub fn watched(mut self, during: impl Fn(&Script) + Send + Sync + 'static) -> Self {
            self.during = Some(Box::new(during));
            self
        }
    }

    pub fn reply(content: &str) -> Result<Reply, ChatError> {
        Ok(Reply {
            content: content.into(),
            tool_calls: Vec::new(),
            prompt_tokens: 10,
            completion_tokens: 5,
            cached_tokens: 0,
        })
    }

    impl Chat for Script {
        fn complete(&self, request: &Request<'_>) -> Result<Reply, ChatError> {
            self.asked.lock().unwrap().push(request.model.to_owned());
            self.factors.lock().unwrap().push(request.timeout_factor);
            let last = request
                .messages
                .last()
                .map_or(String::new(), |m| m.content.clone());
            self.last.lock().unwrap().push(last);
            if let Some(during) = &self.during {
                during(self);
            }
            self.answers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Err(ChatError::Fatal("the script ran out".into())))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{Script, reply};
    use super::*;
    use std::sync::Mutex;

    fn policy<'a>(fallback: Option<&'a str>) -> Policy<'a> {
        Policy {
            model: "m",
            fallback,
            attempts: 3,
            max_tokens: 100,
            pause: Duration::from_secs(2),
            version: "v",
        }
    }

    fn json_only(content: &str) -> Result<String, String> {
        serde_json::from_str::<serde_json::Value>(content)
            .map(|_| content.to_owned())
            .map_err(|e| e.to_string())
    }

    fn run(
        chat: &Script,
        cache: Option<&Cache>,
        fallback: Option<&str>,
    ) -> (Result<Answer<String>, String>, Usage, Vec<Duration>) {
        let pauses = Mutex::new(Vec::new());
        let mut usage = Usage::default();
        let sleep = |d: Duration| pauses.lock().unwrap().push(d);
        let limit = Mutex::new(None);
        let link = Link {
            chat,
            cache,
            policy: policy(fallback),
            sleep: &sleep,
            limit: &limit,
            session: None,
        };
        let got = ask(
            &link,
            &[Message::user("q")],
            &[],
            &|r| json_only(&r.content),
            &mut usage,
        );
        (got, usage, pauses.into_inner().unwrap())
    }

    #[test]
    fn a_bad_try_is_repeated_with_a_doubling_pause() {
        let script = Script::new(vec![
            Err(ChatError::Retry("HTTP 503".into())),
            reply("not json"),
            reply(""),
        ]);
        let (got, usage, pauses) = run(&script, None, None);
        assert!(got.unwrap_err().contains("HTTP 503"));
        assert_eq!(pauses, [Duration::from_secs(2), Duration::from_secs(4)]);
        assert_eq!(usage.requests, 3);
        let script = Script::new(vec![
            Err(ChatError::Retry("HTTP 502".into())),
            reply("{\"a\":1}"),
        ]);
        let (got, usage, pauses) = run(&script, None, None);
        assert_eq!(got.unwrap().content, "{\"a\":1}");
        assert_eq!(
            (usage.requests, usage.prompt_tokens, usage.completion_tokens),
            (2, 10, 5)
        );
        assert_eq!(pauses.len(), 1);
    }

    #[test]
    fn a_timeout_is_tried_once_more_with_a_longer_wait_then_the_fallback_takes_over() {
        let script = Script::new(vec![
            Err(ChatError::Timeout("timeout: global".into())),
            Err(ChatError::Timeout("timeout: global".into())),
            reply("{\"a\":1}"),
        ]);
        let (got, usage, pauses) = run(&script, None, Some("f"));
        assert_eq!(got.unwrap().model, "f");
        assert_eq!(*script.asked.lock().unwrap(), ["m", "m", "f"]);
        assert_eq!(*script.factors.lock().unwrap(), [1, 2, 1]);
        assert_eq!((usage.requests, pauses.len()), (3, 0));
        // without a fallback the reasons say the prompt size and the factor
        let script = Script::new(vec![Err(ChatError::Timeout("timeout: global".into())); 3]);
        let (got, usage, _) = run(&script, None, None);
        let why = got.unwrap_err();
        assert!(
            why.contains("1 messages, 1 chars") && why.contains("timeout x2"),
            "{why}"
        );
        assert_eq!(usage.requests, 2);
    }

    #[test]
    fn a_429_waits_longer_than_a_5xx() {
        let script = Script::new(vec![
            Err(ChatError::Retry("HTTP 429: busy".into())),
            Err(ChatError::Retry("HTTP 429: busy".into())),
            reply("{}"),
        ]);
        let (got, _, pauses) = run(&script, None, None);
        assert!(got.is_ok());
        assert_eq!(pauses, [BUSY_PAUSE, BUSY_PAUSE * 2]);
    }

    #[test]
    fn the_fallback_model_takes_over_after_the_tries() {
        let mut answers = vec![Err(ChatError::Retry("timeout".into())); 3];
        answers.push(reply("{}"));
        let script = Script::new(answers);
        let (got, usage, _) = run(&script, None, Some("f"));
        assert_eq!(got.unwrap().model, "f");
        assert_eq!(*script.asked.lock().unwrap(), ["m", "m", "m", "f"]);
        assert_eq!(usage.requests, 4);
        // a refusal is not tried again, the fallback is
        let script = Script::new(vec![Err(ChatError::Fatal("HTTP 400".into())), reply("{}")]);
        let (got, _, pauses) = run(&script, None, Some("f"));
        assert_eq!(got.unwrap().model, "f");
        assert!(pauses.is_empty());
    }

    #[test]
    fn a_reply_comes_once_from_the_server_then_from_the_cache() {
        let dir = std::env::temp_dir().join(format!("sclbench-ask-{}", std::process::id()));
        let cache = Cache::new(&dir);
        let script = Script::new(vec![reply("{\"x\":2}")]);
        let (first, usage, _) = run(&script, Some(&cache), None);
        assert_eq!(
            (first.unwrap().content, usage.requests, usage.cached),
            ("{\"x\":2}".into(), 1, 0)
        );
        let (second, usage, _) = run(&script, Some(&cache), None);
        assert_eq!(
            (second.unwrap().content, usage.requests, usage.cached),
            ("{\"x\":2}".into(), 0, 1)
        );
        assert_eq!(script.asked.lock().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_server_answer_is_read_for_its_content_alone() {
        let text = r#"{"choices":[{"message":{"content":"{\"names\":[]}","reasoning":"thinking"}}],
            "usage":{"prompt_tokens":12,"completion_tokens":34,
                "prompt_tokens_details":{"cached_tokens":10}}}"#;
        let reply = reply_of(text).unwrap();
        assert_eq!(
            (
                reply.content.as_str(),
                reply.prompt_tokens,
                reply.completion_tokens
            ),
            ("{\"names\":[]}", 12, 34)
        );
        assert_eq!(reply.cached_tokens, 10);
        // DeepSeek's own field, and a server that says nothing
        let hit =
            r#"{"choices":[{"message":{"content":"x"}}],"usage":{"prompt_cache_hit_tokens":7}}"#;
        assert_eq!(reply_of(hit).unwrap().cached_tokens, 7);
        let none = r#"{"choices":[{"message":{"content":"x"}}],"usage":{"prompt_tokens":3}}"#;
        assert_eq!(reply_of(none).unwrap().cached_tokens, 0);
        assert!(matches!(reply_of("<html>"), Err(ChatError::Retry(_))));
        assert!(matches!(
            reply_of(r#"{"choices":[]}"#),
            Err(ChatError::Retry(_))
        ));
    }

    #[test]
    fn a_408_a_504_and_a_524_are_timeouts_and_a_5xx_is_not() {
        for status in [408, 504, 524] {
            match answer(status, "later") {
                Err(ChatError::Timeout(why)) => {
                    assert!(why.starts_with(&format!("HTTP {status}: ")), "{why}")
                }
                other => panic!("HTTP {status}: {other:?}"),
            }
        }
        for status in [500, 502, 503] {
            assert!(matches!(answer(status, "busy"), Err(ChatError::Retry(_))));
        }
        assert!(matches!(answer(400, "bad"), Err(ChatError::Fatal(_))));
    }
}

#[cfg(test)]
mod limit_tests {
    use super::fake::{Script, reply};
    use super::*;
    use std::sync::Arc;

    fn asked(
        script: &Script,
        fallback: Option<&str>,
        model: &str,
        limit: &Mutex<Option<String>>,
    ) -> Result<(), String> {
        let sleep = |_: Duration| {};
        let link = Link {
            chat: script,
            cache: None,
            policy: Policy {
                model,
                fallback,
                attempts: 3,
                max_tokens: 10,
                pause: Duration::ZERO,
                version: "v",
            },
            sleep: &sleep,
            limit,
            session: None,
        };
        ask(
            &link,
            &[Message::user("q")],
            &[],
            &|_| Ok(()),
            &mut Usage::default(),
        )
        .map(|_| ())
    }

    #[test]
    fn the_bodies_of_a_usage_limit_are_told_from_a_rate_limit() {
        for body in [
            "you have reached your session usage limit, upgrade",
            "Quota exceeded for this key",
            "weekly limit reached",
        ] {
            assert!(is_usage_limit(body), "{body}");
        }
        for body in [
            "Rate limit reached for requests",
            "Too many requests",
            "slow down",
            r#"{"error":{"type":"rate_limit_error","message":"Your workspace has reached the concurrency limit for this model (current limit: 20)."}}"#,
            "reached the concurrency limit",
        ] {
            assert!(!is_usage_limit(body), "{body}");
        }
    }

    #[test]
    fn a_usage_limit_is_not_retried_nor_taken_to_a_fallback_of_the_same_provider() {
        let script = Script::new(vec![
            Err(ChatError::Limit("HTTP 429: usage limit".into())),
            reply("{}"),
        ]);
        let limit = Mutex::new(None);
        let err = asked(&script, Some("p/b"), "p/a", &limit).unwrap_err();
        assert!(err.contains("usage limit"));
        assert_eq!(script.asked.lock().unwrap().len(), 1);
        assert_eq!(
            limit.lock().unwrap().as_deref(),
            Some("stopped: usage limit of p")
        );
        // the run is stopped: the next request is refused without a call
        let err = asked(&script, Some("p/b"), "p/a", &limit).unwrap_err();
        assert_eq!(err, "stopped: usage limit of p");
        assert_eq!(script.asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_missing_session_stops_the_run_without_a_retry() {
        let script = Script::new(vec![
            Err(ChatError::Stop("HTTP 400 no session".into())),
            reply("{}"),
        ]);
        let limit = Mutex::new(None);
        let err = asked(&script, Some("q/b"), "p/a", &limit).unwrap_err();
        assert_eq!(err, "stopped: HTTP 400 no session");
        assert_eq!(script.asked.lock().unwrap().len(), 1);
        assert_eq!(limit.lock().unwrap().as_deref(), Some(err.as_str()));
    }

    #[test]
    fn a_fallback_of_another_provider_still_answers_and_a_plain_429_is_retried() {
        let script = Script::new(vec![Err(ChatError::Limit("x".into())), reply("{}")]);
        let limit = Mutex::new(None);
        assert!(asked(&script, Some("q/b"), "p/a", &limit).is_ok());
        assert_eq!(*limit.lock().unwrap(), None);
        let script = Script::new(vec![
            Err(ChatError::Retry("HTTP 429: rate".into())),
            reply("{}"),
        ]);
        assert!(asked(&script, None, "p/a", &limit).is_ok());
        assert_eq!(script.asked.lock().unwrap().len(), 2);
    }

    #[test]
    fn another_workers_stop_ends_the_tries_of_this_one() {
        // a 503 is followed by a pause; the stop another worker set meanwhile is seen before the
        // next request, not after the remaining tries
        let limit = Arc::new(Mutex::new(None));
        let setting = Arc::clone(&limit);
        let script = Script::new(vec![
            Err(ChatError::Retry("HTTP 503".into())),
            reply("{}"),
            reply("{}"),
        ])
        .watched(move |_| {
            if let Ok(mut l) = setting.lock() {
                *l = Some("stopped: usage limit of q".into());
            }
        });
        let err = asked(&script, None, "p/a", &limit).unwrap_err();
        assert_eq!(err, "stopped: usage limit of q");
        assert_eq!(script.asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn another_workers_stop_keeps_the_fallback_from_being_asked() {
        // the first model was refused, and the stop was set while its answer came: the fallback
        // of another provider is not asked
        let limit = Arc::new(Mutex::new(None));
        let setting = Arc::clone(&limit);
        let script = Script::new(vec![Err(ChatError::Fatal("HTTP 400".into())), reply("{}")])
            .watched(move |_| {
                if let Ok(mut l) = setting.lock() {
                    *l = Some("stopped: usage limit of q".into());
                }
            });
        let err = asked(&script, Some("q/b"), "p/a", &limit).unwrap_err();
        assert_eq!(err, "stopped: usage limit of q");
        assert_eq!(*script.asked.lock().unwrap(), ["p/a"]);
        // without the stop the same answer goes to the fallback
        let script = Script::new(vec![Err(ChatError::Fatal("HTTP 400".into())), reply("{}")]);
        let limit = Mutex::new(None);
        assert!(asked(&script, Some("q/b"), "p/a", &limit).is_ok());
        assert_eq!(*script.asked.lock().unwrap(), ["p/a", "q/b"]);
    }

    #[test]
    fn a_gateway_timeout_is_tried_once_more_then_the_fallback_answers() {
        let script = Script::new(vec![
            answer(504, "gateway"),
            answer(524, "gateway"),
            reply("{}"),
        ]);
        let limit = Mutex::new(None);
        assert!(asked(&script, Some("q/b"), "p/a", &limit).is_ok());
        assert_eq!(*script.asked.lock().unwrap(), ["p/a", "p/a", "q/b"]);
        assert_eq!(*script.factors.lock().unwrap(), [1, 2, 1]);
    }
}

#[cfg(test)]
mod authorization_tests {
    use super::authorization;

    #[test]
    fn no_key_sends_no_header() {
        assert_eq!(authorization(""), None);
        assert_eq!(authorization(" \n"), None);
        assert_eq!(authorization("sk-x\n").as_deref(), Some("Bearer sk-x"));
    }
}
