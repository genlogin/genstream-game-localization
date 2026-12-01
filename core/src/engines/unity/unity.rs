//! Unity: không sửa file tài nguyên của game. Bản vá gồm BepInEx + XUnity.AutoTranslator (có sẵn trong Studio
//! cho game Mono, tự chọn bản 64 hay 32 bit; game IL2CPP thì người dùng thêm file zip) và một file bản dịch `gốc=dịch`. Chữ được thu lúc chơi: XUnity gửi từng câu game
//! hiện ra tới Studio (cổng CustomTranslate), Studio dịch bằng model đang chọn và ghi vào bảng.

use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
use std::io::Read;
use std::path::Path;

/// Cổng Studio nghe để XUnity gửi chữ tới
pub const COLLECT_PORT: u16 = 47820;
pub const CONFIG_FILE: &str = "BepInEx/config/AutoTranslatorConfig.ini";
pub const TEXT_DIR: &str = "BepInEx/Translation/vi/Text";
pub const TEXT_FILE: &str = "BepInEx/Translation/vi/Text/GentransVietHoa.txt";

/// File bản dịch XUnity cho một ngôn ngữ đích (XUnity đọc thư mục theo mã `Language` trong cấu hình)
pub fn text_file_for(lang: &str) -> String {
    if lang == "vi" { TEXT_FILE.into() } else { format!("BepInEx/Translation/{lang}/Text/GentransTranslation.txt") }
}
/// Nguồn "thu lúc chơi" của một câu
pub const RUNTIME: &str = "Thu lúc chơi";
/// Nguồn "đọc từ file dữ liệu của game" của một câu
pub const STATIC: &str = "Đọc từ file game";

fn data_dir(root: &Path) -> Option<String> {
    std::fs::read_dir(root).ok()?.flatten().find_map(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        let p = e.path();
        (n.ends_with("_Data") && p.is_dir() && (p.join("globalgamemanagers").exists() || p.join("data.unity3d").exists() || p.join("resources.assets").exists() || p.join("Managed").is_dir() || p.join("il2cpp_data").is_dir())).then_some(n)
    })
}

pub fn is_il2cpp(root: &Path) -> bool {
    root.join("GameAssembly.dll").is_file() || data_dir(root).is_some_and(|d| root.join(d).join("il2cpp_data").is_dir())
}

pub fn detect(root: &Path, name: &str) -> Option<Detected> {
    let data = data_dir(root)?;
    let il2cpp = is_il2cpp(root);
    let mut notes = vec![if il2cpp {
        "Game Unity bản IL2CPP: Studio chưa có sẵn công cụ nạp cho loại này. Cần thêm file zip BepInEx 6 (bản IL2CPP, bleeding edge) và gói XUnity.AutoTranslator-BepInEx-IL2CPP.".to_string()
    } else {
        format!("Game Unity bản Mono, {} bit: công cụ nạp bản dịch (BepInEx {BEPINEX_VERSION} và XUnity.AutoTranslator {XUNITY_VERSION}) có sẵn trong Studio, không cần tải gì thêm.", if is_32bit(root) { 32 } else { 64 })
    }];
    notes.push("Studio đọc bảng chữ trong file dữ liệu của game khi đọc được. Chữ không nằm trong bảng thì thu thêm lúc chơi: bật Thu chữ trong Studio rồi mở game và đi qua các màn cần dịch.".to_string());
    Some(Detected { kind: EngineKind::Unity, root: root.into(), prefix: String::new(), name: name.to_string(), marker: data, notes })
}

/// Một dòng của file bản dịch XUnity: `gốc=dịch`, dấu "=" và xuống dòng được thoát bằng gạch chéo ngược
pub fn encode(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\r', "").replace('\n', "\\n").replace('=', "\\=")
}

