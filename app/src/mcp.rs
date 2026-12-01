//! Cổng MCP của Studio: để các app AI (Claude, ChatGPT, Codex, Cursor...) làm việc trong Studio bằng chính các lệnh mà nút bấm trên giao diện gọi.
//!
//! - Cổng chỉ nghe trên máy này (127.0.0.1:47821), có mã bí mật giữ nguyên giữa các lần mở (file `mcp-key`)
//!   để app nối thẳng bằng địa chỉ không phải cấu hình lại. Cổng và mã đang dùng ghi ở `mcp.json`.
//! - `gentrans-studio --mcp` là cầu nối stdio cho mọi app nói MCP (không cần mã): đọc từng dòng JSON-RPC
//!   từ stdin, chuyển sang cổng trên, in trả lời ra stdout. Studio chưa mở thì cầu nối tự mở.
//! - Mỗi công cụ là một lời gọi vào lệnh sẵn có (`locapp`, `library`), không có đường riêng cho AI.

use crate::{mcptools, rt};
use gentrans_core::config::app_dir;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const FIRST_PORT: u16 = 47821;
const MAX_BODY: usize = 32 << 20;
/// Thời gian chờ người dùng trả lời hộp hỏi trên Studio
const CONFIRM_SECS: u64 = 120;

#[derive(Default)]
pub struct McpState {
    port: Mutex<u16>,
    token: Mutex<String>,
    server: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Hộp hỏi đang chờ người dùng trả lời trên Studio
    confirms: Mutex<HashMap<u64, (Value, tokio::sync::oneshot::Sender<bool>)>>,
    next_confirm: AtomicU64,
    calls: AtomicU64,
    /// Lời gọi gần nhất: giây (từ 1970) và tên công cụ
    last: Mutex<Option<(u64, String)>>,
    /// Tên app AI đang nối (từ bước initialize)
    client: Mutex<String>,
    /// Mã xác nhận của lần ước tính gần nhất: (mã, việc đã ước tính)
    cost: Mutex<Option<(String, String)>>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn port_file() -> PathBuf {
    app_dir().join("mcp.json")
}

fn off_file() -> PathBuf {
    app_dir().join("mcp-off")
}

pub fn log_file() -> PathBuf {
    app_dir().join("ai-log.jsonl")
}

pub fn ideas_file() -> PathBuf {
    app_dir().join("de-xuat.jsonl")
}

fn enabled() -> bool {
    !off_file().exists()
}

/// Mã bí mật 32 ký tự hex. `RandomState` lấy hạt giống ngẫu nhiên từ hệ điều hành.
fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..2)
        .map(|k| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(now() ^ k);
            h.write_u32(std::process::id());
            format!("{:016x}", h.finish())
        })
        .collect()
}

fn key_file() -> PathBuf {
    app_dir().join("mcp-key")
}

/// Mã bí mật của cổng: tạo một lần rồi giữ, để cấu hình đã chép sang app AI vẫn dùng được ở lần mở sau
fn saved_key() -> String {
    if let Some(k) = std::fs::read_to_string(key_file()).ok().map(|k| k.trim().to_string()).filter(|k| k.len() >= 32) {
        return k;
    }
    let k = new_token();
    let _ = std::fs::create_dir_all(app_dir());
    let _ = std::fs::write(key_file(), &k);
    k
}

/// Tên dễ đọc của app AI đang nối, để ghi nhật ký và hiện trên hộp hỏi
pub fn client_label(app: &AppHandle) -> String {
    let raw = app.state::<McpState>().client.lock().unwrap().clone();
    let low = raw.to_lowercase();
    let known = [("claude-code", "Claude Code"), ("claude", "Claude"), ("codex", "Codex"), ("chatgpt", "ChatGPT"), ("openai", "ChatGPT"), ("cursor", "Cursor"), ("windsurf", "Windsurf"), ("gemini", "Gemini"), ("cline", "Cline"), ("vscode", "VS Code"), ("visual studio code", "VS Code")];
    match known.iter().find(|k| low.contains(k.0)) {
        Some(k) => k.1.to_string(),
        None if raw.trim().is_empty() => "AI".into(),
        None => raw.chars().take(30).collect(),
    }
}

