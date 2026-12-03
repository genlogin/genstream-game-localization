//! Việt hoá game: nhập thư mục game, nhận loại engine, trích chữ ra bảng, ghi bản dịch thành file vá
//! và đóng gói bộ cài. Bộ cài chỉ chứa chữ đã dịch, font và script cài; không kèm file gốc của game
//! ngoài những file dữ liệu chữ bắt buộc phải ghi đè (RPG Maker).

pub mod address;
pub mod casting;
pub mod direct;
pub mod dub;
pub mod engine;
pub mod fonts;
pub mod how;
pub mod installer;
pub mod compare;
pub mod qa;
pub mod desk;
pub mod deskfx;
pub mod recfx;
pub mod recording;
pub mod shelf;
pub mod voicemap;
pub mod wave;

// Các engine nằm ở crate::engines; giữ đường dẫn cũ loc::<tên> để code đang gọi không phải sửa
pub use crate::engines::renpy::{renpy, renpy_compiled};
pub use crate::engines::rpgmaker::{rpgmaker};
pub use crate::engines::unity::{unity, unity_assets, unity_bundle};
pub use crate::engines::unreal::{locres, unreal_pak, unreal_iostore, unreal_text, unreal_voice, unreal_diag, voice_cast, voice_order, wwise};
pub use crate::engines::plain::{plain, bethesda, souls, xnb, lspk, godot, re_engine};

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Font có đủ dấu tiếng Việt đi kèm bộ cài (DejaVu Sans, giấy phép tự do, xem assets/fonts)
pub const VI_FONT: &[u8] = include_bytes!("../../assets/fonts/DejaVuSans.ttf");
pub const VI_FONT_NAME: &str = "gentrans-vi.ttf";

/// Trạng thái một câu (dùng chung với mode File phụ đề)
/// File giả của những câu lấy từ tiếng gốc (chữ nghe ra từ lời dẫn, đoạn phim): game không có chữ cho chúng. Câu này
/// được dịch và lồng tiếng như câu thường nhưng không ghi vào file chữ của game.
pub const HEARD_FILE: &str = "@tieng-goc";

/// Câu lấy từ tiếng gốc (xem `HEARD_FILE`)
pub fn is_heard(u: &Unit) -> bool {
    u.file == HEARD_FILE
}

pub const PENDING: u8 = 0;
pub const DONE: u8 = 1;
pub const FROM_MEMORY: u8 = 2;
pub const FAILED: u8 = 3;
pub const EDITED: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    Renpy,
    RpgMv,
    RpgMz,
    Unity,
    Unreal,
    /// Game để chữ ở dạng file văn bản thường (xem `plain`)
    Plain,
    /// Studio tự dò định dạng (xem `engines::scan`)
    Scan,
}

impl EngineKind {
    /// Những việc engine của loại game này làm được (xem `engine::Caps`)
    pub fn caps(self) -> engine::Caps {
        engine::of(self).caps()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Renpy => "Ren'Py",
            Self::RpgMv => "RPG Maker MV",
            Self::RpgMz => "RPG Maker MZ",
            Self::Unity => "Unity",
            Self::Unreal => "Unreal Engine",
            Self::Plain => "File chữ thường",
            Self::Scan => "Dò tự động",
        }
    }
}

/// Kết quả nhận diện một thư mục game
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Detected {
    pub kind: EngineKind,
    /// Thư mục người dùng chọn (thư mục cài game); mọi đường dẫn file vá tính từ đây
    pub root: PathBuf,
    /// Đường dẫn con tới nơi chứa nội dung game, có dấu "/" ở cuối hoặc rỗng (vd. "www/")
    pub prefix: String,
    pub name: String,
    /// Một file phải có trong thư mục game, để bộ cài kiểm tra người dùng chọn đúng thư mục
    pub marker: String,
    /// Điều cần báo cho người dùng (vd. game chỉ có file đã biên dịch)
    pub notes: Vec<String>,
}