fn decode_pair(line: &str) -> Option<(String, String)> {
    let mut parts = [String::new(), String::new()];
    let mut k = 0;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => parts[k].push('\n'),
                Some('r') => {}
                Some(o) => parts[k].push(o),
                None => {}
            },
            '=' if k == 0 => k = 1,
            c => parts[k].push(c),
        }
    }
    (k == 1 && !parts[0].is_empty()).then(|| {
        let [a, b] = parts;
        (a, b)
    })
}

/// Đọc file bản dịch XUnity (bỏ dòng chú thích, dòng regex)
pub fn parse_text_file(src: &str) -> Vec<(String, String)> {
    src.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty() && !l.starts_with("//") && !l.starts_with('#') && !l.starts_with("r:") && !l.starts_with("sr:")).filter_map(decode_pair).collect()
}

pub fn text_file(units: &[Unit]) -> String {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = String::from("// Bản Việt hoá tạo bởi Genstream Studio\n");
    let mut put = |src: &str, dst: &str, out: &mut String| {
        if !src.is_empty() && !dst.is_empty() && src != dst && seen.insert(src.to_string()) {
            out.push_str(&format!("{}={}\n", encode(src), encode(dst)));
        }
    };
    let done = || units.iter().filter(|u| !u.dst.is_empty() && u.dst != u.src);
    for u in done() {
        put(&u.src, &u.dst, &mut out);
    }
    // Lời thoại nhiều trang: game hiện từng trang một, nên ghi thêm từng trang để XUnity khớp được.
    // Ghi sau cùng để câu nguyên vẹn (nếu trùng) được ưu tiên.
    for u in done() {
        let (a, b) = (pages(&u.src), pages(&u.dst));
        if a.len() > 1 && a.len() == b.len() {
            for (s, d) in a.iter().zip(&b) {
                put(s, d, &mut out);
            }
        }
    }
    out
}

/// Tách lời thoại theo thẻ sang trang `<page>`, `<hpage>` (TextMeshPro và game của Team Cherry)
fn pages(s: &str) -> Vec<&str> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"(?i)<h?page(=[^<>]*)?>").unwrap()).split(s).map(str::trim).collect()
}

/// Cấu hình XUnity. `collect`: gửi chữ tới Studio để dịch và thu; không thì chỉ dùng file bản dịch (để phát hành).
pub fn config(collect: bool, from_lang: &str, lang: &str, tmp_font: Option<&str>, replace_font: bool) -> String {
    let endpoint = if collect { "CustomTranslate" } else { "" };
    // Giới hạn của XUnity: tối đa 1000; bản phát hành không được quá 400
    let max = if collect { 1000 } else { 200 };
    // Arial của Windows đủ dấu tiếng Việt và chữ Thổ Nhĩ Kỳ nhưng không có chữ Thái; Tahoma có cả chữ Thái
    let font = match (replace_font, lang) {
        (false, _) => "",
        (true, "th") => "Tahoma",
        (true, _) => "Arial",
    };
    format!(
        "[Service]\r\nEndpoint={endpoint}\r\nFallbackEndpoint=\r\n\r\n[General]\r\nLanguage={lang}\r\nFromLanguage={from_lang}\r\n\r\n[Behaviour]\r\nMaxCharactersPerTranslation={max}\r\nOverrideFont={font}\r\nOverrideFontTextMeshPro=\r\nFallbackFontTextMeshPro={tmp}\r\n\r\n[Custom]\r\nUrl=http://127.0.0.1:{COLLECT_PORT}/translate\r\n",
        tmp = if replace_font { tmp_font.unwrap_or("") } else { "" }
    )
}

pub const BEPINEX_VERSION: &str = "5.4.23.6";
pub const XUNITY_VERSION: &str = "5.6.3.1";
// Bản phát hành chính thức, giữ nguyên từng byte. BepInEx: LGPL-2.1 (github.com/BepInEx/BepInEx).
// XUnity.AutoTranslator: MIT (github.com/bbepis/XUnity.AutoTranslator). Giấy phép được chép kèm vào bản vá.
const BEPINEX_X64: &[u8] = include_bytes!("../../../assets/unity/BepInEx_win_x64_5.4.23.6.zip");
const BEPINEX_X86: &[u8] = include_bytes!("../../../assets/unity/BepInEx_win_x86_5.4.23.6.zip");
const XUNITY_MONO: &[u8] = include_bytes!("../../../assets/unity/XUnity.AutoTranslator-BepInEx-5.6.3.1.zip");
const LICENSE_BEPINEX: &str = include_str!("../../../assets/unity/LICENSE-BepInEx.txt");
const LICENSE_XUNITY: &str = include_str!("../../../assets/unity/LICENSE-XUnity.AutoTranslator.txt");