/// Thêm một dòng JSON vào cuối file (nhật ký, đề xuất)
pub fn append_line(path: &std::path::Path, v: &Value) -> Result<(), String> {
    let _ = std::fs::create_dir_all(app_dir());
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| format!("Không ghi được {}: {e}", path.display()))?;
    writeln!(f, "{v}").map_err(|e| e.to_string())
}

/// Các dòng JSON cuối của một file, mới nhất trước
pub fn tail_lines(path: &std::path::Path, n: usize) -> Vec<Value> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(n).collect()
}

/// Mở cổng MCP (nếu người dùng không tắt). Gọi một lần lúc Studio khởi động và mỗi lần bật lại.
pub fn start(app: &AppHandle) {
    let st = app.state::<McpState>();
    stop(app);
    if !enabled() {
        return;
    }
    let token = saved_key();
    *st.token.lock().unwrap() = token.clone();
    let app2 = app.clone();
    let h = rt().spawn(async move {
        let mut bound = None;
        for port in FIRST_PORT..FIRST_PORT + 20 {
            if let Ok(l) = tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
                bound = Some((l, port));
                break;
            }
        }
        let Some((listener, port)) = bound else {
            log::warn!("Cổng MCP: không mở được cổng nào từ {FIRST_PORT}");
            return;
        };
        *app2.state::<McpState>().port.lock().unwrap() = port;
        let _ = std::fs::write(port_file(), json!({ "port": port, "token": token, "pid": std::process::id() }).to_string());
        log::info!("Cổng MCP đang nghe ở 127.0.0.1:{port}");
        let _ = app2.emit("mcp-state", ());
        loop {
            let Ok((sock, peer)) = listener.accept().await else { continue };
            if !peer.ip().is_loopback() {
                continue;
            }
            let app3 = app2.clone();
            tokio::spawn(async move {
                if let Err(e) = serve(app3, sock).await {
                    log::info!("Cổng MCP: {e}");
                }
            });
        }
    });
    *st.server.lock().unwrap() = Some(h);
}

pub fn stop(app: &AppHandle) {
    let st = app.state::<McpState>();
    if let Some(h) = st.server.lock().unwrap().take() {
        h.abort();
    }
    *st.port.lock().unwrap() = 0;
    let _ = std::fs::remove_file(port_file());
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

async fn reply(sock: &mut tokio::net::TcpStream, status: &str, body: &str) -> Result<(), String> {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    sock.write_all(head.as_bytes()).await.map_err(|e| e.to_string())?;
    sock.write_all(body.as_bytes()).await.map_err(|e| e.to_string())?;
    let _ = sock.shutdown().await;
    Ok(())
}

/// Một kết nối HTTP: một yêu cầu POST /mcp chứa một tin JSON-RPC (hoặc một mảng tin)
async fn serve(app: AppHandle, mut sock: tokio::net::TcpStream) -> Result<(), String> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let head_end = loop {
        if let Some(at) = find(&buf, b"\r\n\r\n") {
            break at;
        }
        if buf.len() > 64 << 10 {
            return reply(&mut sock, "431 Request Header Fields Too Large", "{}").await;
        }
        let n = tokio::time::timeout(Duration::from_secs(15), sock.read(&mut tmp)).await.map_err(|_| "hết giờ đọc yêu cầu")?.map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split(' ');
    let (method, path) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let headers: HashMap<String, String> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string())).collect();
    // Trang web trong trình duyệt luôn gửi Origin: từ chối, cổng này chỉ dành cho chương trình trên máy
    if headers.contains_key("origin") {
        return reply(&mut sock, "403 Forbidden", "{}").await;
    }
    if path != "/mcp" {
        return reply(&mut sock, "404 Not Found", "{}").await;
    }
    if method != "POST" {
        return reply(&mut sock, "405 Method Not Allowed", "{}").await;
    }
    let token = app.state::<McpState>().token.lock().unwrap().clone();
    if token.is_empty() || headers.get("authorization").map(String::as_str) != Some(&format!("Bearer {token}")) {
        return reply(&mut sock, "401 Unauthorized", "{}").await;
    }
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if len > MAX_BODY {
        return reply(&mut sock, "413 Payload Too Large", "{}").await;
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        let n = tokio::time::timeout(Duration::from_secs(30), sock.read(&mut tmp)).await.map_err(|_| "hết giờ đọc yêu cầu")?.map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    let out = match serde_json::from_slice::<Value>(&body) {
        Err(e) => Some(rpc_error(Value::Null, -32700, &format!("JSON không hợp lệ: {e}"))),
        Ok(Value::Array(items)) => {
            let mut outs = Vec::new();
            for m in items {
                if let Some(r) = handle(&app, m).await {
                    outs.push(r);
                }
            }
            if outs.is_empty() {
                None
            } else {
                Some(Value::Array(outs))
            }
        }
        Ok(m) => handle(&app, m).await,
    };
    match out {
        Some(v) => reply(&mut sock, "200 OK", &v.to_string()).await,
        None => reply(&mut sock, "202 Accepted", "").await,
    }
}