/// Một câu cần dịch
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Unit {
    /// File chứa câu (tương đối so với thư mục nội dung game)
    pub file: String,
    /// Vị trí trong file (số dòng, đường dẫn JSON, khoá locres...)
    pub key: String,
    /// Gợi ý cho người dịch: người nói, loại chữ (lựa chọn, tên vật phẩm...)
    #[serde(default)]
    pub ctx: String,
    pub src: String,
    #[serde(default)]
    pub dst: String,
    #[serde(default)]
    pub st: u8,
    /// Người làm đã duyệt câu này
    #[serde(default)]
    pub ok: bool,
    /// Dấu của lần quét lại game: 0 = không có gì, `compare::NEW`, `compare::CHANGED`
    #[serde(default, skip_serializing_if = "is_zero")]
    pub chg: u8,
    /// Câu gốc trước khi game đổi (khi `chg` = CHANGED): bản dịch đang giữ là của câu này
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prev: String,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

impl Unit {
    pub fn new(file: &str, key: impl Into<String>, ctx: &str, src: impl Into<String>) -> Self {
        Self { file: file.to_string(), key: key.into(), ctx: ctx.to_string(), src: src.into(), ..Default::default() }
    }
}

/// Một dự án Việt hoá, lưu trong thư mục cài đặt của Studio
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub kind: EngineKind,
    pub root: PathBuf,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub marker: String,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub units: Vec<Unit>,
    /// Thay font của game bằng font có dấu tiếng Việt
    #[serde(default = "yes")]
    pub replace_font: bool,
    /// Unity: file zip người dùng thêm (font TextMeshPro, công cụ nạp IL2CPP hoặc bản khác bản có sẵn)
    #[serde(default)]
    pub loader_zips: Vec<PathBuf>,
    /// Lồng tiếng: giọng theo nhân vật, có đóng tiếng vào bộ cài hay không
    #[serde(default)]
    pub dub: dub::DubPlan,
    /// Thông tin ghi vào bộ cài
    #[serde(default)]
    pub pack: PackMeta,
    /// Câu đã dịch nhưng game bản mới không còn (từ lần quét lại gần nhất)
    #[serde(default)]
    pub gone: Vec<compare::Gone>,
    /// Thiết lập dịch riêng của dự án
    #[serde(default)]
    pub settings: Settings,
}

/// Thiết lập dịch của một dự án. Mục để trống thì dùng thiết lập chung của Studio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub engine: Option<crate::config::TranslateEngine>,
    /// Phong cách dịch (mã trong `translate::STYLES`)
    pub style: Option<String>,
    /// Từ điển riêng của dự án: từ gốc -> dịch là
    pub glossary: std::collections::BTreeMap<String, String>,
    /// Dùng thêm từ điển chung của Studio (từ điển riêng được ưu tiên khi trùng)
    pub use_common: bool,
    /// Kiểu chữ: phông thay cho phông gốc của game
    pub font: fonts::FontPlan,
    /// Unreal: khoá AES của game do người dùng nhập (64 ký tự hex), để đọc gói .pak mã hoá. Trống = gói không mã hoá.
    pub pak_key: String,
    /// Cách xưng hô theo nhân vật: tên người nói -> tự xưng, gọi người đối diện, giọng điệu
    pub address: std::collections::BTreeMap<String, address::Address>,
    /// Ngôn ngữ gốc của game (mã trong `config::LANGUAGES`, "auto" = tự nhận biết). Trống: theo thiết lập chung.
    pub src_lang: String,
    /// Ngôn ngữ dịch và lồng tiếng sang (mã trong `config::TARGETS`). Trống: theo thiết lập chung (dự án tạo trước khi có mục này).
    pub dst_lang: String,
    /// Cách dịch: sắc thái, thể loại, mức thoát ý, tên riêng, lời nhắc riêng
    pub how: how::How,
}

impl Default for Settings {
    fn default() -> Self {
        Self { engine: None, style: None, glossary: Default::default(), use_common: true, font: Default::default(), pak_key: String::new(), address: Default::default(), src_lang: String::new(), dst_lang: String::new(), how: Default::default() }
    }
}

/// Thông tin của bản phát hành, hiện trong file hướng dẫn của bộ cài
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PackMeta {
    pub version: String,
    /// Tên nhóm dịch
    pub author: String,
    /// Lời nhắn cho người chơi
    pub note: String,
}

fn yes() -> bool {
    true
}

/// Một file của bản vá: đường dẫn tương đối so với thư mục cài game, và nội dung
#[derive(Debug, Clone, PartialEq)]
pub struct OutFile {
    pub rel: String,
    pub data: Vec<u8>,
}

/// Ngôn ngữ đích ghi vào bản vá. Dự án tạo trước khi có mục ngôn ngữ đều là tiếng Việt.
pub fn target_of(p: &Project) -> &str {
    if crate::config::is_target(&p.settings.dst_lang) { &p.settings.dst_lang } else { "vi" }
}

pub fn projects_dir() -> PathBuf {
    crate::config::app_dir().join("projects")
}

pub fn slug(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    // Bỏ dấu tiếng Việt trước ("bản sao" thành "ban-sao", không phải "b-n-sao")
    let plain = name.replace(['đ', 'Đ'], "d");
    let s: String = plain.nfd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() {
        "game".into()
    } else {
        s
    }
}

impl Project {
    pub fn path(dir: &Path, id: &str) -> PathBuf {
        dir.join(format!("{id}.json"))
    }

