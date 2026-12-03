//! Mode Việt hoá game: nhập thư mục game, trích chữ, dịch theo lô, sửa từng câu, cài thử vào game,
//! gỡ, và xuất bộ cài `.zip`. Game Unity: thu chữ lúc chơi qua cổng CustomTranslate của XUnity.

use crate::{new_translator, notify, open_memory, rt, AppState};
use gentrans_core::config::Config;
use gentrans_core::loc::{self, installer, unity, EngineKind, Project, Unit, DONE, EDITED, FAILED, FROM_MEMORY, PENDING};
use gentrans_core::translate::{Translation, TranslationService};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const AI_BATCH: usize = 20;
const PLAIN_BATCH: usize = 4;
const PAGE: usize = 200;

#[derive(Default)]
pub struct LocState {
    /// Dự án đang mở
    project: Option<Project>,
    running: bool,
    cancel: Arc<AtomicBool>,
    translator: Option<Arc<TranslationService>>,
    /// Máy chủ thu chữ Unity đang chạy
    collector: Option<tokio::task::JoinHandle<()>>,
    /// Lồng tiếng: đang tạo tiếng, cờ dừng, tên các file tiếng đã có của dự án đang mở
    pub(crate) dubbing: bool,
    pub(crate) dub_cancel: Arc<AtomicBool>,
    /// Kết quả lần tạo tiếng gần nhất: (id dự án, số câu tạo được, số câu lỗi, bị dừng, lỗi cuối)
    pub(crate) dub_last: Option<(String, usize, usize, bool, String)>,
    pub(crate) voice_have: std::collections::HashSet<String>,
    /// Hoàn tác và làm lại: mỗi bước là trạng thái cũ của các câu đã đổi
    undo: Vec<Vec<Change>>,
    redo: Vec<Vec<Change>>,
    /// Kết quả lần quét lại game gần nhất của dự án đang mở
    last_scan: Option<loc::compare::Scan>,
}

/// Trạng thái của một câu trước khi đổi
#[derive(Clone)]
struct Change {
    i: usize,
    src: String,
    dst: String,
    st: u8,
    ok: bool,
}

fn snapshot(p: &Project, i: usize) -> Option<Change> {
    p.units.get(i).map(|u| Change { i, src: u.src.clone(), dst: u.dst.clone(), st: u.st, ok: u.ok })
}

/// Ghi một bước vào lịch sử hoàn tác
fn record(app: &AppHandle, changes: Vec<Change>) {
    if changes.is_empty() {
        return;
    }
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    s.undo.push(changes);
    if s.undo.len() > 200 {
        s.undo.remove(0);
    }
    s.redo.clear();
}

/// Đưa các câu về trạng thái đã ghi; trả về trạng thái vừa bị thay (để đi ngược lại)
fn swap(p: &mut Project, changes: &[Change]) -> Vec<Change> {
    let mut back = Vec::new();
    for c in changes {
        // Bảng đã trích lại thì vị trí có thể lệch: chỉ đổi khi câu gốc còn khớp
        if p.units.get(c.i).is_some_and(|u| u.src == c.src) {
            back.extend(snapshot(p, c.i));
            let u = &mut p.units[c.i];
            u.dst = c.dst.clone();
            u.st = c.st;
            u.ok = c.ok;
        }
    }
    back
}

impl LocState {
    pub(crate) fn project(&self) -> Option<&Project> {
        self.project.as_ref()
    }
}

#[derive(Serialize, Clone)]
pub struct Info {
    id: String,
    name: String,
    kind: EngineKind,
    engine: &'static str,
    root: String,
    total: usize,
    done: usize,
    failed: usize,
    warn: usize,
    running: bool,
    installed: bool,
    collecting: bool,
    replace_font: bool,
    notes: Vec<String>,
    loaders: Vec<String>,
    /// Unity: công cụ nạp có sẵn trong Studio hợp với game này; rỗng nếu chưa có sẵn (IL2CPP)
    loader_builtin: String,
    /// Thư mục game còn trên máy này không
    exists: bool,
    /// Loại game này chèn được tiếng lồng không
    dub_supported: bool,
    /// Game phát tiếng thoại từ file tiếng có sẵn: lồng tiếng bằng cách thay từng đoạn tiếng gốc (Ghép tiếng gốc)
    voice_swap: bool,
    dub_include: bool,
    /// Số câu thoại cần tiếng và số câu đã có tiếng
    dub_lines: usize,
    dub_done: usize,
    dubbing: bool,
    can_undo: bool,
    can_redo: bool,
    pack: loc::PackMeta,
    /// Số câu đã duyệt
    approved: usize,
    /// Lần lưu cuối (giây từ 1970)
    modified: u64,
    /// Số nhân vật có lời thoại
    speakers: usize,
    /// Số câu mới hoặc bị game đổi từ lần quét lại gần nhất, chưa xử lý
    new_lines: usize,
}

#[derive(Serialize, Clone)]
pub struct Row {
    i: usize,
    file: String,
    ctx: String,
    src: String,
    dst: String,
    st: u8,
    /// Mã của game có trong câu gốc mà bản dịch thiếu
    missing: Vec<String>,
    /// Câu thoại lồng tiếng được (bảng hiện nút nghe)
    speak: bool,
    /// Đã duyệt
    ok: bool,
    /// Có nguy cơ tràn khung thoại
    long: bool,
    /// Đại từ trong bản dịch trái với cách xưng hô đã đặt cho người nói
    addr: Vec<String>,
    /// Dấu của lần quét lại game: 1 = câu mới, 2 = game đã đổi câu gốc
    chg: u8,
    /// Người nói ("" nếu không phải lời thoại hoặc chưa rõ)
    speaker: String,
}

#[derive(Serialize)]
pub struct Page {
    total: usize,
    offset: usize,
    rows: Vec<Row>,
    files: Vec<FileStat>,
}

#[derive(Serialize)]
pub struct FileStat {
    name: String,
    total: usize,
    done: usize,
}

/// Cấu hình đang dùng: thiết lập chung của Studio, đè bằng thiết lập riêng của dự án đang mở.
/// Không gọi khi đang giữ khoá `loc`.
pub(crate) fn cfg(app: &AppHandle) -> Config {
    let st = app.state::<AppState>();
    let base = st.cfg.lock().unwrap().clone();
    let s = st.loc.lock().unwrap();
    match &s.project {
        Some(p) => p.config(&base),
        None => base,
    }
}

/// Đang dịch hoặc đang tạo tiếng (đóng app lúc này thì hỏi lại)
pub(crate) fn busy(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    let s = st.loc.lock().unwrap();
    s.running || s.dubbing
}

/// Dừng mọi việc đang chạy nền và ghi bộ nhớ dịch xuống đĩa (trước khi thoát)
pub(crate) fn stop_all(app: &AppHandle) {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    s.cancel.store(true, Ordering::Relaxed);
    s.dub_cancel.store(true, Ordering::Relaxed);
    if let Some(h) = s.collector.take() {
        h.abort();
    }
    if let Some(t) = &s.translator {
        t.flush();
    }
    if let Some(p) = &s.project {
        let _ = save(p);
    }
}

/// Ghi bộ nhớ dịch đang dùng xuống đĩa
pub(crate) fn flush_memory(app: &AppHandle) {
    if let Some(t) = app.state::<AppState>().loc.lock().unwrap().translator.as_ref() {
        t.flush();
    }
}

/// Bỏ dịch vụ dịch đang giữ (sau khi sửa tay bộ nhớ dịch hoặc đổi thiết lập), lần dịch sau tạo lại
pub(crate) fn drop_translator(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    if s.running {
        return Err("Đang dịch, bấm Dừng rồi mới sửa bộ nhớ dịch".into());
    }
    if let Some(t) = s.translator.take() {
        t.flush();
    }
    Ok(())
}

