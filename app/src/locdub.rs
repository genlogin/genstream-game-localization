//! Lồng tiếng cho bản Việt hoá: bảng phân vai (mỗi nhân vật một giọng), tạo tiếng hàng loạt ở nền,
//! nghe thử từng câu. File tiếng lưu cạnh dự án, lúc cài thử hoặc xuất bộ cài thì đóng kèm.

use crate::locapp::{cfg, emit_info, info, save, with, Info};
use crate::{rt, AppState};
use base64::Engine as _;
use gentrans_core::config::Config;
use gentrans_core::loc::{self, dub};
use gentrans_core::tts::google_tts;
use gentrans_core::voice::{Gender, VoiceEngine};
use gentrans_core::voiceserver;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

/// Giọng Google là cổng miễn phí không chính thức: gọi lần lượt, nghỉ giữa các câu để không bị chặn
const GOOGLE_GAP_MS: u64 = 250;
/// ElevenLabs và AI máy này: tạo song song vài câu
const PARALLEL: usize = 3;

#[derive(Serialize)]
pub struct DubInfo {
    supported: bool,
    include: bool,
    default_voice: String,
    cast: Vec<dub::CastRow>,
    lines: usize,
    done: usize,
    /// Ký tự cần đọc của những câu chưa có tiếng, chia theo loại giọng (để ước tính chi phí)
    chars_google: usize,
    chars_eleven: usize,
    chars_local: usize,
    chars_server: usize,
    running: bool,
    /// "renpy" | "rpg" | "": để giao diện biết tuỳ chọn nào có tác dụng với game này
    engine: &'static str,
    default_style: dub::Style,
    mix: dub::Mix,
    /// Từ điển cách đọc, mỗi dòng "chữ = đọc là"
    says: String,
    /// Số câu đang chỉnh riêng
    custom_lines: usize,
    /// Bỏ qua câu có ít hơn chừng này chữ (0 = không bỏ)
    skip_short: u8,
    /// Các cảnh (file có lời thoại) theo thứ tự trong game
    scenes: Vec<dub::Scene>,
    /// Ghép tiếng gốc: có khi game phát tiếng thoại từ file tiếng có sẵn và Studio đã đọc được các đoạn tiếng đó
    vmap: Option<loc::voicemap::Stats>,
    /// Game thay tiếng gốc (Unreal): lồng tiếng bằng cách thay từng đoạn tiếng gốc đã ghép với câu thoại
    swap: bool,
}

#[derive(Serialize)]
pub struct VoiceOpt {
    id: String,
    name: String,
    /// "google" | "eleven" | "local" | "server"
    group: &'static str,
    gender: Option<Gender>,
    /// Giọng server giọng riêng làm ở Xưởng giọng: mine | consented | game (game = chỉ dùng nội bộ)
    #[serde(skip_serializing_if = "String::is_empty")]
    rights: String,
}

pub(crate) fn audio_dir(id: &str) -> PathBuf {
    dub::audio_dir(&loc::projects_dir(), id)
}

fn dub_info(app: &AppHandle) -> Result<DubInfo, String> {
    with(app, |p, s| {
        let lines = dub::lines(p);
        let todo: Vec<&dub::Line> = lines.iter().filter(|l| !s.voice_have.contains(&l.file)).collect();
        let chars = |pre: &str| todo.iter().filter(|l| if pre.is_empty() { l.voice == dub::GOOGLE } else { l.voice.starts_with(pre) }).map(|l| l.text.chars().count()).sum();
        Ok(DubInfo {
            supported: dub::supported(p.kind),
            include: p.dub.include,
            default_voice: if p.dub.default_voice.is_empty() { dub::GOOGLE.into() } else { p.dub.default_voice.clone() },
            cast: if p.kind == loc::EngineKind::Unreal { loc::voicemap::cast(p, &audio_dir(&p.id).join(loc::unreal_voice::SWAP_DIR)) } else { dub::cast(p, &s.voice_have) },
            lines: lines.len(),
            done: lines.len() - todo.len(),
            chars_google: chars(""),
            chars_eleven: chars("el:"),
            chars_local: chars("ai:"),
            chars_server: chars(voiceserver::PREFIX),
            running: s.dubbing,
            engine: match p.kind {
                loc::EngineKind::Renpy => "renpy",
                loc::EngineKind::RpgMv | loc::EngineKind::RpgMz => "rpg",
                _ => "",
            },
            default_style: p.dub.default_style.clone(),
            mix: p.dub.mix.clone(),
            says: p.dub.says.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join("\n"),
            custom_lines: p.dub.lines.len(),
            skip_short: p.dub.skip_short,
            scenes: dub::scenes(p, &s.voice_have),
            vmap: (!p.dub.voicemap.clips.is_empty()).then(|| loc::voicemap::stats(p)),
            swap: p.kind == loc::EngineKind::Unreal,
        })
    })
}

