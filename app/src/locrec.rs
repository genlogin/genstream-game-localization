//! Phòng thu (đợt 3 của lồng tiếng bằng server giọng riêng): thu tiếng từng câu bằng micro, giữ mọi lần thu, chọn lần
//! hay nhất làm tiếng của câu. Bản chọn đi qua lọc ồn, cắt lặng, cân âm lượng, khớp độ dài tiếng gốc và (nếu muốn)
//! đổi sang giọng nhân vật trên server giọng riêng hoặc ElevenLabs. Mỗi việc là một lệnh, dùng cho cả giao diện lẫn MCP.
//!
//! Giao diện thu bằng micro trong cửa sổ Studio (WebAudio) rồi gửi WAV xuống đây; MCP nhập bản thu từ file.

use crate::locapp::{cfg, emit_info, save, with};
use crate::{rt, AppState};
use base64::Engine as _;
use gentrans_core::config::Config;
use gentrans_core::loc::{self, casting, dub, recfx, recording as rec, voicemap, Project};
use gentrans_core::voice::ELEVEN_URL;
use gentrans_core::voiceserver::{self as vs, LabBody};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};

fn audio_dir(id: &str) -> PathBuf {
    dub::audio_dir(&loc::projects_dir(), id)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn data_url(mime: &str, b: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(b))
}

/// Câu thu được: câu thoại đã dịch mà game nhận tiếng (game thay tiếng gốc: câu đã ghép chắc với một đoạn tiếng gốc)
pub(crate) fn eligible(p: &Project, i: usize, targets: &HashSet<String>) -> bool {
    let Some(u) = p.units.get(i) else { return false };
    if u.dst.is_empty() || !dub::supported(p.kind) {
        return false;
    }
    if p.kind.caps().swap_voice {
        targets.contains(&dub::unit_id(u))
    } else {
        dub::is_dialogue(p.kind, u)
    }
}

pub(crate) fn targets(p: &Project) -> HashSet<String> {
    if p.kind.caps().swap_voice {
        voicemap::targets(p).into_keys().collect()
    } else {
        HashSet::new()
    }
}

fn chosen(p: &Project, i: usize) -> Option<u32> {
    p.dub.lines.get(&dub::unit_id(&p.units[i])).and_then(|o| rec::take_of(&o.voice))
}

/// Một câu trong kịch bản của Phòng thu
#[derive(Serialize)]
pub struct RecRow {
    i: usize,
    key: String,
    text: String,
    src: String,
    speaker: String,
    /// "rec" = dùng bản thu, "ai" = đã có tiếng giọng máy, "none" = chưa có tiếng
    state: &'static str,
    takes: usize,
    chosen: Option<u32>,
    /// Bản Chỉ đạo giọng AI đang chọn
    #[serde(skip_serializing_if = "Option::is_none")]
    dir: Option<String>,
    /// Cảnh (file trong game)
    file: String,
    /// Chỉ khi xem một cảnh: độ dài tiếng gốc, độ dài tiếng đang dùng (bản thu chọn hoặc giọng máy; ước tính nếu chưa có)
    #[serde(skip_serializing_if = "Option::is_none")]
    orig_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ms: Option<u32>,
}

#[derive(Serialize, Default)]
pub struct RecCounts {
    all: usize,
    none: usize,
    rec: usize,
    ai: usize,
}

#[derive(Serialize)]
pub struct RecPage {
    rows: Vec<RecRow>,
    /// Số câu sau khi lọc (rows chỉ là một trang)
    total: usize,
    /// Đếm theo trạng thái, của nhân vật đang chọn
    counts: RecCounts,
    /// Nhân vật có câu thu được: (tên, số câu)
    speakers: Vec<(String, usize)>,
}

/// Tiếng đã có của câu bằng giọng máy (không phải bản thu)
fn has_ai(p: &Project, i: usize, have: &HashSet<String>, made: &HashSet<String>) -> bool {
    if p.kind.caps().swap_voice {
        made.contains(&dub::unit_id(&p.units[i]))
    } else {
        dub::line(p, i).is_some_and(|l| have.contains(&l.file))
    }
}