fn rpc_error(id: Value, code: i32, msg: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } })
}

const PROTOCOLS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// Xử lý một tin JSON-RPC. Thông báo (không có id) thì không trả lời.
async fn handle(app: &AppHandle, msg: Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str).unwrap_or_default().to_string();
    let id = msg.get("id").cloned()?;
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let ok = |result: Value| Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    match method.as_str() {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
            let version = if PROTOCOLS.contains(&asked) { asked } else { PROTOCOLS[1] };
            if let Some(name) = params.pointer("/clientInfo/name").and_then(Value::as_str) {
                *app.state::<McpState>().client.lock().unwrap() = name.to_string();
                let _ = app.emit("mcp-state", ());
            }
            ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "gentrans-studio", "title": "Genstream Studio", "version": env!("CARGO_PKG_VERSION") },
                "instructions": mcptools::RULES,
            }))
        }
        "ping" => ok(json!({})),
        "tools/list" => ok(json!({ "tools": mcptools::list() })),
        "resources/list" => ok(json!({ "resources": [] })),
        "prompts/list" => ok(json!({ "prompts": [] })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let st = app.state::<McpState>();
            st.calls.fetch_add(1, Ordering::Relaxed);
            *st.last.lock().unwrap() = Some((now(), name.clone()));
            let r = mcptools::call(app, &name, &args).await;
            let (text, is_error) = match r {
                Ok(v) => (serde_json::to_string(&v).unwrap_or_default(), false),
                Err(e) => (e, true),
            };
            ok(json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
        }
        _ => Some(rpc_error(id, -32601, &format!("Không có phương thức {method}"))),
    }
}

/// Số ký tự gửi tới dịch vụ tính phí trong một lần chạy mà từ đó Studio hỏi lại người dùng trên màn hình
pub const COST_ASK_CHARS: usize = 50_000;

/// Cấp mã xác nhận cho một lần ước tính. `what` mô tả đúng việc đã ước tính (dự án, số câu, số ký tự, model).
pub fn cost_token(app: &AppHandle, what: String) -> String {
    let token = new_token()[..8].to_string();
    *app.state::<McpState>().cost.lock().unwrap() = Some((token.clone(), what));
    token
}