/// Kiểu máy trong phần đầu PE của một file exe hoặc dll: Some(true) = 32 bit, Some(false) = 64 bit
fn pe_32bit(path: &Path) -> Option<bool> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = vec![0u8; 4096];
    let n = f.read(&mut head).ok()?;
    head.truncate(n);
    if head.len() < 0x40 || &head[..2] != b"MZ" {
        return None;
    }
    let at = u32::from_le_bytes(head[0x3c..0x40].try_into().ok()?) as usize;
    let h = head.get(at..at + 6)?;
    if &h[..4] != b"PE\0\0" {
        return None;
    }
    match u16::from_le_bytes([h[4], h[5]]) {
        0x014c => Some(true),
        0x8664 | 0xaa64 => Some(false),
        _ => None,
    }
}

/// Game chạy 32 bit hay không: đọc file exe cùng tên với thư mục `_Data`, rồi tới UnityPlayer.dll. Không đọc được thì coi là 64 bit.
pub fn is_32bit(root: &Path) -> bool {
    let exe = data_dir(root).map(|d| root.join(format!("{}.exe", d.trim_end_matches("_Data"))));
    exe.into_iter().chain([root.join("UnityPlayer.dll")]).find_map(|p| pe_32bit(&p)).unwrap_or(false)
}

fn unzip(name: &str, src: impl Read + std::io::Seek, out: &mut Vec<OutFile>) -> Result<(), String> {
    let mut z = zip::ZipArchive::new(src).map_err(|e| format!("{name} không phải file zip hợp lệ: {e}"))?;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| format!("{name}: {e}"))?;
        if e.is_dir() {
            continue;
        }
        let Some(rel) = e.enclosed_name().map(|p| p.to_string_lossy().replace('\\', "/")) else { continue };
        let mut data = Vec::with_capacity(e.size() as usize);
        e.read_to_end(&mut data).map_err(|x| format!("{name}: không đọc được {rel}: {x}"))?;
        out.retain(|o| o.rel != rel);
        out.push(OutFile { rel, data });
    }
    Ok(())
}

fn has_bepinex(files: &[OutFile]) -> bool {
    has(files, "winhttp.dll") || has(files, "version.dll") || has(files, "doorstop_config.ini")
}

fn has_xunity(files: &[OutFile]) -> bool {
    files.iter().any(|f| f.rel.to_ascii_lowercase().contains("xunity.autotranslator"))
}

/// Công cụ nạp có sẵn trong Studio hợp với game này; None nếu Studio chưa có sẵn (game IL2CPP)
pub fn bundled_label(root: &Path) -> Option<String> {
    (!is_il2cpp(root)).then(|| format!("BepInEx {BEPINEX_VERSION} ({} bit) và XUnity.AutoTranslator {XUNITY_VERSION}", if is_32bit(root) { 32 } else { 64 }))
}