    pub fn load(dir: &Path, id: &str) -> Result<Self, String> {
        let s = std::fs::read_to_string(Self::path(dir, id)).map_err(|e| format!("Không mở được dự án: {e}"))?;
        serde_json::from_str(&s).map_err(|e| format!("File dự án hỏng: {e}"))
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!("{}.json.tmp", self.id));
        std::fs::write(&tmp, serde_json::to_vec(self).map_err(|e| e.to_string())?).map_err(|e| format!("Không lưu được dự án: {e}"))?;
        std::fs::rename(&tmp, Self::path(dir, &self.id)).map_err(|e| format!("Không lưu được dự án: {e}"))
    }

    pub fn content_dir(&self) -> PathBuf {
        if self.prefix.is_empty() {
            self.root.clone()
        } else {
            self.root.join(self.prefix.trim_end_matches('/'))
        }
    }

    /// Thay danh sách câu bằng lần trích mới, giữ lại bản dịch của những câu vẫn còn (xem `compare::rescan`)
    pub fn merge_units(&mut self, fresh: Vec<Unit>) -> compare::Scan {
        self.rescan(fresh)
    }

    /// Cấu hình dùng khi dịch dự án này: thiết lập chung, đè bằng thiết lập riêng, bộ nhớ dịch riêng
    pub fn config(&self, base: &crate::config::Config) -> crate::config::Config {
        let mut c = base.clone();
        if let Some(e) = self.settings.engine {
            c.translate.engine = e;
        }
        if let Some(s) = self.settings.style.as_ref().filter(|s| !s.is_empty()) {
            c.translate.style = s.clone();
        }
        if !self.settings.use_common {
            c.glossary.clear();
        }
        c.glossary.extend(self.settings.glossary.clone());
        if !self.settings.src_lang.is_empty() {
            c.translate.source_lang = self.settings.src_lang.clone();
        }
        if crate::config::is_target(&self.settings.dst_lang) {
            c.translate.target_lang = self.settings.dst_lang.clone();
        }
        // Lồng tiếng đọc bằng đúng ngôn ngữ đã dịch sang
        c.tts.lang = c.translate.target_lang.clone();
        c.memory_key = format!("du-an-{}", self.id);
        c
    }

    /// Ngôn ngữ dịch sang của dự án (theo thiết lập chung nếu dự án chưa chọn)
    pub fn target(&self, base: &crate::config::Config) -> String {
        if crate::config::is_target(&self.settings.dst_lang) { self.settings.dst_lang.clone() } else { base.translate.target_lang.clone() }
    }

    /// Số nhân vật có lời thoại
    pub fn speakers(&self) -> usize {
        let mut names: Vec<&str> = self.units.iter().filter(|u| dub::is_dialogue(self.kind, u)).map(|u| u.ctx.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        names.len()
    }

    pub fn translated(&self) -> usize {
        self.units.iter().filter(|u| !u.dst.is_empty()).count()
    }
}

/// Nhận loại engine của một thư mục game. Tìm cả trong gói .app của macOS.
pub fn detect(root: &Path) -> Result<Detected, String> {
    if !root.is_dir() {
        return Err("Đây không phải thư mục".into());
    }
    let name = root.file_name().map(|n| n.to_string_lossy().trim_end_matches(".app").to_string()).unwrap_or_else(|| "Game".into());
    engine::detect(root, &name).ok_or_else(|| "Chưa nhận ra loại game này. Hiện hỗ trợ Ren'Py, RPG Maker MV/MZ, Unity, Unreal và game để chữ dạng file văn bản thường. Hãy chọn đúng thư mục cài game (thư mục chứa file chạy game).".into())
}

pub(crate) fn has_ext(dir: &Path, exts: &[&str]) -> bool {
    std::fs::read_dir(dir).map(|rd| rd.flatten().any(|e| e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| exts.contains(&x.to_ascii_lowercase().as_str())))).unwrap_or(false)
}

