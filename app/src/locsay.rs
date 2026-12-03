//! Màn Lồng tiếng: một danh sách câu thoại cần lồng tiếng, chung cho game chèn tiếng theo câu (Ren'Py, RPG Maker)
//! và game thay tiếng gốc (Unreal). Mỗi dòng cho biết lời, vai, độ dài tiếng gốc và tiếng Việt, đã tạo tiếng chưa,
//! người làm đã duyệt chưa. Việc tạo tiếng vẫn do `locdub` và `locvmap` làm; ở đây chỉ gom lại để xem và duyệt.
//! Dấu duyệt nằm ở file `ok.json` cạnh tiếng đã tạo, không đổi định dạng dự án.

use crate::locapp::{cfg, with};
use crate::locdub::audio_dir;
use crate::{rt, AppState};
use base64::Engine as _;
use gentrans_core::loc::{self, casting, dub, voicemap, Project};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const PAGE: usize = 200;
/// Tiếng Việt dài hơn tiếng gốc quá chừng này mili giây thì đưa vào hàng cần xem
const LONG_MS: u32 = 300;
const OK_FILE: &str = "ok.json";

#[derive(Serialize, Clone)]
pub struct SayRow {
    /// Game thay tiếng gốc: số thứ tự đoạn tiếng. Game khác: vị trí câu.
    id: usize,
    /// Vị trí câu trong dự án (để sửa lời), None nếu đoạn tiếng chưa ghép với câu nào
    line: Option<usize>,
    /// Tên đoạn tiếng gốc để nghe ("" nếu game không có tiếng gốc cho câu này)
    ev: String,
    src: String,
    dst: String,
    speaker: String,
    /// Số câu đọc liền trong cùng đoạn tiếng, ngoài câu đầu
    more: usize,
    ms: u32,
    vi_ms: u32,
    /// "made" đã có tiếng Việt | "todo" tạo được nhưng chưa tạo | "keep" không tạo được, giữ tiếng gốc hoặc im lặng
    state: &'static str,
    /// Vì sao không tạo được (chỉ khi `state` là "keep")
    why: &'static str,
    long: bool,
    ok: bool,
    voice: String,
    /// Hồi trong cốt truyện, đoán từ tên đoạn tiếng ("" nếu game không thay tiếng gốc)
    story: String,
}

#[derive(Serialize, Default)]
pub struct SayCounts {
    all: usize,
    todo: usize,
    made: usize,
    review: usize,
    long: usize,
    ok: usize,
    keep: usize,
    /// Số câu đã có tiếng mà chưa đo được độ dài
    unmeasured: usize,
}

#[derive(Serialize)]
pub struct SayPage {
    swap: bool,
    total: usize,
    offset: usize,
    rows: Vec<SayRow>,
    counts: SayCounts,
    /// Vai và số câu của vai, nhiều câu trước
    roles: Vec<(String, usize)>,
    running: bool,
}

fn swap_dir(id: &str) -> PathBuf {
    audio_dir(id).join(loc::unreal_voice::SWAP_DIR)
}

fn out_dir(p: &Project) -> PathBuf {
    if p.kind == loc::EngineKind::Unreal {
        swap_dir(&p.id)
    } else {
        audio_dir(&p.id)
    }
}

