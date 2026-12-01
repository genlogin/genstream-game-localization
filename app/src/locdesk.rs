//! Bàn chỉnh âm (đợt 5 của lồng tiếng bằng server giọng riêng): chỉnh tiếng của một câu sau khi đã có tiếng. Chuỗi
//! hiệu ứng cho câu hoặc cho cả vai, âm lượng, khớp tiếng gốc, và sửa riêng một đoạn trong câu dài: chọn đoạn theo
//! mốc chữ (server nghe lại cho mốc, không có server thì Studio tự ước), chỉnh to nhỏ, cao độ, nhanh chậm, hoặc nhờ
//! máy đọc lại đúng cụm chữ đó rồi ghép vào, chồng mép cho liền. Mỗi việc là một lệnh, dùng cho cả giao diện lẫn MCP.

use crate::locapp::{cfg, emit_info, save, with};
use crate::{rt, AppState};
use base64::Engine as _;
use gentrans_core::config::Config;
use gentrans_core::loc::{self, casting, deskfx, desk, direct, dub, recfx, recording as rec, Project};
use gentrans_core::voiceserver::{self as vs, LabBody};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

fn audio_dir(id: &str) -> PathBuf {
    dub::audio_dir(&loc::projects_dir(), id)
}

fn data_url(b: &[u8]) -> String {
    format!("data:audio/mpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))
}

/// Giải mã MP3/WAV thành mẫu số thực
fn decode(b: &[u8]) -> Result<(Vec<f32>, u32), String> {
    let (pcm, rate) = loc::wave::decode_any(b).ok_or("Không đọc được file tiếng")?;
    Ok((recfx::from_i16(&pcm), rate))
}

/// Dựng tiếng đã chỉnh của một câu: tiếng gốc (có sẵn hoặc đọc lại), các cụm đọc lại, rồi chuỗi hiệu ứng. Trả MP3.
pub(crate) async fn mix(http: &reqwest::Client, c: &Config, id: &str, s: &desk::Spec, i: usize) -> Result<Vec<u8>, String> {
    let dir = audio_dir(id);
    let base = match std::fs::read(dir.join(&s.b.f)) {
        Ok(b) => b,
        Err(_) => {
            let b = Box::pin(crate::locdub::render(http, c, id, &s.b.line(i))).await?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục tiếng: {e}"))?;
            std::fs::write(dir.join(&s.b.f), &b).map_err(|e| format!("Không lưu được tiếng: {e}"))?;
            b
        }
    };
    let (x, rate) = decode(&base)?;
    let mut phrases: Vec<Option<Vec<f32>>> = Vec::with_capacity(s.r.len());
    for r in &s.r {
        phrases.push(if r.text.is_empty() { None } else { Some(phrase_pcm(http, c, &dir, r, rate).await?) });
    }
    let spec = s.clone();
    let y = tokio::task::spawn_blocking(move || desk::render(&x, rate, &spec, &|k| phrases.get(k).cloned().flatten())).await.map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || recfx::encode_mp3(&y, rate)).await.map_err(|e| e.to_string())?
}

/// Tiếng đọc lại một cụm (đọc nếu chưa có), cùng tần số mẫu `rate`
async fn phrase_pcm(http: &reqwest::Client, c: &Config, dir: &Path, r: &desk::Region, rate: u32) -> Result<Vec<f32>, String> {
    let b = phrase_audio(http, c, dir, r).await?;
    let (pcm, from) = loc::wave::decode_any(&b).ok_or("Không đọc được tiếng đọc lại")?;
    let pcm = if from == rate { pcm } else { loc::unreal_voice::resample(&pcm, from, rate) };
    Ok(recfx::from_i16(&pcm))
}