/// Câu của game thay tiếng gốc đã có tiếng Việt (theo sổ ghi của phần ghép tiếng)
fn made_units(p: &Project) -> HashSet<String> {
    if !p.kind.caps().swap_voice {
        return HashSet::new();
    }
    let dir = audio_dir(&p.id).join(loc::unreal_voice::SWAP_DIR);
    let made = voicemap::made(&dir);
    let by_n: BTreeMap<usize, &voicemap::Clip> = p.dub.voicemap.clips.iter().enumerate().collect();
    voicemap::jobs(p)
        .into_iter()
        .filter(|j| voicemap::is_made(&dir, &made, j))
        .filter_map(|j| by_n.get(&j.n).and_then(|c| p.dub.voicemap.matches.get(&c.id)).map(|m| m.line.clone()))
        .collect()
}

/// Kịch bản của Phòng thu: các câu thu được, lọc theo nhân vật và trạng thái ("all" | "none" | "rec" | "ai")
#[tauri::command]
pub fn rec_rows(app: AppHandle, speaker: Option<String>, filter: String, offset: usize, scene: Option<String>) -> Result<RecPage, String> {
    with(&app, |p, s| {
        let t = targets(p);
        let tg = voicemap::targets(p);
        let adir = audio_dir(&p.id);
        let counts_dir = rec::counts(&audio_dir(&p.id));
        let made = made_units(p);
        let mut speakers: BTreeMap<String, usize> = BTreeMap::new();
        let mut counts = RecCounts::default();
        let mut rows = Vec::new();
        for i in 0..p.units.len() {
            if !eligible(p, i, &t) {
                continue;
            }
            let u = &p.units[i];
            if scene.as_ref().is_some_and(|f| *f != u.file) {
                continue;
            }
            let who = casting::who(p, u).speaker;
            *speakers.entry(who.clone()).or_default() += 1;
            if speaker.as_ref().is_some_and(|sp| *sp != who) {
                continue;
            }
            let ch = chosen(p, i);
            let state = if ch.is_some() {
                "rec"
            } else if has_ai(p, i, &s.voice_have, &made) {
                "ai"
            } else {
                "none"
            };
            counts.all += 1;
            match state {
                "rec" => counts.rec += 1,
                "ai" => counts.ai += 1,
                _ => counts.none += 1,
            }
            if filter != "all" && filter != state {
                continue;
            }
            let uid = dub::unit_id(u);
            let text = dub::speech_text(p.kind, &u.dst);
            let (orig_ms, ms) = if scene.is_some() {
                let now = match (ch, dub::line(p, i)) {
                    (Some(n), _) => rec::takes(&rec::dir(&adir, &rec::key(&uid))).into_iter().find(|t| t.n == n).map(|t| t.ms),
                    (None, Some(l)) if state == "ai" && !p.kind.caps().swap_voice => loc::wave::load(&adir, &l.file).map(|w| w.ms),
                    _ => None,
                };
                (Some(tg.get(&uid).map_or(0, |c| c.ms)), Some(now.unwrap_or_else(|| loc::wave::estimate_ms(&text))))
            } else {
                (None, None)
            };
            rows.push(RecRow { i, key: u.key.clone(), text, src: dub::speech_text(p.kind, &u.src), speaker: who, state, takes: counts_dir.get(&rec::key(&uid)).copied().unwrap_or(0), chosen: ch, dir: p.dub.lines.get(&uid).and_then(|o| loc::direct::take_of(&o.voice)).map(str::to_string), file: u.file.clone(), orig_ms, ms });
        }
        let total = rows.len();
        let rows = rows.into_iter().skip(offset).take(500).collect();
        Ok(RecPage { rows, total, counts, speakers: speakers.into_iter().collect() })
    })
}

#[derive(Serialize)]
pub struct TakeView {
    #[serde(flatten)]
    take: rec::Take,
    /// Câu đã sửa sau lần thu này
    stale: bool,
}

