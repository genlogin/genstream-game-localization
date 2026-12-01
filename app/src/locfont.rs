//! Kiểu chữ của dự án: chọn phông thay cho phông gốc của game, thêm phông riêng, xem trước.

use crate::locapp::{emit_info, save, with};
use base64::Engine as _;
use gentrans_core::loc::{self, fonts, EngineKind};
use serde::Serialize;
use std::path::PathBuf;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize)]
pub struct FontOpt {
    /// Chuỗi lựa chọn: mã phông có sẵn hoặc "file:<tên file>"
    id: String,
    name: String,
    /// Kiểu dáng (phông có sẵn) hoặc tên file (phông tự thêm)
    style: String,
    builtin: bool,
    /// Các chữ của ngôn ngữ dự án dịch sang mà phông không có (rỗng = đủ)
    missing: String,
}

#[derive(Serialize)]
pub struct GameFont {
    /// Phông gốc như kịch bản của game ghi
    font: String,
    /// Lựa chọn riêng ("" = theo phông chung, "keep" = giữ phông gốc)
    choice: String,
}

#[derive(Serialize)]
pub struct FontsInfo {
    /// "per" (Ren'Py: chọn riêng từng phông gốc) | "whole" (RPG Maker: một phông cho cả game)
    /// | "system" (Unity: dùng phông Arial của máy người chơi) | "none" (Unreal: chưa đổi phông được)
    scope: &'static str,
    /// Có đổi phông của game không
    replace: bool,
    /// Phông chung đang chọn (mã phông, không bao giờ rỗng)
    main: String,
    game_fonts: Vec<GameFont>,
    list: Vec<FontOpt>,
    /// Cỡ chữ (phần trăm), giãn dòng (phần trăm), giãn chữ (phần mười điểm ảnh)
    size: u16,
    line: u16,
    kern: i8,
    /// Game này đổi được cỡ chữ (Ren'Py, RPG Maker) / giãn dòng và giãn chữ (chỉ Ren'Py)
    can_size: bool,
    can_space: bool,
}

fn font_dir(id: &str) -> PathBuf {
    fonts::dir(&loc::projects_dir(), id)
}

fn fonts_info(app: &AppHandle) -> Result<FontsInfo, String> {
    with(app, |p, _| {
        let dir = font_dir(&p.id);
        let plan = &p.settings.font;
        // Chữ còn thiếu tính theo ngôn ngữ dự án dịch sang
        let lang = loc::target_of(p);
        let mut list: Vec<FontOpt> = fonts::BUILTIN.iter().map(|b| FontOpt { id: b.id.into(), name: b.name.into(), style: b.style.into(), builtin: true, missing: fonts::missing_for(b.data, lang) }).collect();
        list.extend(fonts::imported(&dir).into_iter().map(|(id, c)| {
            let file = id.trim_start_matches("file:").to_string();
            let missing = std::fs::read(dir.join(&file)).map(|d| fonts::missing_for(&d, lang)).unwrap_or(c.missing);
            FontOpt { name: if c.family.is_empty() { file.clone() } else { c.family }, style: file, id, builtin: false, missing }
        }));
        let game_fonts = match p.kind {
            EngineKind::Renpy => loc::renpy::fonts(&p.content_dir().join("game")).into_iter().map(|f| GameFont { choice: plan.per.get(&f).cloned().unwrap_or_default(), font: f }).collect(),
            _ => vec![],
        };
        Ok(FontsInfo {
            scope: match p.kind {
                EngineKind::Renpy => "per",
                EngineKind::RpgMv | EngineKind::RpgMz => "whole",
                EngineKind::Unity => "system",
                EngineKind::Unreal | EngineKind::Plain | EngineKind::Scan => "none",
            },
            replace: p.replace_font,
            main: if plan.main.is_empty() { fonts::DEFAULT.into() } else { plan.main.clone() },
            game_fonts,
            list,
            size: plan.size,
            line: plan.line,
            kern: plan.kern,
            can_size: matches!(p.kind, EngineKind::Renpy | EngineKind::RpgMv | EngineKind::RpgMz),
            can_space: p.kind == EngineKind::Renpy,
        })
    })
}

