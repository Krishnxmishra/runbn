//! `runbn mcp`: the small process that coding apps start to talk to runbn.
//!
//! It speaks the Model Context Protocol over stdin and stdout, and passes tool calls to the
//! open app over localhost. It answers by itself when the app is closed, so the coding app
//! gets a helpful message instead of a broken connection.

use crate::tasks::{Connection, Reply, Request};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Versions of the protocol whose basics, all we use, are the same.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "runbn runs AI models locally on the user's own PC. Use it for simple, repetitive text work that \
doesn't need you: classifying, tagging, extracting fields, short summaries, simple rewrites. For lists, use process_file: it works \
through a CSV, TSV, JSONL or TXT file in the background and writes a new file. The rows are never sent to you, so don't open the \
file yourself unless the user wants that. To discuss something with a local model, or have it read and explain a file, use \
chat_with_local_model. If the user wants a picture or a short video, create_media has it made on their PC. Local models make mistakes: run it with limit 20 first and let the user check the \
result before doing the whole file.";

pub fn run(data: PathBuf) {
    let output = Arc::new(Mutex::new(std::io::stdout()));
    let mut client = String::from("An app");
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(name) = message["params"]["clientInfo"]["name"].as_str() {
            client = name.chars().take(40).collect();
        }
        let (data, output, client) = (data.clone(), output.clone(), client.clone());
        // Each message gets a thread, so a slow answer doesn't hold up the others.
        std::thread::spawn(move || {
            if let Some(answer) = handle(&message, |tool, arguments| {
                let request = Request {
                    key: String::new(),
                    client: client.clone(),
                    tool: tool.into(),
                    arguments,
                };
                forward(&data, request)
            }) {
                let mut output = output.lock().unwrap();
                let _ = writeln!(output, "{answer}").and_then(|_| output.flush());
            }
        });
    }
}

/// The answer to one message, or nothing for notifications.
fn handle(message: &Value, call: impl Fn(&str, Value) -> Reply) -> Option<Value> {
    let id = message.get("id")?;
    let params = &message["params"];
    let result = match message["method"].as_str()? {
        "initialize" => {
            // Lets the app show which program has connected.
            call("hello", Value::Null);
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            json!({
                "protocolVersion": VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "runbn", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or("");
            if !tools().as_array()?.iter().any(|t| t["name"] == name) {
                return Some(
                    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": "Unknown tool" } }),
                );
            }
            let reply = call(name, params["arguments"].clone());
            json!({ "content": [{ "type": "text", "text": reply.text }], "isError": reply.error })
        }
        _ => {
            return Some(
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "Method not found" } }),
            )
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn tools() -> Value {
    let model = json!({ "type": "string", "description": "Name of an installed model. Leave out to use the most capable one." });
    json!([
        {
            "name": "list_local_models",
            "description": "List the AI models installed in runbn on this PC.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        },
        {
            "name": "ask_local_model",
            "description": "Send one prompt to a local model and get its answer. The model sees only this prompt. For many items, use process_file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "labels": { "type": "array", "items": { "type": "string" }, "description": "If given, the answer is exactly one of these" },
                    "model": model
                },
                "required": ["prompt"]
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        },
        {
            "name": "chat_with_local_model",
            "description": "Talk with a local model in a chat that is saved in runbn, where the user can read along and continue it. The model remembers the chat. runbn reads any files you name itself, so you don't have to open them; the model's answer does come back to you.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "message": { "type": "string" },
                    "chat_id": { "type": "string", "description": "Continue this chat. Leave out to start a new one." },
                    "files": { "type": "array", "items": { "type": "string" }, "description": "Full paths of text files on this PC for the model to read with this message" },
                    "model": model
                },
                "required": ["message"]
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false }
        },
        {
            "name": "process_file",
            "description": "Start a background job that applies one instruction to every row of a file with a local model. Returns at once. Results go to a new file next to the original, which is never changed.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Full path of a .csv, .tsv, .jsonl or .txt file (UTF-8, header row for CSV and TSV)" },
                    "instruction": { "type": "string", "description": "What to do with each row, in plain words. Explain what each label means." },
                    "labels": { "type": "array", "items": { "type": "string" }, "description": "For classification: every allowed answer. Leave out for free text." },
                    "column": { "type": "string", "description": "Column or field to look at. Leave out to use the whole row." },
                    "limit": { "type": "integer", "minimum": 1, "description": "Only do the first rows, to try it out" },
                    "model": model
                },
                "required": ["path", "instruction"]
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false }
        },
        {
            "name": "create_media",
            "description": "Have an image or video model on this PC make a picture, or a silent video clip of a few seconds, from a description. It is saved in the user's Downloads folder and you get the path. Videos take minutes: if it isn't ready yet, you are told so and can look at media_status.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["picture", "video"] },
                    "description": { "type": "string", "description": "What it should show, in one detailed English sentence, including style and lighting, and movement for a video" },
                    "model": { "type": "string", "description": "Name of an installed image or video model. Leave out to use any." }
                },
                "required": ["kind", "description"]
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false }
        },
        {
            "name": "media_status",
            "description": "Whether the latest picture or video from create_media is ready, and where it is.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        },
        {
            "name": "job_status",
            "description": "Progress of the latest background job: rows done, time left, label counts and where the results are.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        },
        {
            "name": "stop_job",
            "description": "Stop the running background job, or the picture or video being made. Finished rows are kept.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false }
        }
    ])
}

fn forward(data: &Path, mut request: Request) -> Reply {
    let failed = |text: &str| Reply {
        text: text.into(),
        error: true,
    };
    let connection: Connection =
        crate::store::read_json(&crate::tasks::connection_file(data)).unwrap_or_default();
    if !connection.enabled {
        return failed("The connection is turned off. Ask the user to open runbn, choose Workers and turn it on.");
    }
    request.key = connection.key;
    let exchange = || -> std::io::Result<Reply> {
        let address = SocketAddr::from(([127, 0, 0, 1], connection.port));
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2))?;
        writeln!(stream, "{}", serde_json::to_string(&request)?)?;
        let mut answer = String::new();
        BufReader::new(stream)
            .take(16 << 20)
            .read_line(&mut answer)?;
        Ok(serde_json::from_str(&answer)?)
    };
    exchange()
        .unwrap_or_else(|_| failed("runbn isn't open. Ask the user to open it, then try again."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(message: Value) -> Option<Value> {
        handle(&message, |tool, _| Reply {
            text: tool.into(),
            error: false,
        })
    }

    #[test]
    fn follows_the_protocol() {
        let hello = |version: &str| {
            ask(json!({ "id": 1, "method": "initialize", "params": { "protocolVersion": version } })).unwrap()["result"]
                ["protocolVersion"]
                .clone()
        };
        assert_eq!(hello("2025-03-26"), "2025-03-26");
        assert_eq!(hello("1999-01-01"), VERSIONS[0]);
        assert!(ask(json!({ "method": "notifications/initialized" })).is_none());
        assert_eq!(
            ask(json!({ "id": 2, "method": "resources/list" })).unwrap()["error"]["code"],
            -32601
        );
        let call = |name: &str| {
            ask(json!({ "id": 3, "method": "tools/call", "params": { "name": name } })).unwrap()
        };
        assert_eq!(
            call("job_status")["result"]["content"][0]["text"],
            "job_status"
        );
        // Internal messages can't be sent as tools.
        assert_eq!(call("hello")["error"]["code"], -32602);
    }
}