/// Tiếng gốc đã ghép với câu (game thay tiếng gốc)
#[derive(Serialize)]
pub struct Orig {
    n: usize,
    /// Tên đoạn (tên sự kiện), để phát bằng `loc_voice_original`
    name: String,
    ms: u32,
    heard: String,
}

/// Một câu trong Phòng thu
#[derive(Serialize)]
pub struct RecLine {
    i: usize,
    key: String,
    file: String,
    src: String,
    text: String,
    speaker: String,
    tone: String,
    orig: Option<Orig>,
    /// Độ dài ước tính khi đọc câu tiếng Việt (ms)
    est_ms: u32,
    takes: Vec<TakeView>,
    chosen: Option<u32>,
    /// Bản đã xử lý của lần chọn đã có sẵn
    ready: bool,
    /// Giọng ra đang dùng cho nhân vật này
    out: OutView,
}

#[derive(Serialize)]
pub struct OutView {
    /// "keep" | "convert"
    mode: String,
    /// Giọng đích chọn riêng ("" = giọng đang gán cho nhân vật)
    target: String,
    pitch: f32,
    /// Giọng gán cho nhân vật, và nó đổi giọng được không
    voice: String,
    voice_ok: bool,
    /// Lúc này có đổi giọng thật không (chọn convert và có giọng đích dùng được)
    active: bool,
    active_target: String,
}

fn out_view(p: &Project, speaker: &str) -> OutView {
    let o = p.dub.rec.out.get(speaker).cloned().unwrap_or_default();
    let voice = dub::voice_of(&p.dub, speaker).unwrap_or_default().to_string();
    let (active, active_target, _) = rec::out_of(p, speaker);
    OutView { mode: if o.mode == "convert" { "convert".into() } else { "keep".into() }, target: o.target, pitch: o.pitch, voice_ok: rec::convertible(&voice), voice, active, active_target }
}

fn rec_line_of(p: &Project, i: usize) -> Result<RecLine, String> {
    let u = p.units.get(i).ok_or("Không thấy câu này")?;
    if !eligible(p, i, &targets(p)) {
        return Err(if p.kind.caps().swap_voice { "Câu này chưa ghép chắc với đoạn tiếng gốc nào nên game không phát tiếng cho nó (xem Ghép tiếng gốc)".into() } else { "Câu này không thu tiếng được: chưa dịch, hoặc không phải lời thoại game chèn được tiếng".into() });
    }
    let uid = dub::unit_id(u);
    let who = casting::who(p, u).speaker;
    let text = dub::spoken(p, i).map(|l| l.text).unwrap_or_else(|| dub::speech_text(p.kind, &u.dst));
    let dir = rec::dir(&audio_dir(&p.id), &rec::key(&uid));
    let takes = rec::takes(&dir).into_iter().rev().map(|t| TakeView { stale: !t.text.is_empty() && t.text != text, take: t }).collect();
    let orig = {
        let tg = voicemap::targets(p);
        tg.get(&uid).and_then(|c| p.dub.voicemap.clips.iter().position(|x| x.id == c.id).map(|n| Orig { n, name: c.name.clone(), ms: c.ms, heard: c.heard.clone() }))
    };
    let ch = chosen(p, i);
    let ready = ch.and_then(|t| rec::spec(p, i, &who, t)).is_some_and(|sp| audio_dir(&p.id).join(rec::file_of(&sp)).exists());
    let style = dub::style_of(&p.dub, &who);
    Ok(RecLine { i, key: u.key.clone(), file: u.file.clone(), src: dub::speech_text(p.kind, &u.src), est_ms: loc::wave::estimate_ms(&text), text, tone: style.tone.clone(), out: out_view(p, &who), speaker: who, orig, takes, chosen: ch, ready })
}

#[tauri::command]
pub fn rec_line(app: AppHandle, i: usize) -> Result<RecLine, String> {
    with(&app, |p, _| rec_line_of(p, i))
}

