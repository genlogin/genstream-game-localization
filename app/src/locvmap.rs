//! Ghép tiếng gốc: bảng đoạn tiếng gốc của game và câu thoại ứng với từng đoạn, hàng đoạn cần người xem.
//! Danh sách đoạn tiếng do phần đọc game của từng engine nạp vào (`loc_vmap_import`).

use crate::locapp::{cfg, emit_info, save, with};
use crate::{rt, AppState};
use base64::Engine as _;
use gentrans_core::loc::{self, casting, dub, voicemap, Project};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

const PAGE: usize = 200;

/// Câu thoại đã ghép hoặc đang được gợi ý cho một đoạn tiếng
#[derive(Serialize)]
pub struct VLine {
    i: usize,
    key: String,
    speaker: String,
    src: String,
    dst: String,
}

#[derive(Serialize)]
pub struct VRow {
    /// Số thứ tự đoạn tiếng
    n: usize,
    id: String,
    name: String,
    ms: u32,
    codec: String,
    heard: String,
    /// "ok" | "review" | "none" | "skip"
    state: &'static str,
    /// "user" | "heard" | "order" | ""
    by: String,
    conf: u8,
    line: Option<VLine>,
    /// Các câu đọc tiếp trong cùng đoạn tiếng
    more: Vec<VLine>,
    /// Tiếng Việt thay cho đoạn này: "made" Studio đã tạo từ bảng ghép | "own" có sẵn file không qua bảng ghép |
    /// "todo" tạo được nhưng chưa tạo | "" chưa tạo được (chưa ghép chắc, câu chưa dịch)
    vi: &'static str,
}

/// Việc tạo tiếng Việt thay tiếng gốc
#[derive(Serialize, Default, Clone)]
pub struct Make {
    /// Số đoạn tạo được tiếng (đã ghép chắc với một câu đã dịch)
    jobs: usize,
    made: usize,
    /// Ký tự của những đoạn chưa có tiếng, chia theo loại giọng (để ước tính chi phí)
    chars_google: usize,
    chars_eleven: usize,
    chars_local: usize,
    chars_server: usize,
    running: bool,
}

#[derive(Serialize)]
pub struct VPage {
    total: usize,
    offset: usize,
    rows: Vec<VRow>,
    stats: voicemap::Stats,
    fit: voicemap::Fit,
    make: Make,
}

#[derive(Serialize)]
pub struct VCand {
    #[serde(flatten)]
    line: VLine,
    score: u8,
    why: Vec<String>,
}

#[derive(Serialize)]
pub struct VDetail {
    row: VRow,
    cands: Vec<VCand>,
    stats: voicemap::Stats,
    fit: voicemap::Fit,
    make: Make,
    /// Chữ sẽ đọc và giọng sẽ dùng cho đoạn này ("" nếu chưa tạo được tiếng)
    say: String,
    voice: String,
    /// Độ dài tiếng Việt đã tạo, mili giây (0 nếu chưa tạo)
    vi_ms: u32,
}

fn vline(p: &Project, i: usize) -> VLine {
    let u = &p.units[i];
    VLine { i, key: u.key.clone(), speaker: casting::who(p, u).speaker, src: u.src.clone(), dst: u.dst.clone() }
}

/// Thư mục chứa tiếng Việt thay cho tiếng gốc của dự án
fn swap_dir(id: &str) -> PathBuf {
    dub::audio_dir(&loc::projects_dir(), id).join(loc::unreal_voice::SWAP_DIR)
}

/// Dữ liệu dùng chung khi dựng nhiều dòng của bảng ghép
struct Ctx {
    by_id: HashMap<String, usize>,
    jobs: HashMap<usize, voicemap::Job>,
    made: BTreeMap<String, String>,
    dir: PathBuf,
    running: bool,
}

impl Ctx {
    fn new(p: &Project, running: bool) -> Self {
        let dir = swap_dir(&p.id);
        Ctx { by_id: p.units.iter().enumerate().map(|(i, u)| (dub::unit_id(u), i)).collect(), jobs: voicemap::jobs(p).into_iter().map(|j| (j.n, j)).collect(), made: voicemap::made(&dir), dir, running }
    }