/// Toàn bộ file công cụ nạp cho một game: phần có sẵn trong Studio (game Mono, đúng số bit), rồi tới file zip
/// người dùng thêm. File người dùng thêm được ưu tiên: đã có BepInEx hay XUnity riêng thì không lấy phần có sẵn tương ứng.
pub fn loaders_for(root: &Path, zips: &[std::path::PathBuf]) -> Result<Vec<OutFile>, String> {
    let own = loader_files(zips)?;
    let mut out = Vec::new();
    if !is_il2cpp(root) {
        if !has_bepinex(&own) {
            unzip("BepInEx có sẵn", std::io::Cursor::new(if is_32bit(root) { BEPINEX_X86 } else { BEPINEX_X64 }), &mut out)?;
            out.push(OutFile { rel: "BepInEx/LICENSE-BepInEx.txt".into(), data: format!("BepInEx {BEPINEX_VERSION}, https://github.com/BepInEx/BepInEx\n\n{LICENSE_BEPINEX}").into_bytes() });
        }
        if !has_xunity(&own) {
            unzip("XUnity.AutoTranslator có sẵn", std::io::Cursor::new(XUNITY_MONO), &mut out)?;
            out.push(OutFile { rel: "BepInEx/LICENSE-XUnity.AutoTranslator.txt".into(), data: format!("XUnity.AutoTranslator {XUNITY_VERSION}, https://github.com/bbepis/XUnity.AutoTranslator\n\n{LICENSE_XUNITY}").into_bytes() });
        }
    }
    for f in own {
        out.retain(|o| o.rel != f.rel);
        out.push(f);
    }
    Ok(out)
}

/// Giải nén các file zip công cụ nạp (BepInEx, XUnity, gói font TextMeshPro) thành file của bản vá
pub fn loader_files(zips: &[std::path::PathBuf]) -> Result<Vec<OutFile>, String> {
    let mut out: Vec<OutFile> = Vec::new();
    for zp in zips {
        let name = zp.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let f = std::fs::File::open(zp).map_err(|e| format!("Không mở được {name}: {e}"))?;
        unzip(&name, f, &mut out)?;
    }
    Ok(out)
}

fn has(files: &[OutFile], suffix: &str) -> bool {
    files.iter().any(|f| f.rel.to_ascii_lowercase().ends_with(suffix))
}

/// Kiểm tra bộ công cụ nạp đã đủ chưa; trả về điều còn thiếu
pub fn loader_missing(files: &[OutFile]) -> Vec<&'static str> {
    let mut m = Vec::new();
    if !has_bepinex(files) {
        m.push("BepInEx 6 bản IL2CPP (file zip tải từ trang phát hành BepInEx)");
    }
    if !has_xunity(files) {
        m.push("XUnity.AutoTranslator gói BepInEx-IL2CPP (tải từ trang phát hành XUnity.AutoTranslator)");
    }
    m
}

/// Tên file gói font TextMeshPro (nếu người dùng thêm gói TMP_Font_AssetBundles)
fn tmp_font(files: &[OutFile]) -> Option<String> {
    let mut names: Vec<&str> = files.iter().map(|f| f.rel.as_str()).filter(|r| !r.contains('/') && r.to_ascii_lowercase().contains("_sdf")).collect();
    names.sort();
    names.last().map(|s| s.to_string())
}

/// File cần cài để thu chữ lúc chơi: công cụ nạp + cấu hình trỏ về Studio + các câu đã có
pub fn collect_files(p: &Project, from_lang: &str) -> Result<Vec<OutFile>, String> {
    files(p, from_lang, true)
}

pub fn build(p: &Project) -> Result<Vec<OutFile>, String> {
    files(p, "en", false)
}

fn files(p: &Project, from_lang: &str, collect: bool) -> Result<Vec<OutFile>, String> {
    let mut out = loaders_for(&p.root, &p.loader_zips)?;
    let missing = loader_missing(&out);
    if !missing.is_empty() {
        return Err(format!("Game Unity bản IL2CPP: Studio chưa có sẵn công cụ nạp cho loại này. Còn thiếu: {}. Bấm \"Thêm file zip\" và chọn file đã tải.", missing.join("; ")));
    }
    let font = tmp_font(&out);
    let lang = crate::loc::target_of(p);
    let text = text_file_for(lang);
    out.retain(|f| f.rel != CONFIG_FILE && f.rel != text);
    out.push(OutFile { rel: CONFIG_FILE.into(), data: config(collect, from_lang, lang, font.as_deref(), p.replace_font).into_bytes() });
    out.push(OutFile { rel: text, data: text_file(&p.units).into_bytes() });
    Ok(out)
}