/// Công cụ tốn tiền chỉ chạy khi kèm đúng mã của lần ước tính gần nhất và việc vẫn y như lúc ước tính
pub fn cost_check(app: &AppHandle, token: &str, what: &str, estimate_tool: &str) -> Result<(), String> {
    let st = app.state::<McpState>();
    let mut c = st.cost.lock().unwrap();
    match c.as_ref() {
        Some((t, w)) if t == token && w == what => {
            *c = None;
            Ok(())
        }
        Some((t, _)) if t == token => Err(format!("Dự án đã đổi từ lúc ước tính. Gọi lại {estimate_tool}, báo người dùng con số mới, rồi mới chạy.")),
        _ => Err(format!("Mã xác nhận không đúng hoặc đã dùng. Gọi {estimate_tool} trước, báo người dùng số câu và số ký tự, người dùng đồng ý thì chạy với ma_xac_nhan vừa nhận.")),
    }
}

/// Hỏi người dùng trên cửa sổ Studio. AI không tự trả lời được hộp này.
pub async fn confirm(app: &AppHandle, title: &str, text: &str, yes: &str) -> Result<(), String> {
    let st = app.state::<McpState>();
    let id = st.next_confirm.fetch_add(1, Ordering::Relaxed) + 1;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let ask = json!({ "id": id, "title": title, "text": text, "yes": yes });
    st.confirms.lock().unwrap().insert(id, (ask.clone(), tx));
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    let _ = app.emit("mcp-confirm", ask);
    let answer = tokio::time::timeout(Duration::from_secs(CONFIRM_SECS), rx).await;
    st.confirms.lock().unwrap().remove(&id);
    match answer {
        Ok(Ok(true)) => Ok(()),
        Ok(_) => Err("Người dùng đã bấm Huỷ trên Studio. Không làm việc này nữa, trừ khi người dùng yêu cầu lại.".into()),
        Err(_) => {
            let _ = app.emit("mcp-confirm-gone", id);
            Err(format!("Chưa ai trả lời hộp hỏi trên Studio sau {CONFIRM_SECS} giây. Nhắn người dùng mở cửa sổ Studio để xác nhận, rồi gọi lại."))
        }
    }
}

/// Giao diện trả lời hộp hỏi của `confirm`
#[tauri::command]
pub fn mcp_confirm(app: AppHandle, id: u64, ok: bool) {
    if let Some((_, tx)) = app.state::<McpState>().confirms.lock().unwrap().remove(&id) {
        let _ = tx.send(ok);
    }
}

/// Giao diện vừa nạp xong: những gì AI đã làm trước đó mà giao diện chưa kịp nghe
/// (dự án AI đang mở, hộp hỏi đang chờ). Xảy ra khi cầu nối tự mở Studio rồi gọi công cụ ngay.
#[tauri::command]
pub fn mcp_pending(app: AppHandle) -> Value {
    let st = app.state::<McpState>();
    let mut asks: Vec<Value> = st.confirms.lock().unwrap().values().map(|c| c.0.clone()).collect();
    asks.sort_by_key(|a| a["id"].as_u64());
    let used = st.calls.load(Ordering::Relaxed) > 0;
    json!({ "open": if used { crate::locapp::open_info(&app).ok().map(|i| serde_json::to_value(i).unwrap_or(Value::Null)) } else { None }, "confirms": asks })
}