async fn phrase_audio(http: &reqwest::Client, c: &Config, dir: &Path, r: &desk::Region) -> Result<Vec<u8>, String> {
    if r.voice.is_empty() {
        return Err(format!("Đoạn \"{}\" chưa chọn máy đọc lại: bấm Đọc lại đoạn này", r.text));
    }
    let name = if r.take.is_empty() { desk::take_name(&r.voice, &r.text) } else { r.take.clone() };
    let path = dir.join(desk::TAKES_DIR).join(&name);
    if let Ok(b) = std::fs::read(&path) {
        return Ok(b);
    }
    let l = dub::Line { i: 0, voice: r.voice.clone(), text: r.text.clone(), file: String::new(), tone: String::new(), speed: 1.0, rate: 1.0, volume: 100 };
    let b = Box::pin(crate::locdub::render(http, c, "", &l)).await?;
    std::fs::create_dir_all(path.parent().unwrap_or(dir)).map_err(|e| format!("Không tạo được thư mục: {e}"))?;
    std::fs::write(&path, &b).map_err(|e| format!("Không lưu được tiếng đọc lại: {e}"))?;
    Ok(b)
}

/// Một chữ của câu và mốc của nó trên tiếng gốc (ms)
#[derive(Serialize, Deserialize, Clone)]
pub struct Word {
    w: String,
    a: u32,
    b: u32,
}

/// Mốc chữ đã lưu cho một file tiếng gốc
#[derive(Serialize, Deserialize, Default)]
struct WordsFile {
    /// "server" (máy nghe lại) | "estimate" (Studio ước theo độ lớn tiếng)
    from: String,
    text: String,
    words: Vec<Word>,
}

fn words_path(dir: &Path, base: &str) -> PathBuf {
    dir.join(desk::TAKES_DIR).join(format!("{}.words.json", base.trim_end_matches(".mp3")))
}

fn estimate(x: &[f32], rate: u32, text: &str) -> Vec<Word> {
    let ws = desk::words(text);
    deskfx::align(x, rate, &ws).into_iter().zip(ws).map(|((a, b), w)| Word { w, a, b }).collect()
}

/// Câu ở Bàn chỉnh âm
#[derive(Serialize)]
pub struct DeskLine {
    i: usize,
    key: String,
    file: String,
    speaker: String,
    src: String,
    text: String,
    /// Tiếng gốc của câu: giọng, loại ("ai" | "rec" | "dir"), đã có file chưa
    base_voice: String,
    base_kind: &'static str,
    has_base: bool,
    ms: u32,
    peaks: Vec<u8>,
    words: Vec<Word>,
    words_from: String,
    orig_ms: u32,
    /// Chuỗi đang áp (mặc định nếu chưa đặt) và nó từ đâu: "line" | "speaker" | ""
    chain: desk::Chain,
    chain_from: &'static str,
    regions: Vec<desk::Region>,
    /// Máy sẽ đọc lại một cụm chữ
    reread_voice: String,
    /// Tiếng đã chỉnh đã làm xong
    ready: bool,
    edited: bool,
}

fn base_kind(v: &str) -> &'static str {
    if v.starts_with(rec::REC) {
        "rec"
    } else if v.starts_with(direct::DIR) {
        "dir"
    } else {
        "ai"
    }
}

/// Máy đọc lại một cụm của câu: câu chỉ đạo thì đọc theo đúng chỉ đạo (kèm chữ trước và sau cụm để liền mạch), bản
/// thu thì dùng giọng của vai, còn lại dùng đúng giọng của câu
fn reread_voice(p: &Project, i: usize, base: &dub::Line, region: Option<&desk::Region>) -> String {
    if let Some(mut s) = direct::spec_of(&base.voice) {
        if let Some(r) = region {
            let ws = words_now(p, i);
            let before: Vec<&str> = ws.iter().filter(|w| w.b <= r.a + 20).map(|w| w.w.as_str()).collect();
            let after: Vec<&str> = ws.iter().filter(|w| w.a + 20 >= r.b).map(|w| w.w.as_str()).collect();
            s.prev = [s.prev.as_str(), &before.join(" ")].join(" ").trim().to_string();
            s.next = [after.join(" ").as_str(), s.next.as_str()].join(" ").trim().to_string();
            s.t = r.text.clone();
        }
        return s.voice();
    }
    if base.voice.starts_with(rec::REC) {
        let sp = casting::who(p, &p.units[i]).speaker;
        let (on, target, _) = rec::out_of(p, &sp);
        let v = if on { target } else { dub::voice_of(&p.dub, &sp).unwrap_or(dub::GOOGLE).to_string() };
        return if v.starts_with(rec::REC) || v.starts_with(direct::DIR) || v == dub::OFF { dub::GOOGLE.into() } else { v };
    }
    base.voice.clone()
}

