//! Xưởng giọng cho cả game: chia toàn bộ tiếng thoại gốc theo nhân vật (giải mã ra WAV, cắt tiếng đoạn phim theo câu),
//! rồi tạo và luyện một giọng xưởng cho từng nhân vật trên server giọng riêng. Mỗi việc là một lệnh, dùng cho cả nút
//! trong giao diện lẫn công cụ MCP. Phần lõi: `gentrans_core::loc::voice_cast`.

use super::{call, call_form, check_id, server, vlab_train, MAX_FILES};
use crate::locapp::{cfg, with};
use crate::rt;
use gentrans_core::loc::voice_cast::{self as vcast, Cast, CastClip, CastGroup};
use gentrans_core::loc::{self, unreal_voice, voicemap, EngineKind};
use gentrans_core::voiceserver::LabBody;
use reqwest::Method;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

/// Tình trạng việc chia vai hoặc luyện giọng hàng loạt đang chạy nền
#[derive(Serialize, Clone, Default)]
pub struct CastJob {
    running: bool,
    /// "chia_vai" | "luyen"
    kind: String,
    phase: String,
    done: usize,
    total: usize,
    error: String,
    /// Vài dòng gần nhất
    log: Vec<String>,
}

static CAST_JOB: Mutex<Option<CastJob>> = Mutex::new(None);
static CAST_STOP: AtomicBool = AtomicBool::new(false);

fn job_set(app: &AppHandle, f: impl FnOnce(&mut CastJob)) {
    let mut g = CAST_JOB.lock().unwrap();
    let j = g.get_or_insert_with(CastJob::default);
    f(j);
    if j.log.len() > 30 {
        let n = j.log.len() - 30;
        j.log.drain(..n);
    }
    let _ = app.emit("vlab-cast", j.clone());
}

fn job_log(app: &AppHandle, line: String) {
    log::info!("chia vai: {line}");
    job_set(app, |j| j.log.push(line));
}

fn job_start(app: &AppHandle, kind: &str) -> Result<(), String> {
    let mut g = CAST_JOB.lock().unwrap();
    if g.as_ref().is_some_and(|j| j.running) {
        return Err("Đang có việc chia vai hoặc luyện giọng chạy nền: chờ xong hoặc bấm Dừng".into());
    }
    *g = Some(CastJob { running: true, kind: kind.into(), ..Default::default() });
    CAST_STOP.store(false, Ordering::SeqCst);
    let _ = app.emit("vlab-cast", g.clone());
    Ok(())
}

fn job_end(app: &AppHandle, r: Result<(), String>) {
    job_set(app, |j| {
        j.running = false;
        if let Err(e) = r {
            j.error = e;
        }
        j.phase = if j.error.is_empty() { "Xong".into() } else { "Dừng vì lỗi".into() };
    });
}

fn stopped() -> bool {
    CAST_STOP.load(Ordering::SeqCst)
}

/// Thư mục chia vai của dự án
fn cast_dir(id: &str) -> PathBuf {
    loc::dub::audio_dir(&loc::projects_dir(), id).join(vcast::DIR)
}

fn project_id(app: &AppHandle) -> Result<String, String> {
    with(app, |p, _| Ok(p.id.clone()))
}

#[derive(Serialize)]
pub struct CastGroupView {
    name: String,
    speaker: String,
    keys: Vec<String>,
    clips: usize,
    seconds: f32,
    voice: String,
    jobs: BTreeMap<String, String>,
    error: String,
    /// Cách đọc đã chọn cho vai và ngày duyệt (rỗng = chưa)
    pick: String,
    approved: String,
    /// Tên vai khi lồng tiếng và giọng đang gán cho vai trong dự án (rỗng = chưa gán)
    role: String,
    assigned: String,
}

#[derive(Serialize)]
pub struct CastView {
    job: Option<CastJob>,
    /// Thư mục chứa các file WAV đã tách
    dir: String,
    lang: String,
    events: usize,
    failed: usize,
    groups: Vec<CastGroupView>,
    unassigned_clips: usize,
    unassigned_seconds: f32,
    /// Sửa chia vai người làm đã đặt
    rename: BTreeMap<String, String>,
    /// Phiếu đổi tên theo bảng thoại: tên đoán từ tên sự kiện -> (người nói -> số đoạn khớp)
    votes: BTreeMap<String, BTreeMap<String, usize>>,
}

fn round1(x: f32) -> f32 {
    (x * 10.0).round() / 10.0
}

/// Kết quả chia vai đã lưu của dự án đang mở và việc đang chạy nền (nếu có)
#[tauri::command]
pub fn vlab_cast_status(app: AppHandle) -> Result<CastView, String> {
    let dir = cast_dir(&project_id(&app)?);
    let c = vcast::load(&dir);
    let voices = with(&app, |p, _| Ok(p.dub.voices.clone())).unwrap_or_default();
    Ok(CastView {
        job: CAST_JOB.lock().unwrap().clone(),
        dir: dir.display().to_string(),
        lang: c.lang.clone(),
        events: c.events,
        failed: c.failed,
        groups: c
            .groups
            .iter()
            .map(|g| CastGroupView { name: g.name.clone(), speaker: g.speaker.clone(), keys: g.keys.clone(), clips: g.clips.len(), seconds: round1(g.seconds()), voice: g.voice.clone(), jobs: g.job_state.clone(), error: if !g.job_state.is_empty() && g.job_state.values().all(|s| matches!(s.as_str(), "done" | "queued" | "running")) { String::new() } else { g.error.clone() }, pick: g.pick.clone(), approved: g.approved.clone(), assigned: voices.get(&role_of(g)).cloned().unwrap_or_default(), role: role_of(g) })
            .collect(),
        unassigned_clips: c.unassigned.len(),
        unassigned_seconds: round1(c.unassigned.iter().map(|c| c.ms as f32 / 1000.0).sum()),
        rename: c.rename.clone(),
        votes: c.votes.clone(),
    })
}

