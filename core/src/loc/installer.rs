//! Cài bản vá vào thư mục game (có sao lưu, gỡ được) và đóng gói thành bộ cài `.zip` để gửi cho người chơi.
//! Bộ cài dùng script có sẵn của hệ điều hành (PowerShell trên Windows, bash trên macOS/Linux), không kèm file .exe
//! nên không bị Windows chặn vì thiếu chữ ký. Script và Studio dùng chung một dạng sổ sao lưu.

use super::{OutFile, Project};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

pub const BACKUP_DIR: &str = "_gentrans_backup";
const MANIFEST: &str = "manifest.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct BackupEntry {
    pub rel: String,
    /// File này có sẵn trong game trước khi cài (đã sao lưu); không thì là file bản vá thêm vào
    pub existed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct BackupManifest {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub files: Vec<BackupEntry>,
}

fn safe_rel(rel: &str) -> Result<PathBuf, String> {
    let p = Path::new(rel);
    if rel.is_empty() || rel.contains('\\') || p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(format!("Đường dẫn file không hợp lệ: {rel}"));
    }
    Ok(p.to_path_buf())
}

fn read_manifest(root: &Path) -> BackupManifest {
    std::fs::read(root.join(BACKUP_DIR).join(MANIFEST))
        .ok()
        // PowerShell 5 ghi file UTF-8 có BOM
        .and_then(|raw| serde_json::from_slice(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw)).ok())
        .unwrap_or_default()
}

pub fn is_installed(root: &Path) -> bool {
    root.join(BACKUP_DIR).join(MANIFEST).is_file()
}

/// Cài các file của bản vá vào thư mục game. File gốc bị ghi đè được chép vào `_gentrans_backup` (chỉ lần đầu,
/// nên cài lại nhiều lần vẫn gỡ về đúng bản gốc). Trả về số file đã ghi.
pub fn apply(root: &Path, name: &str, files: &[OutFile]) -> Result<usize, String> {
    if !root.is_dir() {
        return Err("Không thấy thư mục game".into());
    }
    let backup = root.join(BACKUP_DIR);
    let mut m = read_manifest(root);
    m.name = name.to_string();
    for f in files {
        let rel = safe_rel(&f.rel)?;
        let target = root.join(&rel);
        if !m.files.iter().any(|e| e.rel == f.rel) {
            let existed = target.is_file();
            if existed {
                let keep = backup.join(&rel);
                std::fs::create_dir_all(keep.parent().unwrap_or(&backup)).map_err(|e| format!("Không tạo được thư mục sao lưu: {e}"))?;
                std::fs::copy(&target, &keep).map_err(|e| format!("Không sao lưu được {}: {e}", f.rel))?;
            }
            m.files.push(BackupEntry { rel: f.rel.clone(), existed });
            // Ghi sổ ngay sau mỗi file để cài dở vẫn gỡ được
            std::fs::create_dir_all(&backup).map_err(|e| format!("Không tạo được thư mục sao lưu: {e}"))?;
            std::fs::write(backup.join(MANIFEST), serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?).map_err(|e| format!("Không ghi được sổ sao lưu: {e}"))?;
        }
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Không tạo được thư mục cho {}: {e}", f.rel))?;
        }
        std::fs::write(&target, &f.data).map_err(|e| format!("Không ghi được {}: {e}", f.rel))?;
    }
    // Cài lại: file của lần cài trước mà bản vá mới không còn (vd. file tiếng cũ sau khi đổi giọng) thì dọn đi,
    // file gốc từng bị ghi đè mà giờ không vá nữa thì trả về
    let now: std::collections::HashSet<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    let (keep, stale): (Vec<BackupEntry>, Vec<BackupEntry>) = std::mem::take(&mut m.files).into_iter().partition(|e| now.contains(e.rel.as_str()));
    m.files = keep;
    for e in &stale {
        let Ok(rel) = safe_rel(&e.rel) else { continue };
        if e.existed {
            let _ = std::fs::copy(backup.join(&rel), root.join(&rel));
            let _ = std::fs::remove_file(backup.join(&rel));
        } else {
            let _ = std::fs::remove_file(root.join(&rel));
            if e.rel.ends_with(".rpy") {
                let _ = std::fs::remove_file(root.join(format!("{}c", e.rel)));
            }
        }
    }
    if !stale.is_empty() {
        std::fs::write(backup.join(MANIFEST), serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?).map_err(|e| format!("Không ghi được sổ sao lưu: {e}"))?;
    }
    Ok(files.len())
}

