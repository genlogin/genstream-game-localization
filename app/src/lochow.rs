//! Hộp Cách dịch: chọn dịch vụ dịch và phong cách cho dự án, xem lời nhắc đầy đủ, dịch thử vài câu trước khi chạy cả game.

use crate::locapp::{cfg, translate_units, with};
use crate::{rt, AppState};
use gentrans_core::config::TranslateEngine;
use gentrans_core::loc::{self, casting, how::How};
use gentrans_core::translate::{self, TranslationService};
use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
pub struct Choice {
    id: &'static str,
    name: &'static str,
}

#[derive(Serialize)]
pub struct HowInfo {
    how: How,
    /// Dịch vụ riêng của dự án (None = theo thiết lập chung)
    engine: Option<TranslateEngine>,
    /// Tên dịch vụ sẽ dùng thật (đã tính thiết lập chung và Tự chọn)
    engine_label: String,
    /// Dịch vụ đang dùng có nhận lời nhắc không (Google Dịch, DeepL thì không)
    ai: bool,
    /// Dịch vụ của thiết lập chung (dùng khi dự án không chọn riêng): tên, và có nhận lời nhắc không
    common_label: String,
    common_ai: bool,
    /// Vì sao chưa dịch được bằng dịch vụ này ("" = dùng được)
    problem: String,
    summary: String,
    tones: Vec<Choice>,
    genres: Vec<Choice>,
    /// Số nhân vật đã đặt cách xưng hô
    address: usize,
    todo: usize,
}

fn info(app: &AppHandle) -> Result<HowInfo, String> {
    let c = cfg(app);
    let http = app.state::<AppState>().http.clone();
    let (label, ai, problem) = match TranslationService::from_config(&c, http) {
        Ok(t) => (t.primary_name().to_string(), t.is_ai(), String::new()),
        Err(e) => (String::new(), false, e.to_string()),
    };
    // Thiết lập chung: bỏ dịch vụ riêng của dự án rồi hỏi lại (Tự chọn ra dịch vụ nào là do lõi quyết định)
    let mut common = c.clone();
    common.translate.engine = app.state::<AppState>().cfg.lock().unwrap().translate.engine;
    let (common_label, common_ai) = match TranslationService::from_config(&common, app.state::<AppState>().http.clone()) {
        Ok(t) => (t.primary_name().to_string(), t.is_ai()),
        Err(_) => (String::new(), false),
    };
    with(app, |p, _| {
        Ok(HowInfo {
            common_label,
            common_ai,
            how: p.settings.how.clone(),
            engine: p.settings.engine,
            engine_label: label,
            ai,
            problem,
            summary: p.settings.how.summary(),
            tones: loc::how::TONES.iter().map(|t| Choice { id: t.0, name: t.1 }).collect(),
            genres: loc::how::GENRES.iter().map(|t| Choice { id: t.0, name: t.1 }).collect(),
            address: p.settings.address.values().filter(|a| !a.is_empty()).count(),
            todo: p.units.iter().filter(|u| u.dst.is_empty()).count(),
        })
    })
}

#[tauri::command]
pub fn loc_how(app: AppHandle) -> Result<HowInfo, String> {
    info(&app)
}

/// Lưu cách dịch và dịch vụ dịch của dự án (`engine` None = theo thiết lập chung)
#[tauri::command]
pub fn loc_how_set(app: AppHandle, how: How, engine: Option<TranslateEngine>) -> Result<HowInfo, String> {
    crate::locapp::set_how(&app, How { free: how.free.min(2), ..how }, engine)?;
    info(&app)
}

fn with_engine(app: &AppHandle, engine: Option<TranslateEngine>) -> gentrans_core::config::Config {
    let mut c = cfg(app);
    if let Some(e) = engine {
        c.translate.engine = e;
    }
    c
}

/// Lời nhắc đầy đủ sẽ gửi cho AI với các lựa chọn này (chưa lưu), lấy một câu ví dụ của game
#[tauri::command]
pub fn loc_how_prompt(app: AppHandle, how: How, engine: Option<TranslateEngine>) -> Result<String, String> {
    let c = with_engine(&app, engine);
    let langs = TranslationService::from_config(&c, app.state::<AppState>().http.clone()).map(|t| t.langs().clone()).unwrap_or_default();
    let (line, addr) = with(&app, |p, _| {
        let u = p.units.iter().find(|u| how.address && loc::address::of(p, u).is_some()).or_else(|| p.units.first());
        Ok((u.map(|u| u.src.clone()).unwrap_or_default(), u.filter(|_| how.address).map(|u| loc::address::note(p, u)).unwrap_or_default()))
    })?;
    let note = [how.note(), addr].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n");
    Ok(translate::with_note(translate::build_batch_prompt(&langs, &c.translate.style, &[], &[line]), &note))
}

#[derive(Serialize)]
pub struct Tried {
    i: usize,
    speaker: String,
    src: String,
    /// Bản dịch thử ("" nếu chưa dịch hoặc lỗi)
    dst: String,
    error: String,
}

/// Năm câu để dịch thử, lấy rải đều trong game và ưu tiên có câu thoại lẫn chữ giao diện. `seed` đổi bộ câu.
fn sample(p: &loc::Project, seed: usize) -> Vec<usize> {
    let all: Vec<usize> = (0..p.units.len()).filter(|&i| loc::worth_translating(p.kind, &p.units[i].src)).collect();
    if all.len() <= 5 {
        return all;
    }
    let step = all.len() / 5;
    (0..5).map(|k| all[(k * step + seed.wrapping_mul(7919) % step.max(1)) % all.len()]).collect()
}

/// Dịch thử năm câu với các lựa chọn này, không lưu gì vào dự án hay bộ nhớ dịch. `run` false: chỉ trả về năm câu.
#[tauri::command]
pub async fn loc_how_try(app: AppHandle, how: How, engine: Option<TranslateEngine>, seed: usize, run: bool) -> Result<Vec<Tried>, String> {
    let c = with_engine(&app, engine);
    let (kind, mut rows, hints) = with(&app, |p, _| {
        let idx = sample(p, seed);
        let rows: Vec<Tried> = idx.iter().map(|&i| Tried { i, speaker: casting::who(p, &p.units[i]).speaker, src: p.units[i].src.clone(), dst: String::new(), error: String::new() }).collect();
        let hints = idx.iter().map(|&i| if how.address { loc::address::of(p, &p.units[i]).map(|(name, a)| (a.note(&name), a.clone())) } else { None }).collect::<Vec<_>>();
        Ok((p.kind, rows, hints))
    })?;
    if !run || rows.is_empty() {
        return Ok(rows);
    }
    let tr = TranslationService::from_config(&c, app.state::<AppState>().http.clone()).map_err(|e| e.to_string())?;
    let texts: Vec<String> = rows.iter().map(|r| r.src.clone()).collect();
    let base = how.note();
    let got = rt().spawn(async move { translate_units(&tr, kind, &texts, &base, &hints, true).await }).await.map_err(|e| e.to_string())?;
    for (r, g) in rows.iter_mut().zip(got) {
        match g {
            Ok(t) => r.dst = t.vi,
            Err(e) => r.error = e,
        }
    }
    Ok(rows)
}