/// Tên một ngôn ngữ viết bằng chính ngôn ngữ đó (màn chọn ngôn ngữ của game): giữ nguyên, không dịch
pub fn is_language_name(s: &str) -> bool {
    const NAMES: &[&str] = &[
        "english", "français", "francais", "deutsch", "español", "espanol", "italiano", "português", "portugues", "português (brasil)", "portugues (brasil)", "português (portugal)", "русский", "polski", "türkçe", "nederlands", "svenska",
        "norsk", "dansk", "suomi", "čeština", "magyar", "română", "українська", "ελληνικά", "tiếng việt", "bahasa indonesia", "ไทย", "日本語", "한국어", "中文", "简体中文", "繁體中文", "中文 (简体)", "中文 (繁體)", "العربية", "עברית", "हिन्दी",
        "español (latinoamérica)", "español (españa)",
    ];
    NAMES.contains(&s.trim().to_lowercase().as_str())
}

/// Chữ đọc thẳng từ file dữ liệu của game (xem `unity_assets`): mỗi bảng chữ là một "file", khoá là tên mục trong bảng
pub fn extract_static(root: &Path) -> Vec<Unit> {
    let Some(data) = data_dir(root) else { return vec![] };
    let mut out = Vec::new();
    let add = |sheets: Vec<super::unity_assets::Sheet>, out: &mut Vec<Unit>| {
        for sheet in sheets {
            for (key, text) in sheet.entries {
                let src = text.replace("\r\n", "\n");
                if crate::loc::worth_translating(EngineKind::Unity, &src) && !is_language_name(&src) {
                    out.push(Unit::new(&sheet.name, key, STATIC, src));
                }
            }
        }
    };
    add(super::unity_assets::scan(&root.join(&data)), &mut out);
    // Game không có bảng ngôn ngữ (thường là game chỉ có tiếng Anh): gom câu chữ viết thẳng trong cảnh và dữ liệu
    // Game Unity để bảng chữ dạng file văn bản thường trong thư mục cài (vd. RimWorld: Languages/English/Keyed/*.xml):
    // bản dịch vẫn nạp lúc chạy qua XUnity nên chỉ cần câu gốc
    if out.len() < 100 {
        if let Ok(units) = crate::loc::plain::extract(root) {
            out.extend(units);
        }
    }
    if out.len() < 100 {
        add(super::unity_assets::scan_harvest(&root.join(&data)), &mut out);
    }
    out
}

/// Chữ của game: phần đọc được từ file dữ liệu, rồi tới câu đã có trong thư mục bản dịch XUnity
/// (do thu lúc chơi hoặc bản dịch có sẵn) mà file dữ liệu không có
pub fn extract(root: &Path) -> Result<Vec<Unit>, String> {
    let dir = root.join(TEXT_DIR);
    let mut out = extract_static(root);
    // Câu đã có trong bảng đọc từ file (so theo phần chữ, bỏ khoảng trắng game thêm lúc hiện), kể cả từng trang của lời thoại
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut known: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (i, u) in out.iter().enumerate() {
        at.entry(u.src.trim().to_string()).or_insert(i);
        known.extend(pages(&u.src).into_iter().map(str::to_string));
    }
    for f in crate::loc::walk(&dir, &["txt"]) {
        if let Ok(raw) = std::fs::read(dir.join(&f)) {
            for (src, dst) in parse_text_file(&String::from_utf8_lossy(&raw)) {
                if let Some(&i) = at.get(src.trim()) {
                    // Bản dịch đã có sẵn trong game cho một câu của bảng: lấy luôn
                    if out[i].dst.is_empty() && dst.trim() != src.trim() && !dst.trim().is_empty() {
                        out[i].dst = dst.trim().to_string();
                        out[i].st = crate::loc::DONE;
                    }
                } else if crate::loc::worth_translating(EngineKind::Unity, &src) && !known.contains(src.trim()) && !is_language_name(&src) {
                    let mut u = Unit::new(&f, "", RUNTIME, src);
                    if dst != u.src {
                        u.dst = dst;
                        u.st = crate::loc::DONE;
                    }
                    out.push(u);
                }
            }
        }
    }
    Ok(out)
}