fn oks(dir: &Path) -> BTreeMap<String, String> {
    std::fs::read(dir.join(OK_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_oks(dir: &Path, m: &BTreeMap<String, String>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Không tạo được thư mục tiếng: {e}"))?;
    std::fs::write(dir.join(OK_FILE), serde_json::to_vec(m).map_err(|e| e.to_string())?).map_err(|e| format!("Không lưu được dấu duyệt: {e}"))
}

/// Độ dài đã đo của một file tiếng (đọc bản sóng đã lưu, không giải mã)
fn cached_ms(dir: &Path, file: &str) -> u32 {
    use std::io::Read;
    let mut b = [0u8; 4];
    match std::fs::File::open(dir.join(format!("{file}.wave"))).and_then(|mut f| f.read_exact(&mut b)) {
        Ok(()) => u32::from_le_bytes(b),
        Err(_) => 0,
    }
}

/// Một dòng kèm khoá duyệt, dấu của tiếng hiện giờ và tên file tiếng Việt
struct Full {
    row: SayRow,
    key: String,
    sig: String,
    file: String,
}

fn build(p: &Project, have: &HashSet<String>) -> Vec<Full> {
    let dir = out_dir(p);
    let ok = oks(&dir);
    let mut out = Vec::new();
    let finish = |mut row: SayRow, key: String, sig: String, file: String| {
        if row.state == "made" {
            row.vi_ms = cached_ms(&dir, &file);
            row.long = row.ms > 0 && row.vi_ms > row.ms + LONG_MS;
            row.ok = ok.get(&key).is_some_and(|s| s == &sig);
        }
        Full { row, key, sig, file }
    };
    if p.kind == loc::EngineKind::Unreal {
        let vm = &p.dub.voicemap;
        let by_id: HashMap<String, usize> = p.units.iter().enumerate().map(|(i, u)| (dub::unit_id(u), i)).collect();
        let jobs: HashMap<usize, voicemap::Job> = voicemap::jobs(p).into_iter().map(|j| (j.n, j)).collect();
        let made = voicemap::made(&dir);
        for (n, c) in vm.clips.iter().enumerate() {
            let m = vm.matches.get(&c.id);
            let st = voicemap::state(m);
            if st == "skip" {
                continue;
            }
            let line = m.filter(|_| st == "ok").and_then(|m| by_id.get(&m.line)).copied();
            let u = line.map(|i| &p.units[i]);
            let job = jobs.get(&n);
            let speaker = u.map(|u| casting::who(p, u).speaker).filter(|s| !s.is_empty()).or_else(|| voicemap::event_speaker(&c.name)).unwrap_or_default();
            let (state, why) = match job {
                Some(j) if voicemap::is_made(&dir, &made, j) => ("made", ""),
                Some(_) => ("todo", ""),
                None if line.is_none() => ("keep", "chưa ghép với câu thoại nào"),
                None if u.is_some_and(|u| u.dst.is_empty()) => ("keep", "chưa dịch"),
                None => ("keep", "vai này chưa có giọng hoặc đang tắt tiếng"),
            };
            let row = SayRow {
                id: n,
                line,
                ev: c.name.clone(),
                src: u.map_or_else(|| c.heard.clone(), |u| u.src.clone()),
                dst: u.map(|u| u.dst.clone()).unwrap_or_default(),
                speaker,
                more: m.map_or(0, |m| m.more.len()),
                ms: c.ms,
                vi_ms: 0,
                state,
                why,
                long: false,
                ok: false,
                voice: job.map(|j| j.line.voice.clone()).unwrap_or_default(),
                story: story_label(&c.name),
            };
            out.push(finish(row, c.target.clone(), job.map(|j| j.line.file.clone()).unwrap_or_default(), format!("{}.mp3", c.target)));
        }
    } else if dub::supported(p.kind) {
        for (i, u) in p.units.iter().enumerate() {
            if !dub::is_dialogue(p.kind, u) {
                continue;
            }
            let l = dub::line(p, i);
            let (state, why) = match &l {
                Some(l) if have.contains(&l.file) => ("made", ""),
                Some(_) => ("todo", ""),
                None if u.dst.is_empty() => ("keep", "chưa dịch"),
                None => ("keep", "vai này đang tắt tiếng"),
            };
            let file = l.as_ref().map(|l| l.file.clone()).unwrap_or_default();
            let row = SayRow {
                id: i,
                line: Some(i),
                ev: String::new(),
                src: u.src.clone(),
                dst: u.dst.clone(),
                speaker: casting::who(p, u).speaker,
                more: 0,
                ms: 0,
                vi_ms: 0,
                state,
                why,
                long: false,
                ok: false,
                voice: l.map(|l| l.voice).unwrap_or_default(),
                story: String::new(),
            };
            out.push(finish(row, dub::unit_id(u), file.clone(), file));
        }
    }
    out
}

/// Tên hồi của một đoạn tiếng gốc theo tên sự kiện (dùng chung cho các bảng đoạn tiếng)
pub(crate) fn story_label(name: &str) -> String {
    loc::voice_order::chapter_label(loc::voice_order::key(name).chapter)
}

fn review(r: &SayRow) -> bool {
    r.state == "made" && r.long && !r.ok
}

/// Danh sách câu thoại cần lồng tiếng. `filter`: "all" | "todo" | "review" | "long" | "ok" | "keep".
/// `speaker`: chỉ câu của vai này. `q`: tìm trong lời gốc, lời Việt, tên vai.
#[tauri::command]
/// `order`: "game" xếp đoạn tiếng gốc theo cốt truyện (hồi, khu, cảnh); bỏ trống thì theo thứ tự trong file game.
pub fn loc_say_rows(app: AppHandle, filter: String, q: String, speaker: Option<String>, offset: usize, order: Option<String>) -> Result<SayPage, String> {
    with(&app, |p, s| {
        let all = build(p, &s.voice_have);
        let mut counts = SayCounts { all: all.len(), ..Default::default() };
        let mut roles: BTreeMap<String, usize> = BTreeMap::new();
        for f in &all {
            let r = &f.row;
            match r.state {
                "todo" => counts.todo += 1,
                "made" => counts.made += 1,
                _ => counts.keep += 1,
            }
            counts.long += usize::from(r.long);
            counts.ok += usize::from(r.ok);
            counts.review += usize::from(review(r));
            counts.unmeasured += usize::from(r.state == "made" && r.vi_ms == 0);
            *roles.entry(r.speaker.clone()).or_default() += 1;
        }
        let mut roles: Vec<(String, usize)> = roles.into_iter().collect();
        roles.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let q = q.trim().to_lowercase();
        let rows: Vec<SayRow> = all
            .into_iter()
            .map(|f| f.row)
            .filter(|r| match filter.as_str() {
                "todo" => r.state == "todo",
                "review" => review(r),
                "long" => r.long,
                "ok" => r.ok,
                "keep" => r.state == "keep",
                _ => true,
            })
            .filter(|r| speaker.as_ref().is_none_or(|sp| &r.speaker == sp))
            .filter(|r| q.is_empty() || r.src.to_lowercase().contains(&q) || r.dst.to_lowercase().contains(&q) || r.speaker.to_lowercase().contains(&q))
            .collect();
        let mut rows = rows;
        if order.as_deref() == Some("game") && !rows.is_empty() && !rows[0].ev.is_empty() {
            rows.sort_by_cached_key(|r| loc::voice_order::key(&r.ev));
        }
        let total = rows.len();
        Ok(SayPage { swap: p.kind == loc::EngineKind::Unreal, total, offset, rows: rows.into_iter().skip(offset).take(PAGE).collect(), counts, roles, running: s.dubbing })
    })
}

/// Đo độ dài những tiếng Việt đã tạo mà chưa đo (giải mã file, lưu bản sóng). Trả về số file đã đo.
#[tauri::command]
pub async fn loc_say_measure(app: AppHandle) -> Result<usize, String> {
    let (dir, files) = with(&app, |p, s| Ok((out_dir(p), build(p, &s.voice_have).into_iter().filter(|f| f.row.state == "made" && f.row.vi_ms == 0).map(|f| f.file).collect::<Vec<_>>())))?;
    rt().spawn_blocking(move || files.iter().filter(|f| loc::wave::load(&dir, f).is_some()).count()).await.map_err(|e| e.to_string())
}

/// Duyệt hoặc bỏ duyệt các câu (chỉ câu đã có tiếng mới duyệt được). Trả về số câu đã đổi.
#[tauri::command]
pub fn loc_say_ok(app: AppHandle, ids: Vec<usize>, on: bool) -> Result<usize, String> {
    mark(&app, |r| ids.contains(&r.id), on)
}

/// Duyệt mọi câu đã có tiếng mà không nằm trong hàng cần xem
#[tauri::command]
pub fn loc_say_ok_rest(app: AppHandle) -> Result<usize, String> {
    mark(&app, |r| !r.long, true)
}

fn mark(app: &AppHandle, pick: impl Fn(&SayRow) -> bool, on: bool) -> Result<usize, String> {
    with(app, |p, s| {
        let dir = out_dir(p);
        let mut ok = oks(&dir);
        let mut n = 0;
        for f in build(p, &s.voice_have) {
            if f.row.state != "made" || f.row.ok == on || !pick(&f.row) {
                continue;
            }
            if on {
                ok.insert(f.key, f.sig);
            } else {
                ok.remove(&f.key);
            }
            n += 1;
        }
        if n > 0 {
            save_oks(&dir, &ok)?;
        }
        Ok(n)
    })
}

/// Đọc thử một câu bằng một giọng khác để so sánh (không lưu, không đổi gì trong dự án). Trả về địa chỉ `data:`.
#[tauri::command]
pub async fn loc_say_try(app: AppHandle, id: usize, voice: String) -> Result<String, String> {
    let c = cfg(&app);
    let (pid, mut line) = with(&app, |p, _| {
        let l = if p.kind == loc::EngineKind::Unreal { voicemap::jobs(p).into_iter().find(|j| j.n == id).map(|j| j.line) } else { dub::spoken_base(p, id) };
        Ok((p.id.clone(), l.ok_or("Câu này chưa đọc được: cần có lời Việt và đã ghép với câu thoại")?))
    })?;
    line.voice = voice;
    line.tone = String::new();
    line.speed = 1.0;
    let http = app.state::<AppState>().http.clone();
    let audio = crate::locdub::render(&http, &c, &pid, &line).await?;
    Ok(format!("data:audio/mpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(audio)))
}
