use super::{sync, App, Shared};
use crate::ai::bridge::{Handler, Server};
use crate::ai::tools;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::{mpsc, Arc};
use std::time::Duration;

thread_local! {
    static APP: RefCell<Weak<RefCell<App>>> = const { RefCell::new(Weak::new()) };
}

fn run_on_ui(tool: String, args: Value) -> Result<Value, String> {
    let shared = APP.with(|a| a.borrow().upgrade()).ok_or("CxUML is closing")?;
    let mut app = shared.try_borrow_mut().map_err(|_| "CxUML is busy, try again".to_string())?;
    let result = tools::call(&mut app.editor, &tool, &args);
    if result.is_ok() && !tool.starts_with("get_") {
        app.set_welcome(false);
    }
    sync::push(&mut app);
    result
}

fn handler() -> Handler {
    Arc::new(|tool, args| {
        let (tx, rx) = mpsc::channel();
        slint::invoke_from_event_loop(move || {
            let _ = tx.send(run_on_ui(tool, args));
        })
        .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(60)).map_err(|_| "CxUML did not answer".to_string())?
    })
}

pub fn attach(shared: &Shared) {
    APP.with(|a| *a.borrow_mut() = Rc::downgrade(shared));
}

pub fn enable(app: &mut App, on: bool) -> Result<(), String> {
    app.bridge = None;
    if on {
        app.bridge = Some(Server::start(handler()).map_err(|e| e.to_string())?);
    }
    Ok(())
}

pub fn executable() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "cxuml".into())
}

pub fn claude_code_command() -> String {
    format!("claude mcp add cxuml -- \"{}\" mcp", executable())
}

pub fn desktop_config() -> String {
    serde_json::to_string_pretty(&json!({ "mcpServers": { "cxuml": { "command": executable(), "args": ["mcp"] } } }))
        .unwrap_or_default()
}