/// Dừng việc chia vai hoặc luyện giọng đang chạy nền (các lần luyện đã gửi lên server vẫn chạy tiếp trên server)
#[tauri::command]
pub fn vlab_cast_stop() {
    CAST_STOP.store(true, Ordering::SeqCst);
}

/// Đoạn tiếng dài từ mức này trở lên, hoặc tên có `seq`/`mv`, là tiếng của cả đoạn phim (nhiều người nói)
const SCENE_MS: u32 = 15_000;
/// Cỡ tối đa một file gửi server nghe chép lời (server nhận tới 30 MB)
const STT_MAX_BYTES: usize = 25 << 20;

/// Lấy toàn bộ tiếng thoại gốc của game đang mở, giải mã và chia theo nhân vật (xem `voice_cast`). Chạy nền; theo dõi
/// bằng `vlab_cast_status` hoặc sự kiện `vlab-cast`. `scenes`: cắt cả tiếng đoạn phim theo câu (cần server giọng riêng để
/// nghe ra chữ). Giọng xưởng đã tạo cho nhân vật ở lần chia trước được giữ.
#[tauri::command]
pub fn vlab_cast_build(app: AppHandle, scenes: bool) -> Result<(), String> {
    with(&app, |p, _| if p.kind == EngineKind::Unreal { Ok(()) } else { Err("Chia vai từ tiếng gốc hiện chỉ có với game thay tiếng gốc (Unreal)".into()) })?;
    job_start(&app, "chia_vai")?;
    let a = app.clone();
    rt().spawn(async move {
        let r = cast_build(&a, scenes).await;
        job_end(&a, r);
    });
    Ok(())
}

/// Một đoạn tiếng của game và nhân vật đã biết của nó
struct Src {
    name: String,
    ms: u32,
    heard: String,
    /// Người nói theo bảng thoại (đoạn đã ghép chắc)
    speaker: String,
    /// Tên nhân vật đoán từ tên sự kiện
    key: String,
}

impl Src {
    fn is_scene(&self) -> bool {
        let n = self.name.to_ascii_lowercase();
        self.key.is_empty() && self.speaker.is_empty() && (self.ms >= SCENE_MS || n.contains("_seq") || n.contains("_mv"))
    }
}

/// Tên nhóm: người nói nếu biết, không thì tên đoán từ tên sự kiện
fn label(speaker: &str, key: &str) -> String {
    if speaker.is_empty() {
        key.to_string()
    } else {
        speaker.to_string()
    }
}

fn add_clip(groups: &mut BTreeMap<String, CastGroup>, speaker: &str, key: &str, c: CastClip) {
    let g = groups.entry(label(speaker, key)).or_insert_with(|| CastGroup { speaker: speaker.to_string(), ..Default::default() });
    if !key.is_empty() && !g.keys.iter().any(|x| x == key) {
        g.keys.push(key.to_string());
    }
    g.clips.push(c);
}