/// Gỡ bản vá: trả file gốc về, xoá file bản vá thêm vào, xoá thư mục sao lưu. Trả về số file đã xử lý.
pub fn uninstall(root: &Path) -> Result<usize, String> {
    if !is_installed(root) {
        return Err("Game này chưa cài bản Việt hoá nào bằng Genstream Studio".into());
    }
    let backup = root.join(BACKUP_DIR);
    let m = read_manifest(root);
    for e in &m.files {
        let rel = safe_rel(&e.rel)?;
        let target = root.join(&rel);
        if e.existed {
            std::fs::copy(backup.join(&rel), &target).map_err(|x| format!("Không khôi phục được {}: {x}", e.rel))?;
        } else {
            let _ = std::fs::remove_file(&target);
            // Thư mục do bản vá tạo ra (~mods của Unreal, gentrans_voice): hết file thì xoá luôn (remove_dir chỉ xoá thư mục rỗng)
            if let Some(dir) = target.parent().filter(|d| d.file_name().is_some_and(|n| n == "~mods" || n.to_string_lossy().starts_with("gentrans_"))) {
                let _ = std::fs::remove_dir(dir);
            }
            // Ren'Py biên dịch file .rpy thành .rpyc: xoá luôn kẻo bản dịch vẫn chạy
            if e.rel.ends_with(".rpy") {
                let _ = std::fs::remove_file(root.join(format!("{}c", e.rel)));
            }
        }
    }
    // Unity: BepInEx do bản vá mang vào (trước đó game không có) thì lúc chạy nó tự sinh thêm log, cache, cấu hình và
    // file bản dịch tự ghi. Gỡ thì dọn cả những file đó, kẻo thư mục BepInEx còn sót lại trong game.
    let ours = |rel: &str| m.files.iter().any(|e| e.rel == rel && !e.existed);
    if ours("BepInEx/core/BepInEx.dll") || ours("BepInEx/core/BepInEx.Core.dll") {
        let bep = root.join("BepInEx");
        for f in ["LogOutput.log", "ErrorLog.log", "config/BepInEx.cfg", "config/gravydevsupreme.xunity.resourceredirector.cfg"] {
            let _ = std::fs::remove_file(bep.join(f));
        }
        let _ = std::fs::remove_dir_all(bep.join("cache"));
        if let Ok(rd) = std::fs::read_dir(bep.join("Translation/vi/Text")) {
            for e in rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with('_')) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        remove_empty_dirs(&bep);
    }
    std::fs::remove_dir_all(&backup).map_err(|e| format!("Đã khôi phục file nhưng không xoá được thư mục sao lưu: {e}"))?;
    Ok(m.files.len())
}

/// Xoá các thư mục rỗng bên dưới `dir`, và chính `dir` nếu rỗng (không đụng tới thư mục còn file)
fn remove_empty_dirs(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten().filter(|e| e.path().is_dir()) {
            remove_empty_dirs(&e.path());
        }
    }
    let _ = std::fs::remove_dir(dir);
}

#[derive(Serialize)]
struct PackManifest<'a> {
    name: &'a str,
    /// Tên thư mục game (trong steamapps/common) để script tự tìm
    folder: String,
    /// File phải có trong thư mục game
    marker: &'a str,
    engine: &'a str,
    files: Vec<&'a str>,
    created_by: &'static str,
    version: &'a str,
    author: &'a str,
}

const BAT_INSTALL: &str = "@echo off\r\nchcp 65001 >nul\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0gentrans\\install.ps1\"\r\necho.\r\npause\r\n";
const BAT_UNINSTALL: &str = "@echo off\r\nchcp 65001 >nul\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0gentrans\\install.ps1\" -Uninstall\r\necho.\r\npause\r\n";

/// Script cài cho Windows (PowerShell 5 trở lên, có sẵn trên Windows 10/11)
const PS1: &str = include_str!("install.ps1");
/// Script cài cho macOS và Linux
const SH: &str = include_str!("install.sh");

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Game cần tham số chạy riêng thì mới nạp bản Việt hoá (vd. game Unreal ký từng gói .pak cần -fileopenlog).
/// Trả lời dặn người chơi, hoặc None.
pub fn launch_note(p: &Project) -> Option<String> {
    if p.kind == super::EngineKind::Unreal && super::locres::signed_paks(&p.root) {
        let a = super::locres::SIGNED_LAUNCH_ARG;
        Some(format!("Game này chỉ nạp bản Việt hoá khi mở kèm tham số {a}. Trong Steam: bấm chuột phải vào game, chọn Properties, mục General, ô Launch Options, gõ {a}. Thiếu tham số này thì game vẫn hiện tiếng Anh dù đã cài đúng."))
    } else {
        None
    }
}

