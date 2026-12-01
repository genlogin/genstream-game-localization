//! Kiểu chữ của bản Việt hoá: phông có sẵn trong Studio (đều đủ dấu tiếng Việt, giấy phép mở)
//! và phông người làm tự thêm vào dự án. Game Ren'Py chọn được phông thay cho từng phông gốc;
//! RPG Maker dùng một phông cho cả game.

use super::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Một phông có sẵn
pub struct Builtin {
    pub id: &'static str,
    pub name: &'static str,
    /// Kiểu dáng, để người làm chọn nhanh
    pub style: &'static str,
    pub file: &'static str,
    pub data: &'static [u8],
}

pub const DEFAULT: &str = "dejavu";
/// Lựa chọn "giữ phông gốc của game" (chỉ dùng cho từng phông của Ren'Py)
pub const KEEP: &str = "keep";
const FILE: &str = "file:";

pub const BUILTIN: &[Builtin] = &[
    Builtin { id: DEFAULT, name: "DejaVu Sans", style: "Không chân, dễ đọc", file: "DejaVuSans.ttf", data: super::VI_FONT },
    Builtin { id: "be-vietnam", name: "Be Vietnam Pro", style: "Không chân, hiện đại", file: "BeVietnamPro-Regular.ttf", data: include_bytes!("../../assets/fonts/BeVietnamPro-Regular.ttf") },
    Builtin { id: "lora", name: "Lora", style: "Có chân, truyện kể", file: "Lora-Variable.ttf", data: include_bytes!("../../assets/fonts/Lora-Variable.ttf") },
    Builtin { id: "patrick-hand", name: "Patrick Hand", style: "Viết tay", file: "PatrickHand-Regular.ttf", data: include_bytes!("../../assets/fonts/PatrickHand-Regular.ttf") },
    Builtin { id: "vt323", name: "VT323", style: "Điểm ảnh, game cổ", file: "VT323-Regular.ttf", data: include_bytes!("../../assets/fonts/VT323-Regular.ttf") },
    Builtin { id: "bangers", name: "Bangers", style: "Truyện tranh, tiêu đề", file: "Bangers-Regular.ttf", data: include_bytes!("../../assets/fonts/Bangers-Regular.ttf") },
    Builtin { id: THAI, name: "Sarabun", style: "Không chân, có chữ Thái", file: "Sarabun-Regular.ttf", data: include_bytes!("../../assets/fonts/Sarabun-Regular.ttf") },
];

/// Phông có đủ chữ Thái (cùng chữ Latin, tiếng Việt, tiếng Thổ Nhĩ Kỳ): mặc định cho dự án dịch sang tiếng Thái
pub const THAI: &str = "sarabun";

/// Phông mặc định khi tạo dự án dịch sang một ngôn ngữ ("" = phông mặc định chung)
pub fn default_for(lang: &str) -> &'static str {
    if lang == "th" { THAI } else { "" }
}

/// Các chữ của ngôn ngữ đích mà phông không có (rỗng = đủ). File không đọc được thì coi như thiếu hết.
pub fn missing_for(data: &[u8], lang: &str) -> String {
    let need = crate::config::needed_chars(lang);
    match ttf_parser::Face::parse(data, 0) {
        Ok(face) => need.chars().filter(|c| face.glyph_index(*c).is_none()).collect(),
        Err(_) => need.to_string(),
    }
}

/// Lựa chọn phông của một dự án. Chuỗi lựa chọn: "" (mặc định), mã phông có sẵn, hoặc "file:<tên file>" cho phông tự thêm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FontPlan {
    /// Phông cho cả game
    pub main: String,
    /// Ren'Py: phông gốc của game -> lựa chọn riêng ("keep" = giữ phông gốc). Không có trong bảng thì theo `main`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub per: BTreeMap<String, String>,
    /// Cỡ chữ so với game gốc, phần trăm (Ren'Py và RPG Maker)
    pub size: u16,
    /// Giãn dòng so với game gốc, phần trăm (chỉ Ren'Py)
    pub line: u16,
    /// Giãn chữ, tính bằng phần mười điểm ảnh ở cỡ chữ 30 (chỉ Ren'Py bản mới)
    pub kern: i8,
}

pub const SIZE: (u16, u16) = (70, 150);
pub const LINE: (u16, u16) = (80, 160);
pub const KERN: (i8, i8) = (-20, 50);

