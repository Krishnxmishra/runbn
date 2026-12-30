//! Runs llama.cpp's server as a hidden background process and talks to it over localhost.

use crate::assistant::{Briefing, PICTURE_TOOL, SEARCH_TOOL, VIDEO_TOOL};
use crate::documents;
use crate::files;
use crate::images::Request;
use crate::models::{Installed, Library};
use crate::platform::{self, ChildGuard};
use crate::store::{Message, Picture};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

const MAX_SEARCHES: u32 = 2;
/// More than this would take too long to read in full.
const MAX_PORTIONS: usize = 16;

struct Running {
    model_id: String,
    context: u64,
    child: Child,
    address: String,
    key: String,
    _guard: Option<ChildGuard>,
}

#[derive(Serialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    /// The model is being read into memory.
    Loading,
    /// The model is reading the conversation.
    Ready,
    /// The files are too long for the model, so it only gets the parts that matter.
    Partial,
    /// A long file is being read in full, one portion at a time.
    Portion {
        part: usize,
        total: usize,
    },
    /// The model is looking through runbn's other models.
    Searching,
    /// An image model is at work.
    Painting {
        model: String,
        step: u32,
        total: u32,
    },
    Picture {
        picture: Picture,
    },
    Thinking {
        text: String,
    },
    Text {
        text: String,
    },
    /// The user asked for this kind of file, so the window saves it once it is written.
    Save {
        format: documents::Format,
    },
    /// `truncated` means the reply hit the length limit.
    Done {
        truncated: bool,
    },
}

pub struct Engine {
    binary: PathBuf,
    log: PathBuf,
    http: reqwest::Client,
    running: Mutex<Option<Running>>,
    /// Goes up whenever the current reply should stop.
    generation: AtomicU64,
    /// How many chat replies are running, and when the last one ended.
    chats: std::sync::Mutex<(usize, Option<Instant>)>,
}

/// How long a model stays reserved for the user after a reply.
const CHAT_PAUSE: Duration = Duration::from_secs(60);

pub struct ChatGuard<'a>(&'a Engine);

impl Drop for ChatGuard<'_> {
    fn drop(&mut self) {
        let mut chats = self.0.chats.lock().unwrap();
        *chats = (chats.0 - 1, Some(Instant::now()));
    }
}

impl Engine {
    pub fn new(runtime: PathBuf, log: PathBuf) -> Self {
        Self {
            binary: runtime.join(platform::ENGINE_BINARY),
            log,
            // Never send conversations through a system proxy.
            http: reqwest::Client::builder()
                .no_proxy()
                .build()
                .expect("http client"),
            running: Mutex::default(),
            generation: AtomicU64::new(0),
            chats: Default::default(),
        }
    }

    pub fn stop_reply(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Background work steps aside while this is held.
    pub fn chatting(&self) -> ChatGuard<'_> {
        self.chats.lock().unwrap().0 += 1;
        ChatGuard(self)
    }

    /// True while the user is waiting for a reply, or may well continue a chat with another
    /// model that background work would have to push out of memory.
    pub fn chat_needs_it(&self, model_id: &str) -> bool {
        let (active, last) = *self.chats.lock().unwrap();
        active > 0
            || (last.is_some_and(|t| t.elapsed() < CHAT_PAUSE)
                && self
                    .running
                    .try_lock()
                    .map_or(true, |r| r.as_ref().is_some_and(|r| r.model_id != model_id)))
    }