fn modified(id: &str) -> u64 {
    std::fs::metadata(Project::path(&loc::projects_dir(), id)).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

pub(crate) fn info(p: &Project, s: &LocState) -> Info {
    let lines = loc::dub::lines(p);
    let mine = s.project.as_ref().is_none_or(|x| x.id == p.id);
    // Dự án đang mở: danh sách tiếng đã có nằm sẵn trong bộ nhớ; dự án khác thì đọc thư mục tiếng của nó
    let open = s.project.as_ref().is_some_and(|x| x.id == p.id);
    let on_disk = if open { Default::default() } else { loc::dub::existing(&loc::dub::audio_dir(&loc::projects_dir(), &p.id)) };
    let have = if open { &s.voice_have } else { &on_disk };
    // Game thay tiếng gốc (Unreal): câu cần tiếng là các đoạn tiếng đã ghép chắc với một câu đã dịch
    let swap = p.kind == EngineKind::Unreal;
    let (swap_lines, swap_done) = if swap {
        let dir = loc::dub::audio_dir(&loc::projects_dir(), &p.id).join(loc::unreal_voice::SWAP_DIR);
        let (jobs, made) = (loc::voicemap::jobs(p), loc::voicemap::made(&dir));
        (jobs.len(), jobs.iter().filter(|j| loc::voicemap::is_made(&dir, &made, j)).count())
    } else {
        (0, 0)
    };
    Info {
        id: p.id.clone(),
        name: p.name.clone(),
        kind: p.kind,
        engine: p.kind.label(),
        root: p.root.to_string_lossy().to_string(),
        total: p.units.len(),
        done: p.units.iter().filter(|u| !u.dst.is_empty()).count(),
        failed: p.units.iter().filter(|u| u.st == FAILED).count(),
        warn: p.units.iter().filter(|u| !loc::missing_codes(p.kind, &u.src, &u.dst).is_empty()).count(),
        running: s.running && s.project.as_ref().is_some_and(|x| x.id == p.id),
        installed: installer::is_installed(&p.root),
        collecting: s.collector.is_some() && s.project.as_ref().is_some_and(|x| x.id == p.id),
        replace_font: p.replace_font,
        // Unity: ghi chú tính lại theo game hiện tại, để dự án cũ không còn lời nhắc tự tải công cụ nạp
        notes: if p.kind == EngineKind::Unity { unity::detect(&p.root, &p.name).map(|d| d.notes).unwrap_or_else(|| p.notes.clone()) } else { p.notes.clone() },
        loaders: p.loader_zips.iter().map(|z| z.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect(),
        loader_builtin: if p.kind == EngineKind::Unity { unity::bundled_label(&p.root).unwrap_or_default() } else { String::new() },
        exists: p.root.is_dir(),
        dub_supported: loc::dub::supported(p.kind),
        dub_include: p.dub.include,
        voice_swap: swap,
        dub_lines: if swap { swap_lines } else { lines.len() },
        dub_done: if swap { swap_done } else { lines.iter().filter(|l| have.contains(&l.file)).count() },
        dubbing: s.dubbing && mine,
        can_undo: mine && !s.undo.is_empty(),
        can_redo: mine && !s.redo.is_empty(),
        pack: p.pack.clone(),
        approved: p.units.iter().filter(|u| u.ok && !u.dst.is_empty()).count(),
        modified: modified(&p.id),
        speakers: p.speakers(),
        new_lines: p.units.iter().filter(|u| u.chg != 0).count(),
    }
}

fn row(p: &Project, i: usize) -> Row {
    let u = &p.units[i];
    Row { i, file: u.file.clone(), ctx: u.ctx.clone(), src: u.src.clone(), dst: u.dst.clone(), st: u.st, missing: loc::missing_codes(p.kind, &u.src, &u.dst), speak: loc::dub::line(p, i).is_some(), ok: u.ok, long: loc::qa::too_long(p.kind, u), addr: loc::address::wrong_in(p, u), chg: u.chg, speaker: loc::casting::who(p, u).speaker }
}

/// Chạy `f` trên dự án đang mở
pub(crate) fn with<T>(app: &AppHandle, f: impl FnOnce(&mut Project, &LocState) -> Result<T, String>) -> Result<T, String> {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    let mut p = s.project.take().ok_or("Chưa mở dự án Việt hoá nào")?;
    let r = f(&mut p, &s);
    s.project = Some(p);
    r
}

pub(crate) fn save(p: &Project) -> Result<(), String> {
    p.save(&loc::projects_dir())
}

pub(crate) fn emit_info(app: &AppHandle) {
    let st = app.state::<AppState>();
    let s = st.loc.lock().unwrap();
    if let Some(p) = &s.project {
        let _ = app.emit("loc-info", info(p, &s));
    }
}

/// Danh sách dự án đã lưu, mới sửa lên đầu
#[tauri::command]
pub fn loc_list(app: AppHandle) -> Vec<Info> {
    let dir = loc::projects_dir();
    let st = app.state::<AppState>();
    let s = st.loc.lock().unwrap();
    let mut items: Vec<(std::time::SystemTime, Info)> = Vec::new();
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.extension().is_some_and(|x| x == "json") {
            let id = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            // Dự án đang mở: lấy bản trong bộ nhớ (mới hơn file)
            let p = match &s.project {
                Some(p) if p.id == id => Some(p.clone()),
                _ => Project::load(&dir, &id).ok(),
            };
            if let Some(p) = p {
                let t = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                items.push((t, info(&p, &s)));
            }
        }
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    items.into_iter().map(|x| x.1).collect()
}

fn open(app: &AppHandle, p: Project) -> Result<Info, String> {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    if s.running {
        return Err("Đang dịch một game khác, chờ xong hoặc bấm Dừng".into());
    }
    if let Some(h) = s.collector.take() {
        h.abort();
    }
    if s.dubbing {
        return Err("Đang tạo tiếng cho một game khác, chờ xong hoặc bấm Dừng".into());
    }
    s.undo.clear();
    s.redo.clear();
    s.last_scan = None;
    s.voice_have = loc::dub::existing(&loc::dub::audio_dir(&loc::projects_dir(), &p.id));
    s.project = None;
    let i = info(&p, &s);
    s.project = Some(p);
    Ok(i)
}

/// Mở hộp chọn thư mục. Trả về đường dẫn, hoặc lỗi "Đã huỷ".
#[tauri::command]
pub async fn loc_pick_folder(app: AppHandle, title: String) -> Result<String, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title(title).blocking_pick_folder()).await.map_err(|e| e.to_string())?.ok_or("Đã huỷ")?;
    Ok(picked.into_path().map_err(|e| e.to_string())?.to_string_lossy().to_string())
}

#[derive(Serialize)]
pub struct ProbeInfo {
    #[serde(flatten)]
    probe: loc::Probe,
    /// Thư mục này đã có dự án: mã và tên dự án đó
    existing: Option<(String, String)>,
}

pub(crate) fn find_by_root(root: &std::path::Path) -> Option<Project> {
    let dir = loc::projects_dir();
    std::fs::read_dir(&dir).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")).filter_map(|e| Project::load(&dir, &e.path().file_stem()?.to_string_lossy()).ok()).find(|p| p.root == root)
}

/// Bước 2 của tạo dự án: xem thư mục game là loại gì, có bao nhiêu chữ. Chưa lưu gì.
#[tauri::command]
pub async fn loc_probe(path: String) -> Result<ProbeInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let probe = loc::probe(&PathBuf::from(path))?;
        let existing = find_by_root(std::path::Path::new(&probe.root)).map(|p| (p.id, p.name));
        Ok(ProbeInfo { probe, existing })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Thiết lập người dùng chọn ở bước 3 của tạo dự án
#[derive(serde::Deserialize)]
pub struct NewProject {
    path: String,
    name: String,
    engine: Option<gentrans_core::config::TranslateEngine>,
    style: Option<String>,
    use_common: bool,
    /// Lồng tiếng: đóng tiếng vào bộ cài, giọng mặc định, giữ tiếng gốc của game
    dub: bool,
    voice: String,
    keep_original: bool,
    /// Ngôn ngữ gốc của game và ngôn ngữ dịch sang. Trống: theo thiết lập chung lúc tạo.
    #[serde(default)]
    src_lang: String,
    #[serde(default)]
    dst_lang: String,
    /// Khoá AES của game Unreal mã hoá gói, người dùng dán ở màn Bắt đầu
    #[serde(default)]
    pak_key: String,
}

/// Mã dự án chưa ai dùng, đặt theo tên
fn free_id(name: &str) -> String {
    let dir = loc::projects_dir();
    let base = loc::slug(name);
    let mut id = base.clone();
    let mut n = 1;
    while Project::path(&dir, &id).exists() {
        n += 1;
        id = format!("{base}-{n}");
    }
    id
}