#[tauri::command]
pub fn loc_dub_info(app: AppHandle) -> Result<DubInfo, String> {
    dub_info(&app)
}

/// Các giọng chọn được: Google luôn có; ElevenLabs khi đã nhập key; AI máy này khi backend đang chạy
#[tauri::command]
pub async fn loc_dub_voices(app: AppHandle) -> Result<Vec<VoiceOpt>, String> {
    let c = cfg(&app);
    let http = app.state::<AppState>().http.clone();
    let mut out = vec![VoiceOpt { id: dub::GOOGLE.into(), name: "Google (miễn phí, một giọng nữ)".into(), group: "google", gender: Some(Gender::Female), rights: String::new() }];
    let key = c.dub.elevenlabs_api_key.trim().to_string();
    if !key.is_empty() {
        let engine = VoiceEngine::ElevenLabs { api_key: key, model: c.dub.elevenlabs_model.clone() };
        match engine.list_voices(&http).await {
            Ok(list) => out.extend(list.into_iter().map(|v| VoiceOpt { id: format!("el:{}", v.voice_id), name: v.name, group: "eleven", gender: Some(v.gender), rights: String::new() })),
            Err(e) => log::warn!("Lồng tiếng: không lấy được danh sách giọng ElevenLabs: {e}"),
        }
    }
    let url = c.backend.url.trim().trim_end_matches('/').to_string();
    if !url.is_empty() {
        // Backend tắt thì thôi, không báo lỗi
        if let Ok(Ok(list)) = tokio::time::timeout(std::time::Duration::from_secs(2), VoiceEngine::Backend { url }.list_voices(&http)).await {
            out.extend(list.into_iter().map(|v| VoiceOpt { id: format!("ai:{}", v.voice_id), name: v.name, group: "local", gender: Some(v.gender), rights: String::new() }));
        }
    }
    let url = voiceserver::base(&c.dub.server_url);
    if !url.is_empty() {
        match tokio::time::timeout(std::time::Duration::from_secs(10), voiceserver::voices(&http, &url, &c.dub.server_token)).await {
            Ok(Ok(list)) => out.extend({ crate::locvlab::remember_internal(&app, &list); voiceserver::choices(&list) }.into_iter().map(|v| VoiceOpt {
                gender: match v.gender.as_str() {
                    "male" => Some(Gender::Male),
                    "female" => Some(Gender::Female),
                    _ => None,
                },
                id: v.id,
                name: v.name,
                group: "server",
                rights: v.rights,
            })),
            Ok(Err(e)) => log::warn!("Lồng tiếng: không lấy được giọng của server giọng riêng: {e}"),
            Err(_) => log::warn!("Lồng tiếng: server giọng riêng không trả lời"),
        }
    }
    Ok(out)
}

/// Gán giọng. `speaker` = None: giọng mặc định của dự án. `voice` rỗng: quay về giọng mặc định.
#[tauri::command]
pub fn loc_dub_set(app: AppHandle, speaker: Option<String>, voice: String) -> Result<DubInfo, String> {
    with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước khi đổi giọng".into());
        }
        match speaker {
            None => p.dub.default_voice = if voice == dub::OFF { String::new() } else { voice },
            Some(sp) if voice.is_empty() => {
                p.dub.voices.remove(&sp);
            }
            Some(sp) => {
                p.dub.voices.insert(sp, voice);
            }
        }
        save(p)
    })?;
    emit_info(&app);
    dub_info(&app)
}

#[tauri::command]
pub fn loc_dub_include(app: AppHandle, on: bool) -> Result<Info, String> {
    with(&app, |p, s| {
        p.dub.include = on;
        save(p)?;
        Ok(info(p, s))
    })
}