impl Default for FontPlan {
    fn default() -> Self {
        Self { main: String::new(), per: BTreeMap::new(), size: 100, line: 100, kern: 0 }
    }
}

impl FontPlan {
    /// Đặt cỡ chữ, giãn dòng, giãn chữ, tự đưa về trong khoảng cho phép
    pub fn set_type(&mut self, size: u16, line: u16, kern: i8) {
        self.size = size.clamp(SIZE.0, SIZE.1);
        self.line = line.clamp(LINE.0, LINE.1);
        self.kern = kern.clamp(KERN.0, KERN.1);
    }

    /// Cỡ, giãn dòng, giãn chữ đều như game gốc
    pub fn plain_type(&self) -> bool {
        self.size == 100 && self.line == 100 && self.kern == 0
    }

    /// Một cỡ chữ gốc của game sau khi áp phần trăm
    pub fn scaled(&self, px: f64) -> i64 {
        (px * f64::from(self.size) / 100.0).round() as i64
    }

    /// Lựa chọn áp dụng cho một phông gốc của game
    pub fn choice_for(&self, game_font: &str) -> &str {
        self.per.get(game_font).map(String::as_str).filter(|c| !c.is_empty()).unwrap_or(&self.main)
    }
}

/// Thư mục chứa phông tự thêm của một dự án
pub fn dir(projects: &Path, id: &str) -> PathBuf {
    projects.join(format!("{id}.fonts"))
}

pub fn builtin(choice: &str) -> Option<&'static Builtin> {
    let id = if choice.is_empty() { DEFAULT } else { choice };
    BUILTIN.iter().find(|b| b.id == id)
}

/// Một phông đã nạp, sẵn sàng đóng vào bản cài
pub struct Font {
    /// Tên file khi đóng vào game
    pub file: String,
    pub data: Vec<u8>,
}

/// Nạp phông theo lựa chọn. Lỗi khi phông tự thêm không còn trong dự án.
pub fn load(dir: &Path, choice: &str) -> Result<Font, String> {
    if let Some(name) = choice.strip_prefix(FILE) {
        let name = safe_name(name)?;
        let data = std::fs::read(dir.join(&name)).map_err(|_| format!("Không còn file phông {name} trong dự án. Thêm lại phông này hoặc chọn phông khác ở mục Kiểu chữ."))?;
        return Ok(Font { file: name, data });
    }
    let b = builtin(choice).ok_or_else(|| format!("Không có phông {choice}"))?;
    Ok(Font { file: b.file.to_string(), data: b.data.to_vec() })
}

fn safe_name(name: &str) -> Result<String, String> {
    let base = Path::new(name).file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let low = base.to_lowercase();
    if base.is_empty() || base != name || !(low.ends_with(".ttf") || low.ends_with(".otf")) {
        return Err("Phông phải là file .ttf hoặc .otf".into());
    }
    Ok(base.to_string())
}

/// Chữ tiếng Việt cần có trong phông (đại diện cho mọi tổ hợp dấu)
const NEED: &str = "ăâđêôơưĂÂĐÊÔƠƯáàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ";

/// Kết quả xem một file phông
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Check {
    /// Tên họ phông ghi trong file
    pub family: String,
    /// Các chữ tiếng Việt phông không có (rỗng = đủ dấu)
    pub missing: String,
}

pub fn check(data: &[u8]) -> Result<Check, String> {
    let face = ttf_parser::Face::parse(data, 0).map_err(|_| "File này không phải phông chữ đọc được (cần .ttf hoặc .otf)".to_string())?;
    let family = face.names().into_iter().filter(|n| n.name_id == ttf_parser::name_id::FAMILY).find_map(|n| n.to_string()).unwrap_or_default();
    Ok(Check { family, missing: NEED.chars().filter(|c| face.glyph_index(*c).is_none()).collect() })
}

/// Thêm một file phông vào dự án. Trả về lựa chọn ("file:<tên>") và kết quả kiểm tra dấu.
pub fn import(dir: &Path, src: &Path) -> Result<(String, Check), String> {
    let name = safe_name(src.file_name().and_then(|n| n.to_str()).unwrap_or_default())?;
    let data = std::fs::read(src).map_err(|e| format!("Không đọc được file phông: {e}"))?;
    if data.len() > 30 * 1024 * 1024 {
        return Err("File phông lớn hơn 30 MB, bộ cài sẽ rất nặng. Chọn phông khác.".into());
    }
    let c = check(&data)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&name), data).map_err(|e| e.to_string())?;
    Ok((format!("{FILE}{name}"), c))
}

