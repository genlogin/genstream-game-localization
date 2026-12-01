//! Game để chữ ở dạng file văn bản thường, không cần biết engine: Studio tự tìm các file tiếng Anh trong thư mục cài
//! (theo tên thư mục và tên file), đọc từng cặp khoá, chữ, rồi ghi bản dịch vào đúng chỗ đó, giữ nguyên mọi thứ khác
//! của file (bảng mã, chú thích, thứ tự). File gốc được sao lưu như mọi loại game khác.
//!
//! Các dạng đọc được:
//! - `khoá=chữ` theo từng mục `[...]`: `.int` của Unreal Engine 3, `.cfg`, `.ini`, `.lang`, `.properties`
//! - ` khoá:0 "chữ"`: `.yml` của các game Paradox
//! - `"khoá" "chữ"`: file `.txt` kiểu KeyValues của Valve
//! - `Trường = "chữ"` trong khối có `Id`: `.sjson` của Supergiant
//! - `"khoá": "chữ"`: `.json`
//! - `<khoá>chữ</khoá>` và `name="khoá" ... value="chữ"`: `.xml`

use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
use regex::Regex;
use std::path::Path;
use std::sync::OnceLock;

const EXTS: &[&str] = &["int", "yml", "yaml", "cfg", "ini", "lang", "properties", "txt", "sjson", "json", "xml"];
const MAX_FILE: u64 = 24 << 20;
const MAX_FILES: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Style {
    /// Chữ viết trần tới hết dòng
    Raw,
    /// Chữ trong ngoặc kép, thoát bằng dấu `\`
    Quoted,
    /// Chữ trong XML, thoát bằng `&amp;`...
    Xml,
}

#[derive(Debug, Clone, PartialEq)]
struct Item {
    key: String,
    text: String,
    /// Vị trí của phần chữ trong nội dung file đã giải mã
    start: usize,
    end: usize,
    style: Style,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Enc {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

fn decode(raw: &[u8]) -> Option<(String, Enc)> {
    let utf16 = |b: &[u8], le: bool| String::from_utf16(&b.chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect::<Vec<_>>()).ok();
    if let Some(b) = raw.strip_prefix(&[0xff, 0xfe]) {
        return utf16(b, true).map(|s| (s, Enc::Utf16Le));
    }
    if let Some(b) = raw.strip_prefix(&[0xfe, 0xff]) {
        return utf16(b, false).map(|s| (s, Enc::Utf16Be));
    }
    if let Some(b) = raw.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8(b.to_vec()).ok().map(|s| (s, Enc::Utf8Bom));
    }
    String::from_utf8(raw.to_vec()).ok().map(|s| (s, Enc::Utf8))
}

fn encode(s: &str, enc: Enc) -> Vec<u8> {
    match enc {
        Enc::Utf8 => s.as_bytes().to_vec(),
        Enc::Utf8Bom => [&[0xef, 0xbb, 0xbf][..], s.as_bytes()].concat(),
        Enc::Utf16Le => [0xff, 0xfe].into_iter().chain(s.encode_utf16().flat_map(|u| u.to_le_bytes())).collect(),
        Enc::Utf16Be => [0xfe, 0xff].into_iter().chain(s.encode_utf16().flat_map(|u| u.to_be_bytes())).collect(),
    }
}

fn unescape(s: &str, style: Style) -> String {
    match style {
        Style::Raw => s.to_string(),
        Style::Quoted => {
            let mut out = String::with_capacity(s.len());
            let mut it = s.chars();
            while let Some(c) = it.next() {
                if c != '\\' {
                    out.push(c);
                    continue;
                }
                match it.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(x) => {
                        out.push('\\');
                        out.push(x);
                    }
                    None => out.push('\\'),
                }
            }
            out
        }
        Style::Xml => s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&"),
    }
}

fn escape(s: &str, style: Style) -> String {
    match style {
        Style::Raw => s.replace("\r\n", "\\n").replace('\n', "\\n"),
        Style::Quoted => s.replace('\\', "\\\\").replace('"', "\\\"").replace("\r\n", "\\n").replace('\n', "\\n").replace('\t', "\\t"),
        Style::Xml => s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"),
    }
}

/// Giá trị trông như chữ cho người đọc, không phải đường dẫn, số, tên biến
fn looks_text(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 2 || !t.chars().any(|c| c.is_alphabetic()) {
        return false;
    }
    let bare = t.replace("\\n", " ").replace("\\t", " ").replace("\\\"", "\"");
    let t = bare.trim();
    let pathish = !t.contains(' ') && (t.contains('/') || t.contains('\\') || t.contains("::") || (t.contains('.') && t.rsplit('.').next().is_some_and(|e| (2..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()))));
    let ident = !t.contains(' ') && t.contains('_') && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    !pathish && !ident && !["true", "false", "none", "null"].contains(&t.to_ascii_lowercase().as_str())
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

fn key_eq(text: &str) -> Vec<Item> {
    let mut out = Vec::new();
    let (mut section, mut pos) = (String::new(), 0);
    for line in text.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        let t = body.trim_start();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') || t.starts_with("//") {
            continue;
        }
        if t.starts_with('[') && t.trim_end().ends_with(']') {
            section = t.trim_end().trim_matches(['[', ']']).to_string();
            continue;
        }
        let Some(eq) = body.find('=') else { continue };
        let key = body[..eq].trim();
        if key.is_empty() || key.contains(' ') && key.len() > 60 {
            continue;
        }
        let value = &body[eq + 1..];
        let lead = value.len() - value.trim_start().len();
        let v = value.trim();
        let (v_start, inner, style) = if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') { (start + eq + 1 + lead + 1, &v[1..v.len() - 1], Style::Quoted) } else { (start + eq + 1 + lead, v, Style::Raw) };
        if looks_text(inner) {
            let key = if section.is_empty() { key.to_string() } else { format!("{section}.{key}") };
            out.push(Item { key, text: unescape(inner, style), start: v_start, end: v_start + inner.len(), style });
        }
    }
    out
}