fn words_now(p: &Project, i: usize) -> Vec<Word> {
    let Some(b) = dub::spoken_base(p, i) else { return vec![] };
    let dir = audio_dir(&p.id);
    std::fs::read(words_path(&dir, &b.file)).ok().and_then(|v| serde_json::from_slice::<WordsFile>(&v).ok()).map(|w| w.words).unwrap_or_default()
}

fn check(p: &Project, i: usize) -> Result<dub::Line, String> {
    if i >= p.units.len() {
        return Err("Không thấy câu này".into());
    }
    if !crate::locrec::eligible(p, i, &crate::locrec::targets(p)) {
        return Err(if p.kind.caps().swap_voice { "Câu này chưa ghép chắc với đoạn tiếng gốc nào nên game không phát tiếng cho nó (xem Ghép tiếng gốc)".into() } else { "Câu này không lồng tiếng được: chưa dịch, hoặc không phải lời thoại game chèn được tiếng".into() });
    }
    dub::spoken_base(p, i).ok_or_else(|| "Câu này không lồng tiếng (nhân vật đang tắt tiếng hoặc câu quá ngắn)".into())
}

fn desk_line_of(p: &Project, i: usize) -> Result<DeskLine, String> {
    let base = check(p, i)?;
    let u = &p.units[i];
    let uid = dub::unit_id(u);
    let speaker = casting::who(p, u).speaker;
    let dir = audio_dir(&p.id);
    let (ms, peaks, words, words_from) = match std::fs::read(dir.join(&base.file)) {
        Ok(b) => {
            let (x, rate) = decode(&b)?;
            let cached = std::fs::read(words_path(&dir, &base.file)).ok().and_then(|v| serde_json::from_slice::<WordsFile>(&v).ok()).filter(|w| w.text == base.text);
            let (words, from) = match cached {
                Some(w) => (w.words, w.from),
                None => {
                    let w = estimate(&x, rate, &base.text);
                    let f = WordsFile { from: "estimate".into(), text: base.text.clone(), words: w.clone() };
                    let path = words_path(&dir, &base.file);
                    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&dir));
                    let _ = std::fs::write(&path, serde_json::to_vec(&f).unwrap_or_default());
                    (w, "estimate".to_string())
                }
            };
            ((x.len() as u64 * 1000 / rate.max(1) as u64) as u32, recfx::peaks(&x, 600), words, from)
        }
        Err(_) => (0, vec![], vec![], String::new()),
    };
    let (chain, from) = desk::chain_of(&p.dub.desk, &uid, &speaker);
    let d = p.dub.desk.lines.get(&uid).cloned().unwrap_or_default();
    let fin = dub::spoken(p, i);
    let edited = fin.as_ref().is_some_and(|l| desk::spec_of(&l.voice).is_some());
    let ready = edited && fin.is_some_and(|l| dir.join(&l.file).exists());
    Ok(DeskLine {
        i,
        key: u.key.clone(),
        file: u.file.clone(),
        src: dub::speech_text(p.kind, &u.src),
        text: base.text.clone(),
        base_kind: base_kind(&base.voice),
        has_base: ms > 0,
        reread_voice: reread_voice(p, i, &base, None),
        base_voice: base.voice,
        ms,
        peaks,
        words,
        words_from,
        orig_ms: rec::orig_ms(p, &uid),
        chain: chain.cloned().unwrap_or_default(),
        chain_from: from,
        regions: d.regions,
        ready,
        edited,
        speaker,
    })
}