/// Tạo dự án từ thư mục game: nhận loại game, trích chữ, lưu và mở
#[tauri::command]
pub fn loc_create(app: AppHandle, new: NewProject) -> Result<Info, String> {
    let d = loc::detect(&PathBuf::from(&new.path))?;
    let name = if new.name.trim().is_empty() { d.name.clone() } else { new.name.trim().to_string() };
    let mut p = Project { id: free_id(&name), name, kind: d.kind, root: d.root.clone(), prefix: d.prefix, marker: d.marker, notes: d.notes, units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
    p.settings.engine = new.engine;
    p.settings.style = new.style.filter(|s| !s.is_empty());
    p.settings.use_common = new.use_common;
    p.settings.pak_key = new.pak_key.trim().to_string();
    // Ghi hẳn ngôn ngữ vào dự án, để đổi ngôn ngữ mặc định sau này không làm đổi dự án đã tạo
    let base = app.state::<AppState>().cfg.lock().unwrap().translate.clone();
    p.settings.src_lang = if new.src_lang.is_empty() { base.source_lang } else { new.src_lang };
    p.settings.dst_lang = if gentrans_core::config::is_target(&new.dst_lang) { new.dst_lang } else { base.target_lang };
    p.settings.font.main = loc::fonts::default_for(&p.settings.dst_lang).into();
    p.dub.include = new.dub && loc::dub::supported(p.kind);
    if !new.voice.is_empty() && new.voice != loc::dub::GOOGLE {
        p.dub.default_voice = new.voice;
    }
    p.dub.mix.keep_original = new.keep_original;
    match loc::extract(&p) {
        Ok(units) => {
            p.merge_units(units);
        }
        Err(e) => p.notes.push(e),
    }
    save(&p)?;
    open(&app, p)
}

/// Lệnh Lưu của menu Tệp: ghi dự án đang mở xuống đĩa ngay (Studio vẫn tự lưu sau mỗi thay đổi)
#[tauri::command]
pub fn loc_save(app: AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let s = st.loc.lock().unwrap();
    match &s.project {
        Some(p) => save(p),
        None => Err("Chưa mở dự án nào".into()),
    }
}

/// Về màn hình dự án: lưu và đóng dự án đang mở
#[tauri::command]
pub fn loc_close(app: AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    if s.running || s.dubbing {
        // Việc nền vẫn chạy tiếp trên dự án này; giao diện chỉ quay về màn hình dự án
        return Ok(());
    }
    if let Some(h) = s.collector.take() {
        h.abort();
    }
    if let Some(t) = s.translator.take() {
        t.flush();
    }
    if let Some(p) = s.project.take() {
        save(&p)?;
    }
    Ok(())
}

/// Sửa một dự án theo mã: dự án đang mở thì sửa bản trong bộ nhớ, không thì nạp từ đĩa
fn edit_project<T>(app: &AppHandle, id: &str, f: impl FnOnce(&mut Project) -> Result<T, String>) -> Result<T, String> {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    if let Some(p) = s.project.as_mut().filter(|p| p.id == id) {
        let r = f(p)?;
        save(p)?;
        return Ok(r);
    }
    let mut p = Project::load(&loc::projects_dir(), id)?;
    let r = f(&mut p)?;
    save(&p)?;
    Ok(r)
}

#[tauri::command]
pub fn loc_rename(app: AppHandle, id: String, name: String) -> Result<(), String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Tên dự án không được để trống".into());
    }
    edit_project(&app, &id, |p| {
        p.name = name;
        Ok(())
    })?;
    emit_info(&app);
    Ok(())
}

/// Nhân bản dự án (cả bản dịch và tiếng đã tạo) để thử một hướng dịch khác. Trả về mã dự án mới.
#[tauri::command]
pub fn loc_duplicate(app: AppHandle, id: String) -> Result<String, String> {
    let dir = loc::projects_dir();
    let mut p = {
        let st = app.state::<AppState>();
        let s = st.loc.lock().unwrap();
        match s.project.as_ref().filter(|p| p.id == id) {
            Some(p) => p.clone(),
            None => Project::load(&dir, &id)?,
        }
    };
    p.name = format!("{} (bản sao)", p.name);
    p.id = free_id(&p.name);
    save(&p)?;
    let (from, to) = (loc::dub::audio_dir(&dir, &id), loc::dub::audio_dir(&dir, &p.id));
    let files = loc::dub::existing(&from);
    if !files.is_empty() {
        std::fs::create_dir_all(&to).map_err(|e| format!("Không chép được tiếng: {e}"))?;
        for f in files {
            std::fs::copy(from.join(&f), to.join(&f)).map_err(|e| format!("Không chép được tiếng: {e}"))?;
        }
    }
    // Phông tự thêm của dự án cũng chép theo
    let (from, to) = (loc::fonts::dir(&dir, &id), loc::fonts::dir(&dir, &p.id));
    for (choice, _) in loc::fonts::imported(&from) {
        let name = choice.trim_start_matches("file:");
        std::fs::create_dir_all(&to).map_err(|e| format!("Không chép được phông: {e}"))?;
        std::fs::copy(from.join(name), to.join(name)).map_err(|e| format!("Không chép được phông: {e}"))?;
    }
    Ok(p.id)
}

/// Thư mục game đã bị dời: trỏ dự án sang thư mục mới (phải cùng loại game)
#[tauri::command]
pub fn loc_relink(app: AppHandle, id: String, path: String) -> Result<(), String> {
    let d = loc::detect(&PathBuf::from(path))?;
    edit_project(&app, &id, |p| {
        if d.kind != p.kind {
            return Err(format!("Thư mục này là game {}, còn dự án là game {}", d.kind.label(), p.kind.label()));
        }
        p.root = d.root.clone();
        p.prefix = d.prefix.clone();
        p.marker = d.marker.clone();
        Ok(())
    })?;
    emit_info(&app);
    Ok(())
}

pub(crate) fn reveal_path(dir: &std::path::Path) -> Result<(), String> {
    let prog = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(prog).arg(dir).spawn().map_err(|e| format!("Không mở được thư mục: {e}"))?;
    Ok(())
}

/// Mở thư mục game của một dự án (từ menu trên thẻ dự án)
#[tauri::command]
pub fn loc_reveal_game(id: String) -> Result<(), String> {
    let p = Project::load(&loc::projects_dir(), &id)?;
    if !p.root.is_dir() {
        return Err("Thư mục game không còn ở chỗ cũ".into());
    }
    reveal_path(&p.root)
}

/// Thiết lập dịch của dự án đang mở, kèm tên model đang thực dùng
#[derive(Serialize)]
pub struct SettingsInfo {
    settings: loc::Settings,
    /// Model sẽ dùng khi bấm Dịch (đã tính cả thiết lập chung)
    engine_label: String,
    common_glossary: usize,
    /// Ngôn ngữ gốc và ngôn ngữ dịch sang đang thực dùng (đã tính thiết lập chung)
    source: String,
    target: String,
}

fn settings_info(app: &AppHandle) -> Result<SettingsInfo, String> {
    let c = cfg(app);
    let common_glossary = app.state::<AppState>().cfg.lock().unwrap().glossary.len();
    let engine = match c.translate.engine {
        gentrans_core::config::TranslateEngine::Auto => gentrans_core::translate::resolve_auto(&c.translate),
        e => e,
    };
    let (source, target) = (c.translate.source_lang.clone(), c.translate.target_lang.clone());
    with(app, |p, _| Ok(SettingsInfo { settings: p.settings.clone(), engine_label: crate::engine_label(engine).to_string(), common_glossary, source, target }))
}

#[tauri::command]
pub fn loc_settings(app: AppHandle) -> Result<SettingsInfo, String> {
    settings_info(&app)
}

/// Lưu cách dịch và dịch vụ dịch của dự án đang mở
pub(crate) fn set_how(app: &AppHandle, how: loc::how::How, engine: Option<gentrans_core::config::TranslateEngine>) -> Result<(), String> {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    if s.running {
        return Err("Đang dịch, bấm Dừng rồi mới đổi cách dịch".into());
    }
    // Dịch vụ dịch đang giữ thiết lập cũ: bỏ để lần sau tạo lại
    if let Some(t) = s.translator.take() {
        t.flush();
    }
    let p = s.project.as_mut().ok_or("Chưa mở dự án nào")?;
    p.settings.how = how;
    p.settings.engine = engine;
    save(p)
}

#[tauri::command]
pub fn loc_set_settings(app: AppHandle, settings: loc::Settings) -> Result<SettingsInfo, String> {
    {
        let st = app.state::<AppState>();
        let mut s = st.loc.lock().unwrap();
        if s.running {
            return Err("Đang dịch, bấm Dừng rồi mới đổi thiết lập dịch".into());
        }
        // Dịch vụ dịch đang giữ thiết lập cũ: bỏ để lần sau tạo lại
        if let Some(t) = s.translator.take() {
            t.flush();
        }
        let p = s.project.as_mut().ok_or("Chưa mở dự án nào")?;
        p.settings = settings;
        p.settings.style = p.settings.style.take().filter(|x| !x.is_empty());
        save(p)?;
    }
    settings_info(&app)
}

