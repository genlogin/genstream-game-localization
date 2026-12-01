//! Model dịch (mẫu cổng, model trên máy, so sánh model) và bộ nhớ dịch.

use crate::{open_memory, rt, AppState};
use gentrans_core::config::{TranslateEngine, OPENAI_PRESETS};
use gentrans_core::translate::{translator_for, Langs};
use serde::Serialize;
use std::time::Instant;
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
pub struct Preset {
    id: &'static str,
    name: &'static str,
    url: &'static str,
    model: &'static str,
    needs_key: bool,
}

#[tauri::command]
pub fn openai_presets() -> Vec<Preset> {
    OPENAI_PRESETS.iter().map(|&(id, name, url, model, needs_key)| Preset { id, name, url, model, needs_key }).collect()
}

/// Danh sách model trên cổng kiểu OpenAI (Ollama, LM Studio liệt kê model đã tải về máy)
#[tauri::command]
pub async fn list_local_models(app: AppHandle, base_url: String, api_key: String) -> Result<Vec<String>, String> {
    let http = app.state::<AppState>().http.clone();
    rt().spawn(async move {
        let mut req = http.get(format!("{}/models", base_url.trim_end_matches('/'))).timeout(std::time::Duration::from_secs(4));
        if !api_key.trim().is_empty() {
            req = req.bearer_auth(api_key.trim());
        }
        let v: serde_json::Value = req.send().await.map_err(|e| format!("Không kết nối được: {e}"))?.json().await.map_err(|e| e.to_string())?;
        let mut names: Vec<String> = v.get("data").and_then(|d| d.as_array()).map(|a| a.iter().filter_map(|m| m.get("id")?.as_str().map(String::from)).collect()).unwrap_or_default();
        names.sort();
        Ok(names)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
pub struct CompareRow {
    engine: TranslateEngine,
    label: String,
    vi: String,
    ms: u64,
    error: String,
}

/// Dịch cùng một câu bằng nhiều engine cùng lúc để chọn model hợp với game
#[tauri::command]
pub async fn compare_models(app: AppHandle, text: String, engines: Vec<TranslateEngine>) -> Result<Vec<CompareRow>, String> {
    let c = app.state::<AppState>().cfg.lock().unwrap().clone();
    let http = app.state::<AppState>().http.clone();
    let langs = Langs { src: c.translate.source_lang.clone(), dst: c.translate.target_lang.clone() };
    let mut jobs = Vec::new();
    for e in engines {
        let label = crate::engine_label(e).to_string();
        match translator_for(&c, e) {
            Ok(tr) => {
                let (http, text, langs) = (http.clone(), text.clone(), langs.clone());
                jobs.push((e, label, Some(rt().spawn(async move {
                    let t = Instant::now();
                    let r = tr.translate_langs(&http, &text, &[], &langs).await;
                    (r, t.elapsed().as_millis() as u64)
                }))));
            }
            Err(err) => {
                log::info!("So sánh: bỏ qua {label} ({err})");
                jobs.push((e, format!("{label}: {err}"), None));
            }
        }
    }
    let mut rows = Vec::new();
    for (engine, label, job) in jobs {
        let row = match job {
            Some(h) => match h.await {
                Ok((Ok(vi), ms)) => CompareRow { engine, label, vi, ms, error: String::new() },
                Ok((Err(e), ms)) => CompareRow { engine, label, vi: String::new(), ms, error: e.to_string() },
                Err(e) => CompareRow { engine, label, vi: String::new(), ms: 0, error: e.to_string() },
            },
            None => {
                let (l, e) = label.split_once(": ").map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((label.clone(), String::new()));
                CompareRow { engine, label: l, vi: String::new(), ms: 0, error: e }
            }
        };
        rows.push(row);
    }
    Ok(rows)
}


// ---- bộ nhớ dịch của dự án đang mở -------------------------------------------------

#[derive(Serialize)]
pub struct MemoryPage {
    total: usize,
    items: Vec<gentrans_core::memory::MemoryEntry>,
}

/// Ghi bộ nhớ dịch đang dùng xuống đĩa, để đọc được những câu vừa dịch
fn flush(app: &AppHandle) {
    crate::locapp::flush_memory(app);
}

/// Bộ nhớ dịch của dự án đang mở, lọc theo chữ
#[tauri::command]
pub fn memory_list(app: AppHandle, query: String) -> MemoryPage {
    flush(&app);
    let tm = open_memory(&crate::locapp::cfg(&app));
    MemoryPage { total: tm.len(), items: tm.search(&query, 300) }
}

/// Sửa tay (hoặc thêm) một câu trong bộ nhớ dịch: từ nay câu này luôn dịch như vậy
#[tauri::command]
pub fn memory_edit(app: AppHandle, src: String, dst: String) -> Result<(), String> {
    if src.trim().is_empty() || dst.trim().is_empty() {
        return Err("Cần cả câu gốc và bản dịch".into());
    }
    crate::locapp::drop_translator(&app)?;
    let mut tm = open_memory(&crate::locapp::cfg(&app));
    tm.edit(&src, &dst);
    tm.flush();
    Ok(())
}

#[tauri::command]
pub fn memory_delete(app: AppHandle, src: String) -> Result<(), String> {
    crate::locapp::drop_translator(&app)?;
    let mut tm = open_memory(&crate::locapp::cfg(&app));
    tm.remove(&src);
    tm.flush();
    Ok(())
}