/// (mã dự án, thư mục bản thu của câu, chữ của câu)
fn line_dir(app: &AppHandle, i: usize) -> Result<(String, PathBuf, String), String> {
    with(app, |p, _| {
        rec_line_of(p, i)?;
        let u = &p.units[i];
        let text = dub::spoken(p, i).map(|l| l.text).unwrap_or_else(|| dub::speech_text(p.kind, &u.dst));
        Ok((p.id.clone(), rec::dir(&audio_dir(&p.id), &rec::key(&dub::unit_id(u))), text))
    })
}

/// Lưu một lần thu từ micro (WAV PCM 16 bit, mã base64). server giọng riêng đang nối thì chấm rõ chữ ở nền
/// (xong thì phát sự kiện `rec-changed`).
#[tauri::command]
pub fn rec_save(app: AppHandle, i: usize, wav: String) -> Result<rec::Take, String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(wav.trim().trim_start_matches("data:audio/wav;base64,")).map_err(|_| "Bản thu gửi lên hỏng")?;
    add_take(&app, i, &bytes, "mic")
}

/// Nhập một file tiếng làm lần thu mới (WAV PCM 16 bit hoặc MP3, tối đa 60 giây)
#[tauri::command]
pub fn rec_import(app: AppHandle, i: usize, path: String) -> Result<rec::Take, String> {
    let meta = std::fs::metadata(&path).map_err(|_| format!("Không thấy file {path}"))?;
    if meta.len() > 40 << 20 {
        return Err("File lớn quá 40 MB".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Không đọc được file: {e}"))?;
    let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    add_take(&app, i, &bytes, &name)
}

fn add_take(app: &AppHandle, i: usize, bytes: &[u8], from: &str) -> Result<rec::Take, String> {
    let (_, dir, text) = line_dir(app, i)?;
    let t = rec::add(&dir, bytes, &text, from, now())?;
    let c = cfg(app);
    if !vs::base(&c.dub.server_url).is_empty() {
        let (a, n) = (app.clone(), t.n);
        let http = app.state::<AppState>().http.clone();
        rt().spawn(async move {
            match score(&http, &c, &dir, n, &text).await {
                Ok(()) => {
                    let _ = a.emit("rec-changed", serde_json::json!({ "i": i }));
                }
                Err(e) => log::warn!("Phòng thu: không chấm được lần thu {n}: {e}"),
            }
        });
    }
    Ok(t)
}

/// Chấm rõ chữ một lần thu bằng server giọng riêng (server nghe lại, so với câu) rồi ghi vào danh sách
async fn score(http: &reqwest::Client, c: &Config, dir: &Path, n: u32, text: &str) -> Result<(), String> {
    let (x, rate) = rec::load(dir, n)?;
    let wav = recfx::wav(&x, rate);
    let url = vs::base(&c.dub.server_url);
    let fields = [("text", text)];
    let files = [("file", "take.wav", wav.as_slice())];
    let v = vs::lab_call(http, &url, &c.dub.server_token, reqwest::Method::POST, "/v1/lab/score", LabBody::Form(&fields, &files), 120).await.map_err(|e| e.to_string())?;
    let mut list = rec::takes(dir);
    if let Some(t) = list.iter_mut().find(|t| t.n == n) {
        t.clarity = v["intelligibility"].as_f64().map(|x| x as f32);
        t.heard = v["heard"].as_str().unwrap_or_default().to_string();
    }
    rec::save_takes(dir, &list)
}

/// Chấm lại rõ chữ của một lần thu (cần server giọng riêng)
#[tauri::command]
pub async fn rec_score(app: AppHandle, i: usize, n: u32) -> Result<rec::Take, String> {
    let (_, dir, text) = line_dir(&app, i)?;
    let c = cfg(&app);
    if vs::base(&c.dub.server_url).is_empty() {
        return Err("Chấm rõ chữ cần server giọng riêng: nhập địa chỉ và khoá ở trang Giọng đọc".into());
    }
    let http = app.state::<AppState>().http.clone();
    let d = dir.clone();
    rt().spawn(async move { score(&http, &c, &d, n, &text).await }).await.map_err(|e| e.to_string())??;
    rec::takes(&dir).into_iter().find(|t| t.n == n).ok_or_else(|| "Không thấy lần thu này".into())
}

/// Bản thu gốc của một lần thu, để nghe ("trước")
#[tauri::command]
pub fn rec_take_audio(app: AppHandle, i: usize, n: u32) -> Result<String, String> {
    let (_, dir, _) = line_dir(&app, i)?;
    let b = std::fs::read(dir.join(format!("{n}.wav"))).map_err(|_| format!("Không thấy bản thu lần {n}"))?;
    Ok(data_url("audio/wav", &b))
}

/// Xoá một lần thu. Lần đang chọn thì câu thôi dùng bản thu.
#[tauri::command]
pub fn rec_delete(app: AppHandle, i: usize, n: u32) -> Result<RecLine, String> {
    let (_, dir, _) = line_dir(&app, i)?;
    let r = with(&app, |p, _| {
        if chosen(p, i) == Some(n) {
            unchoose(p, i);
            save(p)?;
        }
        rec::remove(&dir, n)?;
        rec_line_of(p, i)
    })?;
    emit_info(&app);
    Ok(r)
}

fn unchoose(p: &mut Project, i: usize) {
    let uid = dub::unit_id(&p.units[i]);
    if let Some(o) = p.dub.lines.get_mut(&uid) {
        o.voice.clear();
        if o.is_empty() {
            p.dub.lines.remove(&uid);
        }
    }
}

/// Kết quả chọn lần thu
#[derive(Serialize)]
pub struct Chosen {
    line: RecLine,
    /// Đã làm xong tiếng của câu từ bản thu
    made: bool,
    /// Làm tiếng chưa được thì vì sao (bản chọn vẫn được giữ, Tạo tiếng sẽ làm lại)
    error: String,
}

/// Chọn lần thu `n` làm tiếng của câu (None = thôi dùng bản thu, câu quay về giọng của nhân vật), rồi làm tiếng ngay
#[tauri::command]
pub async fn rec_choose(app: AppHandle, i: usize, n: Option<u32>) -> Result<Chosen, String> {
    let (_, dir, _) = line_dir(&app, i)?;
    if let Some(n) = n {
        if !rec::takes(&dir).iter().any(|t| t.n == n) {
            return Err(format!("Không thấy lần thu {n} của câu này"));
        }
    }
    with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước khi chọn".into());
        }
        match n {
            Some(n) => p.dub.lines.entry(dub::unit_id(&p.units[i])).or_default().voice = format!("{}{n}", rec::REC),
            None => unchoose(p, i),
        }
        save(p)
    })?;
    let (made, error) = match n {
        Some(_) => match make(&app, i).await {
            Ok(_) => (true, String::new()),
            Err(e) => (false, e),
        },
        None => (false, String::new()),
    };
    emit_info(&app);
    Ok(Chosen { line: rec_line(app, i)?, made, error })
}