#[tauri::command]
pub fn loc_open(app: AppHandle, id: String) -> Result<Info, String> {
    {
        let st = app.state::<AppState>();
        let s = st.loc.lock().unwrap();
        if let Some(p) = s.project.as_ref().filter(|p| p.id == id) {
            return Ok(info(p, &s));
        }
    }
    open(&app, Project::load(&loc::projects_dir(), &id)?)
}

/// Xoá dự án khỏi Studio (không đụng tới thư mục game)
#[tauri::command]
pub fn loc_remove(app: AppHandle, id: String) -> Result<(), String> {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    if s.project.as_ref().is_some_and(|p| p.id == id) {
        if s.running {
            return Err("Đang dịch game này, bấm Dừng trước".into());
        }
        if s.dubbing {
            return Err("Đang tạo tiếng cho game này, bấm Dừng trước".into());
        }
        if let Some(h) = s.collector.take() {
            h.abort();
        }
        s.project = None;
    }
    // Tiếng đã tạo của dự án cũng xoá theo
    let voice = loc::dub::audio_dir(&loc::projects_dir(), &id);
    for name in loc::dub::existing(&voice) {
        let _ = std::fs::remove_file(voice.join(name));
    }
    let _ = std::fs::remove_dir(&voice);
    // Phông tự thêm của dự án cũng xoá theo
    let font_dir = loc::fonts::dir(&loc::projects_dir(), &id);
    for (choice, _) in loc::fonts::imported(&font_dir) {
        let _ = std::fs::remove_file(font_dir.join(choice.trim_start_matches("file:")));
    }
    let _ = std::fs::remove_dir(&font_dir);
    std::fs::remove_file(Project::path(&loc::projects_dir(), &id)).map_err(|e| format!("Không xoá được dự án: {e}"))
}

/// Trích chữ lại từ game (giữ bản dịch của những câu vẫn còn)
#[tauri::command]
pub fn loc_extract(app: AppHandle) -> Result<Info, String> {
    let mut scan = None;
    let r = with(&app, |p, s| {
        if s.running {
            return Err("Đang dịch, bấm Dừng trước".into());
        }
        let d = loc::detect(&p.root)?;
        p.kind = d.kind;
        p.prefix = d.prefix;
        p.marker = d.marker;
        p.notes = d.notes;
        let fresh = loc::extract(p)?;
        if p.kind == EngineKind::Unity {
            // Unity: câu thu lúc chơi không nằm trong file game, chỉ thêm câu mới
            for u in fresh {
                if !p.units.iter().any(|x| x.src == u.src) {
                    p.units.push(u);
                }
            }
        } else {
            scan = Some(p.merge_units(fresh));
        }
        save(p)?;
        Ok(info(p, s))
    });
    if let (Ok(_), Some(sc)) = (&r, scan) {
        app.state::<AppState>().loc.lock().unwrap().last_scan = Some(sc);
    }
    r
}

/// Một trang của bảng câu. `filter`: all | todo | err | warn
#[tauri::command]
pub fn loc_rows(app: AppHandle, filter: String, query: String, file: String, offset: usize) -> Result<Page, String> {
    with(&app, |p, _| {
        let q = query.trim().to_lowercase();
        let mixed = if filter == "mixed" { loc::qa::mixed_sources(p) } else { Default::default() };
        let keep = |u: &Unit| loc::qa::matches(p, u, &filter, &mixed) && (file.is_empty() || u.file == file) && (q.is_empty() || u.src.to_lowercase().contains(&q) || u.dst.to_lowercase().contains(&q));
        let hits: Vec<usize> = (0..p.units.len()).filter(|&i| keep(&p.units[i])).collect();
        let mut files: Vec<FileStat> = Vec::new();
        let mut at: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for u in &p.units {
            let k = *at.entry(u.file.as_str()).or_insert_with(|| {
                files.push(FileStat { name: u.file.clone(), total: 0, done: 0 });
                files.len() - 1
            });
            files[k].total += 1;
            files[k].done += usize::from(!u.dst.is_empty());
        }
        Ok(Page { total: hits.len(), offset, rows: hits.iter().skip(offset).take(PAGE).map(|&i| row(p, i)).collect(), files })
    })
}

fn state_of(r: &Translation) -> u8 {
    if r.engine == "cache" || r.engine == "memory" {
        FROM_MEMORY
    } else {
        DONE
    }
}

/// Cách xưng hô của người nói một câu: dòng chỉ dẫn gửi kèm lời nhắc và bản ghi để soát lại kết quả
type Hint = Option<(String, loc::address::Address)>;

/// Cách xưng hô của người nói từng câu (None = không đặt, hoặc chưa chắc ai nói)
fn hints(p: &Project, idx: &[usize]) -> Vec<Hint> {
    if !p.settings.how.address {
        return idx.iter().map(|_| None).collect();
    }
    idx.iter().map(|&i| p.units.get(i).and_then(|u| loc::address::of(p, u)).map(|(name, a)| (a.note(&name), a.clone()))).collect()
}

/// Dịch một lô câu: giấu mã của game, dịch, trả mã về chỗ cũ.
/// `hints` (rỗng, hoặc dài bằng `texts`): các câu cùng một cách xưng hô được dịch chung một lượt kèm chỉ dẫn đó.
pub(crate) async fn translate_units(tr: &TranslationService, kind: EngineKind, texts: &[String], base: &str, hints: &[Hint], fresh: bool) -> Vec<Result<Translation, String>> {
    let prot: Vec<(String, Vec<String>)> = texts.iter().map(|t| loc::protect(kind, t.trim())).collect();
    let note_of = |i: usize| hints.get(i).and_then(|h| h.as_ref()).map(|h| h.0.as_str()).unwrap_or("");
    let mut groups: Vec<(&str, Vec<usize>)> = Vec::new();
    for i in 0..texts.len() {
        match groups.iter_mut().find(|g| g.0 == note_of(i)) {
            Some(g) => g.1.push(i),
            None => groups.push((note_of(i), vec![i])),
        }
    }
    let mut results: Vec<Option<Result<Translation, gentrans_core::translate::TranslateError>>> = texts.iter().map(|_| None).collect();
    for (note, idx) in groups {
        // Cách dịch của dự án đi trước, cách xưng hô của người nói đi sau
        let full = [base, note].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("\n");
        let plain: Vec<String> = idx.iter().map(|&i| prot[i].0.clone()).collect();
        let mut got = if tr.is_ai() {
            tr.translate_batch_note(&plain, fresh, &full).await
        } else if fresh {
            futures_util::future::join_all(plain.iter().map(|t| tr.translate_fresh(t))).await
        } else {
            futures_util::future::join_all(plain.iter().map(|t| tr.translate(t))).await
        };
        // Bản lấy từ bộ nhớ dịch có thể là của nhân vật khác: trái cách xưng hô thì dịch lại câu đó
        if tr.is_ai() && !fresh && !note.is_empty() {
            let redo: Vec<usize> = (0..idx.len())
                .filter(|&k| {
                    let from_memory = got[k].as_ref().is_ok_and(|t| t.engine == "cache" || t.engine == "memory");
                    from_memory && hints[idx[k]].as_ref().is_some_and(|h| !loc::address::wrong(&h.1, &got[k].as_ref().unwrap().vi).is_empty())
                })
                .collect();
            if !redo.is_empty() {
                let again: Vec<String> = redo.iter().map(|&k| plain[k].clone()).collect();
                for (k, r) in redo.into_iter().zip(tr.translate_batch_note(&again, true, &full).await) {
                    got[k] = r;
                }
            }
        }
        for (k, r) in got.into_iter().enumerate() {
            results[idx[k]] = Some(r);
        }
    }
    let results: Vec<_> = results.into_iter().map(|r| r.expect("đã điền đủ")).collect();
    results
        .into_iter()
        .zip(&prot)
        .map(|(r, (_, found))| {
            r.map(|mut t| {
                t.vi = loc::restore(&t.vi, found);
                t
            })
            .map_err(|e| e.to_string())
        })
        .collect()
}