    /// One short answer for background work. With labels, the answer is always one of them.
    pub async fn complete(
        &self,
        library: &Library,
        model: &Installed,
        context: u64,
        system: &str,
        messages: &[Message],
        labels: &[String],
    ) -> Result<String, String> {
        let (address, key, _) = self.ensure(library, model, context, || {}).await?;
        let mut system = system.to_string();
        if !labels.is_empty() {
            system.push_str(&format!(
                "\n\nReply with exactly one of these: {}",
                labels.join(", ")
            ));
        }
        let mut turns = vec![json!({ "role": "system", "content": system })];
        turns.extend(
            messages
                .iter()
                .map(|m| json!({ "role": m.role, "content": m.content })),
        );
        let mut body = json!({
            "messages": turns,
            "temperature": 0,
            "max_tokens": 2048
        });
        if model.can_think {
            body["chat_template_kwargs"] = json!({ "enable_thinking": false });
        }
        if !labels.is_empty() {
            body["grammar"] = json!(one_of(labels));
        }
        let failed = |_| format!("{} stopped unexpectedly.", model.name);
        let response = self
            .http
            .post(format!("{address}/v1/chat/completions"))
            .bearer_auth(&key)
            .json(&body)
            .send()
            .await
            .map_err(failed)?;
        if !response.status().is_success() {
            return Err(format!(
                "{} couldn't answer that. It may be too long.",
                model.name
            ));
        }
        let value: Value = response.json().await.map_err(failed)?;
        let answer = value["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .trim();
        let usable = if labels.is_empty() {
            !answer.is_empty()
        } else {
            labels.iter().any(|l| l == answer)
        };
        let answer = usable.then(|| answer.to_string());
        answer.ok_or_else(|| format!("{} gave no usable answer.", model.name))
    }

    /// Marks the start of a reply. Any reply still running stops.
    pub fn start_turn(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn is_stopped(&self, turn: u64) -> bool {
        self.generation.load(Ordering::SeqCst) != turn
    }

    /// Frees the model's memory. With an id, only if that model is loaded.
    pub async fn unload(&self, id: Option<&str>) {
        let mut slot = self.running.lock().await;
        if slot
            .as_ref()
            .is_some_and(|r| id.is_none_or(|id| r.model_id == id))
        {
            if let Some(mut old) = slot.take() {
                let _ = old.child.kill().await;
            }
        }
    }

    pub async fn is_loaded(&self, id: &str) -> bool {
        let running = self.running.lock().await;
        running.as_ref().is_some_and(|r| r.model_id == id)
    }

    /// Reads files that are too long for one go: portion by portion, keeping notes on what
    /// matters for the request. Returns `None` if it was stopped or didn't work out.
    #[allow(clippy::too_many_arguments)]
    async fn take_notes(
        &self,
        turn: u64,
        address: &str,
        key: &str,
        model: &Installed,
        messages: &[Message],
        room: usize,
        emit: &(impl Fn(Event) + Sync),
    ) -> Option<String> {
        let portions = files::portions(messages, room);
        let total = portions.len();
        if total > MAX_PORTIONS {
            return None;
        }
        let question = &messages.last()?.content;
        let longest = (room / total).clamp(150, 700);
        let mut notes = String::from("Your notes on every part of the files, in order:\n");
        for (i, portion) in portions.iter().enumerate() {
            emit(Event::Portion { part: i + 1, total });
            let mut body = json!({
                "messages": [
                    { "role": "system", "content": "You read long files part by part and take notes. Write down only what is in the \
            part you are given: facts, names, numbers, dates and conclusions, with the page or section they are from. Use short bullet points in the \
            language of the file. No introduction and no closing remark." },
                    { "role": "user", "content": format!("{portion}\nThis is part {} of {total}. The notes are needed for this request: \
            {question}\nWrite at most {} words. If nothing here matters for it, write only: Nothing relevant.", i + 1, longest / 2) }
                ],
                "temperature": 0.2,
                "max_tokens": longest
            });
            if model.can_think {
                body["chat_template_kwargs"] = json!({ "enable_thinking": false });
            }
            let request = async {
                let url = format!("{address}/v1/chat/completions");
                let sent = self.http.post(url).bearer_auth(key).json(&body).send();
                sent.await.ok()?.json::<Value>().await.ok()
            };
            tokio::pin!(request);
            let value = loop {
                tokio::select! {
                    value = &mut request => break value?,
                    _ = tokio::time::sleep(Duration::from_millis(100)) => if self.is_stopped(turn) {
                        return None;
                    }
                }
            };
            let note = value["choices"][0]["message"]["content"].as_str()?.trim();
            let note = note.rsplit("</think>").next().unwrap_or(note).trim();
            notes.push_str(&format!("\nPart {} of {total}:\n{note}\n", i + 1));
        }
        notes.push('\n');
        Some(notes)
    }

    /// Makes sure `model` is loaded with at least this much room for a conversation. Returns
    /// where to reach it, and how much room it has.
    async fn ensure(
        &self,
        library: &Library,
        model: &Installed,
        context: u64,
        loading: impl Fn(),
    ) -> Result<(String, String, u64), String> {
        let mut slot = self.running.lock().await;
        if let Some(current) = slot.as_mut() {
            if current.model_id == model.id
                && current.context >= context
                && matches!(current.child.try_wait(), Ok(None))
            {
                return Ok((
                    current.address.clone(),
                    current.key.clone(),
                    current.context,
                ));
            }
        }
        loading();
        if let Some(mut old) = slot.take() {
            let _ = old.child.kill().await;
        }
        let weights = library.paths(model)?.remove(0);
        // If the graphics driver misbehaves, the processor is slower but dependable.
        let running = match self.launch(model, &weights, context, true).await {
            Ok(running) => running,
            Err(_) => self.launch(model, &weights, context, false).await?,
        };
        let reach = (running.address.clone(), running.key.clone(), context);
        *slot = Some(running);
        Ok(reach)
    }

    async fn launch(
        &self,
        model: &Installed,
        weights: &std::path::Path,
        context: u64,
        use_gpu: bool,
    ) -> Result<Running, String> {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| format!("Couldn't start the AI engine: {e}"))?
            .port();
        let key = random_key();
        let log =
            std::fs::File::create(&self.log).map_err(|e| format!("Couldn't write the log: {e}"))?;
        let log_too = log.try_clone().map_err(|e| e.to_string())?;

        let mut command = Command::new(&self.binary);
        command
            .arg("--model")
            .arg(weights)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--ctx-size", &context.to_string(), "--parallel", "1"])
            // Saved prompts would otherwise be allowed to take 8 GB.
            .args(["--cache-ram", "1024"])
            .args(["--offline", "--no-ui", "--jinja"])
            .env("LLAMA_API_KEY", &key)
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(log_too)
            .kill_on_drop(true);
        if !use_gpu {
            command.args(["--device", "none", "--gpu-layers", "0"]);
        }
        platform::prepare_command(&mut command);
        let mut child = command.spawn().map_err(|e| {
            format!("Couldn't start the AI engine ({e}). Reinstalling runbn usually fixes this.")
        })?;
        let guard = ChildGuard::attach(&child);

        let address = format!("http://127.0.0.1:{port}");
        let deadline = Instant::now() + Duration::from_secs(300);
        loop {
            if let Ok(Some(_)) = child.try_wait() {
                return Err(format!(
                    "{} couldn't be opened. Close other apps to free up memory, or try a smaller model.",
                    model.name
                ));
            }
            let health = self
                .http
                .get(format!("{address}/health"))
                .timeout(Duration::from_secs(2))
                .send()
                .await;
            if health.is_ok_and(|r| r.status().is_success()) {
                break;
            }
            if Instant::now() > deadline {
                let _ = child.kill().await;
                return Err(format!(
                    "{} took too long to open. Try a smaller model.",
                    model.name
                ));
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        Ok(Running {
            model_id: model.id.clone(),
            context,
            child,
            address,
            key,
            _guard: guard,
        })
    }

    /// Streams an answer. Returns a request if the model asked for a picture or video to be made.
    #[allow(clippy::too_many_arguments)]
    pub async fn reply(
        &self,
        turn: u64,
        library: &Library,
        model: &Installed,
        context: u64,
        messages: Vec<Message>,
        think: bool,
        briefing: &Briefing,
        emit: impl Fn(Event) + Send + Sync,
    ) -> Result<Option<Request>, String> {
        let stopped = || self.is_stopped(turn);

        let (address, key, context) = self
            .ensure(library, model, context, || emit(Event::Loading))
            .await?;
        if stopped() {
            emit(Event::Done { truncated: false });
            return Ok(None);
        }
        emit(Event::Ready);

        let history: Vec<Value> = messages
            .iter()
            .map(|m| {
                // A reply stopped before its first word. Templates reject empty turns.
                let content = match &m.picture {
                    Some(p) => {
                        let kind = if p.moves() { "video" } else { "picture" };
                        format!("[{} made this {kind} for the user: {}]", p.model, p.prompt)
                    }
                    None if m.content.is_empty() => "(no answer)".into(),
                    None => m.content.clone(),
                };
                json!({ "role": m.role, "content": content })
            })
            .collect();
        let crashed = |_| {
            format!(
                "{} stopped unexpectedly. Send your message again.",
                model.name
            )
        };

        // What the model looked up during this reply, and what it was told.
        let mut lookups: Vec<Value> = Vec::new();
        // With a file to work on, models reach for tools that have nothing to do with it.
        let mut tools = briefing.can_use_tools && messages.iter().all(|m| m.files.is_empty());
        let mut searches = 0;
        // The rest is for the instructions, the conversation and the answer.
        let mut room = (context.saturating_sub(files::RESERVED) as f64 * files::SHARE) as usize;
        let mut reading = files::prepare(&messages, room);
        let has_files = !reading.system.is_empty();
        let mut read_all = false;
        if !reading.excerpts.is_empty() && files::needs_everything(&messages) {
            let notes = self.take_notes(turn, &address, &key, model, &messages, room, &emit);
            if let Some(notes) = notes.await {
                read_all = true;
                reading = files::from_notes(notes);
                emit(Event::Ready);
            }
            if stopped() {
                emit(Event::Done { truncated: false });
                return Ok(None);
            }
        }
        // How many of the oldest messages no longer fit.
        let mut forgotten = 0;
        let mut told = false;
        let reminder = documents::reminder(&messages).unwrap_or("");
        // Thoughts come first and don't fit the format.
        let mut grammar = documents::grammar(reminder).filter(|_| !think);

        loop {
            if !told && !read_all && !reading.excerpts.is_empty() {
                told = true;
                emit(Event::Partial);
            }
            let system = format!("{}{}", briefing.system, reading.system);
            let mut conversation = vec![json!({ "role": "system", "content": system })];
            let last = history.len() - 1;
            for (i, turn) in history.iter().enumerate().skip(forgotten) {
                let text = turn["content"].as_str().unwrap_or("");
                // Files outlive the message they came with when that is forgotten.
                let from = if i == forgotten { 0 } else { i };
                let mut content = reading.beside(&messages[from..=i], text, i == last);
                if i == last {
                    content.push_str(reminder);
                }
                conversation.push(json!({ "role": turn["role"], "content": content }));
            }
            conversation.extend(lookups.iter().cloned());
            let mut body = json!({ "messages": conversation, "stream": true });
            if let Some(grammar) = grammar {
                body["grammar"] = json!(grammar);
            } else if tools {
                body["tools"] = briefing.tools();
                // After a few searches it has to answer with what it found.
                body["tool_choice"] = json!(if searches < MAX_SEARCHES {
                    "auto"
                } else {
                    "none"
                });
            }
            if model.can_think {
                body["chat_template_kwargs"] = json!({ "enable_thinking": think });
            }
            let request = self
                .http
                .post(format!("{address}/v1/chat/completions"))
                .bearer_auth(&key)
                .json(&body)
                .send();
            tokio::pin!(request);
            // Reading a long conversation can take a while; stay responsive to Stop.
            let response = loop {
                tokio::select! {
                    r = &mut request => break r.map_err(crashed)?,
                    _ = tokio::time::sleep(Duration::from_millis(100)) => if stopped() {
                        emit(Event::Done { truncated: false });
                        return Ok(None);
                    }
                }
            };
            if !response.status().is_success() {
                let error = response.text().await.unwrap_or_default();
                if error.contains("exceed_context_size") {
                    // Too long for the model's memory: forget the oldest exchange and try again.
                    if history.len() - forgotten <= 2 && has_files && room > 400 {
                        room /= 2;
                        read_all = false;
                        reading = files::prepare(&messages, room);
                        continue;
                    }
                    if history.len() - forgotten <= 2 {
                        return Err(
                            "That message is too long for this model. Try a shorter one.".into(),
                        );
                    }
                    forgotten += 2;
                } else if grammar.take().is_some() {
                    // Some chat formats can't be combined with one. The request itself remains.
                } else if tools {
                    // Not every model's chat format supports tools. It still has the shortlist.
                    tools = false;
                    lookups.clear();
                } else {
                    return Err(format!(
                        "{} couldn't answer that. Try starting a new chat.",
                        model.name
                    ));
                }
                continue;
            }

            let mut stream = response.bytes_stream();
            let mut lines = Lines::default();
            let mut opening = Opening::default();
            let mut truncated = false;
            let mut calls: Vec<ToolCall> = Vec::new();
            loop {
                let chunk = tokio::select! {
                    chunk = stream.next() => chunk,
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {
                        // Dropping the stream tells the engine to stop.
                        if stopped() { break }
                        continue;
                    }
                };
                let Some(chunk) = chunk else { break };
                for line in lines.push(&chunk.map_err(crashed)?) {
                    let Some(data) = line.strip_prefix("data: ") else {
                        continue;
                    };
                    let Ok(value) = serde_json::from_str::<Value>(data) else {
                        continue;
                    };
                    if value.get("error").is_some() {
                        return Err(format!(
                            "{} ran into a problem. Send your message again.",
                            model.name
                        ));
                    }
                    let choice = &value["choices"][0];
                    let text = |field: &str| {
                        choice["delta"][field]
                            .as_str()
                            .filter(|t| !t.is_empty())
                            .map(String::from)
                    };
                    if let Some(text) = text("reasoning_content") {
                        emit(Event::Thinking { text });
                    }
                    if let Some(text) = text("content") {
                        let (thinking, text) = opening.push(&text);
                        if !thinking.is_empty() {
                            emit(Event::Thinking { text: thinking });
                        }
                        if !text.is_empty() {
                            emit(Event::Text { text });
                        }
                    }
                    collect_calls(&mut calls, &choice["delta"]["tool_calls"]);
                    truncated |= choice["finish_reason"] == "length";
                }
                if stopped() {
                    break;
                }
            }
            let rest = opening.finish();
            if !rest.is_empty() {
                emit(Event::Text { text: rest });
            }
            if stopped() || calls.is_empty() || searches >= MAX_SEARCHES {
                emit(Event::Done { truncated });
                return Ok(None);
            }

            if let Some(request) = calls.iter().find_map(|c| {
                let request = match c.name.as_str() {
                    PICTURE_TOOL => Request::Picture,
                    VIDEO_TOOL => Request::Video,
                    _ => return None,
                };
                let arguments: Value = serde_json::from_str(&c.arguments).ok()?;
                arguments["description"]
                    .as_str()
                    .filter(|d| !d.trim().is_empty())
                    .map(|d| request(d.into()))
            }) {
                return Ok(Some(request));
            }
            emit(Event::Searching);
            searches += 1;
            let made: Vec<Value> = calls
                .iter()
                .map(|c| json!({ "id": c.id, "type": "function", "function": { "name": c.name, "arguments": c.arguments } }))
                .collect();
            lookups.push(json!({ "role": "assistant", "content": "", "tool_calls": made }));
            for call in &calls {
                let result = if call.name == SEARCH_TOOL {
                    briefing.search(&call.arguments)
                } else {
                    "There is no such tool.".into()
                };
                lookups.push(json!({ "role": "tool", "tool_call_id": call.id, "content": result }));
            }
        }
    }
}

/// Some models write their thoughts, or an empty place for them, at the start of the answer.
/// This tells the two apart while the words arrive.
#[derive(Default)]
struct Opening {
    held: String,
    done: bool,
}

impl Opening {
    /// Returns thoughts and answer.
    fn push(&mut self, text: &str) -> (String, String) {
        if self.done {
            return (String::new(), text.into());
        }
        self.held.push_str(text);
        let start = self.held.trim_start();
        if let Some(thoughts) = start.strip_prefix("<think>") {
            let Some((thoughts, answer)) = thoughts.split_once("</think>") else {
                return Default::default();
            };
            let answer = answer.trim_start().to_string();
            let thoughts = thoughts.trim().to_string();
            // Blank lines may still follow.
            self.done = !answer.is_empty();
            self.held.clear();
            return (thoughts, answer);
        }
        if "<think>".starts_with(start) {
            return Default::default();
        }
        self.done = true;
        let answer = start.to_string();
        self.held.clear();
        (String::new(), answer)
    }

    /// Whatever was held back when the reply ended.
    fn finish(&mut self) -> String {
        let held = std::mem::take(&mut self.held);
        held.trim_start()
            .trim_start_matches("<think>")
            .trim_start()
            .to_string()
    }
}

#[derive(Default, Debug)]
struct ToolCall {
    id: String,
    name: String,
    arguments: String,
}

/// Tool calls arrive in fragments: the name first, then the arguments a few characters at a time.
fn collect_calls(calls: &mut Vec<ToolCall>, delta: &Value) {
    for part in delta.as_array().into_iter().flatten() {
        let index = part["index"].as_u64().unwrap_or(0).min(7) as usize;
        while calls.len() <= index {
            calls.push(ToolCall {
                id: format!("call{}", calls.len()),
                ..Default::default()
            });
        }
        let call = &mut calls[index];
        if let Some(id) = part["id"].as_str().filter(|id| !id.is_empty()) {
            call.id = id.into();
        }
        call.name
            .push_str(part["function"]["name"].as_str().unwrap_or(""));
        call.arguments
            .push_str(part["function"]["arguments"].as_str().unwrap_or(""));
    }
}

/// Splits a byte stream into lines, holding back incomplete ones (and split characters).
#[derive(Default)]
struct Lines(Vec<u8>);

impl Lines {
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.0.extend_from_slice(bytes);
        let Some(end) = self.0.iter().rposition(|b| *b == b'\n') else {
            return vec![];
        };
        let complete: Vec<u8> = self.0.drain(..=end).collect();
        String::from_utf8_lossy(&complete)
            .lines()
            .map(String::from)
            .collect()
    }
}

/// A grammar that only allows these answers. JSON strings are valid in it as they are.
fn one_of(labels: &[String]) -> String {
    let options: Vec<String> = labels.iter().map(|l| json!(l).to_string()).collect();
    format!("root ::= {}", options.join(" | "))
}

/// Stops other programs on this computer from using the engine.
pub fn random_key() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..4)
        .map(|_| {
            // RandomState is seeded from the operating system's random source.
            let hasher = std::collections::hash_map::RandomState::new().build_hasher();
            format!("{:016x}", hasher.finish())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_survive_awkward_splits() {
        let mut lines = Lines::default();
        let text = "data: héllo\ndata: x\n".as_bytes();
        assert!(lines.push(&text[..8]).is_empty());
        assert_eq!(lines.push(&text[8..]), ["data: héllo", "data: x"]);
    }

    #[test]
    fn thoughts_at_the_start_are_told_apart() {
        let read = |parts: &[&str]| {
            let mut opening = Opening::default();
            let (mut thoughts, mut answer) = (String::new(), String::new());
            for part in parts {
                let (t, a) = opening.push(part);
                thoughts.push_str(&t);
                answer.push_str(&a);
            }
            answer.push_str(&opening.finish());
            (thoughts, answer)
        };
        let pair = |t: &str, a: &str| (t.to_string(), a.to_string());
        assert_eq!(
            read(&["<th", "ink>\n\n</thi", "nk>", "\n\n", "Hi", " you"]),
            pair("", "Hi you")
        );
        assert_eq!(read(&["<think>Hmm</think>Yes"]), pair("Hmm", "Yes"));
        assert_eq!(
            read(&["Hi", " <think> is a tag"]),
            pair("", "Hi <think> is a tag")
        );
        assert_eq!(read(&["<", "b>"]), pair("", "<b>"));
        assert_eq!(read(&["<think>cut off"]), pair("", "cut off"));
    }

    #[test]
    fn label_grammar_escapes_quotes() {
        let labels = ["a \"b\"".to_string(), "c".to_string()];
        assert_eq!(one_of(&labels), r#"root ::= "a \"b\"" | "c""#);
    }

    #[test]
    fn tool_calls_are_assembled_from_fragments() {
        let mut calls = Vec::new();
        for part in [
            json!([{ "index": 0, "id": "x", "function": { "name": "search_runbn_models", "arguments": "" } }]),
            json!([{ "index": 0, "function": { "arguments": "{\"task\":" } }]),
            json!([{ "index": 0, "function": { "arguments": "\"coding\"}" } }]),
            Value::Null,
        ] {
            collect_calls(&mut calls, &part);
        }
        assert_eq!(calls.len(), 1);
        assert_eq!(
            (calls[0].id.as_str(), calls[0].name.as_str()),
            ("x", SEARCH_TOOL)
        );
        assert_eq!(calls[0].arguments, r#"{"task":"coding"}"#);
    }
}
