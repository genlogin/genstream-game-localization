//! Chỉ đạo giọng AI (đợt 4 của lồng tiếng bằng server giọng riêng): chỉnh cách máy đọc một câu (kiểu diễn, mức cảm xúc,
//! ổn định, tốc độ, khoảng nghỉ, thẻ chèn vào câu, đọc liền mạch), tạo vài bản đọc, Studio tự nghe lại để chấm, người
//! làm chọn một bản. Bản chọn khoá bằng hạt giống. Mỗi việc là một lệnh, dùng cho cả giao diện lẫn MCP.
//!
//! Các bản đã tạo nằm ở `<dự án>.voice/dir/<khoá câu>/<bản>.mp3`; bản chọn được chép sang file tiếng của câu.

use crate::locapp::{cfg, emit_info, save, with};
use crate::{rt, AppState};
use base64::Engine as _;
use gentrans_core::config::Config;
use gentrans_core::loc::{self, casting, direct, dub, recfx, recording as rec, voicemap, Project};
use gentrans_core::voice::ELEVEN_URL;
use gentrans_core::voiceserver::{self as vs, LabBody};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Số bản giữ lại cho một câu (bản cũ nhất không được chọn bị bỏ)
const KEEP: usize = 9;

fn audio_dir(id: &str) -> PathBuf {
    dub::audio_dir(&loc::projects_dir(), id)
}

fn takes_dir(audio: &std::path::Path, uid: &str) -> PathBuf {
    audio.join("dir").join(rec::key(uid))
}

/// Máy đọc hiểu gì: "el" (ElevenLabs, hiểu thẻ), "lab" (giọng Xưởng giọng: tốc độ, cao độ, ngừng, hạt giống),
/// "server" (giọng thư viện của server giọng riêng), "other" (Google, AI nội bộ: chỉ tốc độ)
fn engine(voice: &str) -> &'static str {
    if voice.starts_with("el:") {
        "el"
    } else if let Some(v) = voice.strip_prefix(vs::PREFIX) {
        if vs::lab_id_ok(vs::split(v).0) {
            "lab"
        } else {
            "server"
        }
    } else {
        "other"
    }
}

/// Đọc một câu theo spec chỉ đạo, trả MP3
pub(crate) async fn speak(http: &reqwest::Client, c: &Config, s: &direct::Spec) -> Result<Vec<u8>, String> {
    let lang = c.tts.lang.as_str();
    let audio = if let Some(id) = s.v.strip_prefix("el:") {
        let key = c.dub.elevenlabs_api_key.trim();
        if key.is_empty() {
            return Err("Chưa nhập API key ElevenLabs (trang Giọng đọc)".into());
        }
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err("Mã giọng ElevenLabs không hợp lệ".into());
        }
        let body = direct::eleven_body(s, &c.dub.elevenlabs_model, lang);
        let r = http
            .post(format!("{ELEVEN_URL}/v1/text-to-speech/{id}?output_format=mp3_44100_128"))
            .header("xi-api-key", key)
            .json(&body)
            .timeout(std::time::Duration::from_secs(120))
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
                _ => format!("ElevenLabs đọc lỗi {code}: {}", body.chars().take(200).collect::<String>()),
            });
        }
        bytes.to_vec()
    } else if let Some(id) = s.v.strip_prefix(vs::PREFIX) {
        let url = vs::base(&c.dub.server_url);
        if url.is_empty() {
            return Err("Chưa nhập địa chỉ server giọng riêng (trang Giọng đọc)".into());
        }
        let (text, speed, pitch) = direct::plain_render(s, engine(&s.v) == "lab");
        let tune = c.dub.tune.get(vs::split(id).0).copied().unwrap_or_default();
        let o = vs::SpeakOpts { speed: speed * tune.speed, pitch: (tune.pitch + pitch).clamp(-12.0, 12.0), seed: Some(s.seed & 0x7fff_ffff) };
        vs::speak(http, &url, &c.dub.server_token, id, &text, &o).await.map_err(|e| e.to_string())?
    } else {
        // Máy không hiểu thẻ, ngừng hay cao độ: đọc câu sạch với tốc độ theo kiểu diễn
        let (text, speed, _) = direct::plain_render(s, false);
        let l = dub::Line { i: 0, voice: s.v.clone(), text, file: String::new(), tone: String::new(), speed, rate: 1.0, volume: 100 };
        crate::locdub::synth(http, c, &l).await?
    };
    if audio.len() < 200 {
        return Err("Dịch vụ giọng đọc trả về âm thanh rỗng".into());
    }
    Ok(audio)
}