    fn is_made(&self, n: usize) -> bool {
        self.jobs.get(&n).is_some_and(|j| voicemap::is_made(&self.dir, &self.made, j))
    }

    fn make(&self) -> Make {
        let todo: Vec<&voicemap::Job> = self.jobs.values().filter(|j| !voicemap::is_made(&self.dir, &self.made, j)).collect();
        let chars = |pre: &str| todo.iter().filter(|j| if pre.is_empty() { j.line.voice == dub::GOOGLE } else { j.line.voice.starts_with(pre) }).map(|j| j.line.text.chars().count()).sum();
        Make { jobs: self.jobs.len(), made: self.jobs.len() - todo.len(), chars_google: chars(""), chars_eleven: chars("el:"), chars_local: chars("ai:"), chars_server: chars(gentrans_core::voiceserver::PREFIX), running: self.running }
    }
}

fn vrow(p: &Project, x: &Ctx, n: usize) -> VRow {
    let c = &p.dub.voicemap.clips[n];
    let m = p.dub.voicemap.matches.get(&c.id);
    VRow {
        n,
        id: c.id.clone(),
        name: c.name.clone(),
        ms: c.ms,
        codec: c.codec.clone(),
        heard: c.heard.clone(),
        state: voicemap::state(m),
        by: m.map(|m| m.by.clone()).unwrap_or_default(),
        conf: m.map_or(0, |m| m.conf),
        line: m.and_then(|m| x.by_id.get(&m.line)).map(|i| vline(p, *i)),
        more: m.map(|m| m.more.iter().filter_map(|id| x.by_id.get(id)).map(|i| vline(p, *i)).collect()).unwrap_or_default(),
        vi: if x.is_made(n) {
            if x.jobs.get(&n).is_some_and(|j| x.made.contains_key(&j.target)) {
                "made"
            } else {
                "own"
            }
        } else if x.jobs.contains_key(&n) {
            "todo"
        } else {
            ""
        },
    }
}

/// Bảng ghép. `filter`: "all" | "ok" | "review" | "none" | "skip". `query`: tìm trong tên đoạn, chữ nghe ra, câu gốc, bản dịch, khoá.
#[tauri::command]
/// `order`: "game" xếp theo cốt truyện (hồi, khu, cảnh).
pub fn loc_vmap_rows(app: AppHandle, filter: String, query: String, offset: usize, order: Option<String>) -> Result<VPage, String> {
    with(&app, |p, s| {
        let x = Ctx::new(p, s.dubbing);
        let q = query.trim().to_lowercase();
        let hit = |r: &VRow| {
            q.is_empty()
                || r.name.to_lowercase().contains(&q)
                || r.heard.to_lowercase().contains(&q)
                || r.line.as_ref().is_some_and(|l| l.src.to_lowercase().contains(&q) || l.dst.to_lowercase().contains(&q) || l.key.to_lowercase().contains(&q))
        };
        let mut rows: Vec<VRow> = (0..p.dub.voicemap.clips.len()).map(|n| vrow(p, &x, n)).filter(|r| (filter == "all" || r.state == filter) && hit(r)).collect();
        if order.as_deref() == Some("game") {
            rows.sort_by_cached_key(|r| loc::voice_order::key(&r.name));
        }
        let total = rows.len();
        Ok(VPage { total, offset, rows: rows.into_iter().skip(offset).take(PAGE).collect(), stats: voicemap::stats(p), fit: p.dub.voicemap.fit, make: x.make() })
    })
}

/// Một đoạn tiếng kèm các câu ứng viên
#[tauri::command]
pub fn loc_vmap_detail(app: AppHandle, n: usize) -> Result<VDetail, String> {
    with(&app, |p, s| detail(p, n, s.dubbing))
}

