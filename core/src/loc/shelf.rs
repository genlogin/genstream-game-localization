//! Game trên máy: Studio tự tìm game Steam đã cài, nhận loại game, và nhớ kết quả để lần sau hiện ngay.
//!
//! Màn Bắt đầu đọc kết quả đã lưu (`games.json`) rồi cho quét lại ở nền. Game không đổi (file appmanifest của Steam
//! giữ nguyên ngày sửa) thì dùng lại kết quả cũ, không đọc lại thư mục game.
//! Game người dùng tự thêm từ thư mục được nhớ cùng chỗ và kiểm tra giống game Steam.

use super::{engine, EngineKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Một game trên máy
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Game {
    /// Mã ổn định: `steam:<appid>` hoặc `dir:<đường dẫn>`
    pub id: String,
    /// Mã ứng dụng Steam (0: game thêm từ thư mục)
    pub appid: u32,
    pub name: String,
    /// Thư mục cài game
    pub root: String,
    /// Loại game Studio nhận ra; `None`: chưa hỗ trợ
    pub kind: Option<EngineKind>,
    /// Tên loại game để hiện, vd. "Unity"
    pub engine: String,
    /// Dung lượng trên đĩa (byte), 0 nếu không biết
    pub size: u64,
    /// Game Unreal mã hoá gói: phải có khoá AES mới đọc được
    pub needs_key: bool,
    /// File ảnh bìa trên máy (lấy từ thư mục ảnh của Steam), trống nếu không có
    pub cover: String,
    /// Dấu để biết game có đổi từ lần quét trước không (ngày sửa file appmanifest)
    #[serde(default)]
    pub stamp: u64,
}

/// Kết quả quét, lưu ở `games.json`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Shelf {
    /// Lúc quét xong lần gần nhất (giây Unix), 0: chưa quét lần nào
    pub scanned: u64,
    /// Các thư viện Steam tìm thấy
    pub libraries: Vec<String>,
    /// Game Steam đã cài, kể cả game chưa hỗ trợ
    pub games: Vec<Game>,
    /// Game người dùng tự thêm từ thư mục
    #[serde(default)]
    pub manual: Vec<Game>,
}

/// Tiến độ quét, báo cho giao diện
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    /// Thư viện đang quét
    pub library: String,
    /// Game vừa xem xong (để giao diện hiện ngay)
    pub game: Option<Game>,
}

pub fn path() -> PathBuf {
    crate::config::app_dir().join("games.json")
}

impl Shelf {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, serde_json::to_string(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    pub fn find(&self, id: &str) -> Option<&Game> {
        self.games.iter().chain(&self.manual).find(|g| g.id == id)
    }

    /// Thêm game từ thư mục người dùng chọn. Thư mục đã có (kể cả là game Steam) thì trả về game đó.
    pub fn add_dir(&mut self, dir: &Path) -> Result<Game, String> {
        let d = super::detect(dir)?;
        let root = d.root.to_string_lossy().to_string();
        if let Some(g) = self.games.iter().chain(&self.manual).find(|g| same_dir(&g.root, &root)) {
            return Ok(g.clone());
        }
        let g = Game { id: format!("dir:{root}"), appid: 0, name: d.name, root: root.clone(), kind: Some(d.kind), engine: d.kind.label().to_string(), size: 0, needs_key: needs_key(d.kind, &d.root), cover: String::new(), stamp: 0 };
        self.manual.insert(0, g.clone());
        Ok(g)
    }

    /// Bỏ một game thêm tay khỏi danh sách (không đụng tới file game)
    pub fn remove(&mut self, id: &str) -> bool {
        let n = self.manual.len();
        self.manual.retain(|g| g.id != id);
        self.manual.len() != n
    }
}

fn same_dir(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
    norm(a) == norm(b)
}

fn needs_key(kind: EngineKind, root: &Path) -> bool {
    kind == EngineKind::Unreal && crate::engines::unreal::unreal_diag::key_state(root, "").state == "need"
}

/// Giá trị của một khoá trong file VDF/ACF của Steam (`"khoá"  "giá trị"`), tìm ở mọi tầng
fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut parts = Vec::new();
        let mut cur: Option<String> = None;
        let mut esc = false;
        for c in line.chars() {
            match (&mut cur, c) {
                (Some(s), _) if esc => {
                    s.push(c);
                    esc = false;
                }
                (Some(_), '\\') => esc = true,
                (Some(_), '"') => parts.push(cur.take().unwrap()),
                (Some(s), _) => s.push(c),
                (None, '"') => cur = Some(String::new()),
                _ => {}
            }
        }
        if parts.len() == 2 && parts[0].eq_ignore_ascii_case(key) {
            out.push(parts[1].clone());
        }
    }
    out
}