/// Dịch các câu chưa có bản dịch (hoặc dịch lại hết, trừ câu sửa tay). Chạy nền, tiến độ qua sự kiện.
#[tauri::command]
pub fn loc_start(app: AppHandle, redo: bool, file: Option<String>) -> Result<(), String> {
    // `file`: chỉ dịch các câu của một file (để thử một đoạn trước khi dịch cả game)
    let only = file.filter(|f| !f.is_empty());
    let in_scope = |u: &Unit| only.as_deref().map_or(true, |f| u.file == f);
    let c = cfg(&app);
    let st = app.state::<AppState>();
    let translator = Arc::new(new_translator(&c, st.http.clone())?);
    let (todo, cancel, kind, id) = {
        let mut s = st.loc.lock().unwrap();
        if s.running {
            return Err("Đang dịch rồi".into());
        }
        let p = s.project.as_mut().ok_or("Chưa mở dự án Việt hoá nào")?;
        if redo {
            for u in p.units.iter_mut().filter(|u| u.st != EDITED && in_scope(u)) {
                u.st = PENDING;
                u.dst.clear();
            }
        }
        let todo: Vec<(usize, String)> = p.units.iter().enumerate().filter(|(_, u)| u.dst.is_empty() && in_scope(u)).map(|(i, u)| (i, u.src.clone())).collect();
        if todo.is_empty() {
            return Err(if only.is_some() { "File này đã dịch hết.".into() } else { "Đã dịch hết. Bấm Dịch lại để dịch lại từ đầu.".into() });
        }
        let (kind, id) = (p.kind, p.id.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        s.cancel = cancel.clone();
        s.running = true;
        s.translator = Some(translator.clone());
        (todo, cancel, kind, id)
    };
    log::info!("Việt hoá {id}: dịch {} câu bằng {}", todo.len(), translator.primary_name());
    emit_info(&app);
    let a = app.clone();
    rt().spawn(async move {
        let size = if translator.is_ai() { AI_BATCH } else { PLAIN_BATCH };
        let (mut bad_streak, mut chunks, mut error) = (0, 0usize, String::new());
        for chunk in todo.chunks(size) {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let texts: Vec<String> = chunk.iter().map(|(_, t)| t.clone()).collect();
            let hint = {
                let st = a.state::<AppState>();
                let s = st.loc.lock().unwrap();
                let idx: Vec<usize> = chunk.iter().map(|(i, _)| *i).collect();
                s.project.as_ref().filter(|p| p.id == id).map(|p| (p.settings.how.note(), hints(p, &idx))).unwrap_or_default()
            };
            let results = translate_units(&translator, kind, &texts, &hint.0, &hint.1, redo).await;
            let all_failed = results.iter().all(|r| r.is_err());
            let rows = {
                let st = a.state::<AppState>();
                let mut s = st.loc.lock().unwrap();
                let Some(p) = s.project.as_mut().filter(|p| p.id == id) else { break };
                let mut rows = Vec::with_capacity(chunk.len());
                for ((i, src), r) in chunk.iter().zip(results) {
                    // Bảng đã đổi trong lúc chờ (trích lại, sửa tay): bỏ qua câu không còn khớp
                    let Some(u) = p.units.get_mut(*i).filter(|u| u.src == *src && u.st != EDITED) else { continue };
                    match r {
                        Ok(t) => {
                            u.st = state_of(&t);
                            u.dst = t.vi;
                        }
                        Err(e) => {
                            u.st = FAILED;
                            error = e;
                        }
                    }
                    rows.push(row(p, *i));
                }
                chunks += 1;
                if chunks % 10 == 0 {
                    let _ = save(p);
                }
                rows
            };
            let _ = a.emit("loc-rows", rows);
            emit_info(&a);
            bad_streak = if all_failed { bad_streak + 1 } else { 0 };
            if bad_streak >= 2 {
                break;
            }
        }
        translator.flush();
        let stopped = cancel.load(Ordering::Relaxed);
        {
            let st = a.state::<AppState>();
            let mut s = st.loc.lock().unwrap();
            s.running = false;
            s.translator = None;
            if let Some(p) = &s.project {
                let _ = save(p);
            }
        }
        emit_info(&a);
        let _ = a.emit("loc-done", serde_json::json!({ "stopped": stopped, "error": if bad_streak >= 2 { format!("Dừng vì lỗi liên tục: {error}") } else { String::new() } }));
    });
    Ok(())
}

#[tauri::command]
pub fn loc_stop(app: AppHandle) {
    app.state::<AppState>().loc.lock().unwrap().cancel.store(true, Ordering::Relaxed);
}

/// Ghi các bản sửa tay vào bộ nhớ dịch (theo dạng đã giấu mã, khớp với lúc dịch)
fn remember_many(app: &AppHandle, kind: EngineKind, pairs: &[(String, String)]) {
    let hidden: Vec<(String, String)> = pairs
        .iter()
        .map(|(src, dst)| {
            let (psrc, found) = loc::protect(kind, src.trim());
            // Bản dịch: đổi từng mã về dạng giữ chỗ theo đúng thứ tự xuất hiện trong câu gốc
            let mut pdst = dst.to_string();
            for (i, code) in found.iter().enumerate() {
                if let Some(at) = pdst.find(code.as_str()) {
                    pdst.replace_range(at..at + code.len(), &format!("[T{i}]"));
                }
            }
            (psrc, pdst)
        })
        .collect();
    if hidden.is_empty() {
        return;
    }
    let st = app.state::<AppState>();
    if let Some(t) = st.loc.lock().unwrap().translator.clone() {
        for (s, d) in &hidden {
            t.remember_edit(s, d);
        }
        return;
    }
    let mut tm = open_memory(&cfg(app));
    for (s, d) in &hidden {
        tm.edit(s, d);
    }
    tm.flush();
}

fn remember(app: &AppHandle, kind: EngineKind, src: &str, dst: &str) {
    remember_many(app, kind, &[(src.to_string(), dst.to_string())]);
}

#[tauri::command]
pub fn loc_edit(app: AppHandle, i: usize, text: String) -> Result<Row, String> {
    let text = text.trim().to_string();
    let (r, kind, src, before) = with(&app, |p, _| {
        let before = snapshot(p, i).ok_or("Không thấy câu này")?;
        let u = &mut p.units[i];
        u.st = if text.is_empty() { PENDING } else { EDITED };
        u.dst = text.clone();
        if text.is_empty() {
            u.ok = false;
        } else if u.chg == loc::compare::NEW {
            u.chg = 0;
        }
        let src = u.src.clone();
        save(p)?;
        Ok((row(p, i), p.kind, src, before))
    })?;
    record(&app, vec![before]);
    if !text.is_empty() {
        remember(&app, kind, &src, &text);
    }
    emit_info(&app);
    Ok(r)
}

#[tauri::command]
pub async fn loc_retranslate(app: AppHandle, i: usize) -> Result<Row, String> {
    let (src, kind, running, hint) = {
        let st = app.state::<AppState>();
        let s = st.loc.lock().unwrap();
        let p = s.project.as_ref().ok_or("Chưa mở dự án Việt hoá nào")?;
        (p.units.get(i).ok_or("Không thấy câu này")?.src.clone(), p.kind, s.translator.clone(), (p.settings.how.note(), hints(p, &[i])))
    };
    let tr = match running {
        Some(t) => t,
        None => Arc::new(new_translator(&cfg(&app), app.state::<AppState>().http.clone())?),
    };
    let (tr2, src2) = (tr.clone(), src.clone());
    let res = rt().spawn(async move { translate_units(&tr2, kind, &[src2], &hint.0, &hint.1, true).await.pop() }).await.map_err(|e| e.to_string())?;
    tr.flush();
    let t = res.ok_or("Không dịch được")??;
    let r = with(&app, |p, _| {
        let before = snapshot(p, i).filter(|c| c.src == src).ok_or("Câu này đã đổi, tải lại bảng")?;
        let u = &mut p.units[i];
        u.st = DONE;
        u.dst = t.vi;
        u.ok = false;
        save(p)?;
        Ok((row(p, i), before))
    })?;
    let (r, before) = r;
    record(&app, vec![before]);
    emit_info(&app);
    Ok(r)
}

#[tauri::command]
pub fn loc_set_font(app: AppHandle, replace_font: bool) -> Result<Info, String> {
    with(&app, |p, s| {
        p.replace_font = replace_font;
        save(p)?;
        Ok(info(p, s))
    })
}

/// Unity: thêm file zip riêng (gói font TextMeshPro, công cụ nạp cho game IL2CPP, hoặc bản BepInEx, XUnity khác bản có sẵn)
#[tauri::command]
pub async fn loc_add_loaders(app: AppHandle) -> Result<Info, String> {
    let a = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || a.dialog().file().add_filter("File zip", &["zip"]).set_title("Chọn file zip (font TextMeshPro, BepInEx, XUnity.AutoTranslator)").blocking_pick_files()).await.map_err(|e| e.to_string())?.unwrap_or_default();
    let paths: Vec<PathBuf> = picked.into_iter().filter_map(|f| f.into_path().ok()).collect();
    with(&app, |p, s| {
        for z in paths {
            if !p.loader_zips.contains(&z) {
                p.loader_zips.push(z);
            }
        }
        // Kiểm tra đọc được ngay, để báo file hỏng sớm
        unity::loader_files(&p.loader_zips)?;
        save(p)?;
        Ok(info(p, s))
    })
}