fn detail(p: &Project, n: usize, running: bool) -> Result<VDetail, String> {
    if n >= p.dub.voicemap.clips.len() {
        return Err("Không thấy đoạn tiếng này".into());
    }
    let x = Ctx::new(p, running);
    let cands = voicemap::candidates(p, n, 5).into_iter().map(|c| VCand { line: vline(p, c.i), score: c.score, why: c.why }).collect();
    let job = x.jobs.get(&n);
    let vi_ms = if x.is_made(n) { job.and_then(|j| loc::wave::load(&x.dir, &format!("{}.mp3", j.target))).map_or(0, |w| w.ms) } else { 0 };
    Ok(VDetail {
        row: vrow(p, &x, n),
        cands,
        stats: voicemap::stats(p),
        fit: p.dub.voicemap.fit,
        make: x.make(),
        say: job.map(|j| j.line.text.clone()).unwrap_or_default(),
        voice: job.map(|j| j.line.voice.clone()).unwrap_or_default(),
        vi_ms,
    })
}

/// Ghép một đoạn với một câu (`line` = None: bỏ ghép)
#[tauri::command]
pub fn loc_vmap_set(app: AppHandle, n: usize, line: Option<usize>) -> Result<VDetail, String> {
    let r = with(&app, |p, s| {
        voicemap::set(p, n, line)?;
        save(p)?;
        detail(p, n, s.dubbing)
    })?;
    emit_info(&app);
    Ok(r)
}

/// Ghép một đoạn với một dãy câu đọc liền nhau (đoạn tiếng đọc mấy câu phụ đề một lượt)
#[tauri::command]
pub fn loc_vmap_run(app: AppHandle, n: usize, lines: Vec<usize>) -> Result<VDetail, String> {
    let r = with(&app, |p, s| {
        voicemap::set_run(p, n, &lines)?;
        save(p)?;
        detail(p, n, s.dubbing)
    })?;
    emit_info(&app);
    Ok(r)
}

/// Bỏ qua một đoạn (tiếng kêu, không có lời): giữ tiếng gốc. `on` = false: thôi bỏ qua.
#[tauri::command]
pub fn loc_vmap_skip(app: AppHandle, n: usize, on: bool) -> Result<VDetail, String> {
    let r = with(&app, |p, s| {
        voicemap::skip(p, n, on)?;
        save(p)?;
        detail(p, n, s.dubbing)
    })?;
    emit_info(&app);
    Ok(r)
}

#[derive(Serialize)]
pub struct VAuto {
    sure: usize,
    review: usize,
    stats: voicemap::Stats,
}

/// Tự ghép mọi đoạn chưa được người làm ghép hay bỏ qua, theo chữ nghe ra và thứ tự
#[tauri::command]
pub fn loc_vmap_auto(app: AppHandle) -> Result<VAuto, String> {
    let r = with(&app, |p, _| {
        if p.dub.voicemap.clips.is_empty() {
            return Err("Dự án chưa có đoạn tiếng gốc nào".into());
        }
        if voicemap::stats(p).heard == 0 {
            return Err("Chưa đoạn tiếng nào có chữ nghe ra, nên chưa tự ghép được. Bạn vẫn ghép tay được từng đoạn.".into());
        }
        let (sure, review) = voicemap::auto(p);
        save(p)?;
        Ok(VAuto { sure, review, stats: voicemap::stats(p) })
    })?;
    emit_info(&app);
    Ok(r)
}

/// Chốt mọi gợi ý có độ chắc từ `min` trở lên. Trả về số đoạn đã chốt.
#[tauri::command]
pub fn loc_vmap_confirm(app: AppHandle, min: u8) -> Result<usize, String> {
    let n = with(&app, |p, _| {
        let n = voicemap::confirm(p, min.max(50));
        save(p)?;
        Ok(n)
    })?;
    emit_info(&app);
    Ok(n)
}

/// Khi tiếng Việt dài hơn tiếng gốc: "faster" | "keep" | "shorten"
#[tauri::command]
pub fn loc_vmap_fit(app: AppHandle, fit: voicemap::Fit) -> Result<(), String> {
    with(&app, |p, _| {
        p.dub.voicemap.fit = fit;
        save(p)
    })
}

/// Nạp danh sách đoạn tiếng gốc (phần đọc game gọi). `replace`: bỏ các đoạn không còn trong danh sách.
/// Trả về số đoạn mới.
#[tauri::command]
pub fn loc_vmap_import(app: AppHandle, clips: Vec<voicemap::Clip>, replace: bool) -> Result<usize, String> {
    let n = with(&app, |p, _| {
        let n = voicemap::upsert(p, clips, replace);
        save(p)?;
        Ok(n)
    })?;
    emit_info(&app);
    Ok(n)
}