/// Mọi file dưới `dir` có đuôi trong `exts`, đường dẫn tương đối dùng dấu "/", đã sắp xếp. Bỏ qua thư mục sao lưu.
pub fn walk(dir: &Path, exts: &[&str]) -> Vec<String> {
    fn go(base: &Path, dir: &Path, exts: &[&str], out: &mut Vec<String>, depth: usize) {
        if depth > 12 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if n != installer::BACKUP_DIR && !n.starts_with('.') {
                    go(base, &p, exts, out, depth + 1);
                }
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| exts.contains(&x.to_ascii_lowercase().as_str())) {
                if let Ok(rel) = p.strip_prefix(base) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    let mut out = Vec::new();
    go(dir, dir, exts, &mut out, 0);
    out.sort();
    out
}

/// Câu có chữ cái để dịch (bỏ qua câu chỉ có số, dấu, mã)
pub fn worth_translating(kind: EngineKind, s: &str) -> bool {
    let (plain, _) = protect(kind, s);
    token_re().replace_all(&plain, "").chars().any(|c| c.is_alphabetic())
}

/// Trích chữ từ game ra danh sách câu
pub fn extract(p: &Project) -> Result<Vec<Unit>, String> {
    engine::of(p.kind).extract(p)
}

/// Xem trước một thư mục game trước khi tạo dự án: loại game, số file, số câu, số nhân vật
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Probe {
    pub name: String,
    pub kind: EngineKind,
    pub engine: &'static str,
    pub root: String,
    pub files: usize,
    pub lines: usize,
    pub speakers: usize,
    pub chars: usize,
    /// Số ký tự của lời thoại (phần sẽ đọc thành tiếng)
    pub dialogue_chars: usize,
    pub dub_supported: bool,
    /// Số câu game đã có tiếng gốc (chỉ đếm được với Ren'Py)
    pub voiced: usize,
    pub notes: Vec<String>,
    /// Lý do chưa lấy được chữ (game vẫn tạo dự án được, vd. Unity phải thu chữ lúc chơi)
    pub problem: String,
}

pub fn probe(root: &Path) -> Result<Probe, String> {
    probe_with(root, "")
}

/// Như `probe`, với khoá AES người dùng vừa nhập (game Unreal mã hoá gói), để đếm chữ trước khi tạo dự án
pub fn probe_with(root: &Path, pak_key: &str) -> Result<Probe, String> {
    let d = detect(root)?;
    let mut p = Project { id: String::new(), name: d.name.clone(), kind: d.kind, root: d.root.clone(), prefix: d.prefix.clone(), marker: d.marker.clone(), notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
    p.settings.pak_key = pak_key.trim().to_string();
    let (units, problem) = match extract(&p) {
        Ok(u) => (u, String::new()),
        Err(e) => (vec![], e),
    };
    let mut files: Vec<&str> = units.iter().map(|u| u.file.as_str()).collect();
    files.sort_unstable();
    files.dedup();
    let q = Project { units: units.clone(), ..p.clone() };
    Ok(Probe {
        name: d.name,
        kind: d.kind,
        engine: d.kind.label(),
        root: d.root.to_string_lossy().to_string(),
        files: files.len(),
        lines: units.len(),
        speakers: q.speakers(),
        chars: units.iter().map(|u| u.src.chars().count()).sum(),
        dialogue_chars: units.iter().filter(|u| dub::is_dialogue(d.kind, u)).map(|u| u.src.chars().count()).sum(),
        dub_supported: dub::supported(d.kind),
        voiced: engine::of(d.kind).voiced_lines(&p),
        notes: d.notes,
        problem,
    })
}

/// Dựng các file của bản vá từ những câu đã dịch
pub fn build(p: &Project) -> Result<Vec<OutFile>, String> {
    build_with(p, &projects_dir())
}

/// Như `build`, với thư mục dự án cho trước (nơi lưu file tiếng)
pub fn build_with(p: &Project, projects: &Path) -> Result<Vec<OutFile>, String> {
    if p.translated() == 0 {
        return Err("Chưa có câu nào được dịch".into());
    }
    let e = engine::of(p.kind);
    let voiced = if p.dub.include && e.caps().add_voice { dub::ready(p, &dub::audio_dir(projects, &p.id)) } else { vec![] };
    // Câu lấy từ tiếng gốc không có chỗ trong file chữ của game: chỉ dùng để lồng tiếng
    let text_only;
    let p = if p.units.iter().any(is_heard) {
        text_only = Project { units: p.units.iter().filter(|u| !is_heard(u)).cloned().collect(), ..p.clone() };
        &text_only
    } else {
        p
    };
    let mut files = e.build(p, &engine::BuildCtx { projects, voiced: &voiced })?;
    if e.caps().content_relative {
        for f in &mut files {
            f.rel = format!("{}{}", p.prefix, f.rel);
        }
    }
    Ok(files)
}

// ---- mã giữ chỗ: thẻ định dạng, biến, mã điều khiển của engine không được dịch --------------

fn code_re(kind: EngineKind) -> &'static Regex {
    engine::of(kind).codes()
}

fn token_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\s*[Tt]\s*(\d+)\s*\]").unwrap())
}

/// Thay các mã của engine bằng `[T0]`, `[T1]`... để engine dịch không đụng tới
pub fn protect(kind: EngineKind, text: &str) -> (String, Vec<String>) {
    let mut found: Vec<String> = Vec::new();
    let out = code_re(kind).replace_all(text, |c: &regex::Captures| {
        found.push(c[0].to_string());
        format!("[T{}]", found.len() - 1)
    });
    (out.into_owned(), found)
}

