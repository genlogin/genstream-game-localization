//! Phân vai của phần lồng tiếng: câu nào do ai nói, độ chắc tới đâu, hàng câu cần người xem,
//! quy tắc nhận vai và nhờ model AI đoán những câu game không ghi người nói.

use crate::locapp::{cfg, emit_info, save, with};
use crate::{new_translator, rt, AppState};
use gentrans_core::loc::{address, casting, dub, Project};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};

const PAGE: usize = 200;
/// Đang nhờ AI nhận vai, và cờ dừng
static RUNNING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

/// Một câu thoại trong bảng phân vai
#[derive(Serialize)]
pub struct CastLine {
    i: usize,
    file: String,
    key: String,
    speaker: String,
    /// "user" | "rule" | "game" | "pattern" | "ai" | "none"
    by: &'static str,
    conf: u8,
    why: Vec<String>,
    src: String,
    dst: String,
    /// Giọng sẽ đọc câu này ("" = câu không được lồng tiếng)
    voice: String,
}

#[derive(Serialize, Clone, Default)]
pub struct Sum {
    /// Số câu thoại
    lines: usize,
    /// Số câu đã chắc người nói
    sure: usize,
    /// Số câu cần người xem
    review: usize,
    /// Trong số cần xem, bao nhiêu câu AI đã đoán
    guessed: usize,
    /// Số vai (không kể lời dẫn)
    speakers: usize,
    rules: usize,
    /// Đang nhờ AI nhận vai
    running: bool,
}

#[derive(Serialize)]
pub struct CastPage {
    total: usize,
    offset: usize,
    rows: Vec<CastLine>,
    sum: Sum,
    /// Tên các vai, vai nhiều câu lên đầu
    names: Vec<String>,
}

fn cast_line(p: &Project, i: usize, w: casting::Who) -> CastLine {
    let u = &p.units[i];
    CastLine { i, file: u.file.clone(), key: u.key.clone(), speaker: w.speaker, by: w.by, conf: w.conf, why: w.why, src: dub::speech_text(p.kind, &u.src), dst: dub::speech_text(p.kind, &u.dst), voice: dub::line(p, i).map(|l| l.voice).unwrap_or_default() }
}

fn sum_of(p: &Project, all: &[(usize, casting::Who)]) -> Sum {
    let review: Vec<&casting::Who> = all.iter().map(|x| &x.1).filter(|w| !w.sure()).collect();
    Sum { lines: all.len(), sure: all.len() - review.len(), review: review.len(), guessed: review.iter().filter(|w| w.by == "ai").count(), speakers: casting::names(p).len(), rules: p.dub.rules.len(), running: RUNNING.load(Ordering::Relaxed) }
}

/// Một trang của bảng phân vai. `filter`: all | review | ai | who:<tên vai> (who: rỗng = lời dẫn)
#[tauri::command]
pub fn loc_cast_rows(app: AppHandle, filter: String, query: String, offset: usize) -> Result<CastPage, String> {
    with(&app, |p, _| {
        let all = casting::all(p);
        let sum = sum_of(p, &all);
        let q = query.trim().to_lowercase();
        let who = filter.strip_prefix("who:");
        let hits: Vec<(usize, casting::Who)> = all
            .into_iter()
            .filter(|(i, w)| {
                let u = &p.units[*i];
                (match filter.as_str() {
                    "review" => !w.sure(),
                    "ai" => w.by == "ai",
                    _ => who.is_none_or(|n| w.speaker == n),
                }) && (q.is_empty() || u.src.to_lowercase().contains(&q) || u.dst.to_lowercase().contains(&q) || u.key.to_lowercase().contains(&q))
            })
            .collect();
        let total = hits.len();
        Ok(CastPage { total, offset, rows: hits.into_iter().skip(offset).take(PAGE).map(|(i, w)| cast_line(p, i, w)).collect(), sum, names: casting::names(p) })
    })
}

#[derive(Serialize)]
pub struct Near {
    i: usize,
    speaker: String,
    sure: bool,
    src: String,
    dst: String,
}

#[derive(Serialize)]
pub struct CastDetail {
    line: CastLine,
    /// Vài câu thoại trước và sau trong cùng file, để đọc ngữ cảnh
    around: Vec<Near>,
    /// Đoạn đầu khoá có thể lưu thành quy tắc, và số câu thoại nó phủ
    prefix: Option<String>,
    prefix_lines: usize,
}

