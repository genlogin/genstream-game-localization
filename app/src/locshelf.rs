//! Màn Bắt đầu: game trên máy (Studio tự quét Steam ở nền), ảnh bìa, và kiểm tra một game trước khi tạo dự án.

use crate::locapp;
use base64::Engine as _;
use gentrans_core::loc::{self, shelf, unreal_diag, EngineKind};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter};

/// Đang có một lượt quét chạy
static SCANNING: AtomicBool = AtomicBool::new(false);

/// Một game kèm dự án đã tạo từ nó (nếu có)
#[derive(Serialize)]
pub struct GameView {
    #[serde(flatten)]
    game: shelf::Game,
    /// Mã và tên dự án đã tạo từ thư mục game này
    project: Option<(String, String)>,
    /// `steam` hoặc `dir` (thêm từ thư mục)
    source: &'static str,
}

#[derive(Serialize)]
pub struct ShelfView {
    scanned: u64,
    scanning: bool,
    libraries: Vec<String>,
    /// Game Studio làm được: game Steam nhận ra loại, rồi game thêm từ thư mục
    games: Vec<GameView>,
    /// Game Steam chưa hỗ trợ (ẩn mặc định)
    unsupported: Vec<GameView>,
    /// Tổng số game Steam đã cài
    installed: usize,
}

fn view(s: shelf::Shelf) -> ShelfView {
    let wrap = |game: shelf::Game, source| GameView { project: locapp::find_by_root(Path::new(&game.root)).map(|p| (p.id, p.name)), game, source };
    let installed = s.games.len();
    let (ok, unsupported): (Vec<_>, Vec<_>) = s.games.into_iter().partition(|g| g.kind.is_some());
    let mut games: Vec<GameView> = ok.into_iter().map(|g| wrap(g, "steam")).collect();
    games.extend(s.manual.into_iter().map(|g| wrap(g, "dir")));
    ShelfView { scanned: s.scanned, scanning: SCANNING.load(Ordering::SeqCst), libraries: s.libraries, games, unsupported: unsupported.into_iter().map(|g| wrap(g, "steam")).collect(), installed }
}

/// Kết quả quét đã lưu, hiện ngay khi mở app
#[tauri::command]
pub fn shelf_get() -> ShelfView {
    view(shelf::Shelf::load(&shelf::path()))
}

/// Quét lại Steam ở nền. Mỗi game xem xong báo qua sự kiện `shelf-progress`. Đang quét thì trả về kết quả đang có.
#[tauri::command]
pub async fn shelf_scan(app: AppHandle) -> Result<ShelfView, String> {
    if SCANNING.swap(true, Ordering::SeqCst) {
        return Ok(shelf_get());
    }
    let done = tauri::async_runtime::spawn_blocking(move || {
        let old = shelf::Shelf::load(&shelf::path());
        let mut new = shelf::scan(&old, |p| {
            let _ = app.emit("shelf-progress", p);
        });
        // Game người dùng thêm trong lúc đang quét
        let now = shelf::Shelf::load(&shelf::path());
        new.manual = now.manual;
        new.save(&shelf::path()).map(|_| new)
    })
    .await;
    SCANNING.store(false, Ordering::SeqCst);
    Ok(view(done.map_err(|e| e.to_string())??))
}

/// Thêm một game từ thư mục (hoặc file chạy game: lấy thư mục chứa nó)
#[tauri::command]
pub async fn shelf_add(path: String) -> Result<GameView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dir = PathBuf::from(&path);
        if dir.is_file() {
            dir = dir.parent().map(Path::to_path_buf).ok_or("Không tìm thấy thư mục chứa file này")?;
        }
        let mut s = shelf::Shelf::load(&shelf::path());
        let g = s.add_dir(&dir)?;
        s.save(&shelf::path())?;
        let source = if g.appid == 0 { "dir" } else { "steam" };
        Ok(GameView { project: locapp::find_by_root(Path::new(&g.root)).map(|p| (p.id, p.name)), game: g, source })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Bỏ một game thêm từ thư mục khỏi danh sách. Không đụng tới file game.
#[tauri::command]
pub fn shelf_remove(id: String) -> Result<(), String> {
    let mut s = shelf::Shelf::load(&shelf::path());
    if s.remove(&id) {
        s.save(&shelf::path())?;
    }
    Ok(())
}

/// Mở thư mục cài của một game trong trình quản lý file
#[tauri::command]
pub fn shelf_reveal(id: String) -> Result<(), String> {
    let s = shelf::Shelf::load(&shelf::path());
    let g = s.find(&id).ok_or("Không tìm thấy game này")?;
    locapp::reveal_path(Path::new(&g.root))
}

/// Ảnh bìa của một game, dạng `data:` để giao diện hiện thẳng. Trống nếu game không có ảnh bìa.
#[tauri::command]
pub async fn shelf_cover(id: String) -> String {
    tauri::async_runtime::spawn_blocking(move || {
        let s = shelf::Shelf::load(&shelf::path());
        let Some(g) = s.find(&id).filter(|g| !g.cover.is_empty()) else { return String::new() };
        // Ảnh bìa của Steam chỉ vài chục KB; bỏ qua file lớn bất thường
        match std::fs::read(&g.cover) {
            Ok(b) if b.len() < 4_000_000 => format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)),
            _ => String::new(),
        }
    })
    .await
    .unwrap_or_default()
}

/// Kết quả kiểm tra một game ở ngăn bên phải của màn Bắt đầu
#[derive(Serialize)]
pub struct Check {
    #[serde(flatten)]
    probe: loc::Probe,
    existing: Option<(String, String)>,
    /// Khoá AES: `none` (không cần), `need`, `wrong`, `ok`
    key: unreal_diag::KeyState,
    /// Số file tiếng gốc đọc được (game phát tiếng từ file có sẵn), `None` nếu game không thuộc loại đó hoặc chưa đọc được
    voice_files: Option<usize>,
    /// Game cần công cụ nạp chạy cùng (Studio có sẵn)
    loader: bool,
}

/// Kiểm tra một game trước khi tạo dự án: loại game, số câu, tiếng gốc, và khoá AES `key` người dùng vừa dán (trống: chưa có)
#[tauri::command]
pub async fn shelf_check(root: String, key: String) -> Result<Check, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = PathBuf::from(&root);
        let kind = loc::detect(&dir)?.kind;
        let caps = loc::engine::of(kind).caps();
        let state = if kind == EngineKind::Unreal { unreal_diag::key_state(&dir, &key) } else { unreal_diag::KeyState { state: "none", ..Default::default() } };
        // Khoá chưa có hoặc sai thì chưa đọc được gì: không thử đọc chữ cho mất thời gian
        let readable = matches!(state.state, "none" | "ok");
        let probe = loc::probe_with(&dir, if readable { key.trim() } else { "" })?;
        let voice_files = if readable && caps.swap_voice { loc::unreal_voice::voice_langs(&dir, key.trim()).ok().and_then(|l| l.into_iter().map(|(_, n)| n).max()) } else { None };
        let existing = locapp::find_by_root(Path::new(&probe.root)).map(|p| (p.id, p.name));
        Ok(Check { probe, existing, key: state, voice_files, loader: caps.loader })
    })
    .await
    .map_err(|e| e.to_string())?
}