#[tauri::command]
pub fn desk_line(app: AppHandle, i: usize) -> Result<DeskLine, String> {
    with(&app, |p, _| desk_line_of(p, i))
}

/// Các phòng của hiệu ứng không gian
#[tauri::command]
pub fn desk_rooms() -> Vec<(String, String)> {
    deskfx::ROOMS.iter().map(|r| (r.0.to_string(), r.1.to_string())).collect()
}

/// Làm tiếng gốc của câu (khi câu chưa có tiếng) để chỉnh
#[tauri::command]
pub async fn desk_base(app: AppHandle, i: usize) -> Result<DeskLine, String> {
    let (id, base) = with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước".into());
        }
        Ok((p.id.clone(), check(p, i)?))
    })?;
    let dir = audio_dir(&id);
    if !dir.join(&base.file).exists() {
        let c = cfg(&app);
        let http = app.state::<AppState>().http.clone();
        let (l, idc) = (base.clone(), id.clone());
        let b = rt().spawn(async move { crate::locdub::render(&http, &c, &idc, &l).await }).await.map_err(|e| e.to_string())??;
        std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục tiếng: {e}"))?;
        std::fs::write(dir.join(&base.file), &b).map_err(|e| format!("Không lưu được tiếng: {e}"))?;
    }
    desk_line(app, i)
}

