//! Unreal + Wwise: thay tiếng thoại gốc của game bằng tiếng Việt do Studio tạo (xem `gentrans_core::loc::unreal_voice`).
//! Tiếng thay thế lưu trong thư mục tiếng của dự án; Cài thử và Xuất tự đóng chúng vào gói mod.

use crate::locapp::{cfg, with};
use crate::{rt, AppState};
use gentrans_core::loc::{self, dub, unreal_voice, EngineKind};
use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
pub struct VoiceEventRow {
    name: String,
    lang: String,
    /// Đã có tiếng Việt thay thế
    swapped: bool,
}

fn unreal(app: &AppHandle) -> Result<(std::path::PathBuf, String, std::path::PathBuf), String> {
    with(app, |p, _| {
        if p.kind != EngineKind::Unreal {
            return Err("Chỉ dùng cho game Unreal".into());
        }
        Ok((p.root.clone(), p.settings.pak_key.clone(), dub::audio_dir(&loc::projects_dir(), &p.id)))
    })
}

/// Các sự kiện thoại của game ở ngôn ngữ lồng tiếng Studio lấy làm tiếng gốc (tự chọn, xem `unreal_voice::pick_lang`). `query`: lọc theo tên.
#[tauri::command]
pub async fn loc_voice_events(app: AppHandle, query: String) -> Result<Vec<VoiceEventRow>, String> {
    let (root, key, dir) = unreal(&app)?;
    rt().spawn_blocking(move || {
        let swaps = unreal_voice::swaps(&dir);
        let q = query.trim().to_lowercase();
        Ok(unreal_voice::events(&root, &key, unreal_voice::AUTO)?.into_iter().filter(|e| q.is_empty() || e.name.to_lowercase().contains(&q)).map(|e| VoiceEventRow { swapped: swaps.contains(&e.name), name: e.name, lang: e.lang }).collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Tạo tiếng Việt cho một sự kiện thoại: đọc `text` bằng giọng `voice`, lưu lại để lần Cài thử, Xuất sau đóng vào gói mod
#[tauri::command]
pub async fn loc_voice_swap(app: AppHandle, event: String, text: String, voice: String) -> Result<usize, String> {
    let (_, _, dir) = unreal(&app)?;
    if event.is_empty() || event.contains(['/', '\\', '.']) {
        return Err("Tên sự kiện không hợp lệ".into());
    }
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("Chưa có câu để đọc".into());
    }
    let c = cfg(&app);
    let http = app.state::<AppState>().http.clone();
    let line = dub::Line { i: 0, voice, text, file: String::new(), tone: String::new(), speed: 1.0, rate: 1.0, volume: 100 };
    let audio = rt().spawn(async move { crate::locdub::synth(&http, &c, &line).await }).await.map_err(|e| e.to_string())??;
    let out = dir.join(unreal_voice::SWAP_DIR);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    std::fs::write(out.join(format!("{event}.mp3")), &audio).map_err(|e| format!("Không lưu được tiếng: {e}"))?;
    Ok(audio.len())
}

/// Bỏ tiếng thay thế của một sự kiện (game phát lại tiếng gốc sau lần Cài thử tới)
#[tauri::command]
pub fn loc_voice_swap_clear(app: AppHandle, event: String) -> Result<(), String> {
    let (_, _, dir) = unreal(&app)?;
    if event.contains(['/', '\\', '.']) {
        return Err("Tên sự kiện không hợp lệ".into());
    }
    let _ = std::fs::remove_file(dir.join(unreal_voice::SWAP_DIR).join(format!("{event}.mp3")));
    Ok(())
}

/// Nghe chép lời dùng được không: ưu tiên Whisper trên server giọng riêng của người dùng, không có thì ElevenLabs
pub(crate) fn stt_ready(app: &AppHandle) -> Result<(), String> {
    let c = cfg(app);
    if c.dub.server_url.trim().is_empty() && c.dub.elevenlabs_api_key.trim().is_empty() {
        return Err("Nghe chép lời cần server giọng riêng (Whisper trên server của bạn) hoặc API key ElevenLabs: nhập ở trang Giọng đọc".into());
    }
    Ok(())
}

/// Chép lời một đoạn tiếng: (toàn văn, các từ kèm mốc thời gian). Đã nối server giọng riêng thì chỉ dùng server, không gửi
/// tiếng sang ElevenLabs.
pub(crate) async fn stt(app: &AppHandle, audio: Vec<u8>, kind: &'static str) -> Result<(String, Vec<(f32, f32, String)>), String> {
    let c = cfg(app);
    let http = app.state::<AppState>().http.clone();
    let name = format!("voice.{kind}");
    if !c.dub.server_url.trim().is_empty() {
        let (url, token) = (c.dub.server_url.clone(), c.dub.server_token.clone());
        return rt().spawn(async move { gentrans_core::voiceserver::transcribe(&http, &url, &token, &audio, &name, "en").await }).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string());
    }
    let key = c.dub.elevenlabs_api_key.trim().to_string();
    rt().spawn(async move {
        let w = gentrans_core::voice::transcribe_words(&http, &key, &audio, &name, "").await.map_err(|e| e.to_string())?;
        let text = w.iter().map(|x| x.2.as_str()).collect::<Vec<_>>().join(" ");
        Ok((text, w))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Tiếng gốc của một sự kiện thoại, dạng Ogg (để nghe trong Studio)
#[tauri::command]
pub async fn loc_voice_original(app: AppHandle, event: String) -> Result<String, String> {
    use base64::Engine as _;
    let (root, key, _) = unreal(&app)?;
    let (ogg, kind) = rt().spawn_blocking(move || unreal_voice::original_wem(&root, &key, &event, unreal_voice::AUTO).and_then(|w| loc::wwise::wem_to_audio(&w))).await.map_err(|e| e.to_string())??;
    Ok(format!("data:audio/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(ogg)))
}

/// Nghe tiếng gốc của một sự kiện thoại ra chữ (ElevenLabs), để biết nó đọc câu thoại nào. Kết quả được lưu lại
/// cạnh tiếng thay thế (`<tên sự kiện>.en.txt`), lần sau không gửi lại.
#[tauri::command]
pub async fn loc_voice_transcribe(app: AppHandle, event: String) -> Result<String, String> {
    let (root, key, dir) = unreal(&app)?;
    if event.is_empty() || event.contains(['/', '\\', '.']) {
        return Err("Tên sự kiện không hợp lệ".into());
    }
    let cache = dir.join(unreal_voice::SWAP_DIR).join(format!("{event}.en.txt"));
    if let Ok(t) = std::fs::read_to_string(&cache) {
        return Ok(t);
    }
    stt_ready(&app)?;
    let ev = event.clone();
    let (ogg, kind) = rt().spawn_blocking(move || unreal_voice::original_wem(&root, &key, &ev, unreal_voice::AUTO).and_then(|w| loc::wwise::wem_to_audio(&w))).await.map_err(|e| e.to_string())??;
    let text = stt(&app, ogg, kind).await?.0;
    if let Some(d) = cache.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&cache, &text);
    Ok(text)
}

#[derive(Serialize)]
pub struct VoiceMatch {
    /// Lời nghe được từ tiếng gốc
    heard: String,
    /// Các câu trong bảng (vị trí) mà đoạn tiếng này đọc
    rows: Vec<usize>,
    /// Độ khớp 0 tới 1
    score: f32,
    src: String,
    dst: String,
}

/// Chữ để đọc thành tiếng: bỏ thẻ định dạng của game, gộp khoảng trắng
pub(crate) fn speakable(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Ghép một sự kiện thoại với các câu trong bảng: nghe tiếng gốc ra chữ rồi tìm dãy câu liền nhau giống nhất.
/// Tiếng gốc là tiếng Trung thì so với bản chữ tiếng Trung của game, rồi lấy đúng các câu đó ở bảng.
#[tauri::command]
pub async fn loc_voice_match(app: AppHandle, event: String) -> Result<VoiceMatch, String> {
    let heard = loc_voice_transcribe(app.clone(), event).await?;
    let (root, key, _) = unreal(&app)?;
    let units: Vec<(usize, String, String, String)> = with(&app, |p, _| Ok(p.units.iter().enumerate().map(|(i, u)| (i, u.ctx.clone(), u.src.clone(), u.dst.clone())).collect()))?;
    let h = heard.clone();
    rt().spawn_blocking(move || {
        let dialogue: Vec<&(usize, String, String, String)> = units.iter().filter(|u| u.1.contains("Dialogue")).collect();
        let pool: Vec<&(usize, String, String, String)> = if dialogue.is_empty() { units.iter().collect() } else { dialogue };
        let cjk = h.chars().filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c)).count() * 2 > h.chars().filter(|c| c.is_alphanumeric()).count();
        let lines: Vec<(usize, String)> = if cjk {
            let zh = loc::locres::culture_texts(&root, &key, &["zh", "zh-hans", "zh-cn", "zh-hans-cn"]);
            pool.iter().filter_map(|u| zh.get(&u.1).map(|t| (u.0, t.clone()))).collect()
        } else {
            pool.iter().map(|u| (u.0, speakable(&u.2))).collect()
        };
        let (rows, score) = unreal_voice::match_lines(&h, &lines, 8).ok_or("Dự án chưa có câu nào để ghép")?;
        let pick = |f: fn(&(usize, String, String, String)) -> &String| rows.iter().filter_map(|i| units.get(*i)).map(|u| speakable(f(u))).collect::<Vec<_>>().join(" ");
        Ok(VoiceMatch { heard: h, src: pick(|u| &u.2), dst: pick(|u| &u.3), rows, score })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ghép rồi tạo luôn tiếng Việt cho một sự kiện thoại, nếu ghép đủ chắc (độ khớp từ 0,6) và các câu đó đã dịch.
/// Trả về kết quả ghép; `swapped` trong danh sách sự kiện cho biết đã tạo tiếng hay chưa.
#[tauri::command]
pub async fn loc_voice_swap_matched(app: AppHandle, event: String, voice: String) -> Result<VoiceMatch, String> {
    let m = loc_voice_match(app.clone(), event.clone()).await?;
    if m.score >= 0.6 && !m.dst.trim().is_empty() {
        loc_voice_swap(app, event, m.dst.clone(), voice).await?;
    }
    Ok(m)
}

#[derive(Serialize)]
pub struct SequenceDub {
    /// Số câu nghe được trong đoạn tiếng
    heard: usize,
    /// Số câu đã có tiếng Việt
    dubbed: usize,
    /// Câu chưa lồng tiếng được (không ghép được với câu thoại, hoặc câu đó chưa dịch): lúc bắt đầu và lời nghe được
    skipped: Vec<String>,
    /// Số ký tự đã gửi tới giọng đọc
    chars: usize,
    /// Độ dài đoạn tiếng Việt, mili giây
    ms: u32,
}

/// Lồng tiếng cả một đoạn tiếng dài của game (tiếng của một đoạn phim): nghe tiếng gốc ra chữ kèm mốc thời gian,
/// ghép từng câu với câu thoại trong bảng, đọc bản dịch bằng giọng của người nói câu đó rồi đặt vào đúng lúc câu gốc
/// bắt đầu. Kết quả lưu thành `<tên sự kiện>.wav` cạnh các tiếng thay thế khác, Cài thử và Xuất tự đóng vào gói mod.
/// `voices`: tên người nói (như trong bảng thoại của game) -> giọng; người không có trong đó đọc bằng `voice`.
#[tauri::command]
pub async fn loc_voice_swap_sequence(app: AppHandle, event: String, voice: String, voices: std::collections::HashMap<String, String>) -> Result<SequenceDub, String> {
    let (root, key, dir) = unreal(&app)?;
    if event.is_empty() || event.contains(['/', '\\', '.']) {
        return Err("Tên sự kiện không hợp lệ".into());
    }
    let c = cfg(&app);
    let http = app.state::<AppState>().http.clone();
    let swap_dir = dir.join(unreal_voice::SWAP_DIR);
    std::fs::create_dir_all(&swap_dir).map_err(|e| e.to_string())?;
    // 1. Tiếng gốc và các câu có mốc thời gian (lưu lại để lần sau không gửi lại)
    let (r2, k2, ev) = (root.clone(), key.clone(), event.clone());
    let wem = rt().spawn_blocking(move || unreal_voice::original_wem(&r2, &k2, &ev, unreal_voice::AUTO)).await.map_err(|e| e.to_string())??;
    let total_ms = loc::wwise::wem_ms(&wem).unwrap_or(0);
    let cache = swap_dir.join(format!("{event}.words.json"));
    let words: Vec<(f32, f32, String)> = match std::fs::read(&cache).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(w) => w,
        None => {
            stt_ready(&app)?;
            let (audio, kind) = rt().spawn_blocking(move || loc::wwise::wem_to_audio(&wem)).await.map_err(|e| e.to_string())??;
            let w = stt(&app, audio, kind).await?.1;
            let _ = std::fs::write(&cache, serde_json::to_vec(&w).unwrap_or_default());
            w
        }
    };
    let segs = unreal_voice::segments(&words);
    // 2. Ghép từng câu với câu thoại trong bảng
    // Game đặt khoá câu thoại có chữ "Dialogue" thì chỉ so với các câu đó (đỡ nhầm với chữ giao diện); không thì so với mọi câu
    let units: Vec<(usize, String, String, String)> = with(&app, |p, _| {
        let only = p.units.iter().any(|u| u.ctx.contains("Dialogue"));
        Ok(p.units.iter().enumerate().filter(|(_, u)| !only || u.ctx.contains("Dialogue")).map(|(i, u)| (i, u.ctx.clone(), speakable(&u.src), speakable(&u.dst))).collect())
    })?;
    let (r3, k3) = (root.clone(), key.clone());
    let (plan, skipped) = rt()
        .spawn_blocking(move || {
            let speakers = unreal_voice::dialogue_speakers(&r3, &k3);
            let cjk = |s: &str| s.chars().filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c)).count() * 2 > s.chars().filter(|c| c.is_alphanumeric()).count();
            let zh = if segs.iter().any(|s| cjk(&s.text)) { loc::locres::culture_texts(&r3, &k3, &["zh", "zh-hans", "zh-cn", "zh-hans-cn"]) } else { Default::default() };
            let en: Vec<(usize, String)> = units.iter().map(|u| (u.0, u.2.clone())).collect();
            let zh_lines: Vec<(usize, String)> = units.iter().filter_map(|u| zh.get(&u.1).map(|t| (u.0, t.clone()))).collect();
            let by_i: std::collections::HashMap<usize, &(usize, String, String, String)> = units.iter().map(|u| (u.0, u)).collect();
            let (mut plan, mut skipped): (Vec<(u32, String, String)>, Vec<String>) = (Vec::new(), Vec::new());
            // Cả đoạn tiếng là một ngôn ngữ: so với bản chữ của ngôn ngữ đó. Mảnh câu bị ngắt giữa chừng được gộp lại.
            let lines = if segs.iter().filter(|s| cjk(&s.text)).count() * 2 > segs.len() { &zh_lines } else { &en };
            let (hits, missed) = unreal_voice::match_segments(&segs, lines, 3, 0.55);
            skipped.extend(missed.iter().map(|s| format!("{:.1}s {}", s.start as f32 / 1000.0, s.text)));
            for (start, rows, _) in hits {
                let text = rows.iter().filter_map(|i| by_i.get(i)).map(|u| u.3.as_str()).filter(|d| !d.is_empty()).collect::<Vec<_>>().join(" ");
                if text.is_empty() {
                    skipped.push(format!("{:.1}s (câu chưa dịch)", start as f32 / 1000.0));
                    continue;
                }
                let who = rows.first().and_then(|i| by_i.get(i)).and_then(|u| unreal_voice::dialogue_id(&u.1)).and_then(|id| speakers.get(id)).cloned().unwrap_or_default();
                plan.push((start, who, text));
            }
            (plan, skipped, segs.len())
        })
        .await
        .map(|(p, s, n)| ((p, n), s))
        .map_err(|e| e.to_string())?;
    let (plan, heard) = plan;
    // 3. Đọc từng câu bằng giọng của người nói, rồi dựng thành một đoạn tiếng
    const RATE: u32 = 44100;
    let mut clips: Vec<(u32, Vec<i16>)> = Vec::new();
    let mut chars = 0;
    for (start, who, text) in &plan {
        let v = voices.get(who).cloned().unwrap_or_else(|| voice.clone());
        let line = dub::Line { i: 0, voice: v, text: text.clone(), file: String::new(), tone: String::new(), speed: 1.0, rate: 1.0, volume: 100 };
        let (h, cc) = (http.clone(), c.clone());
        let audio = rt().spawn(async move { crate::locdub::synth(&h, &cc, &line).await }).await.map_err(|e| e.to_string())??;
        let (pcm, rate) = loc::wave::decode_any(&audio).ok_or("Không giải mã được tiếng vừa tạo")?;
        chars += text.chars().count();
        clips.push((*start, unreal_voice::resample(&pcm, rate, RATE)));
    }
    if clips.is_empty() {
        return Err(format!("Không câu nào trong đoạn tiếng này ghép được với câu thoại đã dịch ({heard} câu nghe được)"));
    }
    let track = unreal_voice::compose(total_ms, RATE, &clips);
    let ms = (track.len() as u64 * 1000 / RATE as u64) as u32;
    std::fs::write(swap_dir.join(format!("{event}.wav")), loc::wwise::wav(&track, RATE, 1)).map_err(|e| format!("Không lưu được tiếng: {e}"))?;
    Ok(SequenceDub { heard, dubbed: clips.len(), skipped, chars, ms })
}

/// Đoạn tiếng dài từ mức này trở lên được coi là tiếng của cả một đoạn phim (nhiều câu, nhiều người nói)
const SEQUENCE_MS: u32 = 15_000;

#[derive(Serialize)]
pub struct AutoDub {
    /// `line`: một câu thoại; `sequence`: tiếng của cả một đoạn phim
    mode: &'static str,
    /// Độ dài tiếng gốc, mili giây (0 nếu không đo được)
    ms: u32,
    line: Option<VoiceMatch>,
    sequence: Option<SequenceDub>,
}

/// Lồng tiếng một sự kiện mà không cần người dùng biết nó thuộc kiểu nào: Studio đo độ dài tiếng gốc rồi tự chọn cách
/// làm. Tiếng ngắn là một câu thoại (ghép với câu trong bảng rồi đọc bản dịch); tiếng dài là tiếng của cả một đoạn
/// phim (nghe ra từng câu kèm mốc thời gian, đọc từng câu bằng giọng của người nói, dựng lại thành một đoạn).
/// `voices`: tên người nói -> giọng; người không có trong đó đọc bằng `voice`.
#[tauri::command]
pub async fn loc_voice_auto(app: AppHandle, event: String, voice: String, voices: std::collections::HashMap<String, String>) -> Result<AutoDub, String> {
    let (root, key, _) = unreal(&app)?;
    let (r, k, ev) = (root.clone(), key.clone(), event.clone());
    let ms = rt().spawn_blocking(move || unreal_voice::event_ms(&r, &k, &ev, unreal_voice::AUTO)).await.map_err(|e| e.to_string())??.unwrap_or(0);
    if ms >= SEQUENCE_MS {
        let s = loc_voice_swap_sequence(app, event, voice, voices).await?;
        return Ok(AutoDub { mode: "sequence", ms, line: None, sequence: Some(s) });
    }
    let m = loc_voice_match(app.clone(), event.clone()).await?;
    if m.score >= 0.6 && !m.dst.trim().is_empty() {
        // Biết người nói câu này và người đó có giọng riêng thì dùng giọng đó
        let mut v = voice;
        if let (false, Some(row)) = (voices.is_empty(), m.rows.first().copied()) {
            let ctx = with(&app, |p, _| Ok(p.units.get(row).map(|u| u.ctx.clone()).unwrap_or_default()))?;
            let who = rt().spawn_blocking(move || unreal_voice::dialogue_id(&ctx).and_then(|id| unreal_voice::dialogue_speakers(&root, &key).remove(id))).await.map_err(|e| e.to_string())?;
            if let Some(x) = who.and_then(|w| voices.get(&w).cloned()) {
                v = x;
            }
        }
        loc_voice_swap(app, event, m.dst.clone(), v).await?;
    }
    Ok(AutoDub { mode: "line", ms, line: Some(m), sequence: None })
}

/// Studio tự chẩn đoán game Unreal của dự án đang mở: gói, khoá, chữ ký, chữ, tiếng (xem `unreal_diag`)
#[tauri::command]
pub async fn loc_unreal_diagnose(app: AppHandle) -> Result<loc::unreal_diag::Diagnosis, String> {
    let (root, key, _) = unreal(&app)?;
    rt().spawn_blocking(move || loc::unreal_diag::diagnose(&root, &key)).await.map_err(|e| e.to_string())
}

/// Mã ứng dụng Steam của game cài ở `root` (`.../steamapps/common/<thư mục>`), đọc từ các file appmanifest của Steam
fn steam_app_id(root: &std::path::Path) -> Option<String> {
    let common = root.parent()?;
    if !common.file_name()?.eq_ignore_ascii_case("common") {
        return None;
    }
    let dir = root.file_name()?.to_string_lossy().to_lowercase();
    for e in std::fs::read_dir(common.parent()?).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(id) = name.strip_prefix("appmanifest_").and_then(|n| n.strip_suffix(".acf")) else { continue };
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        let install = text.lines().find(|l| l.trim_start().starts_with("\"installdir\"")).and_then(|l| l.trim().rsplit('"').nth(1)).unwrap_or("");
        if install.to_lowercase() == dir {
            return Some(id.to_string());
        }
    }
    None
}

#[cfg(windows)]
fn steam_exe() -> Option<std::path::PathBuf> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("reg").args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamExe"]).creation_flags(0x0800_0000).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let path = text.lines().find_map(|l| l.split("REG_SZ").nth(1))?.trim().to_string();
    let p = std::path::PathBuf::from(path);
    p.is_file().then_some(p)
}

#[cfg(not(windows))]
fn steam_exe() -> Option<std::path::PathBuf> {
    None
}

/// Mở game của dự án. Game Unreal có ký gói thì Studio tự thêm tham số để game nạp gói mod, người dùng không phải
/// sửa Launch Options trong Steam. Chỉ áp dụng cho lần mở này, không đổi thiết lập nào của Steam.
/// Trả về một câu mô tả đã mở bằng cách nào.
#[tauri::command]
pub async fn loc_launch_game(app: AppHandle) -> Result<String, String> {
    let (root, kind) = with(&app, |p, _| Ok((p.root.clone(), p.kind)))?;
    rt().spawn_blocking(move || {
        let args: Vec<&str> = if kind == EngineKind::Unreal && loc::locres::signed_paks(&root) { vec![loc::locres::SIGNED_LAUNCH_ARG] } else { vec![] };
        let extra = if args.is_empty() { String::new() } else { format!(" kèm tham số {}", args.join(" ")) };
        if let (Some(id), Some(steam)) = (steam_app_id(&root), steam_exe()) {
            std::process::Command::new(steam).arg("-applaunch").arg(&id).args(&args).spawn().map_err(|e| format!("Không gọi được Steam: {e}"))?;
            return Ok(format!("Đã nhờ Steam mở game{extra}"));
        }
        let exes: Vec<std::path::PathBuf> = std::fs::read_dir(&root).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) && !p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("crash"))).collect();
        match exes.as_slice() {
            [exe] => {
                std::process::Command::new(exe).args(&args).current_dir(&root).spawn().map_err(|e| format!("Không mở được game: {e}"))?;
                Ok(format!("Đã mở {}{extra}", exe.file_name().unwrap_or_default().to_string_lossy()))
            }
            _ => Err(format!("Studio không tự tìm được cách mở game này. Hãy mở game như thường lệ{}", if args.is_empty() { String::new() } else { format!(", nhớ thêm tham số {} vào Launch Options", args.join(" ")) })),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
