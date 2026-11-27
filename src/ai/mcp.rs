use super::bridge::Client;
use super::tools;
use crate::editor::Editor;
use crate::model::Project;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const PROTOCOL: &str = "2025-06-18";
const INSTRUCTIONS: &str = "CxUML is a UML editor. When the CxUML window is open with AI access enabled (Connect AI in the File menu), every tool acts live on that window and the user sees each change. Otherwise the tools work headlessly: open a project with open_project and write it back with save_project. Start with get_project and get_diagram to learn the current state. Prefer element names over ids when they are unique. Exports always use classic UML rendering.";

struct Backend {
    client: Option<Client>,
    headless: Option<Editor>,
}

impl Backend {
    fn call(&mut self, tool: &str, args: &Value) -> Result<Value, String> {
        for _ in 0..2 {
            if self.client.is_none() {
                self.client = Client::connect();
            }
            let Some(client) = self.client.as_mut() else { break };
            match client.call(tool, args) {
                Some(result) => return result,
                None => self.client = None,
            }
        }
        let ed = self.headless.get_or_insert_with(|| Editor::new(Project::new("Untitled"), None));
        tools::call(ed, tool, args)
    }
}

fn respond(id: &Value, result: Result<Value, (i64, String)>) -> Value {
    match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    }
}

fn handle(backend: &mut Backend, method: &str, params: &Value) -> Result<Value, (i64, String)> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "cxuml", "title": "CxUML", "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::list() })),
        "tools/call" => {
            let name = params["name"].as_str().ok_or((-32602, "missing tool name".to_string()))?;
            let (text, error) = match backend.call(name, &params["arguments"]) {
                Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), false),
                Err(e) => (e, true),
            };
            Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": error }))
        }
        other => Err((-32601, format!("method not found: {other}"))),
    }
}

pub fn serve() {
    let mut backend = Backend { client: None, headless: None };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => {
                let Some(id) = msg.get("id").filter(|id| !id.is_null()) else { continue };
                let method = msg["method"].as_str().unwrap_or_default();
                respond(id, handle(&mut backend, method, &msg["params"]))
            }
            Err(e) => respond(&Value::Null, Err((-32700, e.to_string()))),
        };
        if writeln!(stdout, "{reply}").and_then(|_| stdout.flush()).is_err() {
            break;
        }
    }
}