#[tauri::command]
pub fn loc_clear_loaders(app: AppHandle) -> Result<Info, String> {
    with(&app, |p, s| {
        p.loader_zips.clear();
        save(p)?;
        Ok(info(p, s))
    })
}

/// Cài thử bản Việt hoá thẳng vào thư mục game trên máy này (có sao lưu)
#[tauri::command]
pub fn loc_install(app: AppHandle) -> Result<String, String> {
    let (n, note) = with(&app, |p, _| {
        let files = loc::build(p)?;
        Ok((installer::apply(&p.root, &p.name, &files)?, installer::launch_note(p)))
    })?;
    emit_info(&app);
    let run = note.map(|n| format!(" {n} Cách nhanh: bấm Chơi thử game trong Studio, Studio tự thêm tham số.")).unwrap_or_default();
    Ok(format!("Đã cài {n} file vào game. File gốc được sao lưu, bấm Gỡ để trả game về như cũ.{run}"))
}

#[tauri::command]
pub fn loc_uninstall(app: AppHandle) -> Result<String, String> {
    let n = with(&app, |p, _| installer::uninstall(&p.root))?;
    emit_info(&app);
    Ok(format!("Đã gỡ bản Việt hoá ({n} file), game trở về như cũ."))
}

/// Đóng bộ cài của dự án đang mở: nội dung file zip và tên file nên đặt
fn build_pack(app: &AppHandle, version: &str, author: &str, note: &str) -> Result<(Vec<u8>, String), String> {
    with(app, |p, _| {
        p.pack = loc::PackMeta { version: version.trim().into(), author: author.trim().into(), note: note.trim().into() };
        save(p)?;
        let files = loc::build(p)?;
        let ver: String = p.pack.version.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.').collect();
        Ok((installer::pack(p, &files)?, format!("{}{}.zip", installer::pack_name(p), if ver.is_empty() { String::new() } else { format!("-v{ver}") })))
    })
}

/// Một lần xuất bộ cài đã ghi lại (file `<mã dự án>.exports.json` cạnh dự án; không đụng tới file dự án)
#[derive(Serialize, serde::Deserialize, Clone, Default)]
pub struct ExportRec {
    version: String,
    /// Giây từ 1970
    time: u64,
    path: String,
    bytes: u64,
    /// Số câu đã dịch và số câu có tiếng lúc xuất
    lines: usize,
    voiced: usize,
    #[serde(default)]
    exists: bool,
}

fn exports_file(id: &str) -> PathBuf {
    loc::projects_dir().join(format!("{id}.exports.json"))
}