async fn cast_build(app: &AppHandle, scenes: bool) -> Result<(), String> {
    job_set(app, |j| j.phase = "Đọc danh sách đoạn tiếng".into());
    // 1. Đoạn tiếng của dự án, câu thoại kèm người nói
    let (id, root, key, srcs, lines) = with(app, |p, _| {
        let vm = &p.dub.voicemap;
        if vm.clips.is_empty() {
            return Err("Dự án chưa đọc đoạn tiếng gốc: vào Lồng tiếng > Ghép tiếng gốc, bấm Đọc lại đoạn tiếng".into());
        }
        let by_id: HashMap<String, usize> = p.units.iter().enumerate().map(|(i, u)| (loc::dub::unit_id(u), i)).collect();
        let srcs: Vec<Src> = vm
            .clips
            .iter()
            .map(|c| {
                let speaker = vm.matches.get(&c.id).filter(|m| voicemap::state(Some(m)) == "ok").and_then(|m| by_id.get(&m.line)).and_then(|&i| p.units.get(i)).map(|u| loc::casting::who(p, u).speaker).unwrap_or_default();
                Src { name: c.name.clone(), ms: c.ms, heard: c.heard.trim().to_string(), speaker, key: voicemap::event_speaker(&c.name).unwrap_or_default() }
            })
            .collect();
        let only = p.units.iter().any(|u| u.ctx.contains("Dialogue"));
        // (vị trí câu, câu gốc để so, người nói)
        let lines: Vec<(usize, String, String)> = p.units.iter().enumerate().filter(|(_, u)| !only || u.ctx.contains("Dialogue")).map(|(i, u)| (i, crate::locunreal::speakable(&u.src), loc::casting::who(p, u).speaker)).collect();
        Ok((p.id.clone(), p.root.clone(), p.settings.pak_key.clone(), srcs, lines))
    })?;
    let dir = cast_dir(&id);
    let old = vcast::load(&dir);
    let en: Vec<(usize, String)> = lines.iter().map(|l| (l.0, l.1.clone())).collect();
    let who_of: HashMap<usize, String> = lines.iter().map(|l| (l.0, l.2.clone())).collect();
    let can_listen = crate::locunreal::stt_ready(app).is_ok() && !cfg(app).dub.server_url.trim().is_empty();

    // 2. Đổi tên nhân vật đoán từ tên sự kiện sang tên người nói trong bảng thoại: nghe thử vài đoạn mỗi nhân vật
    let mut votes: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for s in srcs.iter().filter(|s| !s.key.is_empty() && !s.speaker.is_empty()) {
        *votes.entry(s.key.clone()).or_default().entry(s.speaker.clone()).or_default() += 1;
    }
    let mut keys: BTreeMap<String, Vec<&Src>> = BTreeMap::new();
    for s in srcs.iter().filter(|s| !s.key.is_empty() && s.speaker.is_empty()) {
        keys.entry(s.key.clone()).or_default().push(s);
    }
    if can_listen {
        let total = keys.len();
        job_set(app, |j| {
            j.phase = "Nghe thử vài đoạn của mỗi nhân vật để biết tên trong bảng thoại".into();
            j.done = 0;
            j.total = total;
        });
        for (k, (name, list)) in keys.iter().enumerate() {
            if stopped() {
                return Err("Đã dừng".into());
            }
            let mut picked: Vec<&&Src> = list.iter().filter(|s| (2_000..SCENE_MS).contains(&s.ms) || s.ms == 0).collect();
            picked.sort_by_key(|s| std::cmp::Reverse(s.ms));
            for s in picked.into_iter().take(5) {
                let heard = if s.heard.is_empty() { crate::locunreal::loc_voice_transcribe(app.clone(), s.name.clone()).await.unwrap_or_default() } else { s.heard.clone() };
                if heard.trim().is_empty() {
                    continue;
                }
                if let Some((rows, score)) = unreal_voice::match_lines(&heard, &en, 3) {
                    if let Some(w) = rows.first().and_then(|i| who_of.get(i)).filter(|w| score >= 0.6 && !w.is_empty()) {
                        *votes.entry(name.clone()).or_default().entry(w.clone()).or_default() += 1;
                    }
                }
            }
            job_set(app, |j| j.done = k + 1);
        }
    } else {
        job_log(app, "Chưa nối server giọng riêng: nhân vật giữ tên đoán từ tên sự kiện, đoạn phim chưa cắt được".into());
    }
    let key_speaker: HashMap<String, String> = votes.iter().filter_map(|(k, v)| vcast::pick_speaker(v).map(|s| (k.clone(), s))).collect();

    // 3. Giải mã mọi đoạn một lượt (mở các gói của game một lần)
    // Tên sự kiện -> (nhóm (người nói, khoá) nếu biết, là đoạn phim, lời đã nghe)
    let plan: HashMap<String, (Option<(String, String)>, bool, String)> = srcs
        .iter()
        .map(|s| {
            let g = if !s.speaker.is_empty() {
                Some((s.speaker.clone(), s.key.clone()))
            } else if !s.key.is_empty() {
                Some((key_speaker.get(&s.key).cloned().unwrap_or_default(), s.key.clone()))
            } else {
                None
            };
            (s.name.clone(), (g, s.is_scene(), s.heard.clone()))
        })
        .collect();
    let names: Vec<String> = srcs.iter().map(|s| s.name.clone()).collect();
    let total = names.len();
    job_set(app, |j| {
        j.phase = "Giải mã tiếng gốc ra WAV".into();
        j.done = 0;
        j.total = total;
    });
    let (d2, a2) = (dir.clone(), app.clone());
    let (clips, unknown, scene_files, failed) = rt()
        .spawn_blocking(move || {
            let mut clips: Vec<(String, String, CastClip)> = Vec::new(); // (người nói, khoá, câu)
            let mut scenes: Vec<(String, String)> = Vec::new(); // (sự kiện, file WAV cả đoạn)
            let mut unknown: Vec<CastClip> = Vec::new();
            let (mut done, mut failed) = (0usize, 0usize);
            let r = unreal_voice::for_each_wem(&root, &key, &names, unreal_voice::AUTO, |name, wem| {
                done += 1;
                if done % 50 == 0 {
                    job_set(&a2, |j| j.done = done);
                }
                if stopped() {
                    return;
                }
                let Some((g, scene, heard)) = plan.get(name) else { return };
                let Ok(pcm) = vcast::wem_mono(wem) else {
                    failed += 1;
                    return;
                };
                let sub = match g {
                    Some((sp, k)) => vcast::folder_name(&label(sp, k)),
                    None if *scene => "_phim".to_string(),
                    None => "_chua_ro".to_string(),
                };
                let rel = format!("{sub}/{name}.wav");
                let _ = std::fs::create_dir_all(d2.join(&sub));
                if std::fs::write(d2.join(&rel), loc::wwise::wav(&pcm, vcast::RATE, 1)).is_err() {
                    failed += 1;
                    return;
                }
                let c = CastClip { file: rel.clone(), ms: vcast::ms_of(&pcm), text: heard.clone(), event: name.to_string(), start: 0, off: false };
                match g {
                    Some((sp, k)) => clips.push((sp.clone(), k.clone(), c)),
                    None if *scene => scenes.push((name.to_string(), rel)),
                    None => unknown.push(c),
                }
            });
            r.map(|_| (clips, unknown, scenes, failed))
        })
        .await
        .map_err(|e| e.to_string())??;
    if stopped() {
        return Err("Đã dừng".into());
    }
    let mut unassigned = unknown;
    let mut groups: BTreeMap<String, CastGroup> = BTreeMap::new();
    for (sp, k, c) in clips {
        add_clip(&mut groups, &sp, &k, c);
    }

    // 4. Đoạn phim: nghe ra từng câu kèm mốc thời gian, ghép với câu thoại, cắt từng câu theo người nói
    let mut scene_left: Vec<(String, String)> = Vec::new();
    if scenes && can_listen {
        let total = scene_files.len();
        job_set(app, |j| {
            j.phase = "Nghe và cắt tiếng đoạn phim theo câu".into();
            j.done = 0;
            j.total = total;
        });
        let swap = loc::dub::audio_dir(&loc::projects_dir(), &id).join(unreal_voice::SWAP_DIR);
        let _ = std::fs::create_dir_all(&swap);
        let (root, key) = with(app, |p, _| Ok((p.root.clone(), p.settings.pak_key.clone())))?;
        for (k, (event, rel)) in scene_files.iter().enumerate() {
            if stopped() {
                return Err("Đã dừng".into());
            }
            let cache = swap.join(format!("{event}.words.json"));
            let words: Option<Vec<(f32, f32, String)>> = match std::fs::read(&cache).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
                Some(w) => Some(w),
                None => {
                    let (r2, k2, ev, full) = (root.clone(), key.clone(), event.clone(), dir.join(rel));
                    let audio = rt()
                        .spawn_blocking(move || -> Result<(Vec<u8>, &'static str), String> {
                            let (a, kind) = unreal_voice::original_wem(&r2, &k2, &ev, unreal_voice::AUTO).and_then(|w| loc::wwise::wem_to_audio(&w))?;
                            // Server nhận tối đa 30 MB: tiếng nhiều kênh quá lớn thì gửi bản một kênh 16 kHz đã tách
                            if a.len() <= STT_MAX_BYTES {
                                return Ok((a, kind));
                            }
                            let (pcm, rate) = std::fs::read(&full).ok().and_then(|b| loc::wave::decode_any(&b)).ok_or_else(|| "Không đọc được bản WAV đã tách".to_string())?;
                            Ok((loc::wwise::wav(&unreal_voice::resample(&pcm, rate, 16_000), 16_000, 1), "wav"))
                        })
                        .await
                        .map_err(|e| e.to_string())?;
                    match audio {
                        Ok((a, kind)) => match crate::locunreal::stt(app, a, kind).await {
                            Ok((_, w)) => {
                                let _ = std::fs::write(&cache, serde_json::to_vec(&w).unwrap_or_default());
                                Some(w)
                            }
                            Err(e) => {
                                job_log(app, format!("{event}: không nghe được ({e})"));
                                None
                            }
                        },
                        Err(e) => {
                            job_log(app, format!("{event}: {e}"));
                            None
                        }
                    }
                }
            };
            let full = std::fs::read(dir.join(rel)).ok().and_then(|b| loc::wave::decode_any(&b)).map(|(p, _)| p);
            match (words, full) {
                (Some(words), Some(pcm)) => {
                    let segs = unreal_voice::segments(&words);
                    let (hits, missed) = unreal_voice::match_segment_spans(&segs, &en, 3, 0.55);
                    let parts = hits.iter().map(|(seg, rows, _)| (seg, rows.first().and_then(|i| who_of.get(i)).cloned().unwrap_or_default())).chain(missed.iter().map(|seg| (seg, String::new())));
                    for (seg, sp) in parts {
                        let part = vcast::cut(&pcm, seg.start, seg.end);
                        let ms = vcast::ms_of(&part);
                        if ms < 500 {
                            continue;
                        }
                        let sub = if sp.is_empty() { "_chua_ro".to_string() } else { vcast::folder_name(&sp) };
                        let rel = format!("{sub}/{event}_{:07}.wav", seg.start);
                        let _ = std::fs::create_dir_all(dir.join(&sub));
                        if std::fs::write(dir.join(&rel), loc::wwise::wav(&part, vcast::RATE, 1)).is_err() {
                            continue;
                        }
                        let c = CastClip { file: rel, ms, text: seg.text.clone(), event: event.clone(), start: seg.start, off: false };
                        if sp.is_empty() {
                            unassigned.push(c);
                        } else {
                            add_clip(&mut groups, &sp, "", c);
                        }
                    }
                    let _ = std::fs::remove_file(dir.join(rel));
                }
                _ => scene_left.push((event.clone(), rel.clone())),
            }
            job_set(app, |j| j.done = k + 1);
        }
    } else {
        scene_left = scene_files;
    }
    // Đoạn phim chưa cắt: giữ nguyên cả đoạn ở phần chưa rõ người nói
    for (event, rel) in &scene_left {
        let ms = std::fs::read(dir.join(rel)).ok().and_then(|b| loc::wave::decode_any(&b)).map(|(p, _)| vcast::ms_of(&p)).unwrap_or(0);
        unassigned.push(CastClip { file: rel.clone(), ms, text: String::new(), event: event.clone(), start: 0, off: false });
    }

    // 5. Tên hiển thị, giữ giọng xưởng của lần chia trước, lưu sổ
    let mut out: Vec<CastGroup> = groups
        .into_values()
        .map(|mut g| {
            g.name = match (g.speaker.is_empty(), g.keys.is_empty()) {
                (false, false) => format!("{} ({})", g.speaker, g.keys.join(", ")),
                (false, true) => g.speaker.clone(),
                _ => g.keys.join(", "),
            };
            if let Some(o) = old.groups.iter().find(|o| if g.speaker.is_empty() { o.speaker.is_empty() && o.keys == g.keys } else { o.speaker == g.speaker }) {
                g.voice = o.voice.clone();
                g.jobs = o.jobs.clone();
                g.job_state = o.job_state.clone();
                g.pick = o.pick.clone();
                g.approved = o.approved.clone();
                // Câu mẫu người làm đã bỏ vẫn bỏ sau khi chia lại
                let off: std::collections::HashSet<&str> = o.clips.iter().filter(|c| c.off).map(|c| c.file.as_str()).collect();
                for c in g.clips.iter_mut() {
                    c.off = off.contains(c.file.as_str());
                }
            }
            g
        })
        .collect();
    out.sort_by(|a, b| b.seconds().total_cmp(&a.seconds()));
    let (r, k) = with(app, |p, _| Ok((p.root.clone(), p.settings.pak_key.clone())))?;
    let lang = rt().spawn_blocking(move || unreal_voice::voice_langs(&r, &k).ok().and_then(|l| unreal_voice::pick_lang(&l)).unwrap_or_default()).await.unwrap_or_default();
    let mut cast = Cast { lang, groups: out, unassigned, events: total, failed, rename: old.rename.clone(), votes };
    // Sửa chia vai người làm đã đặt (gộp, đổi tên) áp lại cho lần chia này
    if !cast.rename.is_empty() {
        vcast::regroup(&mut cast, |ev| voicemap::event_speaker(ev));
    }
    vcast::save(&dir, &cast)?;
    let secs: f32 = cast.groups.iter().map(|g| g.seconds()).sum();
    job_log(app, format!("{} nhân vật, {:.0} giây câu mẫu; chưa rõ người nói {} đoạn; {} đoạn phim chưa cắt; {failed} đoạn không giải mã được", cast.groups.len(), secs, cast.unassigned.len(), scene_left.len()));
    Ok(())
}