/// Nhờ server giọng riêng nghe lại tiếng gốc của câu để lấy mốc từng chữ (chính xác hơn mốc Studio tự ước)
#[tauri::command]
pub async fn desk_listen(app: AppHandle, i: usize) -> Result<DeskLine, String> {
    let (id, base) = with(&app, |p, _| Ok((p.id.clone(), check(p, i)?)))?;
    let c = cfg(&app);
    let url = vs::base(&c.dub.server_url);
    if url.is_empty() {
        return Err("Lấy mốc chữ cần server giọng riêng: nhập địa chỉ và khoá ở trang Giọng đọc".into());
    }
    let dir = audio_dir(&id);
    let b = std::fs::read(dir.join(&base.file)).map_err(|_| "Câu chưa có tiếng: bấm Làm tiếng của câu trước")?;
    let (x, rate) = decode(&b)?;
    let wav = recfx::wav(&x, rate);
    let http = app.state::<AppState>().http.clone();
    let text = base.text.clone();
    let v = rt()
        .spawn(async move {
            let fields = [("text", text.as_str()), ("words", "true")];
            let files = [("file", "line.wav", wav.as_slice())];
            vs::lab_call(&http, &url, &c.dub.server_token, reqwest::Method::POST, "/v1/lab/score", LabBody::Form(&fields, &files), 120).await.map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())??;
    let heard: Vec<(String, u32, u32)> = match v["words"].as_array() {
        Some(a) => a.iter().filter_map(|w| Some((w["w"].as_str()?.to_string(), w["a"].as_u64()? as u32, w["b"].as_u64()? as u32))).collect(),
        None => return Err("server giọng riêng chưa trả mốc chữ: cần cập nhật server lên bản mới (PR #5)".into()),
    };
    let ours = desk::words(&base.text);
    let ms = (x.len() as u64 * 1000 / rate.max(1) as u64) as u32;
    let t = desk::map_words(&ours, &heard, ms).ok_or_else(|| format!("Máy nghe ra khác câu quá nhiều nên không gắn mốc được (nghe ra: \"{}\"). Studio giữ mốc tự ước.", v["heard"].as_str().unwrap_or_default()))?;
    let f = WordsFile { from: "server".into(), text: base.text.clone(), words: ours.into_iter().zip(t).map(|(w, (a, b))| Word { w, a, b }).collect() };
    let path = words_path(&dir, &base.file);
    std::fs::create_dir_all(path.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
    std::fs::write(&path, serde_json::to_vec(&f).unwrap_or_default()).map_err(|e| format!("Không lưu được mốc chữ: {e}"))?;
    desk_line(app, i)
}

fn busy(s: &crate::locapp::LocState) -> Result<(), String> {
    if s.dubbing {
        return Err("Đang tạo tiếng, bấm Dừng trước khi chỉnh".into());
    }
    Ok(())
}

/// Đặt chuỗi hiệu ứng: cho riêng câu ("line") hoặc làm mẫu cho cả vai ("speaker"). `chain` None = bỏ.
#[tauri::command]
pub fn desk_chain_set(app: AppHandle, i: usize, scope: String, chain: Option<desk::Chain>) -> Result<DeskLine, String> {
    let r = with(&app, |p, s| {
        busy(s)?;
        check(p, i)?;
        let uid = dub::unit_id(&p.units[i]);
        let speaker = casting::who(p, &p.units[i]).speaker;
        let chain = chain.map(|mut c| {
            c.tidy();
            c
        });
        match scope.as_str() {
            "line" => {
                let d = p.dub.desk.lines.entry(uid.clone()).or_default();
                d.chain = chain;
                if d.is_empty() {
                    p.dub.desk.lines.remove(&uid);
                }
            }
            "speaker" => {
                match chain {
                    Some(c) => p.dub.desk.presets.insert(speaker, c),
                    None => p.dub.desk.presets.remove(&speaker),
                };
                // Câu đang theo mẫu vai: bỏ chuỗi riêng để câu theo mẫu mới
                if let Some(d) = p.dub.desk.lines.get_mut(&uid) {
                    d.chain = None;
                    if d.is_empty() {
                        p.dub.desk.lines.remove(&uid);
                    }
                }
            }
            x => return Err(format!("Phạm vi không hợp lệ: {x} (line hoặc speaker)")),
        }
        save(p)?;
        desk_line_of(p, i)
    })?;
    emit_info(&app);
    Ok(r)
}

/// Thay đổi một đoạn sửa. Trường None giữ nguyên.
#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct RegionPatch {
    pub a: Option<u32>,
    pub b: Option<u32>,
    pub gain: Option<f32>,
    pub pitch: Option<f32>,
    pub speed: Option<f32>,
    pub text: Option<String>,
    pub fit: Option<bool>,
}

/// Thêm (k None) hoặc sửa đoạn thứ k. Trả câu và số thứ tự đoạn.
#[tauri::command]
pub fn desk_region_set(app: AppHandle, i: usize, k: Option<usize>, patch: RegionPatch) -> Result<(DeskLine, usize), String> {
    let r = with(&app, |p, s| {
        busy(s)?;
        let base = check(p, i)?;
        let uid = dub::unit_id(&p.units[i]);
        let ms = loc::wave::load(&audio_dir(&p.id), &base.file).map(|w| w.ms).or_else(|| std::fs::read(audio_dir(&p.id).join(&base.file)).ok().and_then(|b| decode(&b).ok()).map(|(x, r)| (x.len() as u64 * 1000 / r as u64) as u32)).ok_or("Câu chưa có tiếng: làm tiếng của câu trước rồi mới sửa từng đoạn")?;
        // Sửa trên bản sao, chỉ ghi lại khi hợp lệ
        let mut rs = p.dub.desk.lines.get(&uid).map(|d| d.regions.clone()).unwrap_or_default();
        let k = match k {
            Some(k) if k < rs.len() => k,
            Some(k) => return Err(format!("Không có đoạn {k}")),
            None => {
                rs.push(desk::Region::default());
                rs.len() - 1
            }
        };
        let mut r = rs[k].clone();
        r.a = patch.a.unwrap_or(r.a).min(ms);
        r.b = patch.b.unwrap_or(r.b).min(ms);
        r.gain = patch.gain.unwrap_or(r.gain);
        r.pitch = patch.pitch.unwrap_or(r.pitch);
        r.speed = patch.speed.unwrap_or(r.speed);
        r.fit = patch.fit.unwrap_or(r.fit);
        if let Some(t) = patch.text {
            r.text = t;
        }
        r.tidy();
        if r.b < r.a + 40 {
            return Err("Đoạn ngắn quá (dưới 40 ms): chọn một đoạn dài hơn".into());
        }
        if rs.iter().enumerate().any(|(j, x)| j != k && x.a < r.b && r.a < x.b) {
            return Err("Đoạn này chồng lên một đoạn đã sửa: sửa đoạn đó, hoặc bỏ nó trước".into());
        }
        // Chữ đọc lại đổi thì phải đọc lại (máy đọc chọn lúc đọc)
        if !r.text.is_empty() && r.take != desk::take_name(&r.voice, &r.text) {
            r.voice.clear();
            r.take.clear();
        }
        let a = r.a;
        rs[k] = r;
        rs.sort_by_key(|x| x.a);
        let k = rs.iter().position(|x| x.a == a).unwrap_or(k);
        p.dub.desk.lines.entry(uid).or_default().regions = rs;
        save(p)?;
        Ok((desk_line_of(p, i)?, k))
    })?;
    emit_info(&app);
    Ok(r)
}

/// Bỏ đoạn thứ k (None = bỏ mọi đoạn)
#[tauri::command]
pub fn desk_region_del(app: AppHandle, i: usize, k: Option<usize>) -> Result<DeskLine, String> {
    let r = with(&app, |p, s| {
        busy(s)?;
        check(p, i)?;
        let uid = dub::unit_id(&p.units[i]);
        if let Some(d) = p.dub.desk.lines.get_mut(&uid) {
            match k {
                Some(k) if k < d.regions.len() => {
                    d.regions.remove(k);
                }
                Some(k) => return Err(format!("Không có đoạn {k}")),
                None => d.regions.clear(),
            }
            if d.is_empty() {
                p.dub.desk.lines.remove(&uid);
            }
        }
        save(p)?;
        desk_line_of(p, i)
    })?;
    emit_info(&app);
    Ok(r)
}

/// Nhờ máy đọc lại cụm chữ của đoạn k (rỗng thì lấy đúng các chữ nằm trong đoạn). Trả câu và tiếng cụm vừa đọc.
#[tauri::command]
pub async fn desk_reread(app: AppHandle, i: usize, k: usize, text: Option<String>) -> Result<(DeskLine, String), String> {
    let (id, region) = with(&app, |p, s| {
        busy(s)?;
        let base = check(p, i)?;
        let uid = dub::unit_id(&p.units[i]);
        let ws = words_now(p, i);
        let d = p.dub.desk.lines.get(&uid).ok_or("Câu này chưa có đoạn sửa nào")?;
        let mut r = d.regions.get(k).cloned().ok_or(format!("Không có đoạn {k}"))?;
        let t = text.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| if r.text.is_empty() { ws.iter().filter(|w| w.a + 30 >= r.a && w.b <= r.b + 30).map(|w| w.w.as_str()).collect::<Vec<_>>().join(" ") } else { r.text.clone() });
        if t.trim().is_empty() {
            return Err("Đoạn này không có chữ nào: gõ cụm chữ cần đọc lại".into());
        }
        r.text = t.split_whitespace().collect::<Vec<_>>().join(" ");
        r.voice = reread_voice(p, i, &base, Some(&r));
        r.take = desk::take_name(&r.voice, &r.text);
        Ok((p.id.clone(), r))
    })?;
    let c = cfg(&app);
    let http = app.state::<AppState>().http.clone();
    let dir = audio_dir(&id);
    let r2 = region.clone();
    let audio = rt().spawn(async move { phrase_audio(&http, &c, &dir, &r2).await }).await.map_err(|e| e.to_string())??;
    let line = with(&app, |p, _| {
        let uid = dub::unit_id(&p.units[i]);
        let d = p.dub.desk.lines.get_mut(&uid).ok_or("Câu này chưa có đoạn sửa nào")?;
        let r = d.regions.get_mut(k).filter(|r| r.a == region.a && r.b == region.b).ok_or("Đoạn đã đổi trong lúc đọc lại")?;
        r.text = region.text.clone();
        r.voice = region.voice.clone();
        r.take = region.take.clone();
        save(p)?;
        desk_line_of(p, i)
    })?;
    emit_info(&app);
    Ok((line, data_url(&audio)))
}