fn exe_path() -> String {
    std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

fn dirs_config() -> PathBuf {
    // app_dir() = <thư mục cấu hình của người dùng>/Gentrans Studio
    app_dir().parent().map(PathBuf::from).unwrap_or_default()
}

const SERVER: &str = "gentrans-studio";

/// Một app AI mà Studio tự thêm cấu hình được
struct Target {
    id: &'static str,
    name: &'static str,
    /// File cấu hình của app
    file: PathBuf,
    /// File dạng TOML của Codex (true) hay JSON có mục mcpServers (false)
    toml: bool,
    note: &'static str,
}

fn targets(app: &AppHandle) -> Vec<Target> {
    let home = app.path().home_dir().unwrap_or_default();
    vec![
        Target { id: "claude-desktop", name: "Claude Desktop", file: dirs_config().join("Claude").join("claude_desktop_config.json"), toml: false, note: "Nối xong thì thoát hẳn Claude Desktop rồi mở lại." },
        Target { id: "codex", name: "ChatGPT trên máy và Codex", file: home.join(".codex").join("config.toml"), toml: true, note: "Dùng chung cho app ChatGPT trên máy, Codex CLI và Codex trong VS Code." },
        Target { id: "cursor", name: "Cursor", file: home.join(".cursor").join("mcp.json"), toml: false, note: "" },
        Target { id: "windsurf", name: "Windsurf", file: home.join(".codeium").join("windsurf").join("mcp_config.json"), toml: false, note: "" },
    ]
}

fn toml_header() -> String {
    format!("[mcp_servers.{SERVER}]")
}

/// Bỏ khối `[mcp_servers.gentrans-studio]` (tới bảng kế tiếp) khỏi một file TOML, giữ nguyên phần còn lại
fn toml_without(text: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') {
            skipping = t == toml_header() || t.starts_with(&format!("[mcp_servers.{SERVER}."));
        }
        if !skipping {
            out.push(l);
        }
    }
    let mut s = out.join("\n");
    while s.ends_with("\n\n") {
        s.pop();
    }
    s
}

fn toml_with(text: &str, exe: &str) -> String {
    let base = toml_without(text);
    let quoted = format!("\"{}\"", exe.replace('\\', "\\\\").replace('"', "\\\""));
    format!("{}{}{}\ncommand = {quoted}\nargs = [\"--mcp\"]\n", base.trim_end(), if base.trim().is_empty() { "" } else { "\n\n" }, toml_header())
}

fn connected(t: &Target) -> bool {
    let Ok(text) = std::fs::read_to_string(&t.file) else { return false };
    if t.toml {
        return text.lines().any(|l| l.trim() == toml_header());
    }
    serde_json::from_str::<Value>(&text).ok().is_some_and(|v| v.pointer(&format!("/mcpServers/{SERVER}")).is_some())
}

fn apps(app: &AppHandle) -> Vec<Value> {
    targets(app).iter().map(|t| json!({ "id": t.id, "name": t.name, "found": t.file.parent().is_some_and(|d| d.is_dir()), "connected": connected(t), "file": t.file.to_string_lossy(), "note": t.note })).collect()
}

/// Trạng thái cổng MCP cho màn Kết nối AI
#[tauri::command]
pub fn mcp_info(app: AppHandle) -> Value {
    let st = app.state::<McpState>();
    let exe = exe_path();
    let last = st.last.lock().unwrap().clone();
    let port = *st.port.lock().unwrap();
    let url = format!("http://127.0.0.1:{}/mcp", if port == 0 { FIRST_PORT } else { port });
    let key = if enabled() { saved_key() } else { String::new() };
    let client = st.client.lock().unwrap().clone();
    json!({
        "enabled": enabled(),
        "port": port,
        "calls": st.calls.load(Ordering::Relaxed),
        "last_time": last.as_ref().map(|l| l.0),
        "last_tool": last.map(|l| l.1),
        "client": if client.is_empty() { String::new() } else { client_label(&app) },
        "apps": apps(&app),
        // Ba cách nối cho app không có trong danh sách
        "json_config": serde_json::to_string_pretty(&json!({ "mcpServers": { SERVER: { "command": exe, "args": ["--mcp"] } } })).unwrap_or_default(),
        "claude_code": format!("claude mcp add {SERVER} -- \"{exe}\" --mcp"),
        "codex": format!("codex mcp add {SERVER} -- \"{exe}\" --mcp"),
        "url": url,
        "header": format!("Authorization: Bearer {key}"),
        "tools": mcptools::list().len(),
        "ideas": tail_lines(&ideas_file(), 10_000).len(),
    })
}

#[tauri::command]
pub fn mcp_set_enabled(app: AppHandle, on: bool) -> Result<Value, String> {
    if on {
        let _ = std::fs::remove_file(off_file());
        start(&app);
    } else {
        std::fs::write(off_file(), "").map_err(|e| e.to_string())?;
        stop(&app);
    }
    Ok(mcp_info(app))
}

