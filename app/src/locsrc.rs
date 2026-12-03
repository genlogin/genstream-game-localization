//! Tiếng gốc của dự án: mọi đoạn tiếng thoại đã trích từ game, mỗi đoạn kèm chữ của nó và người nói. Chữ có ba nguồn:
//! câu thoại của game đã ghép chắc, chữ nghe ra từ tiếng (lời dẫn, đoạn phim game không có chữ), hoặc chưa có. Câu nghe
//! ra được thêm vào Bảng câu (`loc::HEARD_FILE`) để dịch và lồng tiếng như câu thường.
//! Mỗi việc là một lệnh, dùng cho cả giao diện (tab Tiếng gốc) lẫn công cụ MCP.

use crate::locapp::{save, with};
use gentrans_core::loc::voice_cast as vcast;
use gentrans_core::loc::{self, casting, dub, voicemap, Project};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use tauri::AppHandle;

/// Một câu của sổ chia vai thuộc một đoạn tiếng: (lúc bắt đầu, vai, lời, file WAV đã tách)
/// (bắt đầu, người nói, chữ, file câu mẫu, hết lúc) tính bằng ms
type Part = (u32, String, String, String, u32);

/// Sổ chia vai theo đoạn tiếng: tên sự kiện -> các câu đã tách
fn parts_by_event(id: &str) -> HashMap<String, Vec<Part>> {
    let dir = loc::dub::audio_dir(&loc::projects_dir(), id).join(vcast::DIR);
    let c = vcast::load(&dir);
    let mut out: HashMap<String, Vec<Part>> = HashMap::new();
    for g in &c.groups {
        let role = g.role();
        for cl in &g.clips {
            out.entry(cl.event.clone()).or_default().push((cl.start, role.clone(), cl.text.clone(), if cl.off { String::new() } else { cl.file.clone() }, cl.start + cl.ms));
        }
    }
    for cl in &c.unassigned {
        out.entry(cl.event.clone()).or_default().push((cl.start, String::new(), cl.text.clone(), String::new(), cl.start + cl.ms));
    }
    for v in out.values_mut() {
        v.sort_by_key(|p| p.0);
    }
    out
}

fn is_scene(c: &voicemap::Clip) -> bool {
    let n = c.name.to_ascii_lowercase();
    c.ms >= 15_000 || n.contains("_seq") || n.contains("_mv")
}

#[derive(Serialize, Clone)]
pub struct SrcRow {
    /// Số thứ tự đoạn tiếng trong dự án
    pub n: usize,
    pub id: String,
    pub name: String,
    pub ms: u32,
    /// "scene" (đoạn phim, nhiều câu) | "line"
    pub kind: &'static str,
    /// Nguồn chữ: "game" (câu thoại của game) | "heard" (chữ nghe ra, đã ở Bảng câu) | "pending" (có chữ nghe ra, chưa
    /// thêm vào Bảng câu) | "todo" (chưa chép lời) | "none" (không có lời, giữ tiếng gốc)
    pub src: &'static str,
    pub text: String,
    /// Bản dịch (câu đã vào Bảng câu)
    pub dst: String,
    /// Người nói ("" = chưa rõ)
    pub speaker: String,
    /// Số câu (đoạn phim cắt theo câu)
    pub lines: usize,
    /// Số câu mẫu của đoạn đang dùng để luyện giọng nhân vật
    pub samples: usize,
    /// Hồi trong cốt truyện, đoán từ tên đoạn
    pub story: String,
}

#[derive(Serialize, Default)]
pub struct SrcCounts {
    pub all: usize,
    pub game: usize,
    pub heard: usize,
    pub pending: usize,
    pub todo: usize,
    pub none: usize,
    pub scene: usize,
    pub line: usize,
    pub known: usize,
    pub unknown: usize,
    pub seconds: f32,
}