fn exports_read(id: &str) -> Vec<ExportRec> {
    std::fs::read(exports_file(id)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Ghi một lần xuất vào lịch sử (mới nhất ở đầu, giữ 30 lần). Lỗi ghi lịch sử không làm hỏng lần xuất.
fn exports_note(app: &AppHandle, path: &std::path::Path, bytes: u64) {
    let _ = with(app, |p, _| {
        let mut list = exports_read(&p.id);
        let voiced = if p.dub.include || p.kind == EngineKind::Unreal { loc::dub::existing(&loc::dub::audio_dir(&loc::projects_dir(), &p.id)).len() } else { 0 };
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        list.insert(0, ExportRec { version: p.pack.version.clone(), time, path: path.to_string_lossy().to_string(), bytes, lines: p.units.iter().filter(|u| !u.dst.is_empty()).count(), voiced, exists: true });
        list.truncate(30);
        std::fs::write(exports_file(&p.id), serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    });
}

#[derive(Serialize)]
pub struct ExportInfo {
    history: Vec<ExportRec>,
    /// Dung lượng tiếng Việt đã tạo (byte): phần nặng nhất của bộ cài có tiếng
    voice_bytes: u64,
    /// Game thay tiếng gốc: tổng số đoạn tiếng thoại của game (0 với game khác)
    voice_lines: usize,
}

/// Lịch sử các bản đã xuất của dự án đang mở và dung lượng tiếng sẽ đóng vào bộ cài
#[tauri::command]
pub fn loc_export_info(app: AppHandle) -> Result<ExportInfo, String> {
    with(&app, |p, _| {
        let mut history = exports_read(&p.id);
        for h in &mut history {
            h.exists = std::path::Path::new(&h.path).is_file();
        }
        let dir = loc::dub::audio_dir(&loc::projects_dir(), &p.id);
        let swap = p.kind == EngineKind::Unreal;
        // Game thay tiếng gốc: tiếng Việt nằm ở thư mục con, và số câu thoại có tiếng là số đoạn tiếng gốc không bị bỏ qua
        let voice_bytes = if swap {
            let d = dir.join(loc::unreal_voice::SWAP_DIR);
            std::fs::read_dir(&d).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "mp3")).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
        } else {
            loc::dub::existing(&dir).iter().filter_map(|f| std::fs::metadata(dir.join(f)).ok()).map(|m| m.len()).sum()
        };
        let vm = &p.dub.voicemap;
        let voice_lines = if swap { vm.clips.iter().filter(|c| loc::voicemap::state(vm.matches.get(&c.id)) != "skip").count() } else { 0 };
        Ok(ExportInfo { history, voice_bytes, voice_lines })
    })
}

/// Mở thư mục chứa một bản đã xuất (chỉ nhận đường dẫn có trong lịch sử của dự án đang mở)
#[tauri::command]
pub fn loc_export_reveal(app: AppHandle, path: String) -> Result<(), String> {
    let known = with(&app, |p, _| Ok(exports_read(&p.id).iter().any(|h| h.path == path)))?;
    if !known {
        return Err("Bản này không có trong lịch sử xuất của dự án.".into());
    }
    let p = std::path::Path::new(&path);
    if !p.is_file() {
        return Err("File bộ cài không còn ở chỗ cũ.".into());
    }
    reveal(p);
    Ok(())
}

/// Xuất bộ cài `.zip` để gửi cho người chơi
#[tauri::command]
pub async fn loc_export(app: AppHandle, version: String, author: String, note: String) -> Result<String, String> {
    let (bytes, name) = build_pack(&app, &version, &author, &note)?;
    let a = app.clone();
    let dst = tauri::async_runtime::spawn_blocking(move || a.dialog().file().add_filter("Bộ cài Việt hoá", &["zip"]).set_file_name(&name).blocking_save_file()).await.map_err(|e| e.to_string())?.ok_or("Đã huỷ")?;
    let path = dst.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, &bytes).map_err(|e| format!("Không ghi được file: {e}"))?;
    exports_note(&app, &path, bytes.len() as u64);
    reveal(&path);
    Ok(format!("Đã xuất bộ cài {}", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
}

/// Xuất bộ cài vào một thư mục cho trước, không hỏi chỗ lưu (cổng MCP). Trả về đường dẫn file zip.
pub(crate) fn export_to_dir(app: &AppHandle, version: &str, author: &str, note: &str, dir: &std::path::Path) -> Result<PathBuf, String> {
    if !dir.is_dir() {
        return Err(format!("Không có thư mục {}", dir.display()));
    }
    let (bytes, name) = build_pack(app, version, author, note)?;
    let path = dir.join(name);
    std::fs::write(&path, &bytes).map_err(|e| format!("Không ghi được file: {e}"))?;
    exports_note(app, &path, bytes.len() as u64);
    reveal(&path);
    Ok(path)
}

fn reveal(target: &std::path::Path) {
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(target);
        c
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(format!("/select,{}", target.display()));
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(target.parent().unwrap_or(std::path::Path::new(".")));
        c
    };
    let _ = cmd.spawn();
}

#[tauri::command]
pub fn loc_reveal(app: AppHandle) -> Result<(), String> {
    let root = with(&app, |p, _| Ok(p.root.clone()))?;
    reveal_path(&root)
}

// ---- công cụ làm nhanh: chi tiết câu, kiểm tra, tìm và thay, duyệt, hoàn tác ---------------

#[derive(Serialize)]
pub struct Detail {
    row: Row,
    key: String,
    /// Các dòng đúng như game sẽ hiện
    lines: Vec<String>,
    /// Số dòng tối đa của khung thoại (0 = không giới hạn cứng)
    box_lines: usize,
    /// Những bản dịch khác của cùng câu gốc này trong game
    others: Vec<String>,
    /// Game đã đổi câu gốc: câu cũ so với câu mới, từng đoạn (0 giống, 1 chỉ câu cũ có, 2 chỉ câu mới có)
    diff: Vec<loc::compare::Part>,
}

#[tauri::command]
pub fn loc_detail(app: AppHandle, i: usize) -> Result<Detail, String> {
    with(&app, |p, _| {
        let u = p.units.get(i).ok_or("Không thấy câu này")?;
        let rpg = matches!(p.kind, EngineKind::RpgMv | EngineKind::RpgMz) && u.key.contains('#');
        let mut others: Vec<String> = p.units.iter().filter(|x| x.src == u.src && !x.dst.is_empty() && x.dst != u.dst).map(|x| x.dst.clone()).collect();
        others.sort();
        others.dedup();
        Ok(Detail { row: row(p, i), key: u.key.clone(), lines: loc::qa::shown_lines(p.kind, u), box_lines: if rpg { loc::qa::RPG_BOX_LINES } else { 0 }, others, diff: if u.chg == loc::compare::CHANGED && !u.prev.is_empty() { loc::compare::diff(&u.prev, &u.src) } else { vec![] } })
    })
}

#[tauri::command]
pub fn loc_qa(app: AppHandle) -> Result<loc::qa::Report, String> {
    with(&app, |p, _| Ok(loc::qa::report(p)))
}

#[derive(Serialize)]
pub struct Estimate {
    lines: usize,
    chars: usize,
    engine: String,
    ai: bool,
    /// Lý do chưa dịch được (thiếu key...), rỗng nếu sẵn sàng
    problem: String,
}

/// Ước lượng trước khi bấm Dịch: còn bao nhiêu câu, bao nhiêu ký tự sẽ gửi đi, gửi tới đâu
#[tauri::command]
pub fn loc_estimate(app: AppHandle) -> Result<Estimate, String> {
    let c = cfg(&app);
    let (lines, chars) = with(&app, |p, _| {
        let todo: Vec<&Unit> = p.units.iter().filter(|u| u.dst.is_empty()).collect();
        Ok((todo.len(), todo.iter().map(|u| u.src.chars().count()).sum()))
    })?;
    Ok(match gentrans_core::translate::TranslationService::from_config(&c, app.state::<AppState>().http.clone()) {
        Ok(t) => Estimate { lines, chars, engine: t.primary_name().to_string(), ai: t.is_ai(), problem: String::new() },
        Err(e) => Estimate { lines, chars, engine: String::new(), ai: false, problem: e.to_string() },
    })
}

#[derive(Serialize)]
pub struct Changed {
    count: usize,
    rows: Vec<Row>,
    info: Info,
}

/// Đổi nhiều câu một lượt, ghi một bước hoàn tác
fn change_many(app: &AppHandle, pick: impl FnOnce(&Project) -> Vec<(usize, Option<String>, Option<bool>)>) -> Result<Changed, String> {
    let (before, rows) = with(app, |p, s| {
        if s.running {
            return Err("Đang dịch, chờ xong hoặc bấm Dừng".into());
        }
        let edits = pick(p);
        let mut before = Vec::new();
        let mut rows = Vec::new();
        for (i, dst, ok) in edits {
            let Some(old) = snapshot(p, i) else { continue };
            let u = &mut p.units[i];
            if let Some(d) = dst {
                u.st = if d.is_empty() { PENDING } else { EDITED };
                if !d.is_empty() && u.chg == loc::compare::NEW {
                    u.chg = 0;
                }
                u.dst = d;
            }
            if let Some(ok) = ok {
                u.ok = ok && !u.dst.is_empty();
                // Duyệt là đã xem xong: bỏ dấu "mới" và "game đã đổi"
                if u.ok && u.chg != 0 {
                    u.chg = 0;
                    u.prev.clear();
                }
            }
            if u.dst != old.dst || u.ok != old.ok {
                before.push(old);
                if rows.len() < PAGE * 3 {
                    rows.push(i);
                }
            }
        }
        save(p)?;
        Ok((before, rows.into_iter().map(|i| row(p, i)).collect::<Vec<_>>()))
    })?;
    let count = before.len();
    record(app, before);
    let info = with(app, |p, s| Ok(info(p, s)))?;
    Ok(Changed { count, rows, info })
}

/// Ghi bản dịch cho nhiều câu một lượt (một bước hoàn tác), nhớ vào bộ nhớ dịch.
/// Dùng cho cổng MCP: Claude tự dịch rồi ghi theo lô.
pub(crate) fn write_many(app: &AppHandle, edits: Vec<(usize, String)>) -> Result<Changed, String> {
    let edits: Vec<(usize, String)> = edits.into_iter().map(|(i, t)| (i, t.trim().to_string())).collect();
    let (kind, pairs) = with(app, |p, _| {
        if let Some((i, _)) = edits.iter().find(|(i, _)| *i >= p.units.len()) {
            return Err(format!("Không có câu số {i} (dự án có {} câu, đánh số từ 0)", p.units.len()));
        }
        Ok((p.kind, edits.iter().filter(|(_, t)| !t.is_empty()).map(|(i, t)| (p.units[*i].src.clone(), t.clone())).collect::<Vec<_>>()))
    })?;
    let r = change_many(app, |_| edits.into_iter().map(|(i, t)| (i, Some(t), None)).collect())?;
    remember_many(app, kind, &pairs);
    emit_info(app);
    Ok(r)
}

/// Các câu theo số thứ tự (bỏ qua số không có)
pub(crate) fn rows_of(app: &AppHandle, ids: &[usize]) -> Result<Vec<Row>, String> {
    with(app, |p, _| Ok(ids.iter().filter(|&&i| i < p.units.len()).map(|&i| row(p, i)).collect()))
}

/// Thông tin dự án đang mở
pub(crate) fn open_info(app: &AppHandle) -> Result<Info, String> {
    with(app, |p, s| Ok(info(p, s)))
}

/// Tìm và thay trong bản dịch. `dry` = chỉ đếm số câu sẽ đổi.
#[tauri::command]
pub fn loc_replace(app: AppHandle, find: String, with_text: String, match_case: bool, file: String, dry: bool) -> Result<Changed, String> {
    if dry {
        return with(&app, |p, s| Ok(Changed { count: loc::qa::replace_all(p, &find, &with_text, match_case, &file).len(), rows: vec![], info: info(p, s) }));
    }
    change_many(&app, |p| loc::qa::replace_all(p, &find, &with_text, match_case, &file).into_iter().map(|(i, d)| (i, Some(d), None)).collect())
}

/// Đánh dấu đã duyệt (hoặc bỏ duyệt) các câu
#[tauri::command]
pub fn loc_approve(app: AppHandle, ids: Vec<usize>, on: bool) -> Result<Changed, String> {
    change_many(&app, |_| ids.into_iter().map(|i| (i, None, Some(on))).collect())
}

/// Xoá bản dịch của các câu (để dịch lại bằng nút Dịch tiếp)
#[tauri::command]
pub fn loc_clear(app: AppHandle, ids: Vec<usize>) -> Result<Changed, String> {
    change_many(&app, |_| ids.into_iter().map(|i| (i, Some(String::new()), Some(false))).collect())
}

fn step(app: &AppHandle, undo: bool) -> Result<Changed, String> {
    let st = app.state::<AppState>();
    let mut s = st.loc.lock().unwrap();
    if s.running {
        return Err("Đang dịch, chờ xong hoặc bấm Dừng".into());
    }
    let changes = if undo { s.undo.pop() } else { s.redo.pop() }.ok_or(if undo { "Không còn gì để hoàn tác" } else { "Không còn gì để làm lại" })?;
    let mut p = s.project.take().ok_or("Chưa mở dự án Việt hoá nào")?;
    let back = swap(&mut p, &changes);
    let rows: Vec<Row> = back.iter().take(PAGE * 3).map(|c| row(&p, c.i)).collect();
    let count = back.len();
    if !back.is_empty() {
        if undo {
            s.redo.push(back);
        } else {
            s.undo.push(back);
        }
    }
    let saved = save(&p);
    let i = info(&p, &s);
    s.project = Some(p);
    saved?;
    Ok(Changed { count, rows, info: i })
}

#[tauri::command]
pub fn loc_undo(app: AppHandle) -> Result<Changed, String> {
    step(&app, true)
}

#[tauri::command]
pub fn loc_redo(app: AppHandle) -> Result<Changed, String> {
    step(&app, false)
}

// ---- Unity: thu chữ lúc chơi ------------------------------------------------------------

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                match b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Lấy tham số `text` của yêu cầu "GET /translate?from=..&to=..&text=.."
fn request_text(head: &str) -> Option<String> {
    let line = head.lines().next()?;
    let target = line.strip_prefix("GET ")?.split(' ').next()?;
    let query = target.split_once('?')?.1;
    query.split('&').find_map(|kv| kv.strip_prefix("text=")).map(url_decode)
}

async fn collect_one(app: &AppHandle, tr: &TranslationService, id: &str, text: String) -> Result<String, String> {
    // Câu đã có bản dịch (kể cả bản sửa tay) thì trả luôn
    let known = {
        let st = app.state::<AppState>();
        let s = st.loc.lock().unwrap();
        s.project.as_ref().filter(|p| p.id == id).and_then(|p| {
            let exact = p.units.iter().find(|u| u.src == text).filter(|u| !u.dst.is_empty()).map(|u| u.dst.clone());
            // Câu đọc từ file game không có khoảng trắng, xuống dòng mà game thêm lúc hiện: khớp theo phần chữ, trả lại đúng khoảng trắng đó
            exact.or_else(|| {
                let t = text.trim();
                let lead = &text[..text.len() - text.trim_start().len()];
                let tail = &text[text.trim_end().len()..];
                p.units.iter().find(|u| u.src.trim() == t && !u.dst.is_empty()).map(|u| format!("{lead}{}{tail}", u.dst.trim()))
            })
        })
    };
    if let Some(dst) = known {
        return Ok(dst);
    }
    if !loc::worth_translating(EngineKind::Unity, &text) || unity::is_language_name(&text) {
        return Ok(text);
    }
    let base = app.state::<AppState>().loc.lock().unwrap().project.as_ref().filter(|p| p.id == id).map(|p| p.settings.how.note()).unwrap_or_default();
    let t = translate_units(tr, EngineKind::Unity, std::slice::from_ref(&text), &base, &[], false).await.pop().ok_or("Không dịch được")??;
    let r = {
        let st = app.state::<AppState>();
        let mut s = st.loc.lock().unwrap();
        let Some(p) = s.project.as_mut().filter(|p| p.id == id) else { return Ok(t.vi) };
        let i = unity::add_runtime(p, &text);
        if p.units[i].st != EDITED {
            p.units[i].dst = t.vi.clone();
            p.units[i].st = state_of(&t);
        }
        if p.units.len() % 10 == 0 {
            let _ = save(p);
        }
        row(p, i)
    };
    let _ = app.emit("loc-rows", vec![r]);
    emit_info(app);
    Ok(t.vi)
}

async fn collector(app: AppHandle, tr: Arc<TranslationService>, id: String, listener: tokio::net::TcpListener) {
    loop {
        let Ok((mut sock, _)) = listener.accept().await else { continue };
        let (app, tr, id) = (app.clone(), tr.clone(), id.clone());
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 64 * 1024 {
                match sock.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            let head = String::from_utf8_lossy(&buf).to_string();
            let (status, body) = match request_text(&head) {
                Some(text) => match collect_one(&app, &tr, &id, text).await {
                    Ok(vi) => ("200 OK", vi),
                    Err(e) => ("500 Internal Server Error", e),
                },
                None => ("400 Bad Request", "thiếu tham số text".to_string()),
            };
            let resp = format!("HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.write_all(body.as_bytes()).await;
            let _ = sock.shutdown().await;
        });
    }
}

/// Unity: bật hoặc tắt thu chữ. Bật = cài công cụ nạp vào game với cấu hình gửi chữ về Studio, rồi mở cổng nghe.
#[tauri::command]
pub fn loc_collect(app: AppHandle, on: bool) -> Result<Info, String> {
    let c = cfg(&app);
    let st = app.state::<AppState>();
    if !on {
        let mut s = st.loc.lock().unwrap();
        if let Some(h) = s.collector.take() {
            h.abort();
        }
        if !s.running {
            if let Some(t) = s.translator.take() {
                t.flush();
            }
        }
        let p = s.project.as_ref().ok_or("Chưa mở dự án Việt hoá nào")?;
        save(p)?;
        return Ok(info(p, &s));
    }
    let translator = Arc::new(new_translator(&c, st.http.clone())?);
    let id = with(&app, |p, s| {
        if p.kind != EngineKind::Unity {
            return Err("Thu chữ lúc chơi chỉ dùng cho game Unity".into());
        }
        if s.running {
            return Err("Đang dịch, chờ xong hoặc bấm Dừng".into());
        }
        let from = if c.translate.source_lang == "auto" { "en" } else { c.translate.source_lang.as_str() };
        let files = unity::collect_files(p, from)?;
        installer::apply(&p.root, &p.name, &files)?;
        Ok(p.id.clone())
    })?;
    let listener = rt().block_on(tokio::net::TcpListener::bind(("127.0.0.1", unity::COLLECT_PORT))).map_err(|e| format!("Không mở được cổng thu chữ {}: {e}", unity::COLLECT_PORT))?;
    let handle = rt().spawn(collector(app.clone(), translator.clone(), id, listener));
    let mut s = st.loc.lock().unwrap();
    if let Some(h) = s.collector.replace(handle) {
        h.abort();
    }
    s.translator = Some(translator);
    let p = s.project.as_ref().ok_or("Chưa mở dự án Việt hoá nào")?;
    notify(&app, "Đã cài công cụ thu chữ. Mở game và đi qua các màn cần dịch, chữ sẽ hiện dần trong bảng.".to_string());
    Ok(info(p, &s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xunity_request() {
        assert_eq!(request_text("GET /translate?from=en&to=vi&text=Hello+world%21%0A%E3%81%93 HTTP/1.1\r\nHost: x\r\n\r\n").as_deref(), Some("Hello world!\nこ"));
        assert_eq!(request_text("GET /translate?text=100%25 HTTP/1.1\r\n\r\n").as_deref(), Some("100%"));
        assert_eq!(request_text("GET /translate?text=a%zzb% HTTP/1.1\r\n\r\n").as_deref(), Some("a%zzb%"));
        assert_eq!(request_text("POST /x HTTP/1.1\r\n\r\n"), None);
    }
}

/// Kết quả so sánh của lần quét lại game gần nhất, kèm những câu đã dịch mà game không còn
#[derive(Serialize)]
pub struct ScanReport {
    scan: Option<loc::compare::Scan>,
    fresh: usize,
    changed: usize,
    gone_total: usize,
    gone: Vec<loc::compare::Gone>,
}

#[tauri::command]
pub fn loc_scan_report(app: AppHandle) -> Result<ScanReport, String> {
    with(&app, |p, s| {
        Ok(ScanReport {
            scan: s.last_scan.clone(),
            fresh: p.units.iter().filter(|u| u.chg == loc::compare::NEW).count(),
            changed: p.units.iter().filter(|u| u.chg == loc::compare::CHANGED).count(),
            gone_total: p.gone.len(),
            gone: p.gone.iter().take(200).cloned().collect(),
        })
    })
}

/// Chọn thư mục một bản game đã Việt hoá sẵn để lấy bản dịch về
#[tauri::command]
pub async fn loc_borrow_pick(app: AppHandle) -> Result<String, String> {
    let a = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || a.dialog().file().set_title("Chọn thư mục bản game đã Việt hoá").blocking_pick_folder()).await.map_err(|e| e.to_string())?.ok_or("Đã huỷ")?;
    Ok(picked.into_path().map_err(|e| e.to_string())?.to_string_lossy().to_string())
}

#[derive(Serialize)]
pub struct Borrowed {
    result: loc::compare::Borrow,
    /// Có khi `dry` = false: các câu đã đổi
    changed: Option<Changed>,
}

/// So dự án với một bản game khác đã Việt hoá: câu cùng file, cùng vị trí mà chữ khác thì lấy làm bản dịch.
/// `dry` = chỉ đếm và đưa vài câu mẫu. `overwrite` = ghi đè cả câu đã dịch.
#[tauri::command]
pub fn loc_borrow(app: AppHandle, path: String, overwrite: bool, dry: bool) -> Result<Borrowed, String> {
    let other_root = PathBuf::from(&path);
    let (kind, root) = with(&app, |p, _| Ok((p.kind, p.root.clone())))?;
    let d = loc::detect(&other_root)?;
    if d.kind != kind {
        return Err(format!("Thư mục này là game {}, khác loại với dự án đang mở", d.kind.label()));
    }
    if d.root == root {
        return Err("Đây chính là thư mục game của dự án. Hãy chọn thư mục của bản đã Việt hoá.".into());
    }
    let other = Project { id: String::new(), name: d.name, kind: d.kind, root: d.root, prefix: d.prefix, marker: d.marker, notes: vec![], units: vec![], replace_font: false, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
    let units = loc::extract(&other)?;
    let result = with(&app, |p, _| Ok(loc::compare::borrow(p, &units, overwrite)))?;
    if dry || result.edits.is_empty() {
        return Ok(Borrowed { result, changed: None });
    }
    let edits = result.edits.clone();
    let changed = change_many(&app, move |_| edits.into_iter().map(|(i, d)| (i, Some(d), None)).collect())?;
    Ok(Borrowed { result, changed: Some(changed) })
}