#[tauri::command]
pub fn loc_fonts(app: AppHandle) -> Result<FontsInfo, String> {
    fonts_info(&app)
}

/// Chọn phông. `target` = None: phông chung của cả game. `target` = phông gốc của game (Ren'Py): lựa chọn riêng,
/// "" để quay về phông chung, "keep" để giữ phông gốc.
#[tauri::command]
pub fn loc_font_set(app: AppHandle, target: Option<String>, choice: String) -> Result<FontsInfo, String> {
    with(&app, |p, _| {
        let dir = font_dir(&p.id);
        match target {
            None => {
                fonts::valid(&dir, &choice, false)?;
                p.settings.font.main = if choice == fonts::DEFAULT { String::new() } else { choice };
            }
            Some(_) if p.kind != EngineKind::Renpy => return Err("Chỉ game Ren'Py chọn được phông riêng cho từng phông gốc. Game này dùng một phông cho cả game.".into()),
            Some(t) if choice.is_empty() => {
                p.settings.font.per.remove(&t);
            }
            Some(t) => {
                fonts::valid(&dir, &choice, true)?;
                p.settings.font.per.insert(t, choice);
            }
        }
        save(p)
    })?;
    emit_info(&app);
    fonts_info(&app)
}

/// Cỡ chữ (phần trăm so với game gốc), giãn dòng (phần trăm) và giãn chữ (phần mười điểm ảnh).
/// Giá trị ngoài khoảng được đưa về trong khoảng. Game không hỗ trợ mục nào thì mục đó phải để mặc định.
#[tauri::command]
pub fn loc_font_type(app: AppHandle, size: u16, line: u16, kern: i8) -> Result<FontsInfo, String> {
    with(&app, |p, _| {
        match p.kind {
            EngineKind::Renpy => {}
            EngineKind::RpgMv | EngineKind::RpgMz if line == 100 && kern == 0 => {}
            EngineKind::RpgMv | EngineKind::RpgMz => return Err("RPG Maker chỉ đổi được cỡ chữ. Giãn dòng và giãn chữ do khung của game quyết định.".into()),
            _ => return Err("Studio chưa đổi được cỡ chữ cho loại game này.".into()),
        }
        p.settings.font.set_type(size, line, kern);
        save(p)
    })?;
    emit_info(&app);
    fonts_info(&app)
}

/// Thêm một file phông vào dự án theo đường dẫn
pub(crate) fn import_path(app: &AppHandle, path: PathBuf) -> Result<(String, fonts::Check), String> {
    with(app, |p, _| fonts::import(&font_dir(&p.id), &path))
}

/// Mở hộp chọn file phông rồi thêm vào dự án. Trả về danh sách mới và lựa chọn vừa thêm.
#[tauri::command]
pub async fn loc_font_import(app: AppHandle) -> Result<(FontsInfo, String), String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("Chọn file phông chữ").add_filter("Phông chữ", &["ttf", "otf"]).pick_file(move |f| {
        let _ = tx.send(f);
    });
    let path = rx.await.map_err(|e| e.to_string())?.ok_or("Đã huỷ")?.into_path().map_err(|e| e.to_string())?;
    let (choice, _) = import_path(&app, path)?;
    Ok((fonts_info(&app)?, choice))
}

/// Bỏ một phông tự thêm khỏi dự án
#[tauri::command]
pub fn loc_font_remove(app: AppHandle, choice: String) -> Result<FontsInfo, String> {
    with(&app, |p, _| {
        let dir = font_dir(&p.id);
        fonts::remove(p, &dir, &choice)?;
        save(p)
    })?;
    emit_info(&app);
    fonts_info(&app)
}

/// Nội dung file phông (base64) để giao diện xem trước đúng phông đó
#[tauri::command]
pub fn loc_font_data(app: AppHandle, choice: String) -> Result<String, String> {
    let dir = with(&app, |p, _| Ok(font_dir(&p.id)))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(fonts::load(&dir, &choice)?.data))
}