#[derive(Serialize)]
pub struct VariantView {
    #[serde(flatten)]
    v: direct::Variant,
    /// Chỉ đạo đã đổi sau khi tạo bản này: chọn nó thì Studio đọc lại theo chỉ đạo mới với cùng hạt giống
    stale: bool,
}

/// Một câu trong Chỉ đạo giọng AI
#[derive(Serialize)]
pub struct DirLine {
    i: usize,
    key: String,
    file: String,
    speaker: String,
    src: String,
    /// Chữ đọc khi chưa chỉ đạo (bản dịch đã áp cách đọc)
    text: String,
    direct: direct::Direct,
    /// Máy đọc đang dùng và nó hiểu gì ("el" | "lab" | "server" | "other")
    voice: String,
    engine: &'static str,
    /// Thẻ máy này bỏ qua
    ignored: Vec<String>,
    prev: String,
    next: String,
    /// Cách đọc áp vào câu: (chữ, đọc là)
    says: Vec<(String, String)>,
    orig_ms: Option<u32>,
    est_ms: u32,
    chosen: Option<String>,
    /// Câu đang chọn bản đã có tiếng
    ready: bool,
    variants: Vec<VariantView>,
}

fn chosen(p: &Project, i: usize) -> Option<String> {
    p.dub.lines.get(&dub::unit_id(&p.units[i])).and_then(|o| direct::take_of(&o.voice)).map(str::to_string)
}

fn check(p: &Project, i: usize) -> Result<(), String> {
    if i >= p.units.len() {
        return Err("Không thấy câu này".into());
    }
    if !crate::locrec::eligible(p, i, &crate::locrec::targets(p)) {
        return Err(if p.kind.caps().swap_voice { "Câu này chưa ghép chắc với đoạn tiếng gốc nào nên game không phát tiếng cho nó (xem Ghép tiếng gốc)".into() } else { "Câu này không lồng tiếng được: chưa dịch, hoặc không phải lời thoại game chèn được tiếng".into() });
    }
    Ok(())
}

fn dir_line_of(p: &Project, i: usize) -> Result<DirLine, String> {
    check(p, i)?;
    let u = &p.units[i];
    let uid = dub::unit_id(u);
    let who = casting::who(p, u).speaker;
    let d = p.dub.direct.get(&uid).cloned().unwrap_or_default();
    let now = dub::direct_spec(p, i, &d, 0).ok_or("Câu này không có chữ để đọc")?;
    let (prev, next) = direct::neighbours(p, i);
    let variants = d
        .takes
        .iter()
        .map(|v| VariantView { stale: dub::direct_spec(p, i, &d, v.seed).is_none_or(|s| s.file() != v.file), v: v.clone() })
        .collect();
    let text = {
        let mut d0 = d.clone();
        d0.text.clear();
        dub::direct_spec(p, i, &d0, 0).map(|s| s.t).unwrap_or_default()
    };
    let ch = chosen(p, i);
    let ready = ch.is_some() && dub::spoken(p, i).is_some_and(|l| audio_dir(&p.id).join(&l.file).exists());
    let orig_ms = voicemap::targets(p).get(&uid).map(|c| c.ms).filter(|&ms| ms > 0);
    Ok(DirLine {
        i,
        key: u.key.clone(),
        file: u.file.clone(),
        speaker: who,
        src: dub::speech_text(p.kind, &u.src),
        says: direct::says_in(p, &now.t),
        est_ms: loc::wave::estimate_ms(&direct::plain(&now.t)),
        ignored: direct::ignored_tags(&now),
        engine: engine(&now.v),
        voice: now.v,
        text,
        direct: d,
        prev,
        next,
        orig_ms,
        chosen: ch,
        ready,
        variants,
    })
}