fn by_regex(text: &str, rx: &Regex, key_group: usize, value_group: usize, style: Style) -> Vec<Item> {
    rx.captures_iter(text)
        .filter_map(|c| {
            let (k, v) = (c.get(key_group)?, c.get(value_group)?);
            looks_text(v.as_str()).then(|| Item { key: k.as_str().to_string(), text: unescape(v.as_str(), style), start: v.start(), end: v.end(), style })
        })
        .collect()
}

/// Bảng chữ Lua kiểu `STRINGS = { NAMES = { AXE = "Axe", ... } }` (Don't Starve): mỗi dòng `KHOÁ = "chữ",`.
/// Khoá ghép theo các bảng lồng nhau.
fn lua_strings(text: &str) -> Vec<Item> {
    static RX: OnceLock<Regex> = OnceLock::new();
    static OPEN: OnceLock<Regex> = OnceLock::new();
    let rx = re(&RX, r#"^\s*\[?"?([A-Za-z0-9_]+)"?\]?\s*=\s*"((?:[^"\\\r\n]|\\.)*)"\s*,?\s*(?:--.*)?\r?$"#);
    let open = re(&OPEN, r#"^\s*\[?"?([A-Za-z0-9_]+)"?\]?\s*=\s*\{\s*(?:--.*)?\r?$"#);
    let (mut path, mut out, mut pos): (Vec<String>, Vec<Item>, usize) = (Vec::new(), Vec::new(), 0);
    for line in text.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let body = line.trim_end_matches('\n');
        if let Some(c) = open.captures(body) {
            path.push(c[1].to_string());
            continue;
        }
        if body.trim_start().starts_with('}') {
            path.pop();
            continue;
        }
        if let Some(c) = rx.captures(body) {
            let v = c.get(2).unwrap();
            if looks_text(v.as_str()) {
                let mut key = path.clone();
                key.push(c[1].to_string());
                out.push(Item { key: key.join("."), text: unescape(v.as_str(), Style::Quoted), start: start + v.start(), end: start + v.end(), style: Style::Quoted });
            }
        }
    }
    out
}

fn is_lua_strings(path: &str) -> bool {
    path.ends_with(".lua") && path.rsplit('/').next().is_some_and(|n| n.starts_with("strings"))
}

fn paradox_yml(text: &str) -> Vec<Item> {
    static RX: OnceLock<Regex> = OnceLock::new();
    by_regex(text, re(&RX, r#"(?m)^[ \t]*([A-Za-z0-9_.\-]+):\d*[ \t]*"(.*)"[ \t]*(?:#.*)?\r?$"#), 1, 2, Style::Quoted)
}

fn key_values(text: &str) -> Vec<Item> {
    static RX: OnceLock<Regex> = OnceLock::new();
    by_regex(text, re(&RX, r#"(?m)^[ \t]*"([^"\r\n]+)"[ \t]+"((?:[^"\\\r\n]|\\.)*)""#), 1, 2, Style::Quoted)
}

fn json_lines(text: &str) -> Vec<Item> {
    static RX: OnceLock<Regex> = OnceLock::new();
    let flat = by_regex(text, re(&RX, r#"(?m)^[ \t]*"((?:[^"\\\r\n]|\\.)+)"[ \t]*:[ \t]*"((?:[^"\\\r\n]|\\.)*)"[ \t]*,?[ \t]*\r?$"#), 1, 2, Style::Quoted);
    if flat.len() >= 3 {
        return flat;
    }
    // Mảng các object `{"sid": "khoá", "text": "chữ"}` (Heroes of Might and Magic: Olden Era và nhiều game khác)
    static PAIR: OnceLock<Regex> = OnceLock::new();
    let pairs = by_regex(text, re(&PAIR, r#""(?:sid|id|key|name|code|tag|uid)"[ \t]*:[ \t]*"((?:[^"\\\r\n]|\\.)+)"[ \t]*,[ \t]*"(?:text|value|en|string|str|translation|content|english)"[ \t]*:[ \t]*"((?:[^"\\\r\n]|\\.)*)""#), 1, 2, Style::Quoted);
    if pairs.len() > flat.len() { pairs } else { flat }
}

/// `.sjson` của Supergiant: các khối `{ Id = "X" DisplayName = "..." Description = "..." }`
fn sjson(text: &str) -> Vec<Item> {
    static RX: OnceLock<Regex> = OnceLock::new();
    let rx = re(&RX, r#"(?m)^[ \t]*([A-Za-z]+)[ \t]*=[ \t]*"((?:[^"\\\r\n]|\\.)*)""#);
    let mut id = String::new();
    let mut out = Vec::new();
    for c in rx.captures_iter(text) {
        let (field, v) = (&c[1], c.get(2).unwrap());
        if field == "Id" {
            id = v.as_str().to_string();
        } else if ["DisplayName", "Description", "Text", "Name", "Title", "Tooltip", "OverwriteLocalization"].contains(&field) && looks_text(v.as_str()) {
            out.push(Item { key: format!("{id}.{field}"), text: unescape(v.as_str(), Style::Quoted), start: v.start(), end: v.end(), style: Style::Quoted });
        }
    }
    out
}

fn xml(text: &str) -> Vec<Item> {
    static LEAF: OnceLock<Regex> = OnceLock::new();
    static ATTR: OnceLock<Regex> = OnceLock::new();
    let mut out: Vec<Item> = re(&LEAF, r"<([A-Za-z_][\w.\-]*)>([^<>]+)</([A-Za-z_][\w.\-]*)>")
        .captures_iter(text)
        .filter_map(|c| {
            let v = c.get(2)?;
            (c[1] == c[3] && looks_text(v.as_str())).then(|| Item { key: c[1].to_string(), text: unescape(v.as_str(), Style::Xml), start: v.start(), end: v.end(), style: Style::Xml })
        })
        .collect();
    out.extend(by_regex(text, re(&ATTR, r#"name="([^"]+)"[^<>]*?\bvalue="([^"]*)""#), 1, 2, Style::Xml));
    out.sort_by_key(|i| i.start);
    out
}

/// Các cặp khoá, chữ trong một file, theo đuôi file. Khoá trùng trong cùng file được đánh số để phân biệt.
fn parse(rel: &str, text: &str) -> Vec<Item> {
    let ext = rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let mut items = match ext.as_str() {
        "yml" | "yaml" => paradox_yml(text),
        "sjson" => sjson(text),
        "json" => json_lines(text),
        "xml" => xml(text),
        "lua" => lua_strings(text),
        "txt" => {
            let kv = key_values(text);
            if kv.len() >= 3 {
                kv
            } else {
                key_eq(text)
            }
        }
        _ => key_eq(text),
    };
    let mut seen: std::collections::HashMap<String, usize> = Default::default();
    for i in &mut items {
        let n = seen.entry(i.key.clone()).or_default();
        *n += 1;
        if *n > 1 {
            i.key = format!("{}#{}", i.key, n);
        }
    }
    items
}

/// File này có phải bảng chữ tiếng Anh của game không, xét theo đường dẫn (viết thường, dấu "/")
fn is_english_file(rel: &str) -> bool {
    const SKIP: &[&str] = &["cef", "easyanticheat", "battleye", "support", "launcher", "redist", "_commonredist", "jre", "manual", "readme", "license", "licenses", "docs", "html", "binaries", "engine", "crashreporter", "steamworks", "mods", "__installer", "directx", "thirdparty"];
    const EN_DIR: &[&str] = &["en", "eng", "english", "en-us", "en_us", "en-gb", "int", "enu", "english(us)"];
    const HINT: &[&str] = &["locali", "locale", "lang", "text", "string", "i18n", "translat"];
    let parts: Vec<&str> = rel.split('/').collect();
    let (dirs, file) = parts.split_at(parts.len() - 1);
    if dirs.iter().any(|d| SKIP.contains(d)) {
        return false;
    }
    let file = file[0];
    let ext = file.rsplit('.').next().unwrap_or("");
    let tokens: Vec<&str> = file.split(['.', '_', '-', ' ']).collect();
    let english_dir = dirs.iter().any(|d| EN_DIR.contains(d));
    let english_name = tokens.iter().any(|t| *t == "english" || *t == "en" || *t == "enu") || file.contains("en-us") || file.contains("en_us");
    let hinted = dirs.iter().any(|d| HINT.iter().any(|h| d.contains(h))) || file.contains("english") || HINT.iter().any(|h| file.contains(h));
    match ext {
        "int" => dirs.iter().any(|d| d.contains("locali")),
        "sjson" => english_dir || english_name,
        _ => (english_dir || english_name) && hinted,
    }
}

/// Phân cách giữa đường dẫn file nén và đường dẫn bên trong nó (vd. `desktop-1.0.jar!localization/eng/ui.json`)
const IN_ARCHIVE: char = '!';
const MAX_ARCHIVE: u64 = 1 << 30;

/// Các file chữ tiếng Anh nằm trong file nén .zip, .jar của game: (đường dẫn file nén, đường dẫn bên trong)
fn archived_files(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for a in crate::loc::walk(root, &["zip", "jar", "pk3", "pak"]) {
        let low = a.to_ascii_lowercase();
        // Đuôi .pak chỉ nhận khi thật sự là file zip (CryEngine: Kingdom Come)
        if low.ends_with(".pak") {
            let mut head = [0u8; 4];
            let is_zip = std::fs::File::open(root.join(&a)).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_ok() && head == *b"PK\x03\x04";
            if !is_zip {
                continue;
            }
        }
        // File nén mang tên tiếng Anh (vd. English_xml.pak): mọi file chữ trong đó đều là tiếng Anh
        let stem = low.rsplit('/').next().unwrap_or("");
        let english_archive = stem.starts_with("english") || stem.contains("_english") || stem.contains("_en.") || stem.starts_with("en_");
        if ["_commonredist", "redist", "jre/", "/cef/", "easyanticheat", "battleye"].iter().any(|s| low.contains(s)) {
            continue;
        }
        if std::fs::metadata(root.join(&a)).map(|m| m.len() > MAX_ARCHIVE).unwrap_or(true) {
            continue;
        }
        let Ok(f) = std::fs::File::open(root.join(&a)) else { continue };
        let Ok(z) = zip::ZipArchive::new(f) else { continue };
        for name in z.file_names() {
            let n = name.to_ascii_lowercase();
            let ext = n.rsplit('.').next().unwrap_or("");
            if (EXTS.contains(&ext) || ext == "lua") && (is_english_file(&n) || (english_archive && EXTS.contains(&ext)) || is_lua_strings(&n)) {
                out.push((a.clone(), name.to_string()));
            }
        }
    }
    out.sort();
    out.truncate(MAX_FILES);
    out
}

fn read_archived(root: &Path, archive: &str, entry: &str) -> Option<Vec<u8>> {
    let backup = root.join(crate::loc::installer::BACKUP_DIR).join(archive);
    let path = if backup.is_file() { backup } else { root.join(archive) };
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let mut f = z.by_name(entry).ok()?;
    if f.size() > MAX_FILE {
        return None;
    }
    let mut b = Vec::new();
    std::io::Read::read_to_end(&mut f, &mut b).ok()?;
    Some(b)
}

/// Bảng chữ `.xnb` (XNA, MonoGame) tiếng Anh: file không mang đuôi ngôn ngữ (`Strings.de-DE.xnb` là bản tiếng Đức)
fn xnb_files(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = crate::loc::walk(root, &["xnb"])
        .into_iter()
        .filter(|f| {
            let stem = f.rsplit('/').next().unwrap_or("").trim_end_matches(".xnb");
            let culture = stem.rsplit_once('.').is_some_and(|(_, c)| c.len() == 5 && c.as_bytes()[2] == b'-');
            !culture && std::fs::metadata(root.join(f)).map(|m| m.len() <= MAX_FILE).unwrap_or(false)
        })
        .collect();
    v.truncate(20_000);
    v
}

fn english_files(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = crate::loc::walk(root, EXTS).into_iter().filter(|f| is_english_file(&f.to_lowercase())).filter(|f| std::fs::metadata(root.join(f)).map(|m| m.len() <= MAX_FILE).unwrap_or(false)).collect();
    v.truncate(MAX_FILES);
    v
}

pub fn detect(root: &Path, name: &str) -> Option<Detected> {
    let files = english_files(root);
    // Phải thật sự có chữ: ít nhất một file đọc ra từ 5 cặp khoá, chữ trở lên
    let loose = files.iter().find(|f| std::fs::read(root.join(f)).ok().and_then(|raw| decode(&raw)).is_some_and(|(text, _)| parse(f, &text).len() >= 5)).cloned();
    // Không có file rời: tìm trong file nén (dấu hiệu nhận game là chính file nén đó)
    let loose = loose.or_else(|| super::re_engine::paks(root).first().filter(|p| super::re_engine::list(&root.join(p)).is_ok()).cloned());
    let loose = loose.or_else(|| super::tes4::plugins(root).into_iter().next());
    let loose = loose.or_else(|| super::gettext::templates(root).into_iter().find(|f| std::fs::read_to_string(root.join(f)).is_ok_and(|t| super::gettext::read(&t).len() >= 5)));
    let loose = loose.or_else(|| super::gxt::english_files(root).into_iter().next());
    let loose = loose.or_else(|| super::lspk::english_paks(root).into_iter().next());
    let loose = loose.or_else(|| super::bethesda::english_strings(root).into_iter().next().map(|(n, _)| format!("Data/Strings/{n}")));
    let loose = loose.or_else(|| super::souls::english_bundles(root).into_iter().find(|f| std::fs::read(root.join(f)).is_ok_and(|raw| super::souls::bundle_rows(&raw).len() >= 5)));
    let loose = loose.or_else(|| xnb_files(root).into_iter().find(|f| std::fs::read(root.join(f)).ok().and_then(|raw| super::xnb::read(&raw)).is_some_and(|r| r.len() >= 5)));
    let marker = loose.or_else(|| archived_files(root).into_iter().find(|(a, e)| read_archived(root, a, e).and_then(|raw| decode(&raw)).is_some_and(|(text, _)| parse(e, &text).len() >= 5)).map(|(a, _)| a))?;
    Some(Detected {
        kind: EngineKind::Plain,
        root: root.into(),
        prefix: String::new(),
        name: name.to_string(),
        marker,
        notes: vec![
            format!("Game để chữ ở dạng file văn bản thường: Studio tìm thấy {} file tiếng Anh và sẽ ghi bản dịch vào chính các file đó (file gốc được sao lưu, bấm Gỡ để trả lại).", files.len()),
            "Chữ tiếng Việt thay cho tiếng Anh, nên để game ở tiếng Anh. Font của game có thể thiếu dấu tiếng Việt: Studio chưa đổi font cho loại game này.".to_string(),
        ],
    })
}

pub fn extract(root: &Path) -> Result<Vec<Unit>, String> {
    let mut out = Vec::new();
    for f in english_files(root) {
        let backup = root.join(crate::loc::installer::BACKUP_DIR).join(&f);
        let path = if backup.is_file() { backup } else { root.join(&f) };
        let Some((text, _)) = std::fs::read(&path).ok().and_then(|raw| decode(&raw)) else { continue };
        for i in parse(&f, &text) {
            if crate::loc::worth_translating(EngineKind::Plain, &i.text) {
                out.push(Unit::new(&f, i.key.clone(), &i.key, i.text));
            }
        }
    }
    // Oblivion bản gốc: chữ nằm thẳng trong bản ghi của Data/*.esm, *.esp
    for f in super::tes4::plugins(root) {
        let backup = root.join(crate::loc::installer::BACKUP_DIR).join(&f);
        let path = if backup.is_file() { backup } else { root.join(&f) };
        let Ok(b) = std::fs::read(&path) else { continue };
        for (k, v) in super::tes4::rows(&b) {
            if crate::loc::worth_translating(EngineKind::Plain, &v) {
                out.push(Unit::new(&f, k.clone(), &k, v));
            }
        }
    }
    // Bản mẫu gettext (.pot): câu gốc là msgid
    for f in super::gettext::templates(root) {
        let Ok(text) = std::fs::read_to_string(root.join(&f)) else { continue };
        for (ctx, id) in super::gettext::read(&text) {
            if crate::loc::worth_translating(EngineKind::Plain, &id) {
                out.push(Unit::new(&f, super::gettext::key(&ctx, &id), &ctx, id));
            }
        }
    }
    // Grand Theft Auto đời cũ: bảng chữ .gxt
    for f in super::gxt::english_files(root) {
        let backup = root.join(crate::loc::installer::BACKUP_DIR).join(&f);
        let path = if backup.is_file() { backup } else { root.join(&f) };
        let Some((width, tables)) = std::fs::read(&path).ok().and_then(|b| super::gxt::read(&b)) else { continue };
        for (table, rows) in tables {
            for (hash, s) in rows {
                let v = super::gxt::decode(width, &s);
                if crate::loc::worth_translating(EngineKind::Plain, &v) {
                    let key = format!("{table}#{hash:08x}");
                    out.push(Unit::new(&f, key.clone(), &key, v));
                }
            }
        }
    }
    // RE Engine (Capcom): file chữ MSG trong gói re_chunk_000.pak, lấy bản tiếng Anh
    for (lo, hi, raw) in super::re_engine::msgs(root) {
        let Some(m) = super::re_engine::msg_read(&raw) else { continue };
        let Some(li) = m.langs.iter().position(|&l| l == super::re_engine::ENGLISH) else { continue };
        let file = super::re_engine::file_id(lo, hi);
        for e in &m.entries {
            let v = &e.texts[li];
            if !v.contains("#Rejected#") && crate::loc::worth_translating(EngineKind::Plain, v) {
                out.push(Unit::new(&file, e.name.clone(), &e.name, v.clone()));
            }
        }
    }
    // Creation Engine (Skyrim): bảng STRINGS; bản dịch ghi ra file rời Data/Strings/<tên>
    for (name, id, v) in super::bethesda::rows(root) {
        if crate::loc::worth_translating(EngineKind::Plain, &v) {
            out.push(Unit::new(&format!("Data/Strings/{name}"), id.to_string(), &format!("{name}#{id}"), v));
        }
    }
    for f in super::lspk::english_paks(root) {
        let backup = root.join(crate::loc::installer::BACKUP_DIR).join(&f);
        let path = if backup.is_file() { backup } else { root.join(&f) };
        let Ok(raw) = std::fs::read(&path) else { continue };
        for (k, v) in super::lspk::pak_rows(&raw) {
            if crate::loc::worth_translating(EngineKind::Plain, &v) {
                out.push(Unit::new(&f, k.clone(), &k, v));
            }
        }
    }
    for f in super::souls::english_bundles(root) {
        let backup = root.join(crate::loc::installer::BACKUP_DIR).join(&f);
        let path = if backup.is_file() { backup } else { root.join(&f) };
        let Ok(raw) = std::fs::read(&path) else { continue };
        for (k, v) in super::souls::bundle_rows(&raw) {
            if crate::loc::worth_translating(EngineKind::Plain, &v) {
                out.push(Unit::new(&f, k.clone(), &k, v));
            }
        }
    }
    for f in xnb_files(root) {
        let backup = root.join(crate::loc::installer::BACKUP_DIR).join(&f);
        let path = if backup.is_file() { backup } else { root.join(&f) };
        let Some(rows) = std::fs::read(&path).ok().and_then(|raw| super::xnb::read(&raw)) else { continue };
        for (k, v) in rows {
            if looks_text(&v) && crate::loc::worth_translating(EngineKind::Plain, &v) {
                out.push(Unit::new(&f, k.clone(), &k, v));
            }
        }
    }
    for (archive, entry) in archived_files(root) {
        let Some((text, _)) = read_archived(root, &archive, &entry).and_then(|raw| decode(&raw)) else { continue };
        let file = format!("{archive}{IN_ARCHIVE}{entry}");
        for i in parse(&entry, &text) {
            if crate::loc::worth_translating(EngineKind::Plain, &i.text) {
                out.push(Unit::new(&file, i.key.clone(), &i.key, i.text));
            }
        }
    }
    if out.is_empty() {
        return Err("Không đọc được câu chữ nào từ các file văn bản của game".into());
    }
    Ok(out)
}

/// Nội dung mới của một file: thay phần chữ của những mục đã dịch, giữ nguyên mọi thứ khác
fn patch(rel: &str, raw: &[u8], dst: &std::collections::HashMap<(&str, &str), &str>) -> Option<Vec<u8>> {
    let (text, enc) = decode(raw)?;
    let mut items = parse(rel, &text);
    items.sort_by_key(|i| std::cmp::Reverse(i.start));
    let mut out = text.clone();
    for i in items {
        if let Some(d) = dst.get(&(i.key.as_str(), i.text.as_str())) {
            out.replace_range(i.start..i.end, &escape(d, i.style));
        }
    }
    Some(encode(&out, enc))
}

pub fn build(p: &Project) -> Result<Vec<OutFile>, String> {
    let mut by_file: std::collections::BTreeMap<&str, std::collections::HashMap<(&str, &str), &str>> = Default::default();
    for u in p.units.iter().filter(|u| !u.dst.is_empty() && u.dst != u.src) {
        by_file.entry(&u.file).or_default().insert((&u.key, &u.src), &u.dst);
    }
    let mut out = Vec::new();
    // File dữ liệu Oblivion: ghi lại cả file từ bản gốc
    for (f, dst) in std::mem::take(&mut by_file) {
        let l = f.to_ascii_lowercase();
        if !(l.starts_with("data/") && (l.ends_with(".esm") || l.ends_with(".esp"))) {
            by_file.insert(f, dst);
            continue;
        }
        let backup = p.root.join(crate::loc::installer::BACKUP_DIR).join(f);
        let path = if backup.is_file() { backup } else { p.root.join(f) };
        let raw = std::fs::read(&path).map_err(|e| format!("Không đọc được {f}: {e}"))?;
        let by_key: std::collections::HashMap<&str, &str> = dst.iter().map(|((k, _), d)| (*k, *d)).collect();
        out.push(OutFile { rel: f.to_string(), data: super::tes4::write(&raw, &by_key).ok_or_else(|| format!("{f}: không ghi lại được file dữ liệu"))? });
    }
    // Bản mẫu gettext: không sửa bản mẫu, ghi file .po tiếng Việt (kèm settings.json nếu game theo kiểu mod ngôn ngữ)
    for (f, dst) in std::mem::take(&mut by_file) {
        if !f.to_ascii_lowercase().ends_with(".pot") {
            by_file.insert(f, dst);
            continue;
        }
        let text = std::fs::read_to_string(p.root.join(f)).map_err(|e| format!("Không đọc được {f}: {e}"))?;
        let by_key: std::collections::HashMap<&str, &str> = dst.iter().map(|((k, _), d)| (*k, *d)).collect();
        let rows: Vec<(super::gettext::Msg, String)> = super::gettext::read(&text).into_iter().filter_map(|(c, i)| {
            let d = by_key.get(super::gettext::key(&c, &i).as_str())?.to_string();
            Some(((c, i), d))
        }).collect();
        let dir = f.rsplit_once('/').map(|x| x.0).unwrap_or("");
        let settings = p.root.join(dir).join("settings.json");
        let at = |name: &str| if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
        if settings.is_file() {
            out.push(OutFile { rel: at("vi/main.po"), data: super::gettext::write(&rows).into_bytes() });
            let s = "{\n\t\"category\": \"language\",\n\t\"name\": \"Tiếng Việt\",\n\t\"lang\": {\n\t\t\"code\": \"vi\",\n\t\t\"src\": \"en\",\n\t\t\"chars\": \"latin\"\n\t}\n}\n";
            out.push(OutFile { rel: at("vi/settings.json"), data: s.as_bytes().to_vec() });
        } else {
            out.push(OutFile { rel: at("vi.po"), data: super::gettext::write(&rows).into_bytes() });
        }
    }
    // Bảng .gxt: ghi lại cả file từ bản gốc
    for (f, dst) in std::mem::take(&mut by_file) {
        if !f.to_ascii_lowercase().ends_with(".gxt") {
            by_file.insert(f, dst);
            continue;
        }
        let backup = p.root.join(crate::loc::installer::BACKUP_DIR).join(f);
        let path = if backup.is_file() { backup } else { p.root.join(f) };
        let (width, mut tables) = std::fs::read(&path).ok().and_then(|b| super::gxt::read(&b)).ok_or_else(|| format!("{f}: không đọc được bảng chữ"))?;
        let by_key: std::collections::HashMap<&str, &str> = dst.iter().map(|((k, _), d)| (*k, *d)).collect();
        for (table, rows) in &mut tables {
            for (hash, s) in rows.iter_mut() {
                if let Some(d) = by_key.get(format!("{table}#{hash:08x}").as_str()) {
                    *s = super::gxt::encode(width, d);
                }
            }
        }
        out.push(OutFile { rel: f.to_string(), data: super::gxt::write(width, &tables) });
    }
    // File chữ của RE Engine: sửa từng file MSG rồi đóng tất cả vào một gói vá mới
    let mut re_files: Vec<(u32, u32, std::collections::HashMap<&str, &str>)> = Vec::new();
    for (f, dst) in std::mem::take(&mut by_file) {
        match super::re_engine::parse_file_id(f) {
            Some((lo, hi)) => re_files.push((lo, hi, dst.iter().map(|((k, _), d)| (*k, *d)).collect())),
            None => {
                by_file.insert(f, dst);
            }
        }
    }
    if !re_files.is_empty() {
        let originals = super::re_engine::msgs(&p.root);
        let mut packed = Vec::new();
        for (lo, hi, dst) in &re_files {
            let raw = originals.iter().find(|(a, b, _)| a == lo && b == hi).map(|x| &x.2).ok_or("Không còn thấy file chữ gốc trong gói của game")?;
            packed.push((*lo, *hi, super::re_engine::msg_write(raw, super::re_engine::ENGLISH, dst).ok_or("Không ghi lại được file chữ MSG")?));
        }
        out.push(OutFile { rel: super::re_engine::patch_name(&p.root), data: super::re_engine::pak_write(&packed) });
    }
    // Bảng STRINGS của Creation Engine: dựng lại từ bản gốc (trong gói .bsa) rồi ghi ra file rời
    let mut beth: std::collections::HashMap<(String, u32), String> = Default::default();
    for (f, dst) in std::mem::take(&mut by_file) {
        match f.strip_prefix("Data/Strings/") {
            Some(name) if name.to_ascii_lowercase().contains("_english.") => {
                for ((k, _), d) in dst {
                    if let Ok(id) = k.parse::<u32>() {
                        beth.insert((name.to_string(), id), d.to_string());
                    }
                }
            }
            _ => {
                by_file.insert(f, dst);
            }
        }
    }
    if !beth.is_empty() {
        for (name, data) in super::bethesda::build(&p.root, &beth) {
            out.push(OutFile { rel: format!("Data/Strings/{name}"), data });
        }
    }
    // File nằm trong file nén: gom theo file nén, ghi lại cả file nén một lần
    let mut archives: std::collections::BTreeMap<&str, Vec<(&str, std::collections::HashMap<(&str, &str), &str>)>> = Default::default();
    for (f, dst) in std::mem::take(&mut by_file) {
        match f.split_once(IN_ARCHIVE) {
            Some((a, e)) if !a.is_empty() => archives.entry(a).or_default().push((e, dst)),
            _ => {
                by_file.insert(f, dst);
            }
        }
    }
    for (a, entries) in archives {
        out.push(OutFile { rel: a.to_string(), data: rewrite_archive(&p.root, a, &entries)? });
    }
    for (f, dst) in by_file {
        // Luôn đọc từ bản gốc (bản sao lưu nếu game đang cài bản vá), để không dịch chồng lên bản đã dịch
        let backup = p.root.join(crate::loc::installer::BACKUP_DIR).join(f);
        let path = if backup.is_file() { backup } else { p.root.join(f) };
        let raw = std::fs::read(&path).map_err(|e| format!("Không đọc được {f}: {e}"))?;
        if f.to_ascii_lowercase().ends_with("localization/english.pak") {
            let by_key: std::collections::HashMap<&str, &str> = dst.iter().map(|((k, _), d)| (*k, *d)).collect();
            out.push(OutFile { rel: f.to_string(), data: super::lspk::pak_write(&raw, &by_key).ok_or_else(|| format!("{f}: không ghi lại được gói chữ"))? });
            continue;
        }
        if f.to_ascii_lowercase().ends_with(".msgbnd.dcx") {
            let by_key: std::collections::HashMap<&str, &str> = dst.iter().map(|((k, _), d)| (*k, *d)).collect();
            out.push(OutFile { rel: f.to_string(), data: super::souls::bundle_write(&raw, &by_key).ok_or_else(|| format!("{f}: không ghi lại được gói chữ"))? });
            continue;
        }
        if f.to_ascii_lowercase().ends_with(".xnb") {
            let by_key: std::collections::HashMap<&str, &str> = dst.iter().map(|((k, _), d)| (*k, *d)).collect();
            out.push(OutFile { rel: f.to_string(), data: super::xnb::write(&raw, &by_key).ok_or_else(|| format!("{f}: không ghi lại được file .xnb"))? });
            continue;
        }
        out.push(OutFile { rel: f.to_string(), data: patch(f, &raw, &dst).ok_or_else(|| format!("{f}: không đọc được bảng mã của file"))? });
    }
    Ok(out)
}

/// Ghi lại file nén: các file đã dịch được thay, mọi file khác chép nguyên (không nén lại)
fn rewrite_archive(root: &Path, archive: &str, entries: &[(&str, std::collections::HashMap<(&str, &str), &str>)]) -> Result<Vec<u8>, String> {
    let backup = root.join(crate::loc::installer::BACKUP_DIR).join(archive);
    let path = if backup.is_file() { backup } else { root.join(archive) };
    let mut z = zip::ZipArchive::new(std::fs::File::open(&path).map_err(|e| format!("Không mở được {archive}: {e}"))?).map_err(|e| format!("{archive}: {e}"))?;
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let name = z.by_index_raw(i).map_err(|e| e.to_string())?.name().to_string();
        match entries.iter().find(|(e, _)| *e == name) {
            Some((e, dst)) => {
                let mut raw = Vec::new();
                std::io::Read::read_to_end(&mut z.by_index(i).map_err(|e| e.to_string())?, &mut raw).map_err(|e| e.to_string())?;
                let data = patch(e, &raw, dst).ok_or_else(|| format!("{e}: không đọc được bảng mã của file"))?;
                w.start_file(name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).map_err(|e| e.to_string())?;
                std::io::Write::write_all(&mut w, &data).map_err(|e| e.to_string())?;
            }
            None => w.raw_copy_file(z.by_index_raw(i).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?,
        }
    }
    Ok(w.finish().map_err(|e| e.to_string())?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(rel: &str, text: &str) -> Vec<(String, String)> {
        parse(rel, text).into_iter().map(|i| (i.key, i.text)).collect()
    }

    fn s(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    #[test]
    fn reads_each_format() {
        assert_eq!(one("a/Localization/INT/Game.int", "[Menu]\nStart=New Game\nIcon=UI_Icons.Start\nQuit=\"Quit \\\"now\\\"\"\n; note\n"), vec![s("Menu.Start", "New Game"), s("Menu.Quit", "Quit \"now\"")]);
        assert_eq!(one("localisation/english/x_l_english.yml", "l_english:\n KEY_a:0 \"Civilian Government\" # c\n KEY_b: \"Line\\nTwo\"\n"), vec![s("KEY_a", "Civilian Government"), s("KEY_b", "Line\nTwo")]);
        assert_eq!(one("resource/localization/dota_english.txt", "\"lang\"\n{\n\t\"Language\"\t\"English\"\n\t\"a_key\"\t\t\"Hello there\"\n\t\"b_key\" \"Second line\"\n\t\"c\" \"Third one\"\n}\n"), vec![s("Language", "English"), s("a_key", "Hello there"), s("b_key", "Second line"), s("c", "Third one")]);
        assert_eq!(one("Text/en/Help.en.sjson", "{\n Texts = [\n {\n  Id = \"Sword\"\n  DisplayName = \"Stygian Blade\"\n  Description = \"A sharp \\\"thing\\\".\"\n  Speaker = \"NPC_Zeus_01\"\n }\n ]\n}\n"), vec![s("Sword.DisplayName", "Stygian Blade"), s("Sword.Description", "A sharp \"thing\".")]);
        assert_eq!(one("locales/en-US.json", "{\n  \"ui.start\": \"Start game\",\n  \"ui.count\": 3,\n  \"ui.quit\": \"Quit\"\n}\n"), vec![s("ui.start", "Start game"), s("ui.quit", "Quit")]);
        assert_eq!(one("Languages/English/Keyed/Menu.xml", "<LanguageData>\n  <Start>New colony &amp; more</Start>\n  <entry name=\"Quit\" value=\"Quit to OS\"/>\n  <Start>Again here</Start>\n</LanguageData>\n"), vec![s("Start", "New colony & more"), s("Quit", "Quit to OS"), s("Start#2", "Again here")]);
    }

    #[test]
    fn picks_english_files_only() {
        for yes in ["bmgame/localization/int/menus.int", "localisation/english/core_l_english.yml", "data/base/locale/en/base.cfg", "content/game/text/en/helptext.en.sjson", "locales/en-us.json", "game/dota/resource/localization/dota_english.txt", "data/core/languages/english/keyed/menu.xml"] {
            assert!(is_english_file(yes), "{yes}");
        }
        for no in ["bmgame/localization/fra/menus.fra", "localisation/french/core_l_french.yml", "data/base/locale/de/base.cfg", "content/game/text/fr/helptext.fr.sjson", "cef/locales/en-us.json", "engine/localization/int/core.int", "config/settings.ini", "easyanticheat/localization/en.cfg", "data/items/en/list.cfg"] {
            assert!(!is_english_file(no), "{no}");
        }
    }

    #[test]
    fn writes_back_in_place_keeping_encoding() {
        let dir = std::env::temp_dir().join(format!("gentrans-plain-{}", std::process::id()));
        let loc = dir.join("Game/Localization/INT");
        std::fs::create_dir_all(&loc).unwrap();
        let original = encode("[Menu]\r\nStart=New Game\r\nIcon=UI_Icons.Start\r\nQuit=\"Quit now\"\r\nHelp=Press A\r\nBack=Go back\r\nMore=More options\r\n", Enc::Utf16Le);
        std::fs::write(loc.join("Menus.int"), &original).unwrap();
        let d = detect(&dir, "Game").unwrap();
        assert_eq!((d.kind, d.marker.as_str()), (EngineKind::Plain, "Game/Localization/INT/Menus.int"));
        let mut units = extract(&dir).unwrap();
        assert_eq!(units.len(), 5);
        units[0].dst = "Chơi mới".into();
        units[1].dst = "Thoát \"ngay\"\nnhé".into();
        let p = Project { id: "g".into(), name: "Game".into(), kind: EngineKind::Plain, root: dir.clone(), prefix: String::new(), marker: d.marker, notes: vec![], units, replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        let files = build(&p).unwrap();
        assert_eq!(files.len(), 1);
        let (text, enc) = decode(&files[0].data).unwrap();
        assert_eq!(enc, Enc::Utf16Le);
        assert_eq!(text, "[Menu]\r\nStart=Chơi mới\r\nIcon=UI_Icons.Start\r\nQuit=\"Thoát \\\"ngay\\\"\\nnhé\"\r\nHelp=Press A\r\nBack=Go back\r\nMore=More options\r\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