/// Đổi mã bí mật: mọi app đang nối thẳng bằng địa chỉ phải chép lại mã mới. Cầu nối `--mcp` không bị ảnh hưởng.
#[tauri::command]
pub fn mcp_new_key(app: AppHandle) -> Result<Value, String> {
    std::fs::write(key_file(), new_token()).map_err(|e| e.to_string())?;
    if enabled() {
        start(&app);
    }
    Ok(mcp_info(app))
}

/// Thêm (hoặc gỡ) Studio trong cấu hình MCP của một app AI. Giữ nguyên các mục khác trong file.
#[tauri::command]
pub fn mcp_connect(app: AppHandle, id: String, on: bool) -> Result<Value, String> {
    let all = targets(&app);
    let t = all.iter().find(|t| t.id == id).ok_or("Không có app này trong danh sách")?;
    let dir = t.file.parent().ok_or("Không xác định được thư mục cấu hình")?;
    if on && !dir.is_dir() {
        return Err(format!("Chưa thấy {} trên máy này. Cài và mở app đó một lần rồi bấm lại.", t.name));
    }
    let old = std::fs::read_to_string(&t.file).unwrap_or_default();
    let new = if t.toml {
        if on {
            toml_with(&old, &exe_path())
        } else {
            format!("{}\n", toml_without(&old).trim_end())
        }
    } else {
        let mut v: Value = if old.trim().is_empty() { json!({}) } else { serde_json::from_str(&old).map_err(|e| format!("File cấu hình của {} đang lỗi, Studio không sửa để tránh làm hỏng thêm: {e}", t.name))? };
        let root = v.as_object_mut().ok_or_else(|| format!("File cấu hình của {} không đúng dạng", t.name))?;
        let servers = root.entry("mcpServers").or_insert_with(|| json!({}));
        let servers = servers.as_object_mut().ok_or_else(|| format!("Mục mcpServers trong file cấu hình của {} không đúng dạng", t.name))?;
        if on {
            servers.insert(SERVER.into(), json!({ "command": exe_path(), "args": ["--mcp"] }));
        } else {
            servers.remove(SERVER);
        }
        serde_json::to_string_pretty(&v).unwrap_or_default()
    };
    // Giữ một bản sao file cũ cạnh đó, phòng khi cần trả lại
    if !old.is_empty() && old != new {
        let _ = std::fs::write(t.file.with_extension("gentrans-bak"), &old);
    }
    std::fs::write(&t.file, new).map_err(|e| format!("Không ghi được file cấu hình của {}: {e}", t.name))?;
    Ok(mcp_info(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_block_is_added_once_and_removed_cleanly() {
        let before = "model = \"x\"\n\n[mcp_servers.other]\ncommand = \"npx\"\n";
        let with = toml_with(before, "C:\\Apps\\Genstream Studio\\Genstream Studio.exe");
        assert!(with.contains("[mcp_servers.gentrans-studio]\ncommand = \"C:\\\\Apps\\\\Genstream Studio\\\\Genstream Studio.exe\"\nargs = [\"--mcp\"]"));
        assert!(with.starts_with(before.trim_end()));
        // Thêm lần nữa không sinh khối thứ hai
        let again = toml_with(&with, "/opt/gs");
        assert_eq!(again.matches("[mcp_servers.gentrans-studio]").count(), 1);
        assert!(again.contains("command = \"/opt/gs\""));
        assert_eq!(toml_without(&again).trim_end(), before.trim_end());
        // Khối nằm giữa file: bảng phía sau vẫn còn
        let mid = "[mcp_servers.gentrans-studio]\ncommand = \"a\"\nargs = [\"--mcp\"]\n\n[profiles.x]\nmodel = \"y\"\n";
        assert_eq!(toml_without(mid), "[profiles.x]\nmodel = \"y\"");
        assert_eq!(toml_with("", "a"), "[mcp_servers.gentrans-studio]\ncommand = \"a\"\nargs = [\"--mcp\"]\n");
    }
}

/// Nhật ký việc AI đã làm, mới nhất trước
#[tauri::command]
pub fn mcp_log(limit: usize) -> Vec<Value> {
    tail_lines(&log_file(), limit.clamp(1, 500))
}

/// Các đề xuất tính năng AI đã ghi, mới nhất trước
#[tauri::command]
pub fn mcp_ideas() -> Vec<Value> {
    tail_lines(&ideas_file(), 500)
}

// ---- cầu nối stdio: `gentrans-studio --mcp` ------------------------------------------------

fn read_port() -> Option<(u16, String)> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(port_file()).ok()?).ok()?;
    Some((v.get("port")?.as_u64()? as u16, v.get("token")?.as_str()?.to_string()))
}