#[derive(Serialize)]
pub struct SrcView {
    pub counts: SrcCounts,
    /// Số hàng khớp bộ lọc
    pub total: usize,
    pub rows: Vec<SrcRow>,
}

fn rows(p: &Project, parts: &HashMap<String, Vec<Part>>) -> Vec<SrcRow> {
    let vm = &p.dub.voicemap;
    let by_id: HashMap<String, usize> = p.units.iter().enumerate().map(|(i, u)| (dub::unit_id(u), i)).collect();
    vm.clips
        .iter()
        .enumerate()
        .map(|(n, c)| {
            let m = vm.matches.get(&c.id);
            let st = voicemap::state(m);
            let ps = parts.get(&c.name).map(Vec::as_slice).unwrap_or_default();
            let samples = ps.iter().filter(|x| !x.3.is_empty()).count();
            let cast_role = ps.iter().find(|x| !x.1.is_empty()).map(|x| x.1.clone()).unwrap_or_default();
            // Đoạn dài chưa đo (ms = 0): lấy chỗ hết của câu cuối đã cắt trong sổ chia vai
            let ms = if c.ms > 0 { c.ms } else { ps.iter().map(|x| x.4).max().unwrap_or(0) };
            let kind = if is_scene(c) || ms >= 15_000 { "scene" } else { "line" };
            if st == "skip" {
                return SrcRow { n, id: c.id.clone(), name: c.name.clone(), ms, kind, src: "none", text: String::new(), dst: String::new(), speaker: cast_role, lines: 0, samples, story: crate::locsay::story_label(&c.name) };
            }
            if st == "ok" {
                let m = m.unwrap();
                let idx: Vec<usize> = std::iter::once(&m.line).chain(&m.more).filter_map(|id| by_id.get(id).copied()).collect();
                let units: Vec<&loc::Unit> = idx.iter().filter_map(|&i| p.units.get(i)).collect();
                let join = |f: fn(&loc::Unit) -> &str| units.iter().map(|u| f(u)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
                let speaker = units.first().map(|u| casting::who(p, u).speaker).filter(|s| !s.is_empty()).unwrap_or(cast_role);
                let src = if m.by == "own" { "heard" } else { "game" };
                return SrcRow { n, id: c.id.clone(), name: c.name.clone(), ms, kind, src, text: join(|u| &u.src), dst: join(|u| &u.dst), speaker, lines: units.len(), samples, story: crate::locsay::story_label(&c.name) };
            }
            let heard: Vec<&str> = ps.iter().map(|x| x.2.trim()).filter(|t| !t.is_empty()).collect();
            let (src, text, lines) = if !heard.is_empty() {
                ("pending", heard.join(" "), heard.len())
            } else if !c.heard.trim().is_empty() {
                ("pending", c.heard.trim().to_string(), 1)
            } else {
                ("todo", String::new(), 0)
            };
            SrcRow { n, id: c.id.clone(), name: c.name.clone(), ms, kind, src, text, dst: String::new(), speaker: cast_role, lines, samples, story: crate::locsay::story_label(&c.name) }
        })
        .collect()
}

fn keep(r: &SrcRow, filter: &str) -> bool {
    match filter {
        "game" => r.src == "game",
        "heard" => r.src == "heard" || r.src == "pending",
        "pending" => r.src == "pending",
        "todo" => r.src == "todo",
        "none" => r.src == "none",
        "scene" => r.kind == "scene",
        "line" => r.kind == "line",
        "known" => !r.speaker.is_empty(),
        "unknown" => r.speaker.is_empty() && r.src != "none",
        _ => true,
    }
}

/// Danh sách đoạn tiếng gốc của dự án đang mở. `filter`: all | game | heard | pending | todo | none | scene | line |
/// known | unknown. `q`: tìm trong tên đoạn, chữ, bản dịch, người nói. `order`: "game" xếp theo cốt truyện.
#[tauri::command]
pub fn loc_src_rows(app: AppHandle, filter: String, q: String, offset: usize, limit: usize, speaker: Option<String>, order: Option<String>) -> Result<SrcView, String> {
    let id = with(&app, |p, _| Ok(p.id.clone()))?;
    let parts = parts_by_event(&id);
    let all = with(&app, |p, _| Ok(rows(p, &parts)))?;
    let mut c = SrcCounts { all: all.len(), ..Default::default() };
    for r in &all {
        match r.src {
            "game" => c.game += 1,
            "heard" => c.heard += 1,
            "pending" => c.pending += 1,
            "todo" => c.todo += 1,
            _ => c.none += 1,
        }
        if r.kind == "scene" {
            c.scene += 1
        } else {
            c.line += 1
        }
        if r.src != "none" {
            if r.speaker.is_empty() {
                c.unknown += 1
            } else {
                c.known += 1
            }
        }
        c.seconds += r.ms as f32 / 1000.0;
    }
    let q = q.trim().to_lowercase();
    let hits: Vec<SrcRow> = all
        .into_iter()
        .filter(|r| keep(r, &filter))
        // Màn Giọng: chỉ các đoạn của một vai ("?" = đoạn chưa rõ vai)
        .filter(|r| match speaker.as_deref() {
            None | Some("") => true,
            Some("?") => r.speaker.is_empty() && r.src != "none",
            Some(s) => r.speaker == s,
        })
        .filter(|r| q.is_empty() || [&r.name, &r.text, &r.dst, &r.speaker].iter().any(|s| s.to_lowercase().contains(&q)))
        .collect();
    let mut hits = hits;
    if order.as_deref() == Some("game") {
        hits.sort_by_cached_key(|r| loc::voice_order::key(&r.name));
    }
    let total = hits.len();
    let limit = if limit == 0 { 200 } else { limit.min(2000) };
    Ok(SrcView { counts: c, total, rows: hits.into_iter().skip(offset).take(limit).collect() })
}

#[derive(Serialize)]
pub struct SrcPart {
    pub start: u32,
    pub speaker: String,
    pub text: String,
    /// File câu mẫu đã tách (nghe bằng `vlab_cast_wav`), "" = không có
    pub file: String,
}

#[derive(Serialize)]
pub struct SrcDetail {
    #[serde(flatten)]
    pub row: SrcRow,
    /// Các câu trong đoạn (đoạn phim cắt theo câu), theo thứ tự
    pub parts: Vec<SrcPart>,
    /// Chữ nghe ra cả đoạn
    pub heard: String,
}

/// Một đoạn tiếng gốc kèm các câu đã cắt
#[tauri::command]
pub fn loc_src_detail(app: AppHandle, n: usize) -> Result<SrcDetail, String> {
    let id = with(&app, |p, _| Ok(p.id.clone()))?;
    let parts = parts_by_event(&id);
    with(&app, |p, _| {
        let c = p.dub.voicemap.clips.get(n).ok_or("Không có đoạn tiếng này")?;
        let row = rows(p, &parts).into_iter().nth(n).ok_or("Không có đoạn tiếng này")?;
        let ps = parts.get(&c.name).cloned().unwrap_or_default();
        Ok(SrcDetail { row, parts: ps.into_iter().map(|(start, speaker, text, file, _)| SrcPart { start, speaker, text, file }).collect(), heard: c.heard.trim().to_string() })
    })
}

/// Các câu nghe ra của những đoạn chưa có câu thoại game (`n` = None: mọi đoạn)
fn heard_lines(p: &Project, parts: &HashMap<String, Vec<Part>>, only: Option<usize>) -> Vec<voicemap::HeardLine> {
    let vm = &p.dub.voicemap;
    let mut out = Vec::new();
    for (k, c) in vm.clips.iter().enumerate() {
        if only.is_some_and(|n| n != k) {
            continue;
        }
        let m = vm.matches.get(&c.id);
        if m.is_some_and(|m| m.skip || (voicemap::state(Some(m)) == "ok" && m.by != "own")) {
            continue;
        }
        let ps: Vec<&Part> = parts.get(&c.name).map(|v| v.iter().filter(|x| !x.2.trim().is_empty()).collect()).unwrap_or_default();
        if !ps.is_empty() {
            for x in ps {
                out.push(voicemap::HeardLine { clip: c.id.clone(), start: x.0, text: x.2.trim().to_string(), speaker: x.1.clone() });
            }
        } else if !c.heard.trim().is_empty() {
            let speaker = parts.get(&c.name).and_then(|v| v.iter().find(|x| !x.1.is_empty())).map(|x| x.1.clone()).unwrap_or_default();
            out.push(voicemap::HeardLine { clip: c.id.clone(), start: 0, text: c.heard.trim().to_string(), speaker });
        }
    }
    out
}

#[derive(Serialize)]
pub struct AddHeard {
    /// Số câu mới thêm vào Bảng câu
    pub added: usize,
    /// Số đoạn tiếng đã có chữ trong Bảng câu nhờ lần này
    pub clips: usize,
}

/// Thêm chữ nghe ra của các đoạn tiếng chưa có câu thoại game (lời dẫn, đoạn phim) vào Bảng câu để dịch và lồng tiếng.
/// `n`: chỉ một đoạn; bỏ trống: mọi đoạn.
#[tauri::command]
pub fn loc_src_add_heard(app: AppHandle, n: Option<usize>) -> Result<AddHeard, String> {
    let id = with(&app, |p, _| Ok(p.id.clone()))?;
    let parts = parts_by_event(&id);
    with(&app, |p, _| {
        let lines = heard_lines(p, &parts, n);
        let clips = lines.iter().map(|l| l.clip.as_str()).collect::<std::collections::BTreeSet<_>>().len();
        let added = voicemap::add_heard(p, &lines);
        save(p)?;
        Ok(AddHeard { added, clips })
    })
}

/// Đổi người nói của một đoạn tiếng: các câu nghe ra của đoạn, hoặc câu thoại game đã ghép với nó
#[tauri::command]
pub fn loc_src_speaker(app: AppHandle, n: usize, speaker: String) -> Result<usize, String> {
    with(&app, |p, _| {
        let c = p.dub.voicemap.clips.get(n).ok_or("Không có đoạn tiếng này")?.clone();
        let speaker = speaker.trim().to_string();
        let mut k = voicemap::set_heard_speaker(p, &c.id, &speaker);
        if k == 0 {
            if let Some(m) = p.dub.voicemap.matches.get(&c.id).filter(|m| voicemap::state(Some(m)) == "ok").cloned() {
                let by_id: BTreeMap<String, usize> = p.units.iter().enumerate().map(|(i, u)| (dub::unit_id(u), i)).collect();
                let idx: Vec<usize> = std::iter::once(&m.line).chain(&m.more).filter_map(|id| by_id.get(id).copied()).collect();
                for i in idx {
                    let uid = dub::unit_id(&p.units[i]);
                    p.dub.picks.insert(uid, casting::Pick { speaker: speaker.clone(), ai: false, conf: 100, why: "Người làm chọn ở Tiếng gốc".into() });
                    k += 1;
                }
            }
        }
        if k == 0 {
            return Err("Đoạn này chưa có câu trong Bảng câu: bấm Thêm chữ nghe ra vào Bảng câu trước".into());
        }
        save(p)?;
        Ok(k)
    })
}

/// Bỏ qua một đoạn tiếng (tiếng kêu, không có lời): giữ tiếng gốc, không dịch
#[tauri::command]
pub fn loc_src_skip(app: AppHandle, n: usize, on: bool) -> Result<(), String> {
    with(&app, |p, _| {
        voicemap::skip(p, n, on)?;
        save(p)
    })
}