#[tauri::command]
pub fn dir_line(app: AppHandle, i: usize) -> Result<DirLine, String> {
    with(&app, |p, _| dir_line_of(p, i))
}

/// Kiểu diễn và thẻ chèn có sẵn: (mã, tên) và thẻ tiếng Việt
#[tauri::command]
pub fn dir_styles() -> serde_json::Value {
    serde_json::json!({
        "styles": direct::STYLES.iter().map(|s| serde_json::json!({ "id": s.0, "name": s.1 })).collect::<Vec<_>>(),
        "tags": direct::TAGS.iter().map(|t| t.0).collect::<Vec<_>>(),
    })
}

/// Thay đổi chỉ đạo của một câu. Trường None giữ nguyên.
#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct DirPatch {
    pub style: Option<String>,
    pub level: Option<u8>,
    pub stability: Option<u8>,
    pub speed: Option<f32>,
    pub pause: Option<f32>,
    pub text: Option<String>,
    pub context: Option<bool>,
    pub voice: Option<String>,
}

/// Đổi chỉ đạo của câu. Các bản đã tạo được giữ (bản không còn khớp chỉ đạo thì báo `stale`).
#[tauri::command]
pub fn dir_set(app: AppHandle, i: usize, patch: DirPatch) -> Result<DirLine, String> {
    if let Some(st) = &patch.style {
        if !direct::STYLES.iter().any(|s| s.0 == st) {
            return Err(format!("Không có kiểu diễn \"{st}\". Có: {}", direct::STYLES.iter().map(|s| s.0).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")));
        }
    }
    if let Some(v) = &patch.voice {
        if v.starts_with(rec::REC) || v.starts_with(direct::DIR) || v == dub::OFF {
            return Err("Máy đọc phải là một giọng đọc (Google, server giọng riêng, ElevenLabs, AI nội bộ)".into());
        }
    }
    if let Some(t) = &patch.text {
        if t.chars().count() > 600 {
            return Err("Câu đọc dài quá 600 ký tự".into());
        }
    }
    let r = with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước khi chỉnh".into());
        }
        check(p, i)?;
        let uid = dub::unit_id(&p.units[i]);
        let d = p.dub.direct.entry(uid.clone()).or_default();
        if let Some(x) = patch.style {
            d.style = x;
        }
        if let Some(x) = patch.level {
            d.level = x.min(100);
        }
        if let Some(x) = patch.stability {
            d.stability = x.min(100);
        }
        if let Some(x) = patch.speed {
            d.speed = (x.clamp(0.7, 1.3) * 100.0).round() / 100.0;
        }
        if let Some(x) = patch.pause {
            d.pause = (x.clamp(0.0, 1.0) * 20.0).round() / 20.0;
        }
        if let Some(x) = patch.text {
            d.text = x.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        if let Some(x) = patch.context {
            d.context = x;
        }
        if let Some(x) = patch.voice {
            d.voice = x.trim().to_string();
        }
        if *d == direct::Direct::default() {
            p.dub.direct.remove(&uid);
        }
        save(p)?;
        dir_line_of(p, i)
    })?;
    emit_info(&app);
    Ok(r)
}

/// Tên bản thứ `n` (0 = A, 25 = Z, 26 = AA…)
fn letter(mut n: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            return s;
        }
        n = n / 26 - 1;
    }
}

fn index_of(id: &str) -> usize {
    id.bytes().fold(0usize, |a, b| a * 26 + (b.saturating_sub(b'A') as usize + 1)) - 1
}

/// Nghe lại một bản bằng server giọng riêng: (rõ chữ, giống giọng mẫu, chữ nghe ra)
async fn score(http: &reqwest::Client, c: &Config, wav: &[u8], text: &str, voice: &str) -> Result<(Option<f32>, Option<f32>, String), String> {
    let url = vs::base(&c.dub.server_url);
    let lab = voice.strip_prefix(vs::PREFIX).map(|v| vs::split(v).0).filter(|v| vs::lab_id_ok(v)).unwrap_or_default();
    let fields = [("text", text), ("voice", lab)];
    let files = [("file", "take.wav", wav)];
    let v = vs::lab_call(http, &url, &c.dub.server_token, reqwest::Method::POST, "/v1/lab/score", LabBody::Form(&fields, &files), 120).await.map_err(|e| e.to_string())?;
    let f = |k: &str| v[k].as_f64().map(|x| ((x * 100.0).round() / 100.0) as f32);
    Ok((f("intelligibility"), f("similarity"), v["heard"].as_str().unwrap_or_default().to_string()))
}