/// Đọc một câu bằng giọng, sắc thái và tốc độ của nó, trả về MP3
pub(crate) async fn synth(http: &reqwest::Client, c: &Config, l: &dub::Line) -> Result<Vec<u8>, String> {
    let (voice, text, lang) = (l.voice.as_str(), l.text.as_str(), c.tts.lang.as_str());
    if voice.starts_with(loc::recording::REC) {
        return Err("Câu này dùng bản thu ở Phòng thu, không đọc bằng giọng máy".into());
    }
    if voice.starts_with(loc::desk::MIX) {
        return Err("Câu này đã chỉnh ở Bàn chỉnh âm".into());
    }
    if voice.starts_with(loc::direct::DIR) {
        return Err("Câu này đọc theo Chỉ đạo giọng AI".into());
    }
    let audio = if let Some(id) = voice.strip_prefix("el:") {
        let key = c.dub.elevenlabs_api_key.trim();
        if key.is_empty() {
            return Err("Chưa nhập API key ElevenLabs (trang Giọng đọc)".into());
        }
        VoiceEngine::ElevenLabs { api_key: key.to_string(), model: c.dub.elevenlabs_model.clone() }.speak_with(http, id, text, lang, &l.tone, l.speed).await
    } else if let Some(id) = voice.strip_prefix(voiceserver::PREFIX) {
        let url = voiceserver::base(&c.dub.server_url);
        if url.is_empty() {
            return Err("Chưa nhập địa chỉ server giọng riêng (trang Giọng đọc)".into());
        }
        // Mỗi file tiếng một seed riêng: tạo lại (đổi lượt) ra bản đọc khác, cùng file thì đọc lại y hệt
        let seed = Some((dub::fnv64(&l.file) & 0x7fff_ffff) as u32);
        let tune = c.dub.tune.get(voiceserver::split(id).0).copied().unwrap_or_default();
        let speed = if l.speed > 0.0 { l.speed } else { 1.0 } * tune.speed;
        voiceserver::speak(http, &url, &c.dub.server_token, id, text, &voiceserver::SpeakOpts { speed, pitch: tune.pitch, seed }).await
    } else if let Some(id) = voice.strip_prefix("ai:") {
        VoiceEngine::Backend { url: c.backend.url.trim().trim_end_matches('/').to_string() }.speak_with(http, id, text, lang, &l.tone, l.speed).await
    } else {
        google_tts(http, text, lang).await
    }
    .map_err(|e| e.to_string())?;
    if audio.len() < 200 {
        return Err("Dịch vụ giọng đọc trả về âm thanh rỗng".into());
    }
    Ok(audio)
}

/// Tiếng của một câu: câu dùng bản thu ở Phòng thu thì dựng từ bản thu, còn lại thì đọc bằng giọng đã chọn
pub(crate) async fn render(http: &reqwest::Client, c: &Config, id: &str, l: &dub::Line) -> Result<Vec<u8>, String> {
    match loc::recording::spec_of(&l.voice) {
        Some(spec) => crate::locrec::process(http, c, &audio_dir(id), &spec, &l.text).await,
        None if l.voice.starts_with(loc::desk::MIX) => {
            let spec = loc::desk::spec_of(&l.voice).ok_or("Chỉnh sửa ở Bàn chỉnh âm hỏng")?;
            crate::locdesk::mix(http, c, id, &spec, l.i).await
        }
        None => match loc::direct::spec_of(&l.voice) {
            Some(spec) => crate::locdirect::speak(http, c, &spec).await,
            None => synth(http, c, l).await,
        },
    }
}

/// Ghi nhận một file tiếng đã có trong thư mục tiếng của dự án đang mở
pub(crate) fn remember(app: &AppHandle, id: &str, file: &str) {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    if s.project().is_some_and(|p| p.id == id) && audio_dir(id).join(file).exists() {
        s.voice_have.insert(file.to_string());
    }
}