/// Làm tiếng của câu từ lần thu đang chọn và lưu vào chỗ game lấy (tiếng câu, hoặc tiếng thay tiếng gốc)
async fn make(app: &AppHandle, i: usize) -> Result<Vec<u8>, String> {
    with(app, |p, _| dub::spoken_base(p, i).filter(|l| rec::spec_of(&l.voice).is_some()).map(|_| ()).ok_or_else(|| "Câu này chưa chọn lần thu nào".to_string()))?;
    make_line(app, i, None).await
}

/// Làm tiếng của một câu theo giọng đang chọn (giọng máy, bản thu hoặc bản đã chỉ đạo) và lưu vào chỗ game lấy:
/// file tiếng của câu, và với game thay tiếng gốc (Unreal) thì cả tiếng thay cho đoạn gốc. `ready`: tiếng đã có sẵn.
pub(crate) async fn make_line(app: &AppHandle, i: usize, ready: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    let (id, line, jobs) = with(app, |p, _| {
        let l = dub::spoken(p, i).ok_or("Câu này không lồng tiếng")?;
        let uid = dub::unit_id(&p.units[i]);
        let first_of = |j: &voicemap::Job| p.dub.voicemap.clips.get(j.n).and_then(|c| p.dub.voicemap.matches.get(&c.id)).is_some_and(|m| m.line == uid);
        let jobs: Vec<voicemap::Job> = if p.kind.caps().swap_voice { voicemap::jobs(p).into_iter().filter(first_of).collect() } else { vec![] };
        Ok((p.id.clone(), l, jobs))
    })?;
    let dir = audio_dir(&id);
    let path = dir.join(&line.file);
    let audio = match ready {
        Some(a) => a,
        None => match std::fs::read(&path) {
            Ok(a) => a,
            Err(_) => {
                let c = cfg(app);
                let http = app.state::<AppState>().http.clone();
                let (l, idc) = (line.clone(), id.clone());
                rt().spawn(async move { crate::locdub::render(&http, &c, &idc, &l).await }).await.map_err(|e| e.to_string())??
            }
        },
    };
    if !path.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục tiếng: {e}"))?;
        std::fs::write(&path, &audio).map_err(|e| format!("Không lưu được tiếng: {e}"))?;
    }
    crate::locdub::remember(app, &id, &line.file);
    for j in &jobs {
        crate::locvmap::store(&id, j, &audio)?;
    }
    Ok(audio)
}