/// Kết quả tạo bản
#[derive(Serialize)]
pub struct Made {
    line: DirLine,
    /// Các bản vừa tạo
    made: Vec<String>,
    /// Lỗi (bản nào lỗi thì không có)
    error: String,
    /// Chấm không được thì vì sao
    score_error: String,
}

/// Tạo `count` bản đọc mới (1–3) theo chỉ đạo hiện tại, mỗi bản một hạt giống. server giọng riêng đang nối thì nghe lại
/// từng bản để chấm rõ chữ (và độ giống với giọng mẫu, nếu là giọng Xưởng giọng).
#[tauri::command]
pub async fn dir_make(app: AppHandle, i: usize, count: Option<usize>) -> Result<Made, String> {
    let count = count.unwrap_or(3).clamp(1, 3);
    let (id, uid, d, next) = with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước khi tạo bản".into());
        }
        check(p, i)?;
        let uid = dub::unit_id(&p.units[i]);
        let d = p.dub.direct.get(&uid).cloned().unwrap_or_default();
        let next = d.takes.iter().map(|t| index_of(&t.id) + 1).max().unwrap_or(0);
        Ok((p.id.clone(), uid, d, next))
    })?;
    let c = cfg(&app);
    let http = app.state::<AppState>().http.clone();
    let scoring = !vs::base(&c.dub.server_url).is_empty();
    let dir = takes_dir(&audio_dir(&id), &uid);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut out = Vec::new();
    let (mut error, mut score_error) = (String::new(), String::new());
    for k in 0..count {
        let seed = (dub::fnv64(&format!("{uid}\n{nanos}\n{k}")) & 0x7fff_ffff) as u32;
        let spec = with(&app, |p, _| dub::direct_spec(p, i, &d, seed).ok_or_else(|| "Câu này không có chữ để đọc".to_string()))?;
        let (h, cc, sp) = (http.clone(), c.clone(), spec.clone());
        let audio = match rt().spawn(async move { speak(&h, &cc, &sp).await }).await.map_err(|e| e.to_string())? {
            Ok(a) => a,
            Err(e) => {
                error = e;
                break;
            }
        };
        let Some((pcm, rate)) = loc::wave::decode_any(&audio) else {
            error = "Không đọc được tiếng máy đọc trả về".into();
            break;
        };
        let x = recfx::from_i16(&pcm);
        let ms = (pcm.len() as u64 * 1000 / rate.max(1) as u64) as u32;
        let vid = letter(next + k);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục: {e}"))?;
        std::fs::write(dir.join(format!("{vid}.mp3")), &audio).map_err(|e| format!("Không lưu được bản đọc: {e}"))?;
        let mut v = direct::Variant { id: vid, seed, ms, peaks: recfx::peaks(&x, 120), file: spec.file(), ..Default::default() };
        if scoring {
            let (h, cc, wav, text, voice) = (http.clone(), c.clone(), recfx::wav(&x, rate), direct::plain(&spec.t), spec.v.clone());
            match rt().spawn(async move { score(&h, &cc, &wav, &text, &voice).await }).await.map_err(|e| e.to_string())? {
                Ok((cl, si, heard)) => {
                    v.clarity = cl;
                    v.similarity = si;
                    v.heard = heard;
                }
                Err(e) => score_error = e,
            }
        }
        out.push(v);
    }
    let made: Vec<String> = out.iter().map(|v| v.id.clone()).collect();
    let line = with(&app, |p, _| {
        if !out.is_empty() {
            let ch = chosen(p, i);
            let d = p.dub.direct.entry(uid.clone()).or_default();
            d.takes.extend(out);
            // Giữ tối đa KEEP bản: bỏ bản cũ nhất không được chọn
            while d.takes.len() > KEEP {
                let Some(k) = d.takes.iter().position(|t| Some(&t.id) != ch.as_ref()) else { break };
                let gone = d.takes.remove(k);
                let _ = std::fs::remove_file(dir.join(format!("{}.mp3", gone.id)));
            }
            save(p)?;
        }
        dir_line_of(p, i)
    })?;
    if made.is_empty() && !error.is_empty() {
        return Err(error);
    }
    Ok(Made { line, made, error, score_error })
}