/// Lưu file tiếng và ghi nhận là đã có
fn store(app: &AppHandle, id: &str, file: &str, audio: &[u8]) -> Result<(), String> {
    let dir = audio_dir(id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục tiếng: {e}"))?;
    let tmp = dir.join(format!("{file}.tmp"));
    std::fs::write(&tmp, audio).and_then(|_| std::fs::rename(&tmp, dir.join(file))).map_err(|e| format!("Không lưu được file tiếng: {e}"))?;
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    if s.project().is_some_and(|p| p.id == id) {
        s.voice_have.insert(file.to_string());
    }
    Ok(())
}

/// Các câu sẽ được tạo tiếng: câu thoại đã dịch chưa có tiếng, lọc theo cảnh và nhân vật. Câu đọc giống hệt nhau chỉ tính một lần.
fn todo_lines(p: &loc::Project, have: &std::collections::HashSet<String>, file: Option<&str>, speaker: Option<&str>) -> Vec<dub::Line> {
    let mut seen = std::collections::HashSet::new();
    dub::lines(p)
        .into_iter()
        .filter(|l| {
            let u = &p.units[l.i];
            file.is_none_or(|f| u.file == f) && speaker.is_none_or(|sp| loc::casting::who(p, u).speaker == sp) && !have.contains(&l.file) && seen.insert(l.file.clone())
        })
        .collect()
}

/// Ước tính trước khi tạo tiếng
#[derive(Serialize)]
pub struct DubTodo {
    lines: usize,
    chars_google: usize,
    chars_eleven: usize,
    chars_local: usize,
    chars_server: usize,
    /// Lý do chưa chạy được ("" = chạy được)
    problem: String,
}

/// Kết quả lần tạo tiếng gần nhất của dự án đang mở (None nếu chưa chạy lần nào từ lúc mở Studio)
#[derive(Serialize)]
pub struct DubLast {
    made: usize,
    failed: usize,
    stopped: bool,
    error: String,
}

pub(crate) fn dub_last(app: &AppHandle) -> Option<DubLast> {
    let st = app.state::<AppState>();
    let s = st.loc.lock().unwrap();
    let open = s.project().map(|p| p.id.clone())?;
    s.dub_last.as_ref().filter(|l| l.0 == open).map(|l| DubLast { made: l.1, failed: l.2, stopped: l.3, error: l.4.clone() })
}

/// Bấm tạo tiếng (cả game, một cảnh hoặc một nhân vật) thì sẽ tạo bao nhiêu câu, bao nhiêu ký tự theo từng loại giọng. Không tạo gì.
#[tauri::command]
pub fn loc_dub_plan(app: AppHandle, file: Option<String>, speaker: Option<String>) -> Result<DubTodo, String> {
    let c = cfg(&app);
    with(&app, |p, s| {
        let todo = if dub::supported(p.kind) { todo_lines(p, &dub::existing(&audio_dir(&p.id)), file.as_deref(), speaker.as_deref()) } else { vec![] };
        let chars = |pre: &str| todo.iter().filter(|l| if pre.is_empty() { l.voice == dub::GOOGLE } else { l.voice.starts_with(pre) }).map(|l| l.text.chars().count()).sum::<usize>();
        let (chars_google, chars_eleven, chars_local, chars_server) = (chars(""), chars("el:"), chars("ai:"), chars(voiceserver::PREFIX));
        let problem = if !dub::supported(p.kind) {
            "Loại game này chưa chèn được tiếng vào game"
        } else if s.dubbing {
            "Đang tạo tiếng rồi"
        } else if chars_eleven > 0 && c.dub.elevenlabs_api_key.trim().is_empty() {
            "Có nhân vật dùng giọng ElevenLabs nhưng chưa nhập API key (trang Giọng đọc ở màn hình chính)"
        } else {
            ""
        };
        Ok(DubTodo { lines: todo.len(), chars_google, chars_eleven, chars_local, chars_server, problem: problem.into() })
    })
}

/// Tạo tiếng cho mọi câu thoại chưa có tiếng, hoặc chỉ của một cảnh (`file`), một nhân vật (`speaker`). Chạy nền; tiến độ qua sự kiện `loc-info`, kết thúc qua `loc-dub-done`.
#[tauri::command]
pub fn loc_dub_start(app: AppHandle, file: Option<String>, speaker: Option<String>) -> Result<(), String> {
    let c = cfg(&app);
    let st = app.state::<AppState>();
    let http = st.http.clone();
    let (todo, id, cancel) = {
        let mut s = st.loc.lock().unwrap();
        if s.dubbing {
            return Err("Đang tạo tiếng rồi".into());
        }
        let p = s.project().ok_or("Chưa mở dự án Việt hoá nào")?;
        if !dub::supported(p.kind) {
            return Err("Loại game này chưa chèn được tiếng vào game".into());
        }
        let id = p.id.clone();
        // Dọn tiếng của câu đã sửa hoặc đã đổi giọng
        dub::prune(p, &audio_dir(&id));
        let have = dub::existing(&audio_dir(&id));
        let todo = todo_lines(p, &have, file.as_deref(), speaker.as_deref());
        s.voice_have = have;
        if todo.is_empty() {
            return Err(if file.is_some() || speaker.is_some() { "Các câu này đều có tiếng rồi" } else { "Mọi câu thoại đã dịch đều có tiếng rồi" }.into());
        }
        if todo.iter().any(|l| l.voice.starts_with("el:")) && c.dub.elevenlabs_api_key.trim().is_empty() {
            return Err("Có nhân vật dùng giọng ElevenLabs nhưng chưa nhập API key (trang Giọng đọc ở màn hình chính)".into());
        }
        if todo.iter().any(|x| x.voice.starts_with(gentrans_core::voiceserver::PREFIX)) && gentrans_core::voiceserver::base(&c.dub.server_url).is_empty() {
            return Err("Có nhân vật dùng giọng server giọng riêng nhưng chưa nhập địa chỉ server (trang Giọng đọc ở màn hình chính)".into());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        s.dub_cancel = cancel.clone();
        s.dubbing = true;
        (todo, id, cancel)
    };
    log::info!("Lồng tiếng {id}: tạo {} câu", todo.len());
    emit_info(&app);
    let a = app.clone();
    rt().spawn(async move {
        let (mut made, mut failed, mut streak, mut error) = (0usize, 0usize, 0usize, String::new());
        // Câu giọng Google đi lần lượt; các giọng khác đi theo nhóm song song
        let (google, other): (Vec<dub::Line>, Vec<dub::Line>) = todo.into_iter().partition(|l| l.voice == dub::GOOGLE);
        let groups = other.chunks(PARALLEL).map(<[dub::Line]>::to_vec).chain(google.into_iter().map(|l| vec![l]));
        for group in groups {
            if cancel.load(Ordering::Relaxed) || streak >= 3 {
                break;
            }
            let slow = group[0].voice == dub::GOOGLE;
            let results = futures_util::future::join_all(group.iter().map(|l| render(&http, &c, &id, l))).await;
            for (l, r) in group.iter().zip(results) {
                match r.and_then(|audio| store(&a, &id, &l.file, &audio)) {
                    Ok(()) => {
                        made += 1;
                        streak = 0;
                    }
                    Err(e) => {
                        failed += 1;
                        streak += 1;
                        error = e;
                    }
                }
            }
            emit_info(&a);
            if slow {
                tokio::time::sleep(std::time::Duration::from_millis(GOOGLE_GAP_MS)).await;
            }
        }
        let stopped = cancel.load(Ordering::Relaxed);
        {
            let st = a.state::<AppState>();
            let mut s = st.loc.lock().unwrap();
            s.dubbing = false;
            s.dub_last = Some((id.clone(), made, failed, stopped, if failed > 0 { error.clone() } else { String::new() }));
        }
        emit_info(&a);
        if failed > 0 {
            log::warn!("Lồng tiếng {id}: {failed} câu lỗi, lỗi cuối: {error}");
        }
        let _ = a.emit("loc-dub-done", serde_json::json!({ "made": made, "failed": failed, "stopped": stopped, "error": if failed > 0 { error } else { String::new() } }));
    });
    Ok(())
}

#[tauri::command]
pub fn loc_dub_stop(app: AppHandle) {
    app.state::<AppState>().loc.lock().unwrap().dub_cancel.store(true, Ordering::Relaxed);
}

/// Nghe một câu: có tiếng rồi thì trả luôn, chưa có thì tạo. Trả về địa chỉ `data:` để giao diện phát.
#[tauri::command]
pub async fn loc_dub_play(app: AppHandle, i: usize) -> Result<String, String> {
    let c = cfg(&app);
    let (id, line) = with(&app, |p, _| Ok((p.id.clone(), dub::line(p, i).ok_or("Câu này không lồng tiếng (chưa dịch, không phải lời thoại, hoặc nhân vật đang tắt tiếng)")?)))?;
    let path = audio_dir(&id).join(&line.file);
    let audio = match std::fs::read(&path) {
        Ok(a) => a,
        Err(_) => {
            let http = app.state::<AppState>().http.clone();
            let audio = render(&http, &c, &id, &line).await?;
            store(&app, &id, &line.file, &audio)?;
            emit_info(&app);
            audio
        }
    };
    Ok(format!("data:audio/mpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(audio)))
}

/// Xoá hết tiếng đã tạo của dự án đang mở (để tạo lại từ đầu)
#[tauri::command]
pub fn loc_dub_clear(app: AppHandle) -> Result<DubInfo, String> {
    {
        let st = app.state::<AppState>();
        let mut s = st.loc.lock().unwrap();
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước".into());
        }
        let id = s.project().ok_or("Chưa mở dự án Việt hoá nào")?.id.clone();
        let dir = audio_dir(&id);
        for name in dub::existing(&dir) {
            let _ = std::fs::remove_file(dir.join(&name));
            loc::wave::forget(&dir, &name);
        }
        s.voice_have.clear();
    }
    emit_info(&app);
    dub_info(&app)
}

fn idle(s: &crate::locapp::LocState) -> Result<(), String> {
    if s.dubbing {
        Err("Đang tạo tiếng, bấm Dừng trước khi chỉnh".into())
    } else {
        Ok(())
    }
}

/// Cách đọc (sắc thái, tốc độ, âm lượng). `speaker` = None: mặc định của dự án.
#[tauri::command]
pub fn loc_dub_style(app: AppHandle, speaker: Option<String>, tone: String, speed: f32, volume: u8) -> Result<DubInfo, String> {
    with(&app, |p, s| {
        idle(s)?;
        let style = dub::Style { tone: if dub::TONES.contains(&tone.as_str()) { tone } else { String::new() }, speed: dub::clamp_speed(speed), volume: volume.clamp(10, 100) };
        match speaker {
            None => p.dub.default_style = style,
            Some(sp) if style == p.dub.default_style => {
                p.dub.styles.remove(&sp);
            }
            Some(sp) => {
                p.dub.styles.insert(sp, style);
            }
        }
        save(p)
    })?;
    emit_info(&app);
    dub_info(&app)
}

/// Cách phát tiếng trong game
#[tauri::command]
pub fn loc_dub_mix(app: AppHandle, volume: u8, duck: u8, keep_original: bool, cut: bool) -> Result<DubInfo, String> {
    with(&app, |p, _| {
        p.dub.mix = dub::Mix { volume: volume.clamp(10, 100), duck: duck.min(90), keep_original, cut };
        save(p)
    })?;
    dub_info(&app)
}

/// Từ điển cách đọc: mỗi dòng "chữ = đọc là"
#[tauri::command]
pub fn loc_dub_says(app: AppHandle, text: String) -> Result<DubInfo, String> {
    with(&app, |p, s| {
        idle(s)?;
        p.dub.says = text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).filter(|(k, v)| !k.is_empty() && !v.is_empty()).collect();
        save(p)
    })?;
    emit_info(&app);
    dub_info(&app)
}

/// Quy tắc bỏ qua câu ngắn (tiếng kêu, tiếng thở): câu ít hơn `short` chữ thì không lồng tiếng
#[tauri::command]
pub fn loc_dub_skip(app: AppHandle, short: u8) -> Result<DubInfo, String> {
    with(&app, |p, s| {
        idle(s)?;
        p.dub.skip_short = short.min(20);
        save(p)
    })?;
    emit_info(&app);
    dub_info(&app)
}

/// Một câu trên timeline: thông tin câu, độ dài và hình sóng của tiếng
#[derive(Serialize)]
pub struct ClipInfo {
    #[serde(flatten)]
    clip: dub::Clip,
    /// Độ dài, mili giây. Câu chưa có tiếng: ước lượng theo số chữ
    ms: u32,
    /// Độ dài là ước lượng (chưa có tiếng)
    est: bool,
    /// Đỉnh âm lượng theo thời gian, 0 đến 255 (rỗng nếu chưa có tiếng)
    peaks: Vec<u8>,
}

/// Timeline của một cảnh: các câu thoại theo thứ tự, kèm độ dài và sóng âm
#[tauri::command]
pub async fn loc_dub_timeline(app: AppHandle, file: String) -> Result<Vec<ClipInfo>, String> {
    let (id, clips) = with(&app, |p, s| Ok((p.id.clone(), dub::timeline(p, &file, &s.voice_have))))?;
    // Giải mã file tiếng ngoài khoá dự án: cảnh dài lần đầu mở mất vài giây
    tauri::async_runtime::spawn_blocking(move || {
        let dir = audio_dir(&id);
        clips
            .into_iter()
            .map(|clip| {
                let wave = if clip.state == dub::CLIP_READY { loc::wave::load(&dir, &clip.file) } else { None };
                match wave {
                    Some(w) => ClipInfo { clip, ms: w.ms.max(200), est: false, peaks: w.peaks },
                    None => {
                        let ms = loc::wave::estimate_ms(if clip.dst.is_empty() { &clip.src } else { &clip.dst });
                        ClipInfo { clip, ms, est: true, peaks: vec![] }
                    }
                }
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Tiếng đã tạo của một câu để phát trên timeline. None nếu câu chưa có tiếng (không tự tạo).
#[tauri::command]
pub fn loc_dub_audio(app: AppHandle, i: usize) -> Result<Option<String>, String> {
    let (id, line) = with(&app, |p, _| Ok((p.id.clone(), dub::line(p, i))))?;
    Ok(line.and_then(|l| std::fs::read(audio_dir(&id).join(l.file)).ok()).map(|a| format!("data:audio/mpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(a))))
}

/// Phần lồng tiếng của một câu, cho khung câu đang chọn
#[derive(Serialize)]
pub struct LineDub {
    /// Câu này là lời thoại lồng tiếng được
    speak: bool,
    opt: dub::LineOpt,
    /// Chữ sẽ đọc (đã bỏ mã của game, đã áp từ điển cách đọc và chữ đọc riêng)
    text: String,
    /// Giọng sẽ đọc ("" nếu câu đang tắt tiếng)
    voice: String,
    has: bool,
}

fn line_dub(p: &loc::Project, s: &crate::locapp::LocState, i: usize) -> Result<LineDub, String> {
    let u = p.units.get(i).ok_or("Không thấy câu này")?;
    let l = dub::line(p, i);
    Ok(LineDub {
        speak: dub::supported(p.kind) && dub::is_dialogue(p.kind, u) && !u.dst.is_empty(),
        opt: p.dub.lines.get(&dub::unit_id(u)).cloned().unwrap_or_default(),
        text: l.as_ref().map(|l| l.text.clone()).unwrap_or_default(),
        voice: l.as_ref().map(|l| l.voice.clone()).unwrap_or_default(),
        has: l.is_some_and(|l| s.voice_have.contains(&l.file)),
    })
}

#[tauri::command]
pub fn loc_dub_line(app: AppHandle, i: usize) -> Result<LineDub, String> {
    with(&app, |p, s| line_dub(p, s, i))
}

/// Chỉnh riêng một câu: giọng, chữ đọc, sắc thái. Để rỗng hết là bỏ chỉnh riêng.
#[tauri::command]
pub fn loc_dub_line_set(app: AppHandle, i: usize, voice: String, text: String, tone: String) -> Result<LineDub, String> {
    let r = with(&app, |p, s| {
        idle(s)?;
        let id = dub::unit_id(p.units.get(i).ok_or("Không thấy câu này")?);
        let take = p.dub.lines.get(&id).map_or(0, |o| o.take);
        let opt = dub::LineOpt { voice, text: text.trim().to_string(), tone: if dub::TONES.contains(&tone.as_str()) { tone } else { String::new() }, take };
        if opt.is_empty() {
            p.dub.lines.remove(&id);
        } else {
            p.dub.lines.insert(id, opt);
        }
        save(p)?;
        line_dub(p, s, i)
    })?;
    emit_info(&app);
    Ok(r)
}

/// Tạo lại tiếng của một câu (lấy bản đọc khác) rồi trả về để nghe
#[tauri::command]
pub async fn loc_dub_retake(app: AppHandle, i: usize) -> Result<String, String> {
    let c = cfg(&app);
    let (id, line, old_file) = with(&app, |p, s| {
        idle(s)?;
        let uid = dub::unit_id(p.units.get(i).ok_or("Không thấy câu này")?);
        let old = dub::line(p, i).ok_or("Câu này không lồng tiếng")?;
        let base = dub::spoken_base(p, i).ok_or("Câu này không lồng tiếng")?;
        if loc::recording::spec_of(&base.voice).is_some() {
            return Err("Câu này dùng bản thu ở Phòng thu: thu lại hoặc chọn lần thu khác ở đó".into());
        }
        if loc::direct::spec_of(&base.voice).is_some() {
            return Err("Câu này đọc theo Chỉ đạo giọng AI: tạo bản mới và chọn bản ở đó".into());
        }
        if base.voice == dub::GOOGLE {
            return Err("Giọng Google luôn đọc giống nhau, tạo lại không khác đi. Hãy đổi giọng hoặc sửa chữ đọc.".into());
        }
        p.dub.lines.entry(uid).or_default().take += 1;
        save(p)?;
        // Bỏ bản đọc cũ nếu không còn câu nào dùng
        let now = dub::line(p, i).ok_or("Câu này không lồng tiếng")?;
        if !dub::lines(p).iter().any(|l| l.file == old.file) {
            let _ = std::fs::remove_file(audio_dir(&p.id).join(&old.file));
            loc::wave::forget(&audio_dir(&p.id), &old.file);
        }
        Ok((p.id.clone(), now, old.file))
    })?;
    if !audio_dir(&id).join(&old_file).exists() {
        app.state::<AppState>().loc.lock().unwrap().voice_have.remove(&old_file);
    }
    let http = app.state::<AppState>().http.clone();
    // Câu đã chỉnh ở Bàn chỉnh âm: đọc lại tiếng gốc rồi áp lại các chỉnh sửa
    let audio = render(&http, &c, &id, &line).await?;
    store(&app, &id, &line.file, &audio)?;
    emit_info(&app);
    Ok(format!("data:audio/mpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(audio)))
}

/// Nghe thử một giọng với một câu bất kỳ (trang Giọng đọc, bước tạo dự án). Trả về địa chỉ `data:`.
#[tauri::command]
pub async fn voice_preview(app: AppHandle, voice: String, text: String) -> Result<String, String> {
    let c = app.state::<AppState>().cfg.lock().unwrap().clone();
    let http = app.state::<AppState>().http.clone();
    let text = if text.trim().is_empty() { "Xin chào, đây là giọng đọc trong Genstream Studio.".to_string() } else { text.trim().chars().take(300).collect() };
    let line = dub::Line { i: 0, voice, text, file: String::new(), tone: String::new(), speed: 1.0, rate: 1.0, volume: 100 };
    let audio = rt().spawn(async move { synth(&http, &c, &line).await }).await.map_err(|e| e.to_string())??;
    Ok(format!("data:audio/mpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(audio)))
}

/// Trạng thái kết nối server giọng riêng
#[derive(Serialize)]
pub struct ServerState {
    /// Đã nhập địa chỉ chưa
    set: bool,
    /// Đã nhập khoá chưa (không trả khoá ra)
    has_token: bool,
    url: String,
    ok: bool,
    version: String,
    /// Model đọc giọng đã nạp
    tts: bool,
    /// Số giọng đọc được (giọng xưởng mỗi cách đọc tính một)
    voices: usize,
    /// Số giọng của Xưởng giọng
    lab: usize,
    error: String,
}

async fn server_state(http: &reqwest::Client, url: &str, token: &str) -> ServerState {
    let url = voiceserver::base(url);
    let mut st = ServerState { set: !url.is_empty(), has_token: !token.trim().is_empty(), url: url.clone(), ok: false, version: String::new(), tts: false, voices: 0, lab: 0, error: String::new() };
    if url.is_empty() {
        return st;
    }
    match voiceserver::health(http, &url).await {
        Ok(h) => {
            st.version = h.version;
            st.tts = h.tts;
        }
        Err(e) => {
            st.error = format!("Không kết nối được: {e}");
            return st;
        }
    }
    match voiceserver::voices(http, &url, token).await {
        Ok(list) => {
            st.lab = list.iter().filter(|v| v.kind == "lab").count();
            st.voices = voiceserver::choices(&list).len();
            st.ok = st.tts;
            if !st.tts {
                st.error = "Server đang chạy nhưng model đọc giọng chưa nạp xong".into();
            }
        }
        Err(e) => st.error = e.to_string(),
    }
    st
}

/// Kiểm tra server giọng riêng với địa chỉ và khoá đang lưu
#[tauri::command]
pub async fn voice_server_check(app: AppHandle) -> Result<ServerState, String> {
    let c = cfg(&app);
    let http = app.state::<AppState>().http.clone();
    Ok(rt().spawn(async move { server_state(&http, &c.dub.server_url, &c.dub.server_token).await }).await.map_err(|e| e.to_string())?)
}

/// Lưu địa chỉ và khoá server giọng riêng (chỉ trong config.json trên máy) rồi kiểm tra. `token` = None: giữ khoá cũ.
#[tauri::command]
pub async fn voice_server_set(app: AppHandle, url: String, token: Option<String>) -> Result<ServerState, String> {
    let url = voiceserver::base(&url);
    if !url.is_empty() && !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Địa chỉ server phải bắt đầu bằng http:// hoặc https://".into());
    }
    let c = {
        let st = app.state::<AppState>();
        let mut c = st.cfg.lock().unwrap();
        c.dub.server_url = url;
        if let Some(t) = token {
            c.dub.server_token = t.trim().to_string();
        }
        c.save().map_err(|e| format!("Không lưu được cài đặt: {e}"))?;
        c.clone()
    };
    let _ = app.emit("config-changed", c.clone());
    let http = app.state::<AppState>().http.clone();
    Ok(rt().spawn(async move { server_state(&http, &c.dub.server_url, &c.dub.server_token).await }).await.map_err(|e| e.to_string())?)
}