/// Thêm một câu thu lúc chơi vào dự án (nếu chưa có). Trả về vị trí của câu.
pub fn add_runtime(p: &mut Project, src: &str) -> usize {
    // Game hay thêm khoảng trắng, xuống dòng quanh chữ lúc hiện: coi là cùng một câu với câu đọc từ file
    let t = src.trim();
    if let Some(i) = p.units.iter().position(|u| u.src == src).or_else(|| p.units.iter().position(|u| u.src.trim() == t)) {
        return i;
    }
    p.units.push(Unit::new("runtime", "", RUNTIME, src));
    p.units.len() - 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn language_of_the_patch() {
        assert_eq!(text_file_for("vi"), TEXT_FILE);
        assert_eq!(text_file_for("th"), "BepInEx/Translation/th/Text/GentransTranslation.txt");
        let c = config(false, "en", "tr", None, true);
        assert!(c.contains("Language=tr\r\n") && c.contains("FromLanguage=en\r\n") && c.contains("OverrideFont=Arial\r\n"));
        assert!(config(false, "en", "th", None, true).contains("OverrideFont=Tahoma\r\n"));
        assert!(config(false, "en", "vi", None, false).contains("OverrideFont=\r\n"));
    }

    #[test]
    fn text_format() {
        assert_eq!(encode("a=b\nc\\d"), "a\\=b\\nc\\\\d");
        let mut units = vec![Unit::new("runtime", "", RUNTIME, "HP = {0}\nMP"), Unit::new("runtime", "", RUNTIME, "Start"), Unit::new("runtime", "", RUNTIME, "Start")];
        units[0].dst = "Máu = {0}\nNăng lượng".into();
        units[1].dst = "Bắt đầu".into();
        units[2].dst = "Khác".into();
        let s = text_file(&units);
        assert_eq!(s, "// Bản Việt hoá tạo bởi Genstream Studio\nHP \\= {0}\\nMP=Máu \\= {0}\\nNăng lượng\nStart=Bắt đầu\n");
        assert_eq!(parse_text_file(&s), vec![("HP = {0}\nMP".to_string(), "Máu = {0}\nNăng lượng".to_string()), ("Start".to_string(), "Bắt đầu".to_string())]);
        assert!(parse_text_file("r:\"^x$\"=y\n//c\nno equals\n").is_empty());
    }

    /// Đọc bảng chữ từ file dữ liệu, ghép với câu thu lúc chơi, ghi file bản dịch có thêm từng trang
    #[test]
    fn static_text() {
        use super::super::unity_assets::tests::{encrypt, fake_assets, utf16};
        let dir = std::env::temp_dir().join(format!("gentrans-unity-static-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let data = dir.join("Game_Data");
        std::fs::create_dir_all(data.join("Managed")).unwrap();
        let key = "0123456789abcdefGHIJKLMNOPQRSTUV";
        std::fs::write(data.join("Managed/Assembly-CSharp.dll"), utf16(key)).unwrap();
        let talk = encrypt(key.as_bytes(), "<entries><entry name=\"A\">Hello there.&lt;page&gt;Mind the well.</entry><entry name=\"N\">123</entry></entries>");
        let menu = b"<entries><entry name=\"START\">Start Game</entry><entry name=\"LANG\">Deutsch</entry></entries>";
        std::fs::write(data.join("resources.assets"), fake_assets(&[("EN_Talk", &talk), ("DE_Talk", &talk), ("EN_Menu", menu)])).unwrap();
        std::fs::create_dir_all(dir.join(TEXT_DIR)).unwrap();
        std::fs::write(dir.join(TEXT_FILE), "Start Game\\n=Bắt đầu\\n\nLoading...=Loading...\n").unwrap();
        let units = extract(&dir).unwrap();
        let got: Vec<(&str, &str, &str, &str)> = units.iter().map(|u| (u.file.as_str(), u.key.as_str(), u.ctx.as_str(), u.src.as_str())).collect();
        assert_eq!(got, vec![("EN_Talk", "A", STATIC, "Hello there.<page>Mind the well."), ("EN_Menu", "START", STATIC, "Start Game"), ("GentransVietHoa.txt", "", RUNTIME, "Loading...")]);
        assert_eq!((units[1].dst.as_str(), units[1].st), ("Bắt đầu", crate::loc::DONE));
        assert!(is_language_name(" Français ") && is_language_name("Português (Brasil)") && !is_language_name("French toast"));

        let mut p = Project { id: "g".into(), name: "Game".into(), kind: EngineKind::Unity, root: dir.clone(), prefix: String::new(), marker: "Game_Data".into(), notes: vec![], units, replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        // Game hiện "Start Game\n": là câu START đọc từ file, không thêm câu mới
        assert_eq!(add_runtime(&mut p, "Start Game\n"), 1);
        assert_eq!(p.units.len(), 3);
        p.units[0].dst = "Chào đằng ấy.<page>Coi chừng cái giếng.".into();
        p.units[1].dst = "Bắt đầu".into();
        let s = text_file(&p.units);
        assert_eq!(s, "// Bản Việt hoá tạo bởi Genstream Studio\nHello there.<page>Mind the well.=Chào đằng ấy.<page>Coi chừng cái giếng.\nStart Game=Bắt đầu\nHello there.=Chào đằng ấy.\nMind the well.=Coi chừng cái giếng.\n");
        // Bản dịch làm mất thẻ sang trang: không tách được, chỉ ghi câu nguyên vẹn
        p.units[0].dst = "Chào đằng ấy. Coi chừng cái giếng.".into();
        assert!(!text_file(&p.units).contains("Mind the well.=Coi"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Chạy trên game thật: `GENTRANS_UNITY_GAME=<thư mục game> cargo test -p gentrans-core real_game -- --nocapture`
    #[test]
    fn real_game() {
        let Ok(root) = std::env::var("GENTRANS_UNITY_GAME") else { return };
        let t = std::time::Instant::now();
        let units = extract_static(Path::new(&root));
        let mut files: Vec<&str> = units.iter().map(|u| u.file.as_str()).collect();
        files.dedup();
        println!("{} câu, {} bảng, {} ký tự, {:?}", units.len(), files.len(), units.iter().map(|u| u.src.chars().count()).sum::<usize>(), t.elapsed());
        files.sort_unstable();
        files.dedup();
        println!("bảng: {}", files.join(", "));
        for u in units.iter().step_by((units.len() / 12).max(1)) {
            println!("[{}] {} = {}", u.file, u.key, u.src.chars().take(110).collect::<String>());
        }
    }

    #[test]
    fn loader_and_config() {
        let dir = std::env::temp_dir().join(format!("gentrans-unity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Game_Data/Managed")).unwrap();
        let d = detect(&dir, "Game").unwrap();
        assert_eq!((d.kind, d.marker.as_str()), (EngineKind::Unity, "Game_Data"));
        assert!(!is_il2cpp(&dir));
        let mk = |name: &str, entries: &[(&str, &str)]| {
            let path = dir.join(name);
            let mut zw = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            for (n, body) in entries {
                zw.start_file(n.to_string(), zip::write::SimpleFileOptions::default()).unwrap();
                zw.write_all(body.as_bytes()).unwrap();
            }
            zw.finish().unwrap();
            path
        };
        let bep = mk("bep.zip", &[("winhttp.dll", "mine"), ("doorstop_config.ini", "x"), ("BepInEx/core/BepInEx.dll", "core")]);
        let xu = mk("xu.zip", &[("BepInEx/plugins/XUnity.AutoTranslator/XUnity.AutoTranslator.Plugin.Core.dll", "p"), ("../evil.txt", "no")]);
        let mut p = Project { id: "g".into(), name: "Game".into(), kind: EngineKind::Unity, root: dir.clone(), prefix: String::new(), marker: d.marker, notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        p.units.push(Unit { dst: "Chơi".into(), ..Unit::new("runtime", "", RUNTIME, "Play") });
        // Game Mono: không thêm file nào vẫn đủ, lấy bản 64 bit có sẵn kèm giấy phép
        let size = |f: &[OutFile], rel: &str| f.iter().find(|x| x.rel == rel).map(|x| x.data.len());
        let f = build(&p).unwrap();
        let x64 = size(&f, "winhttp.dll").unwrap();
        assert!(loader_missing(&f).is_empty() && size(&f, "BepInEx/core/BepInEx.dll").unwrap() > 1000);
        assert!(size(&f, "BepInEx/plugins/XUnity.AutoTranslator/XUnity.AutoTranslator.Plugin.Core.dll").unwrap() > 1000);
        assert!(size(&f, "BepInEx/LICENSE-BepInEx.txt").is_some() && size(&f, "BepInEx/LICENSE-XUnity.AutoTranslator.txt").is_some());
        assert_eq!(bundled_label(&dir).unwrap(), "BepInEx 5.4.23.6 (64 bit) và XUnity.AutoTranslator 5.6.3.1");
        // Exe 32 bit: chọn bản x86
        let mut pe = vec![0u8; 0x100];
        pe[..2].copy_from_slice(b"MZ");
        pe[0x3c] = 0x80;
        pe[0x80..0x86].copy_from_slice(&[b'P', b'E', 0, 0, 0x4c, 0x01]);
        std::fs::write(dir.join("Game.exe"), &pe).unwrap();
        assert!(is_32bit(&dir) && bundled_label(&dir).unwrap().contains("32 bit"));
        assert_ne!(size(&build(&p).unwrap(), "winhttp.dll").unwrap(), x64);
        pe[0x84..0x86].copy_from_slice(&[0x64, 0x86]);
        std::fs::write(dir.join("Game.exe"), &pe).unwrap();
        assert!(!is_32bit(&dir));
        // File người dùng thêm được ưu tiên hơn phần có sẵn
        p.loader_zips = vec![bep.clone(), xu];
        let f = build(&p).unwrap();
        assert_eq!(size(&f, "winhttp.dll"), Some(4));
        assert!(size(&f, "BepInEx/LICENSE-BepInEx.txt").is_none() && size(&f, "BepInEx/core/XUnity.Common.dll").is_none());
        // Game IL2CPP: chưa có sẵn, phải thêm đủ file
        std::fs::write(dir.join("GameAssembly.dll"), b"x").unwrap();
        p.loader_zips = vec![bep];
        assert!(bundled_label(&dir).is_none() && build(&p).unwrap_err().contains("XUnity.AutoTranslator"));
        std::fs::remove_file(dir.join("GameAssembly.dll")).unwrap();
        p.loader_zips = vec![];
        let f = build(&p).unwrap();
        let rels: Vec<&str> = f.iter().map(|x| x.rel.as_str()).collect();
        assert!(rels.contains(&"winhttp.dll") && rels.contains(&CONFIG_FILE) && rels.contains(&TEXT_FILE) && !rels.iter().any(|r| r.contains("evil")));
        let cfg = String::from_utf8(f.iter().find(|x| x.rel == CONFIG_FILE).unwrap().data.clone()).unwrap();
        assert!(cfg.contains("Endpoint=\r\n") && cfg.contains("Language=vi") && cfg.contains("OverrideFont=Arial"));
        let c = String::from_utf8(collect_files(&p, "ja").unwrap().into_iter().find(|x| x.rel == CONFIG_FILE).unwrap().data).unwrap();
        assert!(c.contains("Endpoint=CustomTranslate") && c.contains("FromLanguage=ja") && c.contains("Url=http://127.0.0.1:47820/translate"));
        assert_eq!(add_runtime(&mut p, "Play"), 0);
        assert_eq!(add_runtime(&mut p, "Quit"), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
