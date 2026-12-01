//! Các engine game Studio hỗ trợ. Mỗi engine một thư mục con; `mod.rs` của thư mục đó cài hợp đồng
//! [`Engine`](crate::loc::engine::Engine), các file còn lại đọc ghi định dạng của game.
//! Thêm engine mới: xem `docs/viet-engine-moi.md`.
//!
//! Game engines Studio supports, one folder each. Each folder's `mod.rs` implements the shared
//! [`Engine`](crate::loc::engine::Engine) contract. To add an engine, see `docs/viet-engine-moi.en.md`.

pub mod plain;
pub mod renpy;
pub mod rpgmaker;
pub mod scan;
pub mod testkit;
pub mod unity;
pub mod unreal;

use std::path::Path;

pub use plain::Plain;
pub use scan::Scan;
pub use renpy::Renpy;
pub use rpgmaker::{RpgMaker, RPG_BOX_LINES};
pub use unity::Unity;
pub use unreal::Unreal;

/// Các nơi có thể chứa nội dung game, tính từ thư mục cài: thư mục gốc, `www/`, và bên trong gói `.app` của macOS
pub fn content_bases(root: &Path) -> Vec<String> {
    let mut bases: Vec<String> = vec![String::new(), "www/".into()];
    let mut apps: Vec<String> = Vec::new();
    if root.extension().is_some_and(|e| e == "app") {
        apps.push(String::new());
    }
    if let Ok(rd) = std::fs::read_dir(root) {
        let mut names: Vec<String> = rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".app")).collect();
        names.sort();
        apps.extend(names.into_iter().map(|n| format!("{n}/")));
    }
    for a in &apps {
        bases.push(format!("{a}Contents/Resources/autorun/"));
        bases.push(format!("{a}Contents/Resources/app.nw/"));
        bases.push(format!("{a}Contents/Resources/app.nw/www/"));
        bases.push(format!("{a}Contents/Resources/"));
    }
    bases
}