/// Ghi chữ nghe ra của các đoạn tiếng (mã đoạn -> chữ). Trả về số đoạn đã ghi.
#[tauri::command]
pub fn loc_vmap_heard(app: AppHandle, heard: BTreeMap<String, String>) -> Result<usize, String> {
    let n = with(&app, |p, _| {
        let n = voicemap::set_heard(p, &heard);
        save(p)?;
        Ok(n)
    })?;
    emit_info(&app);
    Ok(n)
}

/// Đọc lại các đoạn tiếng thoại gốc từ game (hiện có: game Unreal dùng Wwise). Kết quả ghép cũ được giữ.
/// Trả về (tổng số đoạn, số đoạn mới).
#[tauri::command]
pub async fn loc_vmap_scan(app: AppHandle) -> Result<(usize, usize), String> {
    let (kind, root, key) = with(&app, |p, _| Ok((p.kind, p.root.clone(), p.settings.pak_key.clone())))?;
    if kind != gentrans_core::loc::EngineKind::Unreal {
        return Err("Loại game này không phát tiếng thoại từ file tiếng có sẵn mà Studio đọc được. Ren'Py và RPG Maker lồng tiếng thẳng, không cần ghép.".into());
    }
    // Đọc luôn bảng thoại của game để biết ai nói câu nào (game không có bảng này thì trả về rỗng)
    let (events, speakers) = crate::rt()
        .spawn_blocking(move || (gentrans_core::loc::unreal_voice::events(&root, &key, gentrans_core::loc::unreal_voice::AUTO), gentrans_core::loc::unreal_voice::dialogue_speakers(&root, &key)))
        .await
        .map_err(|e| e.to_string())?;
    let events = events?;
    if events.is_empty() {
        return Err("Không thấy sự kiện thoại Wwise nào trong các gói của game.".into());
    }
    let clips: Vec<voicemap::Clip> = events.into_iter().map(|e| voicemap::Clip { id: e.bnk, target: e.name.clone(), name: e.name, ..Default::default() }).collect();
    let total = clips.len();
    let new = with(&app, |p, _| {
        let n = voicemap::upsert(p, clips, true);
        if !speakers.is_empty() {
            p.dub.game_speakers = speakers.into_iter().collect();
        }
        save(p)?;
        Ok(n)
    })?;
    emit_info(&app);
    Ok((total, new))
}