/// Gửi một tin tới cổng của Studio đang chạy. Trả về thân trả lời (rỗng nếu là thông báo).
fn post(port: u16, token: &str, body: &str) -> Result<String, String> {
    let mut s = std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(2)).map_err(|e| e.to_string())?;
    // Công cụ có hộp hỏi trên Studio chờ người dùng tới CONFIRM_SECS giây
    let _ = s.set_read_timeout(Some(Duration::from_secs(CONFIRM_SECS + 180)));
    let head = format!("POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(body.as_bytes())).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    s.read_to_end(&mut out).map_err(|e| e.to_string())?;
    let at = find(&out, b"\r\n\r\n").ok_or("Studio trả lời không đúng dạng")?;
    let head = String::from_utf8_lossy(&out[..at]);
    let status = head.split(' ').nth(1).unwrap_or_default().to_string();
    if status == "401" {
        return Err("401".into());
    }
    if !status.starts_with('2') {
        return Err(format!("Studio trả lời mã {status}"));
    }
    Ok(String::from_utf8_lossy(&out[at + 4..]).to_string())
}

/// Tìm cổng của Studio đang chạy; chưa chạy thì mở Studio và chờ tới 25 giây
fn connect(launched: &mut bool) -> Result<(u16, String), String> {
    let alive = |p: &(u16, String)| post(p.0, &p.1, r#"{"jsonrpc":"2.0","id":0,"method":"ping"}"#).is_ok();
    if let Some(p) = read_port().filter(alive) {
        return Ok(p);
    }
    if off_file().exists() {
        return Err("Cổng MCP của Genstream Studio đang tắt. Mở Studio, vào Cài đặt, bật Kết nối AI.".into());
    }
    if !*launched {
        *launched = true;
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
        }
    }
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(500));
        if let Some(p) = read_port().filter(alive) {
            return Ok(p);
        }
    }
    Err("Không nối được tới Genstream Studio. Mở Genstream Studio trên máy này rồi thử lại.".into())
}

/// Chạy cầu nối: mỗi dòng stdin là một tin JSON-RPC, mỗi trả lời là một dòng stdout
pub fn bridge() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut conn: Option<(u16, String)> = None;
    let mut launched = false;
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut answer = Err(String::new());
        for _ in 0..2 {
            if conn.is_none() {
                match connect(&mut launched) {
                    Ok(c) => conn = Some(c),
                    Err(e) => {
                        answer = Err(e);
                        break;
                    }
                }
            }
            let (port, token) = conn.clone().unwrap();
            answer = post(port, &token, line);
            if answer.is_ok() {
                break;
            }
            // Studio vừa đóng hoặc vừa mở lại (mã bí mật mới): nối lại một lần
            conn = None;
        }
        let out = match answer {
            Ok(body) => body,
            Err(e) => match serde_json::from_str::<Value>(line).ok().and_then(|m| m.get("id").cloned()) {
                Some(id) => rpc_error(id, -32000, &e).to_string(),
                None => String::new(),
            },
        };
        let out = out.trim();
        if !out.is_empty() && writeln!(stdout, "{out}").and_then(|_| stdout.flush()).is_err() {
            break;
        }
    }
}