/// Những chỗ Steam hay được cài, theo từng hệ điều hành
fn steam_candidates() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        // Steam ghi nơi cài của nó vào registry
        use std::os::windows::process::CommandExt;
        for (hive, name) in [("HKCU\\Software\\Valve\\Steam", "SteamPath"), ("HKLM\\SOFTWARE\\WOW6432Node\\Valve\\Steam", "InstallPath")] {
            if let Ok(o) = std::process::Command::new("reg").args(["query", hive, "/v", name]).creation_flags(0x0800_0000).output() {
                for line in String::from_utf8_lossy(&o.stdout).lines() {
                    if let Some(i) = line.find("REG_SZ") {
                        v.push(PathBuf::from(line[i + 6..].trim()));
                    }
                }
            }
        }
        for d in 'C'..='Z' {
            for sub in ["Program Files (x86)\\Steam", "Program Files\\Steam", "Steam", "SteamLibrary", "Games\\Steam", "Games\\SteamLibrary"] {
                v.push(PathBuf::from(format!("{d}:\\{sub}")));
            }
        }
    }
    #[cfg(not(windows))]
    if let Some(h) = dirs::home_dir() {
        for sub in [".steam/steam", ".local/share/Steam", "Library/Application Support/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"] {
            v.push(h.join(sub));
        }
    }
    v
}

/// Các thư viện Steam trên máy: mỗi nơi cài Steam kể ra các thư viện của nó trong `steamapps/libraryfolders.vdf`
pub fn libraries(candidates: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let add = |p: PathBuf, out: &mut Vec<PathBuf>| {
        if p.join("steamapps").is_dir() && !out.iter().any(|o| same_dir(&o.to_string_lossy(), &p.to_string_lossy())) {
            out.push(p);
        }
    };
    for c in candidates {
        add(c.clone(), &mut out);
        if let Ok(t) = std::fs::read_to_string(c.join("steamapps").join("libraryfolders.vdf")) {
            for p in vdf_values(&t, "path") {
                add(PathBuf::from(p), &mut out);
            }
        }
    }
    out
}

/// Ảnh bìa ngang Steam đã tải sẵn về máy cho một game
fn cover(steam_roots: &[PathBuf], appid: u32) -> String {
    for r in steam_roots {
        let cache = r.join("appcache").join("librarycache");
        let old = cache.join(format!("{appid}_header.jpg"));
        if old.is_file() {
            return old.to_string_lossy().to_string();
        }
        // Bản Steam mới: librarycache/<appid>/header.jpg, hoặc nằm trong một thư mục con tên là mã băm
        let dir = cache.join(appid.to_string());
        let mut stack = vec![(dir, 0)];
        while let Some((d, depth)) = stack.pop() {
            // Tên file tuỳ bản Steam: header.jpg hoặc library_header.jpg
            for name in ["header.jpg", "library_header.jpg"] {
                let direct = d.join(name);
                if direct.is_file() {
                    return direct.to_string_lossy().to_string();
                }
            }
            if depth < 2 {
                for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    if e.path().is_dir() {
                        stack.push((e.path(), depth + 1));
                    }
                }
            }
        }
    }
    String::new()
}

fn mtime(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

/// Mã của công cụ Steam tự cài kèm, không phải game
const NOT_GAMES: [u32; 1] = [228980];

/// Quét mọi thư viện Steam. `old`: kết quả lần trước, để khỏi xem lại game không đổi. `tick` nhận tiến độ sau mỗi game.
pub fn scan(old: &Shelf, tick: impl FnMut(&Progress)) -> Shelf {
    scan_in(&steam_candidates(), old, tick)
}

/// Như `scan`, với các nơi cài Steam cho trước
pub fn scan_in(candidates: &[PathBuf], old: &Shelf, mut tick: impl FnMut(&Progress)) -> Shelf {
    let libs = libraries(candidates);
    let mut manifests: Vec<(PathBuf, PathBuf)> = Vec::new();
    for lib in &libs {
        let apps = lib.join("steamapps");
        let mut found: Vec<PathBuf> = std::fs::read_dir(&apps).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("appmanifest_") && n.ends_with(".acf"))).collect();
        found.sort();
        manifests.extend(found.into_iter().map(|m| (lib.clone(), m)));
    }
    let total = manifests.len();
    let mut games: Vec<Game> = Vec::new();
    for (i, (lib, manifest)) in manifests.iter().enumerate() {
        let game = read_manifest(lib, manifest, old, &libs);
        if let Some(g) = &game {
            if !games.iter().any(|x| x.id == g.id) {
                games.push(g.clone());
            }
        }
        tick(&Progress { done: i + 1, total, library: lib.to_string_lossy().to_string(), game });
    }
    games.sort_by_key(|g| g.name.to_lowercase());
    // Game thêm tay: thư mục đã mất thì bỏ, còn thì xem lại có cần khoá không
    let manual = old.manual.iter().filter(|g| Path::new(&g.root).is_dir()).cloned().collect();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    Shelf { scanned: now, libraries: libs.iter().map(|l| l.to_string_lossy().to_string()).collect(), games, manual }
}