/// Lưu tiếng Việt của một đoạn và ghi vào sổ
pub(crate) fn store(id: &str, j: &voicemap::Job, audio: &[u8]) -> Result<(), String> {
    let dir = swap_dir(id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục tiếng: {e}"))?;
    let (name, tmp) = (format!("{}.mp3", j.target), dir.join(format!("{}.tmp", j.target)));
    std::fs::write(&tmp, audio).and_then(|_| std::fs::rename(&tmp, dir.join(&name))).map_err(|e| format!("Không lưu được file tiếng: {e}"))?;
    loc::wave::forget(&dir, &name);
    let mut m = voicemap::made(&dir);
    m.insert(j.target.clone(), j.line.file.clone());
    voicemap::save_made(&dir, &m)
}

/// Tạo tiếng Việt cho mọi đoạn tiếng gốc đã ghép chắc với một câu đã dịch mà chưa có tiếng (chạy nền, theo dõi qua
/// `loc-info`, xong thì phát `loc-dub-done`). Tiếng đã cũ (sửa bản dịch, đổi giọng, ghép câu khác) được dọn trước.
#[tauri::command]
pub fn loc_vmap_make(app: AppHandle) -> Result<(), String> {
    let c = cfg(&app);
    let st = app.state::<AppState>();
    let http = st.http.clone();
    let (todo, id, cancel) = {
        let mut s = st.loc.lock().unwrap();
        if s.dubbing {
            return Err("Đang tạo tiếng rồi".into());
        }
        let p = s.project().ok_or("Chưa mở dự án Việt hoá nào")?;
        let (id, dir) = (p.id.clone(), swap_dir(&p.id));
        voicemap::prune_made(p, &dir);
        let made = voicemap::made(&dir);
        let jobs = voicemap::jobs(p);
        if jobs.is_empty() {
            return Err("Chưa có đoạn tiếng gốc nào ghép chắc với một câu đã dịch. Ghép và dịch trước rồi mới tạo tiếng được.".into());
        }
        let mut todo: Vec<voicemap::Job> = jobs.into_iter().filter(|j| !voicemap::is_made(&dir, &made, j)).collect();
        // Tạo từ đầu game trở đi, để dừng giữa chừng thì phần đầu game đã có tiếng
        let names: HashMap<usize, String> = p.dub.voicemap.clips.iter().enumerate().map(|(n, c)| (n, c.name.clone())).collect();
        todo.sort_by_cached_key(|j| loc::voice_order::key(names.get(&j.n).map_or("", String::as_str)));
        if todo.is_empty() {
            return Err("Mọi đoạn đã ghép đều có tiếng Việt rồi".into());
        }
        if todo.iter().any(|j| j.line.voice.starts_with("el:")) && c.dub.elevenlabs_api_key.trim().is_empty() {
            return Err("Có nhân vật dùng giọng ElevenLabs nhưng chưa nhập API key (trang Giọng đọc ở màn hình chính)".into());
        }
        if todo.iter().any(|x| x.line.voice.starts_with(gentrans_core::voiceserver::PREFIX)) && gentrans_core::voiceserver::base(&c.dub.server_url).is_empty() {
            return Err("Có nhân vật dùng giọng server giọng riêng nhưng chưa nhập địa chỉ server (trang Giọng đọc ở màn hình chính)".into());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        s.dub_cancel = cancel.clone();
        s.dubbing = true;
        (todo, id, cancel)
    };
    log::info!("Thay tiếng gốc {id}: tạo {} đoạn", todo.len());
    emit_info(&app);
    let a = app.clone();
    rt().spawn(async move {
        // Lỗi của riêng một câu (chữ chưa dịch, server từ chối câu đó) thì bỏ qua câu đó và làm tiếp; chỉ dừng cả lượt khi
        // nhiều câu liền nhau gặp lỗi kiểu server hỏng (mất kết nối, lỗi 5xx), để khỏi gửi tiếp vào server đang chết.
        let (mut made, mut failed, mut streak, mut error) = (0usize, 0usize, 0usize, String::new());
        for j in todo {
            if cancel.load(Ordering::Relaxed) || streak >= 5 {
                break;
            }
            if let Some(why) = dub::unspeakable(&j.line.text) {
                failed += 1;
                error = format!("Bỏ qua đoạn {}: {why}", j.target);
                emit_info(&a);
                continue;
            }
            match crate::locdub::render(&http, &c, &id, &j.line).await.and_then(|audio| store(&id, &j, &audio)) {
                Ok(()) => {
                    made += 1;
                    streak = 0;
                }
                Err(e) => {
                    failed += 1;
                    if server_down(&e) {
                        streak += 1;
                    }
                    error = format!("Đoạn {}: {e}", j.target);
                }
            }
            emit_info(&a);
            if j.line.voice == dub::GOOGLE {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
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
            log::warn!("Thay tiếng gốc {id}: {failed} đoạn lỗi, lỗi cuối: {error}");
        }
        let _ = a.emit("loc-dub-done", serde_json::json!({ "made": made, "failed": failed, "stopped": stopped, "error": if failed > 0 { error } else { String::new() } }));
    });
    Ok(())
}

/// Lỗi cho thấy server hỏng chung (không phải lỗi riêng một câu)
fn server_down(e: &str) -> bool {
    let e = e.to_lowercase();
    ["lỗi mạng", "error sending request", "connection", "timed out", "hết giờ", " 500", " 502", " 503", " 504", "cuda", "out of memory"].iter().any(|k| e.contains(k))
}

/// Nghe tiếng Việt của một đoạn: có rồi thì trả luôn, chưa có thì tạo. `fresh`: tạo lại dù đã có.
/// Trả về địa chỉ `data:` để giao diện phát.
#[tauri::command]
pub async fn loc_vmap_play(app: AppHandle, n: usize, fresh: bool) -> Result<String, String> {
    let c = cfg(&app);
    let (id, job) = with(&app, |p, _| Ok((p.id.clone(), voicemap::jobs(p).into_iter().find(|j| j.n == n).ok_or("Đoạn này chưa có tiếng Việt để nghe: cần ghép chắc với câu đã dịch")?)))?;
    let dir = swap_dir(&id);
    let audio = if !fresh && voicemap::is_made(&dir, &voicemap::made(&dir), &job) {
        std::fs::read(dir.join(format!("{}.mp3", job.target))).map_err(|e| e.to_string())?
    } else {
        let http = app.state::<AppState>().http.clone();
        let audio = crate::locdub::render(&http, &c, &id, &job.line).await?;
        store(&id, &job, &audio)?;
        emit_info(&app);
        audio
    };
    Ok(format!("data:audio/mpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(audio)))
}

/// Đo độ dài tiếng gốc của một đoạn (đọc file tiếng trong gói của game) và ghi vào bảng. Trả về mili giây,
/// 0 nếu không đo được (vd. tiếng PTADPCM).
#[tauri::command]
pub async fn loc_vmap_ms(app: AppHandle, n: usize) -> Result<u32, String> {
    let (root, key, name, have) = with(&app, |p, _| {
        if p.kind != loc::EngineKind::Unreal {
            return Err("Studio mới đo được tiếng gốc của game Unreal".into());
        }
        let c = p.dub.voicemap.clips.get(n).ok_or("Không thấy đoạn tiếng này")?;
        Ok((p.root.clone(), p.settings.pak_key.clone(), c.name.clone(), c.ms))
    })?;
    if have > 0 {
        return Ok(have);
    }
    let ev = name.clone();
    let ms = rt().spawn_blocking(move || loc::unreal_voice::event_ms(&root, &key, &ev, loc::unreal_voice::AUTO)).await.map_err(|e| e.to_string())??.unwrap_or(0);
    if ms > 0 {
        with(&app, |p, _| {
            // Bảng có thể đã được đọc lại trong lúc đo: tìm lại đoạn theo tên
            if let Some(c) = p.dub.voicemap.clips.iter_mut().find(|c| c.name == name) {
                c.ms = ms;
                if c.codec.is_empty() {
                    c.codec = "Vorbis".into();
                }
            }
            save(p)
        })?;
    }
    Ok(ms)
}

/// Ước tính trước khi nghe chép lời
#[derive(Serialize)]
pub struct ListenPlan {
    /// Số đoạn sẽ nghe
    clips: usize,
    /// Trong đó số đoạn đã có bản chép lời lưu sẵn (không gửi đi nữa)
    cached: usize,
    /// Lý do chưa chạy được ("" = chạy được)
    problem: String,
    /// Nơi nghe chép lời: "server" (Whisper trên server giọng riêng) hoặc "elevenlabs"
    via: String,
}

fn listen_names(app: &AppHandle, ns: &[usize]) -> Result<(String, Vec<(usize, String)>), String> {
    with(app, |p, _| {
        if p.kind != loc::EngineKind::Unreal {
            return Err("Studio mới nghe chép lời được tiếng gốc của game Unreal".into());
        }
        Ok((p.id.clone(), ns.iter().filter_map(|&n| p.dub.voicemap.clips.get(n).map(|c| (n, c.name.clone()))).collect()))
    })
}

/// Sẽ nghe bao nhiêu đoạn, bao nhiêu đoạn đã có bản chép lời lưu sẵn
#[tauri::command]
pub fn loc_vmap_listen_plan(app: AppHandle, ns: Vec<usize>) -> Result<ListenPlan, String> {
    let (id, names) = listen_names(&app, &ns)?;
    let dir = swap_dir(&id);
    let cached = names.iter().filter(|(_, name)| dir.join(format!("{name}.en.txt")).is_file()).count();
    let problem = if names.is_empty() {
        "Không có đoạn nào để nghe".to_string()
    } else if cached < names.len() && crate::locunreal::stt_ready(&app).is_err() {
        "Nghe chép lời cần server giọng riêng (Whisper trên server của bạn) hoặc API key ElevenLabs: nhập ở trang Giọng đọc".to_string()
    } else {
        String::new()
    };
    let via = if cfg(&app).dub.server_url.trim().is_empty() { "elevenlabs" } else { "server" };
    Ok(ListenPlan { clips: names.len(), cached, problem, via: via.into() })
}

#[derive(Serialize, Clone, Default)]
pub struct Listened {
    /// Số đoạn đã nghe ra chữ
    heard: usize,
    /// Số đoạn được gợi ý câu (kể cả gợi ý chưa đủ chắc)
    suggested: usize,
    /// Số đoạn gợi ý đủ chắc (từ 85%)
    sure: usize,
    failed: usize,
    /// Lỗi cuối ("" nếu không lỗi)
    error: String,
}

/// Nghe chép lời tiếng gốc của các đoạn (ElevenLabs, đoạn đã có bản lưu thì không gửi lại) rồi gợi ý dãy câu ứng với
/// từng đoạn. Tiếng gốc không phải tiếng Anh thì so với bản chữ cùng ngôn ngữ của game. Đoạn người làm đã ghép hay bỏ qua
/// thì chỉ ghi chữ nghe ra. Tiến độ phát qua sự kiện `loc-vmap` ({ done, total }).
#[tauri::command]
pub async fn loc_vmap_listen(app: AppHandle, ns: Vec<usize>) -> Result<Listened, String> {
    let (_, names) = listen_names(&app, &ns)?;
    let total = names.len();
    let mut out = Listened::default();
    let mut streak = 0;
    for (k, (n, name)) in names.into_iter().enumerate() {
        match crate::locunreal::loc_voice_match(app.clone(), name).await {
            Ok(m) => {
                streak = 0;
                let m = serde_json::to_value(m).unwrap_or_default();
                let heard = m["heard"].as_str().unwrap_or_default().trim().to_string();
                let rows: Vec<usize> = m["rows"].as_array().map(|r| r.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).collect()).unwrap_or_default();
                let conf = (m["score"].as_f64().unwrap_or(0.0) * 100.0).round().clamp(0.0, 100.0) as u8;
                with(&app, |p, _| {
                    let Some(id) = p.dub.voicemap.clips.get(n).map(|c| c.id.clone()) else { return Ok(()) };
                    if !heard.is_empty() {
                        voicemap::set_heard(p, &BTreeMap::from([(id, heard.clone())]));
                        out.heard += 1;
                    }
                    // Dưới 30% là không giống câu nào: không gợi ý bừa
                    if !rows.is_empty() && conf >= 30 && voicemap::suggest(p, n, &rows, conf)? {
                        out.suggested += 1;
                        if conf >= voicemap::SURE {
                            out.sure += 1;
                        }
                    }
                    save(p)
                })?;
            }
            Err(e) => {
                out.failed += 1;
                streak += 1;
                out.error = e;
            }
        }
        let _ = app.emit("loc-vmap", serde_json::json!({ "done": k + 1, "total": total }));
        // Ba đoạn lỗi liền nhau (hết hạn mức, mất mạng, sai khoá): dừng, không gửi tiếp
        if streak >= 3 {
            break;
        }
    }
    emit_info(&app);
    Ok(out)
}

/// Xoá hết tiếng Việt do bảng ghép tạo (tiếng người làm tự đặt vào thì giữ). Trả về số file đã xoá.
#[tauri::command]
pub fn loc_vmap_clear(app: AppHandle) -> Result<usize, String> {
    let n = with(&app, |p, s| {
        if s.dubbing {
            return Err("Đang tạo tiếng, bấm Dừng trước".into());
        }
        let dir = swap_dir(&p.id);
        let made = voicemap::made(&dir);
        for k in made.keys() {
            let name = format!("{k}.mp3");
            let _ = std::fs::remove_file(dir.join(&name));
            loc::wave::forget(&dir, &name);
        }
        voicemap::save_made(&dir, &BTreeMap::new())?;
        Ok(made.len())
    })?;
    emit_info(&app);
    Ok(n)
}