/// Đọc file câu mẫu của sổ chia vai
fn cast_files(dir: &Path, clips: &[&CastClip]) -> Vec<(String, Vec<u8>)> {
    clips.iter().filter_map(|c| std::fs::read(dir.join(&c.file)).ok().map(|b| (c.file.rsplit('/').next().unwrap_or("cau.wav").to_string(), b))).collect()
}

/// Tạo giọng xưởng cho mọi nhân vật trong sổ chia vai rồi xếp hàng luyện trên server, chạy nền tới khi server luyện xong:
/// nhân vật có từ `min_seconds` giây câu mẫu: finetune `steps` bước; từ `vc_seconds` giây: luyện thêm vc `vc_steps` bước
/// (sau khi finetune xong, vì server luyện mỗi giọng một việc một lúc); ít hơn `min_seconds`: chỉ tạo giọng (nhái nhanh).
/// `vc_seconds` = 0: không luyện vc. Quyền dùng: giọng diễn viên game, chỉ dùng thử nội bộ.
#[tauri::command]
pub fn vlab_cast_train(app: AppHandle, min_seconds: f32, steps: u32, vc_seconds: f32, vc_steps: u32) -> Result<(), String> {
    server(&app)?;
    let dir = cast_dir(&project_id(&app)?);
    if vcast::load(&dir).groups.is_empty() {
        return Err("Chưa chia vai: chạy Chia vai từ tiếng gốc trước".into());
    }
    job_start(&app, "luyen")?;
    let a = app.clone();
    let steps = if steps == 0 { 1000 } else { steps.clamp(10, 5000) };
    let vc_steps = if vc_steps == 0 { 1000 } else { vc_steps.clamp(10, 5000) };
    rt().spawn(async move {
        let r = cast_train(&a, &dir, min_seconds.max(1.0), steps, vc_seconds, vc_steps).await;
        job_end(&a, r);
    });
    Ok(())
}