fn readme(p: &Project) -> String {
    let m = &p.pack;
    let mut head = String::new();
    if !m.version.trim().is_empty() {
        head.push_str(&format!("Phiên bản: {}\r\n", m.version.trim()));
    }
    if !m.author.trim().is_empty() {
        head.push_str(&format!("Nhóm dịch: {}\r\n", m.author.trim()));
    }
    if !m.note.trim().is_empty() {
        head.push_str(&format!("\r\n{}\r\n", m.note.trim().replace("\r\n", "\n").replace('\n', "\r\n")));
    }
    format!(
        "BẢN VIỆT HOÁ: {name}\r\n{head}{run}\r\nCÀI\r\n- Windows: bấm đúp file Cai-Viet-hoa.bat. Bộ cài tự tìm game trong Steam; không thấy thì hỏi thư mục cài game.\r\n- macOS, Linux: bấm đúp cai-viet-hoa.command (macOS lần đầu: bấm chuột phải, chọn Open).\r\n- Giải nén cả thư mục này ra trước khi chạy, đừng chạy thẳng trong file zip.\r\n\r\nGỠ\r\n- Windows: Go-Viet-hoa.bat. macOS, Linux: go-viet-hoa.command.\r\n- File gốc của game được sao lưu trong thư mục _gentrans_backup nằm trong thư mục game.\r\n\r\nLƯU Ý\r\n- Game cập nhật có thể ghi đè bản Việt hoá: chạy lại bộ cài.\r\n- Không dùng cho game online có chống gian lận (anti-cheat): sửa file game có thể bị khoá tài khoản.\r\n- Bộ cài chỉ chứa chữ đã dịch, font, tiếng lồng (nếu có) và công cụ nạp bản dịch; bạn cần có game bản quyền.\r\n\r\nTạo bằng Genstream Studio.\r\n",
        name = p.name,
        head = head,
        run = launch_note(p).map(|n| format!("\r\nQUAN TRỌNG KHI MỞ GAME\r\n- {n}\r\n")).unwrap_or_default()
    )
}

/// Tên thư mục và tên file zip của bộ cài
pub fn pack_name(p: &Project) -> String {
    let base: String = p.name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let base = base.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    format!("{}-Viet-hoa", if base.is_empty() { "Game" } else { &base })
}