/// Tiếng của một bản đã tạo, để nghe
#[tauri::command]
pub fn dir_audio(app: AppHandle, i: usize, id: String) -> Result<String, String> {
    let path = with(&app, |p, _| {
        check(p, i)?;
        let uid = dub::unit_id(&p.units[i]);
        p.dub.direct.get(&uid).filter(|d| d.takes.iter().any(|t| t.id == id)).ok_or(format!("Không thấy bản {id} của câu này"))?;
        Ok(takes_dir(&audio_dir(&p.id), &uid).join(format!("{id}.mp3")))
    })?;
    let b = std::fs::read(&path).map_err(|_| format!("File của bản {id} đã mất, hãy tạo bản mới"))?;
    Ok(format!("data:audio/mpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
}

fn unchoose(p: &mut Project, i: usize) {
    let uid = dub::unit_id(&p.units[i]);
    if let Some(o) = p.dub.lines.get_mut(&uid) {
        if direct::take_of(&o.voice).is_some() {
            o.voice.clear();
        }
        if o.is_empty() {
            p.dub.lines.remove(&uid);
        }
    }
}

#[derive(Serialize)]
pub struct DirChosen {
    line: DirLine,
    made: bool,
    error: String,
}

/// Chọn bản `id` làm tiếng của câu (None = thôi, câu quay về giọng của vai) rồi làm tiếng ngay. Bản còn khớp chỉ đạo
/// thì dùng đúng file đã nghe; chỉ đạo đã đổi thì đọc lại với cùng hạt giống.
#[tauri::command]
pub async fn dir_choose(app: AppHandle, i: usize, id: Option<String>) -> Result<DirChosen, String> {
    let ready = with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước khi chọn".into());
        }
        check(p, i)?;
        let uid = dub::unit_id(&p.units[i]);
        let Some(id) = &id else {
            unchoose(p, i);
            save(p)?;
            return Ok(None);
        };
        let v = p.dub.direct.get(&uid).and_then(|d| d.takes.iter().find(|t| t.id == *id)).cloned().ok_or(format!("Không thấy bản {id} của câu này"))?;
        p.dub.lines.entry(uid.clone()).or_default().voice = format!("{}{id}", direct::DIR);
        save(p)?;
        let l = dub::spoken(p, i).ok_or("Câu này không lồng tiếng")?;
        Ok(Some((l.file == v.file).then(|| std::fs::read(takes_dir(&audio_dir(&p.id), &uid).join(format!("{id}.mp3"))).ok()).flatten()))
    })?;
    let (made, error) = match ready {
        Some(audio) => match crate::locrec::make_line(&app, i, audio).await {
            Ok(_) => (true, String::new()),
            Err(e) => (false, e),
        },
        None => (false, String::new()),
    };
    emit_info(&app);
    Ok(DirChosen { line: dir_line(app, i)?, made, error })
}

/// Bỏ chỉ đạo của câu: xoá chỉ đạo, mọi bản đã tạo, và thôi dùng bản đã chọn
#[tauri::command]
pub fn dir_clear(app: AppHandle, i: usize) -> Result<DirLine, String> {
    let r = with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước khi chỉnh".into());
        }
        check(p, i)?;
        let uid = dub::unit_id(&p.units[i]);
        unchoose(p, i);
        p.dub.direct.remove(&uid);
        save(p)?;
        let _ = std::fs::remove_dir_all(takes_dir(&audio_dir(&p.id), &uid));
        dir_line_of(p, i)
    })?;
    emit_info(&app);
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_names() {
        assert_eq!((letter(0), letter(2), letter(25), letter(26), letter(27)), ("A".into(), "C".into(), "Z".into(), "AA".into(), "AB".into()));
        for n in [0, 5, 25, 26, 51, 700] {
            assert_eq!(index_of(&letter(n)), n);
        }
    }
}