async fn create_voice(app: &AppHandle, dir: &Path, g: &CastGroup, samples: &[&CastClip]) -> Result<String, String> {
    let first = cast_files(dir, &samples[..samples.len().min(MAX_FILES)]);
    let name: String = g.name.chars().take(60).collect();
    let fields = vec![("name".into(), name), ("rights".into(), "game".into()), ("rights_speaker".into(), String::new()), ("rights_date".into(), String::new())];
    let m = call_form(app, "/v1/lab/voices".into(), fields, first, 1800).await?;
    let id = m["id"].as_str().unwrap_or_default().to_string();
    check_id(&id)?;
    for chunk in samples[MAX_FILES.min(samples.len())..].chunks(MAX_FILES) {
        call_form(app, format!("/v1/lab/voices/{id}/clips"), vec![], cast_files(dir, chunk), 1800).await?;
    }
    Ok(id)
}

async fn cast_train(app: &AppHandle, dir: &Path, min_s: f32, steps: u32, vc_s: f32, vc_steps: u32) -> Result<(), String> {
    let mut cast = vcast::load(dir);
    // Lần luyện lỗi hoặc server không còn biết (server khởi động lại thì mất hàng chờ): xếp lại từ đầu
    let st = job_states(app).await?;
    let trained = trained_methods(app).await?;
    for g in cast.groups.iter_mut() {
        for (m, jid) in g.jobs.clone() {
            g.job_state.insert(m.clone(), state_of(&st, &trained, &g.voice, &m, &jid));
        }
    }
    for g in cast.groups.iter_mut() {
        let lost: Vec<String> = g.jobs.keys().filter(|m| !matches!(g.job_state.get(*m).map(String::as_str), Some("done" | "queued" | "running"))).cloned().collect();
        for m in lost {
            g.jobs.remove(&m);
            g.job_state.remove(&m);
        }
    }
    let total = cast.groups.len();
    job_set(app, |j| {
        j.phase = "Tạo giọng xưởng cho từng nhân vật".into();
        j.done = 0;
        j.total = total;
    });
    // 1. Tạo giọng cho mọi nhân vật (câu mẫu tốt nhất, tối đa 200 câu và 15 phút)
    for k in 0..cast.groups.len() {
        if stopped() {
            return Err("Đã dừng".into());
        }
        let g = cast.groups[k].clone();
        let samples = vcast::pick_samples(&g, 200, 900.0);
        if samples.is_empty() {
            cast.groups[k].error = "Không có câu mẫu dài 1–25 giây".into();
            continue;
        }
        if g.voice.is_empty() {
            match create_voice(app, dir, &g, &samples).await {
                Ok(id) => {
                    job_log(app, format!("{}: tạo giọng {id} ({} câu)", g.name, samples.len()));
                    cast.groups[k].voice = id;
                    cast.groups[k].error.clear();
                }
                Err(e) => {
                    job_log(app, format!("{}: không tạo được giọng: {e}", g.name));
                    cast.groups[k].error = e;
                }
            }
            save_keep(dir, &mut cast)?;
        }
        job_set(app, |j| j.done = k + 1);
    }
    // Xếp hàng luyện sau khi đã tạo hết giọng: server nghe lại câu mẫu bằng GPU khi tạo giọng, chạy cùng lúc với luyện
    // thì GPU 8 GB dễ hết bộ nhớ
    for k in 0..cast.groups.len() {
        let g = cast.groups[k].clone();
        let voice = g.voice.clone();
        if !voice.is_empty() && g.seconds() >= min_s && !cast.groups[k].jobs.contains_key("finetune") {
            match vlab_train(app.clone(), voice, "finetune".into(), steps).await {
                Ok(j) => {
                    cast.groups[k].jobs.insert("finetune".into(), j["id"].as_str().unwrap_or_default().into());
                    cast.groups[k].job_state.insert("finetune".into(), "queued".into());
                }
                Err(e) => cast.groups[k].error = e,
            }
            save_keep(dir, &mut cast)?;
        }
    }
    // 2. Theo dõi hàng luyện trên server; finetune xong thì xếp vc cho nhân vật nhiều câu mẫu
    job_set(app, |j| j.phase = "Server đang luyện giọng (theo dõi mỗi phút)".into());
    loop {
        if stopped() {
            return Err("Đã dừng theo dõi (server vẫn luyện tiếp các việc đã xếp hàng)".into());
        }
        let jobs = call(app, Method::GET, "/v1/lab/jobs".into(), LabBody::None, 30).await?;
        let by_id: HashMap<String, Value> = jobs.as_array().into_iter().flatten().filter_map(|j| j["id"].as_str().map(|i| (i.to_string(), j.clone()))).collect();
        let trained = trained_methods(app).await?;
        let states: HashMap<String, String> = by_id.iter().filter_map(|(k, j)| Some((k.clone(), j["status"].as_str()?.to_string()))).collect();
        let (mut pending, mut done) = (0, 0);
        for k in 0..cast.groups.len() {
            let g = cast.groups[k].clone();
            for (method, jid) in &g.jobs {
                let st = state_of(&states, &trained, &g.voice, method, jid);
                let before = g.job_state.get(method).map(String::as_str).unwrap_or_default();
                if st == "error" && before != "error" {
                    let msg = by_id.get(jid).and_then(|j| j["message"].as_str()).unwrap_or_default();
                    job_log(app, format!("{}: luyện {method} lỗi: {msg}", g.name));
                    cast.groups[k].error = msg.to_string();
                }
                if st == "done" && before != "done" {
                    job_log(app, format!("{}: luyện {method} xong", g.name));
                }
                match st.as_str() {
                    "queued" | "running" => pending += 1,
                    "done" => done += 1,
                    _ => {}
                }
                cast.groups[k].job_state.insert(method.clone(), st);
            }
            // Lỗi cũ (vd. hết bộ nhớ GPU) đã được luyện lại thành công: bỏ dòng lỗi
            {
                let gs = &cast.groups[k].job_state;
                if !cast.groups[k].error.is_empty() && !gs.is_empty() && gs.values().all(|s| matches!(s.as_str(), "done" | "queued" | "running")) {
                    cast.groups[k].error.clear();
                }
            }
            let ft_done = cast.groups[k].job_state.get("finetune").map(String::as_str) == Some("done");
            if vc_s > 0.0 && ft_done && g.seconds() >= vc_s && !g.jobs.contains_key("vc") && !g.voice.is_empty() {
                match vlab_train(app.clone(), g.voice.clone(), "vc".into(), vc_steps).await {
                    Ok(j) => {
                        cast.groups[k].jobs.insert("vc".into(), j["id"].as_str().unwrap_or_default().into());
                        cast.groups[k].job_state.insert("vc".into(), "queued".into());
                        pending += 1;
                    }
                    Err(e) => cast.groups[k].error = e,
                }
            }
        }
        save_keep(dir, &mut cast)?;
        let all: usize = cast.groups.iter().map(|g| g.jobs.len()).sum();
        job_set(app, |j| {
            j.done = done;
            j.total = all;
        });
        if pending == 0 {
            break;
        }
        for _ in 0..60 {
            if stopped() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }
    Ok(())
}

/// Sửa chia vai: gộp hoặc đổi tên nhân vật. `from` là tên người nói (vd. `八戒`) hoặc tên đoán từ tên sự kiện (vd.
/// `erlangshen`); `to` là tên nhân vật đúng (gộp vào nhân vật đã có nếu trùng tên), rỗng = bỏ tên Studio đã đổi theo
/// bảng thoại, giữ tên đoán từ tên sự kiện. Áp ngay vào kết quả đã chia và cả các lần chia lại sau này.
#[tauri::command]
pub fn vlab_cast_rename(app: AppHandle, from: String, to: String) -> Result<CastView, String> {
    if CAST_JOB.lock().unwrap().as_ref().is_some_and(|j| j.running) {
        return Err("Đang chia vai hoặc luyện giọng: chờ xong rồi sửa".into());
    }
    let (from, to) = (from.trim().to_string(), to.trim().to_string());
    if from.is_empty() || from == to {
        return Err("Ghi tên nhân vật cần sửa và tên mới".into());
    }
    let dir = cast_dir(&project_id(&app)?);
    let mut c = vcast::load(&dir);
    if c.groups.is_empty() {
        return Err("Chưa chia vai".into());
    }
    if !c.groups.iter().any(|g| g.speaker == from || g.keys.contains(&from)) {
        return Err(format!("Không có nhân vật nào tên {from}"));
    }
    c.rename.insert(from, to);
    vcast::regroup(&mut c, |ev| voicemap::event_speaker(ev));
    vcast::save(&dir, &c)?;
    vlab_cast_status(app)
}

/// Lưu sổ chia vai từ việc chạy nền (luyện giọng) mà không đè phần người làm vừa sửa trong lúc đó: cách đọc đã chọn, ngày
/// duyệt, câu mẫu đã bỏ (đọc lại từ file trước khi ghi)
fn save_keep(dir: &Path, cast: &mut Cast) -> Result<(), String> {
    let disk = vcast::load(dir);
    for g in cast.groups.iter_mut() {
        if let Some(d) = disk.groups.iter().find(|d| d.name == g.name) {
            g.pick = d.pick.clone();
            g.approved = d.approved.clone();
            let off: std::collections::HashSet<&str> = d.clips.iter().filter(|c| c.off).map(|c| c.file.as_str()).collect();
            for c in g.clips.iter_mut() {
                c.off = off.contains(c.file.as_str());
            }
        }
    }
    vcast::save(dir, cast)
}

/// Tên vai của một nhân vật trong phần lồng tiếng: người nói trong bảng thoại, không có thì tên đoán từ tên sự kiện
fn role_of(g: &CastGroup) -> String {
    g.role()
}

#[derive(Serialize)]
pub struct CastClipView {
    file: String,
    ms: u32,
    text: String,
    event: String,
    start: u32,
    off: bool,
    /// Câu này nằm trong số câu mẫu gửi server (tối đa 200 câu, 15 phút)
    used: bool,
}

#[derive(Serialize)]
pub struct CastDetail {
    name: String,
    /// Tên vai dùng khi lồng tiếng
    role: String,
    speaker: String,
    keys: Vec<String>,
    seconds: f32,
    voice: String,
    jobs: BTreeMap<String, String>,
    error: String,
    pick: String,
    approved: String,
    /// Giọng đang gán cho vai trong dự án
    assigned: String,
    used_clips: usize,
    used_seconds: f32,
    clips: Vec<CastClipView>,
}

const SAMPLE_N: usize = 200;
const SAMPLE_S: f32 = 900.0;

fn detail(app: &AppHandle, dir: &Path, g: &CastGroup) -> CastDetail {
    let used: std::collections::HashSet<&str> = vcast::pick_samples(g, SAMPLE_N, SAMPLE_S).into_iter().map(|c| c.file.as_str()).collect();
    let role = role_of(g);
    let assigned = with(app, |p, _| Ok(p.dub.voices.get(&role).cloned().unwrap_or_default())).unwrap_or_default();
    let _ = dir;
    CastDetail {
        name: g.name.clone(),
        role,
        speaker: g.speaker.clone(),
        keys: g.keys.clone(),
        seconds: round1(g.seconds()),
        voice: g.voice.clone(),
        jobs: g.job_state.clone(),
        error: if !g.job_state.is_empty() && g.job_state.values().all(|s| matches!(s.as_str(), "done" | "queued" | "running")) { String::new() } else { g.error.clone() },
        pick: g.pick.clone(),
        approved: g.approved.clone(),
        assigned,
        used_clips: used.len(),
        used_seconds: round1(g.clips.iter().filter(|c| used.contains(c.file.as_str())).map(|c| c.ms as f32 / 1000.0).sum()),
        clips: g.clips.iter().map(|c| CastClipView { file: c.file.clone(), ms: c.ms, text: c.text.clone(), event: c.event.clone(), start: c.start, off: c.off, used: used.contains(c.file.as_str()) }).collect(),
    }
}

fn edit_group<T>(app: &AppHandle, name: &str, f: impl FnOnce(&mut CastGroup) -> Result<T, String>) -> Result<(T, CastDetail), String> {
    let dir = cast_dir(&project_id(app)?);
    let mut c = vcast::load(&dir);
    let g = c.groups.iter_mut().find(|g| g.name == name).ok_or_else(|| format!("Không có nhân vật {name}"))?;
    let r = f(g)?;
    let g = g.clone();
    vcast::save(&dir, &c)?;
    Ok((r, detail(app, &dir, &g)))
}

/// Một nhân vật trong sổ chia vai: câu mẫu, giọng xưởng, các lần luyện, cách đọc đã chọn, đã duyệt chưa
#[tauri::command]
pub fn vlab_cast_group(app: AppHandle, name: String) -> Result<CastDetail, String> {
    let dir = cast_dir(&project_id(&app)?);
    let c = vcast::load(&dir);
    let g = c.groups.iter().find(|g| g.name == name).ok_or_else(|| format!("Không có nhân vật {name}"))?;
    Ok(detail(&app, &dir, g))
}

/// Bật hoặc bỏ một câu mẫu của nhân vật (câu ồn, có nhạc, sai người nói). Có tác dụng ở lần tạo giọng hoặc thêm câu sau.
#[tauri::command]
pub fn vlab_cast_clip(app: AppHandle, name: String, file: String, on: bool) -> Result<CastDetail, String> {
    Ok(edit_group(&app, &name, |g| {
        let c = g.clips.iter_mut().find(|c| c.file == file).ok_or("Không có câu mẫu này")?;
        c.off = !on;
        Ok(())
    })?
    .1)
}

const METHODS_OK: [&str; 3] = ["clone", "finetune", "vc"];

/// Chọn cách đọc cho vai (clone | finetune | vc) và gán giọng đó cho vai trong phần lồng tiếng của dự án
#[tauri::command]
pub fn vlab_cast_pick(app: AppHandle, name: String, method: String) -> Result<CastDetail, String> {
    if !METHODS_OK.contains(&method.as_str()) {
        return Err("Cách đọc phải là clone, finetune hoặc vc".into());
    }
    let (voice, mut d) = edit_group(&app, &name, |g| {
        if g.voice.is_empty() {
            return Err("Nhân vật này chưa có giọng xưởng: chạy Luyện giọng cả game trước".into());
        }
        if method != "clone" && g.job_state.get(&method).map(String::as_str) != Some("done") {
            return Err(format!("Giọng chưa luyện xong cách {method}"));
        }
        g.pick = method.clone();
        Ok(format!("{}{}#{}", gentrans_core::voiceserver::PREFIX, g.voice, method))
    })?;
    let role = d.role.clone();
    with(&app, |p, _| {
        p.dub.voices.insert(role.clone(), voice.clone());
        crate::locapp::save(p)
    })?;
    d.assigned = voice;
    Ok(d)
}

/// Duyệt giọng của một nhân vật: chọn cách đọc, gán cho vai và lưu vào Kho giọng kèm dự án gốc, nhân vật, ngày duyệt.
/// `score`: điểm giống giọng gốc đo được (0..1), nếu có.
#[tauri::command]
pub fn vlab_cast_approve(app: AppHandle, name: String, method: String, score: Option<f32>, date: String) -> Result<CastDetail, String> {
    let mut d = vlab_cast_pick(app.clone(), name.clone(), method.clone())?;
    let date = if date.trim().len() == 10 { date.trim().to_string() } else { return Err("Ngày duyệt phải dạng YYYY-MM-DD".into()) };
    let (pid, pname) = with(&app, |p, _| Ok((p.id.clone(), p.name.clone())))?;
    crate::locvault::add(crate::locvault::VaultVoice {
        voice: d.assigned.clone(),
        name: d.role.clone(),
        character: d.role.clone(),
        project_id: pid,
        project_name: pname,
        method: method.clone(),
        score: score.filter(|s| (0.0..=1.0).contains(s)),
        seconds: d.used_seconds,
        clips: d.used_clips,
        approved: date.clone(),
        rights: "game".into(),
    })?;
    d = edit_group(&app, &name, |g| {
        g.approved = date;
        Ok(())
    })?
    .1;
    Ok(d)
}

/// Bỏ duyệt: giọng ra khỏi Kho giọng, vai vẫn giữ giọng đang gán
#[tauri::command]
pub fn vlab_cast_unapprove(app: AppHandle, name: String) -> Result<CastDetail, String> {
    let (voice, d) = edit_group(&app, &name, |g| {
        g.approved.clear();
        Ok(g.voice.clone())
    })?;
    if !voice.is_empty() {
        for m in METHODS_OK {
            crate::locvault::remove(&format!("{}{}#{}", gentrans_core::voiceserver::PREFIX, voice, m))?;
        }
    }
    Ok(d)
}

/// Tiếng của một câu mẫu đã tách (WAV), dạng data URL để nghe trong giao diện
#[tauri::command]
pub fn vlab_cast_wav(app: AppHandle, file: String) -> Result<String, String> {
    use base64::Engine;
    if file.contains("..") || file.starts_with('/') || file.starts_with('\\') || !file.ends_with(".wav") {
        return Err("Tên file không hợp lệ".into());
    }
    let dir = cast_dir(&project_id(&app)?);
    let b = std::fs::read(dir.join(&file)).map_err(|e| format!("Không đọc được câu mẫu: {e}"))?;
    Ok(format!("data:audio/wav;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
}

/// Tình trạng các lần luyện trên server: mã lần luyện -> queued | running | done | error
async fn job_states(app: &AppHandle) -> Result<HashMap<String, String>, String> {
    let jobs = call(app, Method::GET, "/v1/lab/jobs".into(), LabBody::None, 30).await?;
    Ok(jobs.as_array().into_iter().flatten().filter_map(|j| Some((j["id"].as_str()?.to_string(), j["status"].as_str()?.to_string()))).collect())
}

/// Các cách đã luyện xong của từng giọng xưởng (server chỉ giữ 100 lần luyện gần nhất, nên lần luyện cũ phải tra ở
/// đây): mã giọng -> các cách (finetune, vc)
async fn trained_methods(app: &AppHandle) -> Result<HashMap<String, Vec<String>>, String> {
    let voices = call(app, Method::GET, "/v1/lab/voices".into(), LabBody::None, 30).await?;
    Ok(voices
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| Some((m["id"].as_str()?.to_string(), m["trained"].as_object().map(|t| t.keys().cloned().collect()).unwrap_or_default())))
        .collect())
}

/// Tình trạng một lần luyện: đang chạy hay xếp hàng theo server; không thì "done" nếu giọng đã luyện xong cách đó (kể
/// cả khi lần luyện ghi trong sổ đã bị server bỏ hoặc là một lần luyện lại bị ngắt); còn lại theo server, hoặc "unknown"
fn state_of(st: &HashMap<String, String>, trained: &HashMap<String, Vec<String>>, voice: &str, method: &str, jid: &str) -> String {
    let s = st.get(jid).map(String::as_str);
    if matches!(s, Some("queued" | "running")) {
        return s.unwrap_or_default().into();
    }
    if trained.get(voice).is_some_and(|t| t.iter().any(|m| m == method)) {
        return "done".into();
    }
    s.unwrap_or("unknown").into()
}