fn read_manifest(lib: &Path, manifest: &Path, old: &Shelf, steam_roots: &[PathBuf]) -> Option<Game> {
    let text = std::fs::read_to_string(manifest).ok()?;
    let one = |k: &str| vdf_values(&text, k).into_iter().next();
    let appid: u32 = one("appid")?.parse().ok()?;
    if NOT_GAMES.contains(&appid) {
        return None;
    }
    let root = lib.join("steamapps").join("common").join(one("installdir")?);
    if !root.is_dir() {
        return None;
    }
    let id = format!("steam:{appid}");
    let stamp = mtime(manifest);
    let root_s = root.to_string_lossy().to_string();
    if let Some(g) = old.games.iter().find(|g| g.id == id && g.stamp == stamp && g.root == root_s) {
        // Ảnh bìa có thể mới được Steam tải về sau lần quét trước
        let cover = if g.cover.is_empty() || !Path::new(&g.cover).is_file() { cover(steam_roots, appid) } else { g.cover.clone() };
        return Some(Game { cover, ..g.clone() });
    }
    let name = one("name").unwrap_or_else(|| root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    let kind = engine::detect(&root, &name).map(|d| d.kind);
    Some(Game {
        id,
        appid,
        name,
        root: root_s,
        kind,
        engine: kind.map(|k| k.label().to_string()).unwrap_or_default(),
        size: one("SizeOnDisk").and_then(|s| s.parse().ok()).unwrap_or(0),
        needs_key: kind.is_some_and(|k| needs_key(k, &root)),
        cover: cover(steam_roots, appid),
        stamp,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gs-shelf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn manifest(lib: &Path, appid: u32, name: &str, dir: &str) {
        std::fs::create_dir_all(lib.join("steamapps")).unwrap();
        std::fs::write(lib.join("steamapps").join(format!("appmanifest_{appid}.acf")), format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{appid}\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{dir}\"\n\t\"SizeOnDisk\"\t\t\"123456\"\n}}\n")).unwrap();
    }

    fn renpy_game(root: &Path) {
        std::fs::create_dir_all(root.join("game")).unwrap();
        std::fs::create_dir_all(root.join("renpy")).unwrap();
        std::fs::write(root.join("game").join("script.rpy"), "label start:\n    e \"Hello there, how are you?\"\n    return\n").unwrap();
    }

    #[test]
    fn vdf_reads_quoted_pairs_with_escapes() {
        let t = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}";
        assert_eq!(vdf_values(t, "path"), vec!["C:\\Program Files (x86)\\Steam", "D:\\SteamLibrary"]);
        assert!(vdf_values(t, "name").is_empty());
    }

    #[test]
    fn scan_finds_games_in_every_library_and_reuses_unchanged_ones() {
        let d = tmp("scan");
        let (main, second) = (d.join("Steam"), d.join("Lib2"));
        manifest(&main, 10, "Visual Novel", "VN");
        manifest(&main, 228980, "Steamworks Common Redistributables", "Steamworks Shared");
        manifest(&second, 20, "Unknown Game", "Other");
        manifest(&second, 30, "Not Installed", "Gone");
        renpy_game(&main.join("steamapps/common/VN"));
        std::fs::create_dir_all(main.join("steamapps/common/Steamworks Shared")).unwrap();
        std::fs::create_dir_all(second.join("steamapps/common/Other")).unwrap();
        std::fs::write(main.join("steamapps/libraryfolders.vdf"), format!("\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}", second.to_string_lossy().replace('\\', "\\\\"))).unwrap();
        std::fs::create_dir_all(main.join("appcache/librarycache/10/abcdef")).unwrap();
        std::fs::write(main.join("appcache/librarycache/10/abcdef/header.jpg"), b"jpg").unwrap();

        let mut ticks = 0;
        let s = scan_in(&[main.clone()], &Shelf::default(), |_| ticks += 1);
        assert_eq!(s.libraries.len(), 2);
        assert_eq!(ticks, 4);
        assert_eq!(s.games.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), vec!["Unknown Game", "Visual Novel"]);
        let vn = s.find("steam:10").unwrap();
        assert_eq!(vn.kind, Some(EngineKind::Renpy));
        assert_eq!(vn.size, 123456);
        assert!(vn.cover.ends_with("header.jpg"));
        assert_eq!(s.find("steam:20").unwrap().kind, None);

        // Lần sau: game không đổi thì giữ nguyên kết quả cũ, kể cả khi thư mục game đã khác đi
        std::fs::remove_dir_all(main.join("steamapps/common/VN/game")).unwrap();
        let again = scan_in(&[main.clone()], &s, |_| {});
        assert_eq!(again.find("steam:10").unwrap().kind, Some(EngineKind::Renpy));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn manual_games_are_kept_and_not_duplicated() {
        let d = tmp("manual");
        renpy_game(&d.join("MyGame"));
        let mut s = Shelf::default();
        let g = s.add_dir(&d.join("MyGame")).unwrap();
        assert_eq!(g.kind, Some(EngineKind::Renpy));
        assert_eq!(s.add_dir(&d.join("MyGame")).unwrap().id, g.id);
        assert_eq!(s.manual.len(), 1);
        assert!(s.add_dir(&d.join("nothing")).is_err());
        let file = d.join("games.json");
        s.save(&file).unwrap();
        assert_eq!(Shelf::load(&file).manual, s.manual);
        let kept = scan_in(&[], &s, |_| {});
        assert_eq!(kept.manual.len(), 1);
        assert!(s.remove(&g.id));
        assert!(s.manual.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