/// Đóng gói bộ cài thành file zip (trả về nội dung file)
pub fn pack(p: &Project, files: &[OutFile]) -> Result<Vec<u8>, String> {
    use zip::write::SimpleFileOptions;
    for f in files {
        safe_rel(&f.rel)?;
    }
    let dir = pack_name(p);
    let folder = p.root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let manifest = PackManifest { name: &p.name, folder: folder.clone(), marker: &p.marker, engine: p.kind.label(), files: files.iter().map(|f| f.rel.as_str()).collect(), created_by: "Genstream Studio", version: p.pack.version.trim(), author: p.pack.author.trim() };
    let sh = SH.replace("__NAME__", &sh_quote(&p.name)).replace("__FOLDER__", &sh_quote(&folder)).replace("__MARKER__", &sh_quote(&p.marker));
    let sh_uninstall = "#!/bin/bash\nexec \"$(dirname \"$0\")/cai-viet-hoa.command\" go\n";
    // PowerShell 5 chỉ đọc đúng tiếng Việt khi file có BOM
    let ps1 = format!("\u{feff}{}", PS1.replace("\r\n", "\n").replace('\n', "\r\n"));
    let list: String = files.iter().map(|f| format!("{}\n", f.rel)).collect();

    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let text = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).unix_permissions(0o644);
    let exec = text.unix_permissions(0o755);
    let mut put = |name: String, opt: SimpleFileOptions, data: &[u8]| -> Result<(), String> {
        zw.start_file(name, opt).map_err(|e| e.to_string())?;
        zw.write_all(data).map_err(|e| e.to_string())
    };
    put(format!("{dir}/Doc-truoc.txt"), text, format!("\u{feff}{}", readme(p)).as_bytes())?;
    put(format!("{dir}/Cai-Viet-hoa.bat"), text, BAT_INSTALL.as_bytes())?;
    put(format!("{dir}/Go-Viet-hoa.bat"), text, BAT_UNINSTALL.as_bytes())?;
    put(format!("{dir}/cai-viet-hoa.command"), exec, sh.as_bytes())?;
    put(format!("{dir}/go-viet-hoa.command"), exec, sh_uninstall.as_bytes())?;
    put(format!("{dir}/gentrans/install.ps1"), text, ps1.as_bytes())?;
    put(format!("{dir}/gentrans/manifest.json"), text, &serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?)?;
    put(format!("{dir}/gentrans/files.txt"), text, list.as_bytes())?;
    for f in files {
        put(format!("{dir}/gentrans/files/{}", f.rel), text, &f.data)?;
    }
    Ok(zw.finish().map_err(|e| e.to_string())?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::super::EngineKind;
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gentrans-inst-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        d
    }

    #[test]
    fn apply_and_uninstall() {
        let root = tmp("apply");
        std::fs::write(root.join("data/System.json"), "ORIGINAL").unwrap();
        let v1 = vec![OutFile { rel: "data/System.json".into(), data: b"VI-1".to_vec() }, OutFile { rel: "game/zz.rpy".into(), data: b"new".to_vec() }];
        assert_eq!(apply(&root, "G", &v1).unwrap(), 2);
        assert!(is_installed(&root));
        std::fs::write(root.join("game/zz.rpyc"), "compiled").unwrap();
        // Cài lần hai không được làm hỏng bản sao lưu gốc
        let v2 = vec![OutFile { rel: "data/System.json".into(), data: b"VI-2".to_vec() }];
        apply(&root, "G", &v2).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("data/System.json")).unwrap(), "VI-2");
        assert_eq!(std::fs::read_to_string(root.join(BACKUP_DIR).join("data/System.json")).unwrap(), "ORIGINAL");
        // Bản vá lần hai không còn file .rpy: file đó và bản .rpyc đã biên dịch được dọn ngay lúc cài lại
        assert!(!root.join("game/zz.rpy").exists() && !root.join("game/zz.rpyc").exists());
        assert_eq!(uninstall(&root).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(root.join("data/System.json")).unwrap(), "ORIGINAL");
        assert!(!root.join("game/zz.rpy").exists() && !root.join("game/zz.rpyc").exists() && !root.join(BACKUP_DIR).exists());
        assert!(uninstall(&root).is_err());
        assert!(apply(&root, "G", &[OutFile { rel: "../evil".into(), data: vec![] }]).is_err());
        assert!(apply(&root, "G", &[OutFile { rel: "/abs".into(), data: vec![] }]).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn packs_zip() {
        let p = Project { id: "x".into(), name: "My Quest: Đệ nhất".into(), kind: EngineKind::RpgMv, root: "/games/My Quest".into(), prefix: "www/".into(), marker: "www/data/System.json".into(), notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        assert_eq!(pack_name(&p), "My-Quest-nh-t-Viet-hoa");
        let zip_bytes = pack(&p, &[OutFile { rel: "www/data/Map001.json".into(), data: b"{}".to_vec() }]).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        let d = "My-Quest-nh-t-Viet-hoa";
        for want in ["Doc-truoc.txt", "Cai-Viet-hoa.bat", "Go-Viet-hoa.bat", "cai-viet-hoa.command", "gentrans/install.ps1", "gentrans/manifest.json", "gentrans/files.txt", "gentrans/files/www/data/Map001.json"] {
            assert!(names.contains(&format!("{d}/{want}")), "{want}");
        }
        let mut m = String::new();
        std::io::Read::read_to_string(&mut z.by_name(&format!("{d}/gentrans/manifest.json")).unwrap(), &mut m).unwrap();
        let m: serde_json::Value = serde_json::from_str(&m).unwrap();
        assert_eq!((m["folder"].as_str(), m["marker"].as_str()), (Some("My Quest"), Some("www/data/System.json")));
        assert_eq!(z.by_name(&format!("{d}/cai-viet-hoa.command")).unwrap().unix_mode().unwrap() & 0o111, 0o111);
    }
}

#[cfg(test)]
mod reinstall_tests {
    use super::*;

    /// Cài lại với bộ file khác: file thêm vào của lần trước được dọn, file gốc từng bị ghi đè được trả về, gỡ vẫn sạch
    #[test]
    fn reinstall_cleans_stale_files() {
        let root = std::env::temp_dir().join(format!("gentrans-reinstall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::write(root.join("data/a.json"), "goc a").unwrap();
        std::fs::write(root.join("data/b.json"), "goc b").unwrap();
        let f = |rel: &str, body: &str| OutFile { rel: rel.into(), data: body.as_bytes().to_vec() };
        apply(&root, "G", &[f("data/a.json", "vi a"), f("data/b.json", "vi b"), f("voice/1.mp3", "cu"), f("voice/2.mp3", "cu")]).unwrap();
        apply(&root, "G", &[f("data/a.json", "vi a2"), f("voice/2.mp3", "moi"), f("voice/3.mp3", "moi")]).unwrap();
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).ok();
        assert_eq!(read("data/a.json").as_deref(), Some("vi a2"));
        assert_eq!(read("data/b.json").as_deref(), Some("goc b"));
        assert_eq!((read("voice/1.mp3"), read("voice/2.mp3").as_deref(), read("voice/3.mp3").as_deref()), (None, Some("moi"), Some("moi")));
        assert_eq!(uninstall(&root).unwrap(), 3);
        assert_eq!((read("data/a.json").as_deref(), read("data/b.json").as_deref()), (Some("goc a"), Some("goc b")));
        assert!(read("voice/2.mp3").is_none() && read("voice/3.mp3").is_none() && !root.join(BACKUP_DIR).exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