/// Nghe: "base" = tiếng của câu trước khi chỉnh, "after" = tiếng đã chỉnh (làm xong thì câu dùng luôn bản này),
/// "phrase:k" = cụm đọc lại của đoạn k
#[tauri::command]
pub async fn desk_play(app: AppHandle, i: usize, what: String) -> Result<String, String> {
    let (id, base, region) = with(&app, |p, _| {
        let base = check(p, i)?;
        let region = match what.strip_prefix("phrase:") {
            Some(k) => {
                let k: usize = k.parse().map_err(|_| "Số đoạn không hợp lệ")?;
                Some(p.dub.desk.lines.get(&dub::unit_id(&p.units[i])).and_then(|d| d.regions.get(k)).cloned().ok_or(format!("Không có đoạn {k}"))?)
            }
            None => None,
        };
        Ok((p.id.clone(), base, region))
    })?;
    let dir = audio_dir(&id);
    match what.as_str() {
        "base" => std::fs::read(dir.join(&base.file)).map(|b| data_url(&b)).map_err(|_| "Câu chưa có tiếng: bấm Làm tiếng của câu".into()),
        "after" => Ok(data_url(&desk_make_inner(&app, i).await?)),
        _ => {
            let r = region.ok_or("Cần base, after hoặc phrase:<số đoạn>")?;
            if r.text.is_empty() {
                return Err("Đoạn này không đọc lại".into());
            }
            let c = cfg(&app);
            let http = app.state::<AppState>().http.clone();
            let b = rt().spawn(async move { phrase_audio(&http, &c, &dir, &r).await }).await.map_err(|e| e.to_string())??;
            Ok(data_url(&b))
        }
    }
}