/// Dựng tiếng từ bản thu theo `spec`: lọc, (đổi giọng), khớp độ dài, cân âm lượng, MP3. Lưu bản đã dựng trong
/// thư mục tiếng của dự án, lần sau cùng spec thì dùng lại.
pub(crate) async fn process(http: &reqwest::Client, c: &Config, audio_dir: &Path, spec: &rec::Spec, text: &str) -> Result<Vec<u8>, String> {
    let file = audio_dir.join(rec::file_of(spec));
    if let Ok(b) = std::fs::read(&file) {
        return Ok(b);
    }
    let dir = rec::dir(audio_dir, &spec.u);
    let (fx, t) = (spec.fx(), spec.t);
    let d = dir.clone();
    let (x, rate) = tokio::task::spawn_blocking(move || rec::load(&d, t).map(|(x, r)| (recfx::clean(&x, r, &fx), r))).await.map_err(|e| e.to_string())??;
    let (y, rate) = if spec.v.is_empty() {
        (x, rate)
    } else {
        let out = convert(http, c, &spec.v, spec.p, &recfx::wav(&x, rate), text).await?;
        let (pcm, r) = loc::wave::decode_any(&out).ok_or("Không đọc được tiếng đổi giọng trả về")?;
        let mut y = recfx::from_i16(&pcm);
        if spec.v.starts_with("el:") && spec.p.abs() > 0.05 {
            y = recfx::pitch_shift(&y, r, spec.p);
        }
        (y, r)
    };
    let mp3 = tokio::task::spawn_blocking(move || recfx::encode_mp3(&recfx::finish(&y, rate, &fx), rate)).await.map_err(|e| e.to_string())??;
    std::fs::create_dir_all(audio_dir).map_err(|e| format!("Không tạo được thư mục tiếng: {e}"))?;
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, &mp3).and_then(|_| std::fs::rename(&tmp, &file)).map_err(|e| format!("Không lưu được tiếng: {e}"))?;
    Ok(mp3)
}