#[tauri::command]
pub fn loc_cast_detail(app: AppHandle, i: usize) -> Result<CastDetail, String> {
    with(&app, |p, _| {
        let u = p.units.get(i).ok_or("Không có câu này")?;
        let talk = |k: usize| p.units[k].file == u.file && dub::is_dialogue(p.kind, &p.units[k]);
        let mut near: Vec<usize> = (0..i).rev().filter(|&k| talk(k)).take(2).collect();
        near.reverse();
        near.push(i);
        near.extend((i + 1..p.units.len()).filter(|&k| talk(k)).take(2));
        let around = near.into_iter().map(|k| {
            let w = casting::who(p, &p.units[k]);
            Near { i: k, sure: w.sure(), speaker: w.speaker, src: dub::speech_text(p.kind, &p.units[k].src), dst: dub::speech_text(p.kind, &p.units[k].dst) }
        });
        let prefix = casting::rule_prefix(p.kind, u);
        let prefix_lines = prefix.as_ref().map_or(0, |pre| casting::covered(p, &casting::Rule { file: u.file.clone(), prefix: pre.clone(), speaker: String::new() }));
        Ok(CastDetail { line: cast_line(p, i, casting::who(p, u)), around: around.collect(), prefix, prefix_lines })
    })
}

/// Tên AI đưa ra chỉ khác kiểu chữ hoa thường với một vai đã có thì dùng tên vai đã có
fn same_name(known: &[String], name: &str) -> String {
    known.iter().find(|k| k.to_lowercase() == name.to_lowercase()).cloned().unwrap_or_else(|| name.to_string())
}

const NOT_AI: &str = "Model dịch đang chọn không phải model AI nên không nhận người nói được. Chọn Gemini, Claude, OpenAI hoặc Groq trong Cài đặt.";

fn busy(s: &crate::locapp::LocState) -> Result<(), String> {
    if s.dubbing {
        return Err("Đang tạo tiếng, bấm Dừng trước khi đổi vai".into());
    }
    Ok(())
}

/// Chọn vai cho các câu. `speaker` = None: bỏ lựa chọn riêng, quay về cách nhận tự động. Trả về số câu đã đổi.
#[tauri::command]
pub fn loc_cast_set(app: AppHandle, idx: Vec<usize>, speaker: Option<String>) -> Result<usize, String> {
    let n = with(&app, |p, s| {
        busy(s)?;
        let n = match &speaker {
            Some(sp) => casting::set(p, &idx, sp),
            None => casting::unset(p, &idx),
        };
        save(p)?;
        Ok(n)
    })?;
    emit_info(&app);
    Ok(n)
}

/// Bảng xưng hô: mọi nhân vật đã biết kèm cách xưng hô đã đặt và số câu đang dùng sai
#[tauri::command]
pub fn loc_addr_rows(app: AppHandle) -> Result<Vec<address::Row>, String> {
    with(&app, |p, _| Ok(address::rows(p)))
}

/// Đặt cách xưng hô của một nhân vật (để trống cả ba ô = xoá). Trả về bảng xưng hô mới.
#[tauri::command]
pub fn loc_addr_set(app: AppHandle, speaker: String, me: String, you: String, tone: String) -> Result<Vec<address::Row>, String> {
    let rows = with(&app, |p, _| {
        address::set(p, &speaker, &address::Address { me, you, tone })?;
        save(p)?;
        Ok(address::rows(p))
    })?;
    emit_info(&app);
    Ok(rows)
}

/// Lưu quy tắc từ câu `i`: mọi câu cùng đoạn đầu khoá là của `speaker`. Trả về số câu thoại quy tắc phủ.
#[tauri::command]
pub fn loc_cast_rule(app: AppHandle, i: usize, speaker: String) -> Result<usize, String> {
    let n = with(&app, |p, s| {
        busy(s)?;
        let n = casting::add_rule(p, i, &speaker)?;
        save(p)?;
        Ok(n)
    })?;
    emit_info(&app);
    Ok(n)
}

/// Một app AI nối qua MCP tự đọc kịch bản rồi đoán vai: ghi như lời đoán của AI, kèm độ chắc và lý do.
/// Câu người làm đã chọn thì giữ nguyên. Trả về số câu đã ghi.
pub(crate) fn guess(app: &AppHandle, items: Vec<(usize, String, u8, String)>) -> Result<usize, String> {
    let n = with(app, |p, s| {
        busy(s)?;
        let idx: Vec<usize> = items.iter().map(|x| x.0).collect();
        let known = casting::names(p);
        let n = casting::ai_apply(p, &idx, items.into_iter().map(|(_, sp, c, w)| Some((same_name(&known, sp.trim()), c.min(100), w))).collect());
        save(p)?;
        Ok(n)
    })?;
    emit_info(app);
    Ok(n)
}

#[derive(Serialize)]
pub struct RuleRow {
    file: String,
    prefix: String,
    speaker: String,
    lines: usize,
}

#[tauri::command]
pub fn loc_cast_rules(app: AppHandle) -> Result<Vec<RuleRow>, String> {
    with(&app, |p, _| Ok(p.dub.rules.iter().map(|r| RuleRow { file: r.file.clone(), prefix: r.prefix.clone(), speaker: r.speaker.clone(), lines: casting::covered(p, r) }).collect()))
}