async fn desk_make_inner(app: &AppHandle, i: usize) -> Result<Vec<u8>, String> {
    with(app, |p, s| {
        busy(s)?;
        check(p, i).map(|_| ())
    })?;
    crate::locrec::make_line(app, i, None).await
}

/// Kết quả làm tiếng đã chỉnh
#[derive(Serialize)]
pub struct Made {
    line: DeskLine,
    ms: u32,
    lufs: Option<f64>,
    peak_db: f64,
}

/// Làm tiếng đã chỉnh của câu và dùng nó cho câu (bản cài, ghép tiếng gốc)
#[tauri::command]
pub async fn desk_make(app: AppHandle, i: usize) -> Result<Made, String> {
    let b = desk_make_inner(&app, i).await?;
    let (x, rate) = decode(&b)?;
    emit_info(&app);
    Ok(Made { line: desk_line(app, i)?, ms: (x.len() as u64 * 1000 / rate.max(1) as u64) as u32, lufs: recfx::lufs(&x, rate).map(|v| (v * 10.0).round() / 10.0), peak_db: (recfx::peak_db(&x) * 10.0).round() / 10.0 })
}

/// Bỏ mọi chỉnh sửa của câu (chuỗi riêng và các đoạn). Mẫu của vai vẫn áp nếu có.
#[tauri::command]
pub fn desk_clear(app: AppHandle, i: usize) -> Result<DeskLine, String> {
    let r = with(&app, |p, s| {
        busy(s)?;
        check(p, i)?;
        p.dub.desk.lines.remove(&dub::unit_id(&p.units[i]));
        save(p)?;
        desk_line_of(p, i)
    })?;
    emit_info(&app);
    Ok(r)
}