/// Đổi giọng một bản thu sang giọng đích, giữ nhịp và cảm xúc. Trả về tiếng (WAV hoặc MP3).
async fn convert(http: &reqwest::Client, c: &Config, target: &str, pitch: f32, wav: &[u8], text: &str) -> Result<Vec<u8>, String> {
    if let Some(v) = target.strip_prefix(vs::PREFIX) {
        let vid = vs::split(v).0;
        if !vs::lab_id_ok(vid) {
            return Err("server giọng riêng chỉ đổi giọng sang giọng làm ở Xưởng giọng".into());
        }
        let url = vs::base(&c.dub.server_url);
        if url.is_empty() {
            return Err("Đổi giọng cần server giọng riêng: nhập địa chỉ và khoá ở trang Giọng đọc".into());
        }
        let p = format!("{pitch:.1}");
        let fields = [("text", text), ("pitch", p.as_str()), ("score", "false")];
        let files = [("file", "take.wav", wav)];
        let v = vs::lab_call(http, &url, &c.dub.server_token, reqwest::Method::POST, &format!("/v1/lab/voices/{vid}/convert"), LabBody::Form(&fields, &files), 600).await.map_err(|e| e.to_string())?;
        let name = v["file"].as_str().filter(|n| vs::lab_file_ok(n)).ok_or("server giọng riêng không trả tên file đổi giọng")?;
        return vs::lab_file(http, &url, &c.dub.server_token, vid, name).await.map_err(|e| e.to_string());
    }
    if let Some(id) = target.strip_prefix("el:") {
        let key = c.dub.elevenlabs_api_key.trim();
        if key.is_empty() {
            return Err("Đổi giọng bằng ElevenLabs cần API key (trang Giọng đọc)".into());
        }
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err("Mã giọng ElevenLabs không hợp lệ".into());
        }
        let (b, body) = vs::multipart(&[("model_id", "eleven_multilingual_sts_v2")], &[("audio", "take.wav", wav)]);
        let r = http
            .post(format!("{ELEVEN_URL}/v1/speech-to-speech/{id}?output_format=mp3_44100_128"))
            .header("xi-api-key", key)
            .header("Content-Type", format!("multipart/form-data; boundary={b}"))
            .body(body)
            .timeout(std::time::Duration::from_secs(180))
            .send()
            .await
            .map_err(|e| format!("ElevenLabs: {}", e.without_url()))?;
        let code = r.status().as_u16();
        let bytes = r.bytes().await.map_err(|e| format!("ElevenLabs: {}", e.without_url()))?;
        if code != 200 {
            let body = String::from_utf8_lossy(&bytes);
            return Err(match code {
                401 => "ElevenLabs từ chối API key".into(),
                402 | 429 => format!("ElevenLabs: hết lượt hoặc gửi quá nhanh ({code})"),
                _ => format!("ElevenLabs đổi giọng lỗi {code}: {}", body.chars().take(200).collect::<String>()),
            });
        }
        return Ok(bytes.to_vec());
    }
    Err("Giọng này không đổi giọng từ bản thu được: chọn giọng Xưởng giọng (server giọng riêng) hoặc giọng ElevenLabs".into())
}

/// Nghe một lần thu sau khi xử lý theo thiết lập hiện tại ("sau"), kể cả đổi giọng. Không đổi lần chọn của câu.
#[tauri::command]
pub async fn rec_preview(app: AppHandle, i: usize, n: u32) -> Result<String, String> {
    let (id, spec, text) = with(&app, |p, _| {
        rec_line_of(p, i)?;
        let who = casting::who(p, &p.units[i]).speaker;
        let text = dub::spoken(p, i).map(|l| l.text).unwrap_or_default();
        Ok((p.id.clone(), rec::spec(p, i, &who, n).ok_or("Không thấy câu này")?, text))
    })?;
    let c = cfg(&app);
    let http = app.state::<AppState>().http.clone();
    let d = audio_dir(&id);
    let mp3 = rt().spawn(async move { process(&http, &c, &d, &spec, &text).await }).await.map_err(|e| e.to_string())??;
    Ok(data_url("audio/mpeg", &mp3))
}

/// Thiết lập Phòng thu của dự án đang mở
#[tauri::command]
pub fn rec_settings(app: AppHandle) -> Result<rec::RecPlan, String> {
    with(&app, |p, _| Ok(p.dub.rec.clone()))
}