#[tauri::command]
pub fn loc_cast_rule_del(app: AppHandle, n: usize) -> Result<(), String> {
    with(&app, |p, s| {
        busy(s)?;
        if n >= p.dub.rules.len() {
            return Err("Không có quy tắc này".into());
        }
        p.dub.rules.remove(n);
        save(p)
    })?;
    emit_info(&app);
    Ok(())
}

/// Duyệt hết câu AI đoán có độ chắc từ `min` trở lên. Trả về số câu.
#[tauri::command]
pub fn loc_cast_confirm(app: AppHandle, min: u8) -> Result<usize, String> {
    let n = with(&app, |p, s| {
        busy(s)?;
        let n = casting::confirm(p, min);
        save(p)?;
        Ok(n)
    })?;
    emit_info(&app);
    Ok(n)
}

#[derive(Serialize)]
pub struct AiPlan {
    /// Số câu sẽ gửi AI đoán
    lines: usize,
    /// Số lần gọi model
    calls: usize,
    /// Tổng ký tự gửi đi (ước tính chi phí)
    chars: usize,
    model: String,
    /// Model đang chọn có phải model AI không (không phải thì không chạy được)
    ai: bool,
}

/// Ước tính trước khi nhờ AI nhận vai: bao nhiêu câu, bao nhiêu chữ, model nào
#[tauri::command]
pub fn loc_cast_ai_plan(app: AppHandle) -> Result<AiPlan, String> {
    let svc = new_translator(&cfg(&app), app.state::<AppState>().http.clone())?;
    let (model, ai) = (svc.primary_name().to_string(), svc.is_ai());
    with(&app, |p, _| {
        let batches = casting::ai_batches(p);
        Ok(AiPlan { lines: batches.iter().map(Vec::len).sum(), calls: batches.len(), chars: batches.iter().map(|b| casting::ai_prompt(p, b).chars().count()).sum(), model, ai })
    })
}

#[derive(Serialize, Clone)]
struct AiProgress {
    done: usize,
    total: usize,
    found: usize,
    running: bool,
    error: String,
}

/// Nhờ model AI đoán người nói cho các câu chưa chắc. Chạy nền, tiến độ qua sự kiện `loc-cast`.
#[tauri::command]
pub fn loc_cast_ai_start(app: AppHandle) -> Result<(), String> {
    let svc = new_translator(&cfg(&app), app.state::<AppState>().http.clone())?;
    if !svc.is_ai() {
        return Err(NOT_AI.into());
    }
    let (id, batches) = with(&app, |p, s| {
        busy(s)?;
        Ok((p.id.clone(), casting::ai_batches(p)))
    })?;
    if batches.is_empty() {
        return Err("Không còn câu nào cần nhận người nói".into());
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("Đang nhận vai rồi".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let total: usize = batches.iter().map(Vec::len).sum();
    log::info!("Phân vai {id}: nhờ AI đoán {total} câu, {} lần gọi", batches.len());
    let a = app.clone();
    rt().spawn(async move {
        let (mut done, mut found, mut streak, mut error) = (0usize, 0usize, 0usize, String::new());
        for batch in batches {
            if CANCEL.load(Ordering::Relaxed) || streak >= 3 {
                break;
            }
            // Dự án đã đóng hoặc đổi sang dự án khác thì dừng
            let Ok(prompt) = with(&a, |p, _| if p.id == id { Ok(casting::ai_prompt(p, &batch)) } else { Err(String::new()) }) else { break };
            match svc.ask(&prompt).await {
                Ok(out) => {
                    streak = 0;
                    let got = casting::ai_parse(&out, batch.len());
                    found += with(&a, |p, _| {
                        if p.id != id {
                            return Ok(0);
                        }
                        // Tên AI trả về khác kiểu chữ hoa thường với vai đã có thì dùng tên đã có
                        let known = casting::names(p);
                        let got = got.into_iter().map(|g| g.map(|(sp, c, w)| (same_name(&known, &sp), c, w))).collect();
                        let n = casting::ai_apply(p, &batch, got);
                        save(p)?;
                        Ok(n)
                    })
                    .unwrap_or(0);
                }
                Err(e) => {
                    streak += 1;
                    error = e.to_string();
                    log::warn!("Phân vai {id}: model lỗi: {error}");
                }
            }
            done += batch.len();
            let _ = a.emit("loc-cast", AiProgress { done, total, found, running: true, error: String::new() });
        }
        RUNNING.store(false, Ordering::SeqCst);
        let _ = a.emit("loc-cast", AiProgress { done, total, found, running: false, error: if streak >= 3 || found == 0 { error } else { String::new() } });
        emit_info(&a);
    });
    Ok(())
}

#[tauri::command]
pub fn loc_cast_ai_stop() {
    CANCEL.store(true, Ordering::SeqCst);
}