/// Trả các mã về chỗ cũ. Mã nào engine dịch làm rơi thì không khôi phục được (xem `missing_codes`).
pub fn restore(text: &str, found: &[String]) -> String {
    token_re()
        .replace_all(text, |c: &regex::Captures| c[1].parse::<usize>().ok().and_then(|i| found.get(i)).cloned().unwrap_or_default())
        .into_owned()
}

/// Các mã có trong câu gốc mà bản dịch thiếu (thiếu thì game có thể hiện sai tên, màu, hoặc lỗi)
pub fn missing_codes(kind: EngineKind, src: &str, dst: &str) -> Vec<String> {
    if dst.is_empty() {
        return vec![];
    }
    let mut rest = dst.to_string();
    let mut missing = Vec::new();
    for m in code_re(kind).find_iter(src) {
        let code = m.as_str();
        if code.trim().is_empty() {
            continue; // xuống dòng: bản dịch được phép ngắt dòng khác đi
        }
        match rest.find(code) {
            Some(i) => rest.replace_range(i..i + code.len(), ""),
            None => missing.push(code.to_string()),
        }
    }
    missing
}

/// Ngắt câu thành các dòng không quá `max` ký tự (đếm cả mã điều khiển, đủ tốt cho hộp thoại game)
pub fn wrap(text: &str, max: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        for w in para.split_whitespace() {
            if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > max {
                lines.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(w);
        }
        lines.push(cur);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let (p, f) = protect(EngineKind::Renpy, "{b}Hi{/b} [name], you have %(n)s coins");
        assert_eq!(p, "[T0]Hi[T1] [T2], you have [T3] coins");
        assert_eq!(restore("[T0]Chào[T1] [ t2 ], bạn có [T3] xu", &f), "{b}Chào{/b} [name], bạn có %(n)s xu");
        let (p, f) = protect(EngineKind::RpgMv, r"\C[2]Harold\C[0] gained %1 gold\!");
        assert_eq!(p, "[T0]Harold[T1] gained [T2] gold[T3]");
        assert_eq!(f, vec![r"\C[2]", r"\C[0]", "%1", r"\!"]);
        let (p, _) = protect(EngineKind::Unity, "<color=red>Load {0}</color>\nNow");
        assert_eq!(p, "[T0]Load [T1][T2][T3]Now");
        assert!(missing_codes(EngineKind::Renpy, "Hi [name]{w}", "Chào [name]{w}").is_empty());
        assert_eq!(missing_codes(EngineKind::Renpy, "Hi [name]{w}", "Chào bạn"), vec!["[name]", "{w}"]);
        assert_eq!(missing_codes(EngineKind::RpgMv, r"\N[1] and \N[1]", r"\N[1] và"), vec![r"\N[1]"]);
        assert!(worth_translating(EngineKind::Unity, "Hello"));
        assert!(!worth_translating(EngineKind::Unity, "{0} / {1}"));
        assert!(!worth_translating(EngineKind::RpgMv, r"\C[2]123..."));
    }

    #[test]
    fn probe_and_project_config() {
        let base = std::env::temp_dir().join(format!("gentrans-probe-{}", std::process::id()));
        let game = base.join("My Game").join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("script.rpy"), "label start:\n    voice \"v/001.ogg\"\n    e \"Hello there.\"\n    m \"Hi!\"\n    \"Narration line.\"\n    menu:\n        \"Go\":\n            pass\n").unwrap();
        let pr = probe(&base.join("My Game")).unwrap();
        assert_eq!((pr.kind, pr.engine, pr.name.as_str()), (EngineKind::Renpy, "Ren'Py", "My Game"));
        assert_eq!((pr.files, pr.lines, pr.voiced, pr.dub_supported), (1, 4, 1, true));
        assert_eq!(pr.speakers, 3);
        assert!(pr.problem.is_empty() && pr.dialogue_chars < pr.chars);
        assert!(probe(&base.join("nope")).is_err());
        let _ = std::fs::remove_dir_all(&base);

        let mut p = Project { id: "abc".into(), name: "X".into(), kind: EngineKind::Renpy, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        let mut cfg = crate::config::Config::default();
        cfg.translate.engine = crate::config::TranslateEngine::Google;
        cfg.translate.style = "tu-nhien".into();
        cfg.glossary.insert("HP".into(), "Máu".into());
        cfg.glossary.insert("Mana".into(), "Năng lượng".into());
        // Chưa đặt gì riêng: theo thiết lập chung, nhưng bộ nhớ dịch luôn riêng
        let c = p.config(&cfg);
        assert_eq!((c.translate.engine, c.translate.style.as_str(), c.glossary.len()), (crate::config::TranslateEngine::Google, "tu-nhien", 2));
        assert_eq!(c.memory_id(), "du-an-abc");
        assert_eq!(cfg.memory_id(), "chung");
        p.settings.engine = Some(crate::config::TranslateEngine::Claude);
        p.settings.style = Some("kiem-hiep".into());
        p.settings.glossary.insert("HP".into(), "Sinh lực".into());
        let c = p.config(&cfg);
        assert_eq!((c.translate.engine, c.translate.style.as_str()), (crate::config::TranslateEngine::Claude, "kiem-hiep"));
        assert_eq!((c.glossary["HP"].as_str(), c.glossary["Mana"].as_str()), ("Sinh lực", "Năng lượng"));
        p.settings.use_common = false;
        assert_eq!(p.config(&cfg).glossary.len(), 1);
        // Dự án cũ không có mục settings vẫn mở được
        let old: Project = serde_json::from_str(r#"{"id":"o","name":"O","kind":"renpy","root":"/o"}"#).unwrap();
        assert!(old.settings.use_common && old.settings.engine.is_none());
        // Ngôn ngữ: dự án cũ (chưa ghi ngôn ngữ) theo thiết lập chung khi dịch, các phần theo ngôn ngữ coi là tiếng Việt
        assert_eq!((old.target(&cfg).as_str(), target_of(&old)), ("vi", "vi"));
        cfg.translate.target_lang = "id".into();
        assert_eq!(old.config(&cfg).tts.lang, "id");
        // Dự án dịch sang tiếng Thái: dịch và đọc tiếng Thái dù thiết lập chung là ngôn ngữ khác
        p.settings.src_lang = "ja".into();
        p.settings.dst_lang = "th".into();
        let c = p.config(&cfg);
        assert_eq!((c.translate.source_lang.as_str(), c.translate.target_lang.as_str(), c.tts.lang.as_str()), ("ja", "th", "th"));
        assert_eq!((p.target(&cfg).as_str(), target_of(&p)), ("th", "th"));
        // Mã lạ trong file dự án không làm hỏng: coi như chưa đặt
        p.settings.dst_lang = "xx".into();
        assert_eq!(target_of(&p), "vi");
    }

    #[test]
    fn wrap_and_merge() {
        assert_eq!(wrap("một hai ba bốn năm", 8), vec!["một hai", "ba bốn", "năm"]);
        assert_eq!(wrap("a\nb", 10), vec!["a", "b"]);
        assert_eq!(slug("Doki Doki: Literature Club!"), "doki-doki-literature-club");
        let mut p = Project { id: "x".into(), name: "X".into(), kind: EngineKind::Renpy, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        p.units = vec![Unit { dst: "Chào".into(), st: EDITED, ..Unit::new("a.rpy", "3", "", "Hi") }, Unit::new("a.rpy", "4", "", "Bye")];
        p.merge_units(vec![Unit::new("a.rpy", "9", "", "Hi"), Unit::new("a.rpy", "10", "", "New")]);
        assert_eq!((p.units[0].dst.as_str(), p.units[0].st), ("Chào", EDITED));
        assert_eq!(p.units[1].dst, "");
        assert_eq!(p.translated(), 1);
    }

    /// Lồng tiếng: file tiếng vào bản cài, Ren'Py gọi voice(), RPG Maker thêm plugin và đăng ký trong plugins.js
    #[test]
    fn dub_flow() {
        let base = std::env::temp_dir().join(format!("gentrans-dubflow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let projects = base.join("projects");
        let fake_audio = |p: &Project| {
            let dir = dub::audio_dir(&projects, &p.id);
            std::fs::create_dir_all(&dir).unwrap();
            for l in dub::lines(p) {
                std::fs::write(dir.join(&l.file), format!("mp3 {}", l.text)).unwrap();
            }
        };

        let rp = base.join("VN");
        std::fs::create_dir_all(rp.join("game")).unwrap();
        std::fs::create_dir_all(rp.join("renpy")).unwrap();
        std::fs::write(rp.join("game/script.rpy"), "label start:\n    e \"Hello [name].\"\n    \"Rain.\"\n    menu:\n        \"Go\":\n            pass\n    return\n").unwrap();
        let d = detect(&rp).unwrap();
        let mut p = Project { id: "vn".into(), name: d.name, kind: d.kind, root: d.root, prefix: d.prefix, marker: d.marker, notes: d.notes, units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        p.merge_units(extract(&p).unwrap());
        for (src, dst) in [("Hello [name].", "Chào [name]."), ("Rain.", "Mưa."), ("Go", "Đi")] {
            p.units.iter_mut().find(|u| u.src == src).unwrap().dst = dst.into();
        }
        fake_audio(&p);
        // Chưa bật "đóng tiếng": bản cài chỉ có chữ
        assert_eq!(build_with(&p, &projects).unwrap().len(), 1);
        p.dub.include = true;
        p.dub.voices.insert(String::new(), dub::OFF.into());
        let files = build_with(&p, &projects).unwrap();
        let line = &dub::lines(&p)[0];
        assert_eq!(files.iter().map(|f| f.rel.clone()).collect::<Vec<_>>(), vec!["game/zz_gentrans_vi.rpy".to_string(), format!("game/gentrans_voice/{}", line.file)]);
        assert_eq!(files[1].data, "mp3 Chào.".as_bytes());
        let patch = String::from_utf8(files[0].data.clone()).unwrap();
        assert!(patch.contains(&format!("u\"Hello [name].\": u\"gentrans_voice/{}\",", line.file)), "{patch}");
        assert!(patch.contains("voice(_gentrans_v)"));
        assert!(!patch.contains("u\"Rain.\": u\"gentrans_voice"));

        let mz = base.join("Quest");
        std::fs::create_dir_all(mz.join("data")).unwrap();
        std::fs::create_dir_all(mz.join("js/plugins")).unwrap();
        std::fs::write(mz.join("js/rmmz_core.js"), "").unwrap();
        std::fs::write(mz.join("js/plugins.js"), "// Generated by RPG Maker.\nvar $plugins =\n[\n{\"name\":\"Other\",\"status\":true,\"description\":\"x [y]\",\"parameters\":{}}\n];\n").unwrap();
        std::fs::write(mz.join("data/System.json"), r#"{"gameTitle":"Quest","advanced":{"mainFontFilename":"a.woff"}}"#).unwrap();
        std::fs::write(mz.join("data/Map001.json"), r#"{"displayName":"","events":[null,{"id":1,"pages":[{"list":[{"code":101,"indent":0,"parameters":["",0,0,2,"Harold"]},{"code":401,"indent":0,"parameters":["Welcome to the old town, \\N[1]."]},{"code":0,"indent":0,"parameters":[]}]}]}]}"#).unwrap();
        let d = detect(&mz).unwrap();
        assert_eq!(d.kind, EngineKind::RpgMz);
        let mut p = Project { id: "quest".into(), name: d.name, kind: d.kind, root: d.root, prefix: d.prefix, marker: d.marker, notes: d.notes, units: vec![], replace_font: false, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        p.merge_units(extract(&p).unwrap());
        p.units.iter_mut().find(|u| u.src.starts_with("Welcome")).unwrap().dst = "Chào mừng tới phố cổ, \\N[1]. Ở đây lúc nào cũng đông vui lắm đó.".into();
        p.dub.include = true;
        fake_audio(&p);
        let files = build_with(&p, &projects).unwrap();
        let get = |rel: &str| String::from_utf8(files.iter().find(|f| f.rel == rel).unwrap_or_else(|| panic!("thiếu {rel}")).data.clone()).unwrap();
        let plugins = get("js/plugins.js");
        assert!(plugins.starts_with("// Generated by RPG Maker.\nvar $plugins =\n[\n") && plugins.trim_end().ends_with("];"), "{plugins}");
        assert!(plugins.contains("\"name\":\"Other\"") && plugins.contains("\"name\":\"GentransVoice\""));
        assert_eq!(rpgmaker::register_plugin(&plugins, "GentransVoice").unwrap(), plugins);
        let line = &dub::lines(&p)[0];
        assert_eq!(line.text, "Chào mừng tới phố cổ,. Ở đây lúc nào cũng đông vui lắm đó.");
        assert!(files.iter().any(|f| f.rel == format!("gentrans_voice/{}", line.file)));
        // Khoá tra tiếng trong plugin phải đúng bằng chữ game hiện (các dòng 401 nối bằng xuống dòng)
        let map: serde_json::Value = serde_json::from_str(&get("data/Map001.json")).unwrap();
        let shown: Vec<&str> = map["events"][1]["pages"][0]["list"].as_array().unwrap().iter().filter(|c| c["code"] == 401).map(|c| c["parameters"][0].as_str().unwrap()).collect();
        assert!(shown.len() > 1);
        let plugin = get("js/plugins/GentransVoice.js");
        assert!(plugin.contains(&format!("{}:[\"{}\",1.0,1.0]", serde_json::to_string(&shown.join("\n")).unwrap(), line.file)), "{plugin}");
        if std::env::var("GENTRANS_KEEP").is_ok() {
            std::fs::write(base.join("GentransVoice.js"), plugin).unwrap();
            println!("giữ lại: {}", base.display());
        } else {
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    /// Cả luồng trên game giả: nhận loại, trích chữ, dịch, dựng bản vá, cài, gỡ, đóng gói
    #[test]
    fn whole_flow() {
        let base = std::env::temp_dir().join(format!("gentrans-flow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // RPG Maker MV: nội dung nằm trong www/
        let mv = base.join("My Quest");
        std::fs::create_dir_all(mv.join("www/data")).unwrap();
        std::fs::create_dir_all(mv.join("www/fonts")).unwrap();
        std::fs::write(mv.join("www/fonts/gamefont.css"), "old css").unwrap();
        std::fs::write(mv.join("www/data/System.json"), r#"{"gameTitle":"My Quest","terms":{"commands":["Fight"]},"advanced":{}}"#).unwrap();
        std::fs::write(mv.join("www/data/Items.json"), r#"[null,{"id":1,"name":"Potion","description":"Restores HP."}]"#).unwrap();
        let d = detect(&mv).unwrap();
        assert_eq!((d.kind, d.prefix.as_str(), d.marker.as_str(), d.name.as_str()), (EngineKind::RpgMv, "www/", "www/data/System.json", "My Quest"));
        let mut p = Project { id: slug(&d.name), name: d.name, kind: d.kind, root: d.root, prefix: d.prefix, marker: d.marker, notes: d.notes, units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        assert!(build(&p).is_err());
        p.merge_units(extract(&p).unwrap());
        assert_eq!(p.units.len(), 4);
        p.units.iter_mut().find(|u| u.src == "Potion").unwrap().dst = "Thuốc hồi máu".into();
        let files = build(&p).unwrap();
        let rels: Vec<&str> = files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(rels, vec!["www/data/Items.json", "www/fonts/gentrans-vi.ttf", "www/fonts/gamefont.css"]);
        installer::apply(&p.root, &p.name, &files).unwrap();
        assert!(std::fs::read_to_string(mv.join("www/data/Items.json")).unwrap().contains("Thuốc hồi máu"));
        // Trích lại khi đang cài bản vá: không lấy file trong thư mục sao lưu
        assert!(walk(&p.root, &["json"]).iter().all(|f| !f.contains(installer::BACKUP_DIR)));
        installer::uninstall(&p.root).unwrap();
        assert!(std::fs::read_to_string(mv.join("www/data/Items.json")).unwrap().contains("Potion"));
        assert_eq!(std::fs::read_to_string(mv.join("www/fonts/gamefont.css")).unwrap(), "old css");
        let dir = projects_dir_for_test(&base);
        p.save(&dir).unwrap();
        assert_eq!(Project::load(&dir, &p.id).unwrap(), p);

        // Ren'Py
        let rp = base.join("VN");
        std::fs::create_dir_all(rp.join("game")).unwrap();
        std::fs::create_dir_all(rp.join("renpy")).unwrap();
        std::fs::write(rp.join("game/script.rpy"), "label start:\n    e \"Hello there.\"\n    return\n").unwrap();
        let d = detect(&rp).unwrap();
        assert_eq!((d.kind, d.marker.as_str()), (EngineKind::Renpy, "game"));
        let mut p = Project { id: "vn".into(), name: d.name, kind: d.kind, root: d.root, prefix: d.prefix, marker: d.marker, notes: d.notes, units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        p.merge_units(extract(&p).unwrap());
        p.units[0].dst = "Chào đằng ấy.".into();
        let files = build(&p).unwrap();
        assert_eq!(files[0].rel, "game/zz_gentrans_vi.rpy");
        std::fs::write(base.join("vn-pack.zip"), installer::pack(&p, &files).unwrap()).unwrap();
        installer::apply(&p.root, &p.name, &files).unwrap();
        // File vá của chính mình không bị trích ngược lại
        assert_eq!(extract(&p).unwrap().len(), 1);
        assert!(detect(&base.join("nothing")).is_err());
        if std::env::var("GENTRANS_KEEP").is_err() {
            let _ = std::fs::remove_dir_all(&base);
        } else {
            println!("KEEP {}", base.display());
        }
    }

    fn projects_dir_for_test(base: &Path) -> PathBuf {
        base.join("projects")
    }
}

#[cfg(test)]
mod slug_tests {
    #[test]
    fn slug_strips_vietnamese_marks() {
        assert_eq!(super::slug("Lantern Road (bản sao)"), "lantern-road-ban-sao");
        assert_eq!(super::slug("Đường Về Nhà"), "duong-ve-nha");
        assert_eq!(super::slug("???"), "game");
    }
}