/// Đổi các bước xử lý sau khi thu. Trường None giữ nguyên. Câu đã chọn bản thu sẽ được làm lại khi Tạo tiếng.
#[tauri::command]
pub fn rec_fx_set(app: AppHandle, denoise: Option<bool>, trim: Option<bool>, loud: Option<bool>, fit: Option<bool>) -> Result<rec::RecPlan, String> {
    let r = with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước khi chỉnh".into());
        }
        let r = &mut p.dub.rec;
        r.denoise = denoise.unwrap_or(r.denoise);
        r.trim = trim.unwrap_or(r.trim);
        r.loud = loud.unwrap_or(r.loud);
        r.fit = fit.unwrap_or(r.fit);
        save(p)?;
        Ok(p.dub.rec.clone())
    })?;
    emit_info(&app);
    Ok(r)
}

/// Giọng ra của bản thu cho một nhân vật: giữ giọng người thu, hoặc đổi sang giọng đích (rỗng = giọng đang gán cho
/// nhân vật) với cao độ dịch thêm.
#[tauri::command]
pub fn rec_out_set(app: AppHandle, speaker: String, mode: String, target: String, pitch: f32) -> Result<OutView, String> {
    if mode != "keep" && mode != "convert" {
        return Err("Giọng ra chỉ là keep (giữ giọng) hoặc convert (đổi giọng)".into());
    }
    if !target.is_empty() && !rec::convertible(&target) {
        return Err("Giọng đích phải là giọng Xưởng giọng trên server giọng riêng (gt:lab-…) hoặc giọng ElevenLabs (el:…)".into());
    }
    let r = with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước khi chỉnh".into());
        }
        if mode == "convert" && target.is_empty() && !rec::convertible(dub::voice_of(&p.dub, &speaker).unwrap_or_default()) {
            return Err("Giọng đang gán cho nhân vật này không đổi giọng được: chọn một giọng đích (giọng Xưởng giọng hoặc ElevenLabs)".into());
        }
        let o = rec::RecOut { mode: mode.clone(), target: target.clone(), pitch: (pitch.clamp(-12.0, 12.0) * 2.0).round() / 2.0 };
        if o == rec::RecOut::default() || (o.mode == "keep" && o.target.is_empty() && o.pitch == 0.0) {
            p.dub.rec.out.remove(&speaker);
        } else {
            p.dub.rec.out.insert(speaker.clone(), o);
        }
        save(p)?;
        Ok(out_view(p, &speaker))
    })?;
    emit_info(&app);
    Ok(r)
}

/// Làm tiếng cho mọi câu đã chọn bản thu mà chưa có tiếng (sau khi đổi thiết lập). Trả (đã làm, lỗi, lỗi cuối).
#[tauri::command]
pub async fn rec_make_all(app: AppHandle, speaker: Option<String>) -> Result<(usize, usize, String), String> {
    let todo: Vec<usize> = with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng rồi".into());
        }
        let dir = audio_dir(&p.id);
        Ok((0..p.units.len())
            .filter(|&i| chosen(p, i).is_some())
            .filter(|&i| speaker.as_ref().is_none_or(|sp| casting::who(p, &p.units[i]).speaker == *sp))
            .filter(|&i| dub::spoken(p, i).is_some_and(|l| !dir.join(&l.file).exists() || p.kind.caps().swap_voice))
            .collect())
    })?;
    let (mut made, mut failed, mut error) = (0, 0, String::new());
    for i in todo {
        match make(&app, i).await {
            Ok(_) => made += 1,
            Err(e) => {
                failed += 1;
                error = e;
            }
        }
    }
    emit_info(&app);
    Ok((made, failed, error))
}

/// Chọn file tiếng để nhập làm lần thu
#[tauri::command]
pub async fn rec_pick_file(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().add_filter("Âm thanh", &["wav", "mp3"]).set_title("Chọn bản thu").blocking_pick_file()).await.map_err(|e| e.to_string())?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().to_string()))
}
