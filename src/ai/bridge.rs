use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize)]
struct Ticket {
    port: u16,
    token: String,
    pid: u32,
}

fn ticket_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("cxuml").join("bridge.json"))
}

fn token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    (0..4u8)
        .map(|i| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(nanos);
            h.write_u8(i);
            format!("{:016x}", h.finish())
        })
        .collect()
}

pub type Handler = Arc<dyn Fn(String, Value) -> Result<Value, String> + Send + Sync>;

pub struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl Server {
    pub fn start(handler: Handler) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let ticket = Ticket { port, token: token(), pid: std::process::id() };
        let path = ticket_path().ok_or_else(|| std::io::Error::other("no config directory"))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, serde_json::to_vec(&ticket)?)?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let secret = ticket.token;
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let handler = handler.clone();
                let secret = secret.clone();
                std::thread::spawn(move || serve(stream, &secret, &handler));
            }
        });
        Ok(Self { port, stop })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(path) = ticket_path() {
            let ours = std::fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Ticket>(&b).ok())
                .is_some_and(|t| t.port == self.port);
            if ours {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

fn serve(stream: TcpStream, secret: &str, handler: &Handler) {
    let Ok(mut out) = stream.try_clone() else { return };
    let mut lines = BufReader::new(stream).lines();
    if lines.next().and_then(Result::ok).as_deref() != Some(secret) {
        let _ = out.shutdown(Shutdown::Both);
        return;
    }
    for line in lines {
        let Ok(line) = line else { break };
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(req) => {
                let tool = req["tool"].as_str().unwrap_or_default().to_string();
                match handler(tool, req["args"].clone()) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "error": e }),
                }
            }
            Err(e) => json!({ "error": e.to_string() }),
        };
        if writeln!(out, "{reply}").is_err() {
            break;
        }
    }
}

pub struct Client {
    out: TcpStream,
    lines: std::io::Lines<BufReader<TcpStream>>,
}

impl Client {
    pub fn connect() -> Option<Self> {
        let bytes = std::fs::read(ticket_path()?).ok()?;
        let ticket: Ticket = serde_json::from_slice(&bytes).ok()?;
        let addr = ([127, 0, 0, 1], ticket.port).into();
        let mut out = TcpStream::connect_timeout(&addr, Duration::from_millis(400)).ok()?;
        writeln!(out, "{}", ticket.token).ok()?;
        let lines = BufReader::new(out.try_clone().ok()?).lines();
        Some(Self { out, lines })
    }

    pub fn call(&mut self, tool: &str, args: &Value) -> Option<Result<Value, String>> {
        writeln!(self.out, "{}", json!({ "tool": tool, "args": args })).ok()?;
        let reply: Value = serde_json::from_str(&self.lines.next()?.ok()?).ok()?;
        Some(match reply.get("ok") {
            Some(v) => Ok(v.clone()),
            None => Err(reply["error"].as_str().unwrap_or("bridge error").to_string()),
        })
    }
}