/// Các phông tự thêm của dự án: (lựa chọn, kết quả kiểm tra)
pub fn imported(dir: &Path) -> Vec<(String, Check)> {
    let mut names: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| safe_name(n).is_ok()).collect();
    names.sort();
    names.into_iter().filter_map(|n| std::fs::read(dir.join(&n)).ok().and_then(|d| check(&d).ok()).map(|c| (format!("{FILE}{n}"), c))).collect()
}

/// Bỏ một phông tự thêm khỏi dự án, và mọi chỗ đang chọn nó quay về mặc định
pub fn remove(p: &mut Project, dir: &Path, choice: &str) -> Result<(), String> {
    let name = safe_name(choice.strip_prefix(FILE).ok_or("Chỉ bỏ được phông tự thêm")?)?;
    std::fs::remove_file(dir.join(name)).map_err(|e| format!("Không xoá được file phông: {e}"))?;
    let plan = &mut p.settings.font;
    if plan.main == choice {
        plan.main.clear();
    }
    plan.per.retain(|_, c| c != choice);
    Ok(())
}

/// Lựa chọn có hợp lệ không (phông có sẵn, phông tự thêm còn file, hoặc "keep" khi cho phép)
pub fn valid(dir: &Path, choice: &str, allow_keep: bool) -> Result<(), String> {
    if choice == KEEP {
        return if allow_keep { Ok(()) } else { Err("Giữ phông gốc chỉ dùng cho từng phông của game Ren'Py".into()) };
    }
    load(dir, choice).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thai_projects_get_a_font_with_thai_letters() {
        let b = builtin(default_for("th")).unwrap();
        for lang in ["th", "vi", "tr"] {
            assert_eq!(missing_for(b.data, lang), "", "{} thiếu chữ {lang}", b.name);
        }
        assert_eq!(default_for("vi"), "");
        assert!(!missing_for(builtin(DEFAULT).unwrap().data, "th").is_empty());
        assert_eq!(missing_for(builtin(DEFAULT).unwrap().data, "tr"), "");
    }

    #[test]
    fn every_builtin_font_has_all_vietnamese_marks() {
        for b in BUILTIN {
            let c = check(b.data).unwrap_or_else(|e| panic!("{}: {e}", b.name));
            assert_eq!(c.missing, "", "{} thiếu dấu", b.name);
            assert!(!c.family.is_empty());
        }
        assert_eq!(builtin("").unwrap().id, DEFAULT);
        assert!(builtin("khong-co").is_none());
    }

    #[test]
    fn import_use_and_remove_a_font() {
        let dir = std::env::temp_dir().join(format!("gentrans-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("My Font.ttf");
        std::fs::write(&src, builtin("vt323").unwrap().data).unwrap();
        let store = dir.join("store");
        let (choice, c) = import(&store, &src).unwrap();
        assert_eq!((choice.as_str(), c.missing.as_str()), ("file:My Font.ttf", ""));
        assert_eq!(imported(&store).len(), 1);
        assert_eq!(load(&store, &choice).unwrap().file, "My Font.ttf");
        assert!(valid(&store, &choice, false).is_ok());
        assert!(valid(&store, KEEP, false).is_err() && valid(&store, KEEP, true).is_ok());

        std::fs::write(dir.join("bad.ttf"), b"not a font").unwrap();
        assert!(import(&store, &dir.join("bad.ttf")).is_err());
        assert!(import(&store, &dir.join("notes.txt")).is_err());
        assert!(load(&store, "file:../x.ttf").is_err());

        let mut p = Project { id: "x".into(), name: "X".into(), kind: super::super::EngineKind::Renpy, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        p.settings.font.main = choice.clone();
        p.settings.font.per.insert("gui/a.ttf".into(), choice.clone());
        p.settings.font.per.insert("gui/b.ttf".into(), KEEP.into());
        assert_eq!(p.settings.font.choice_for("gui/b.ttf"), KEEP);
        assert_eq!(p.settings.font.choice_for("gui/c.ttf"), choice);
        remove(&mut p, &store, &choice).unwrap();
        assert_eq!(p.settings.font.main, "");
        assert_eq!(p.settings.font.per.len(), 1);
        assert!(load(&store, &choice).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
