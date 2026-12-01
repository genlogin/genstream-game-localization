//! Đọc thẳng file dữ liệu của game Unity (`resources.assets`, `sharedassets*.assets`...) để lấy chữ mà không cần
//! chơi tới đâu thu tới đó. Chỉ đọc, không sửa file nào của game: bản dịch vẫn được nạp lúc chạy qua XUnity.
//!
//! Hiện đọc được chữ nằm trong TextAsset ở các dạng:
//! - bảng XML `<entry name="KHOÁ">chữ</entry>` (kiểu Team Cherry và nhiều game tự làm bảng ngôn ngữ),
//! - JSON phẳng `{"khoá": "chữ"}`,
//! - hai dạng trên được mã base64, hoặc base64 + AES-ECB với khoá là một chuỗi nằm ngay trong file dll của game
//!   (Studio dò khoá trong `Managed/*.dll` của chính game đó, không mang sẵn khoá của game nào).
//!
//! Chưa đọc: gói `data.unity3d`/AssetBundle (UnityFS), bảng của I2 Localization và Unity Localization.

use aes::cipher::{generic_array::GenericArray, BlockDecrypt, KeyInit};
use base64::Engine;
use regex::Regex;
use std::path::Path;
use std::sync::OnceLock;

const CLASS_TEXT_ASSET: i32 = 49;
/// File lớn hơn mức này thì bỏ qua (tránh nuốt hết RAM với game rất lớn)
const MAX_FILE: u64 = 1 << 30;

/// Một bảng chữ đọc được từ file dữ liệu
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// Tên TextAsset, vd. `EN_Elderbug`
    pub name: String,
    /// (khoá, chữ) theo thứ tự trong bảng
    pub entries: Vec<(String, String)>,
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
    be: bool,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.p..self.p.checked_add(n)?)?;
        self.p += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    fn u16(&mut self) -> Option<u16> {
        let a: [u8; 2] = self.take(2)?.try_into().ok()?;
        Some(if self.be { u16::from_be_bytes(a) } else { u16::from_le_bytes(a) })
    }
    fn u32(&mut self) -> Option<u32> {
        let a: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(if self.be { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) })
    }
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
    fn u64(&mut self) -> Option<u64> {
        let a: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(if self.be { u64::from_be_bytes(a) } else { u64::from_le_bytes(a) })
    }
    fn cstr(&mut self) -> Option<()> {
        let n = self.b.get(self.p..)?.iter().position(|&c| c == 0)?;
        self.p += n + 1;
        Some(())
    }
    fn align4(&mut self) {
        self.p = (self.p + 3) & !3;
    }
}

/// Vị trí các object của một lớp trong file SerializedFile của Unity: (bắt đầu, độ dài)
pub(super) fn objects_of(b: &[u8], class: i32) -> Option<Vec<(usize, usize)>> {
    let mut r = Rd { b, p: 0, be: true };
    let _meta = r.u32()?;
    let _size = r.u32()?;
    let ver = r.u32()?;
    let mut data_off = r.u32()? as u64;
    if !(9..=40).contains(&ver) {
        return None;
    }
    let endian = r.u8()?;
    r.take(3)?;
    if ver >= 22 {
        let _meta = r.u32()?;
        let _size = r.u64()?;
        data_off = r.u64()?;
        r.u64()?;
    }
    r.be = endian != 0;
    r.cstr()?; // phiên bản Unity
    r.i32()?; // nền tảng
    let type_tree = if ver >= 13 { r.u8()? != 0 } else { false };
    let n_types = r.i32()?;
    if !(0..=100_000).contains(&n_types) {
        return None;
    }
    let mut classes = Vec::with_capacity(n_types as usize);
    for _ in 0..n_types {
        let class_id = r.i32()?;
        if ver >= 16 {
            r.u8()?;
        }
        if ver >= 17 {
            r.u16()?;
        }
        if ver >= 13 {
            if (ver < 16 && class_id < 0) || (ver >= 16 && class_id == 114) {
                r.take(16)?;
            }
            r.take(16)?;
        }
        if type_tree {
            if ver < 12 && ver != 10 {
                return None; // cây kiểu dạng cũ (Unity 4 trở về trước): chưa đọc
            }
            let nodes = r.i32()? as usize;
            let strings = r.i32()? as usize;
            r.take(nodes.checked_mul(if ver >= 19 { 32 } else { 24 })?)?;
            r.take(strings)?;
            if ver >= 21 {
                let deps = r.i32()? as usize;
                r.take(deps.checked_mul(4)?)?;
            }
        }
        classes.push(class_id);
    }
    if (7..14).contains(&ver) {
        r.i32()?;
    }
    let n_obj = r.i32()?;
    if !(0..=20_000_000).contains(&n_obj) {
        return None;
    }
    let mut out = Vec::new();
    for _ in 0..n_obj {
        if ver >= 14 {
            r.align4();
            r.u64()?;
        } else {
            r.u32()?;
        }
        let start = if ver >= 22 { r.u64()? } else { r.u32()? as u64 } + data_off;
        let size = r.u32()? as usize;
        let type_id = r.i32()?;
        let class_id = if ver < 16 { r.u16()? as i32 } else { *classes.get(type_id as usize)? };
        if ver < 11 {
            r.u16()?;
        }
        if (11..17).contains(&ver) {
            r.u16()?;
        }
        if ver == 15 || ver == 16 {
            r.u8()?;
        }
        let start = usize::try_from(start).ok()?;
        if class_id == class && start.checked_add(size)? <= b.len() {
            out.push((start, size));
        }
    }
    Some(out)
}

/// Mọi TextAsset trong một file dữ liệu Unity: (tên, nội dung)
pub fn text_assets(b: &[u8]) -> Vec<(String, &[u8])> {
    let mut out = Vec::new();
    for (start, size) in objects_of(b, CLASS_TEXT_ASSET).unwrap_or_default() {
        let mut r = Rd { b: &b[start..start + size], p: 0, be: false };
        let Some(name) = r.u32().and_then(|n| r.take(n as usize)) else { continue };
        r.align4();
        let Some(body) = r.u32().and_then(|n| r.take(n as usize)) else { continue };
        if let Ok(name) = std::str::from_utf8(name) {
            out.push((name.to_string(), body));
        }
    }
    out
}

/// Chuỗi ASCII dài đúng 16, 24 hoặc 32 ký tự trong file dll .NET (chuỗi trong mã được lưu UTF-16): ứng viên khoá AES
pub fn key_candidates(dll: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for shift in 0..2 {
        let mut run: Vec<u8> = Vec::new();
        let mut flush = |run: &mut Vec<u8>| {
            if matches!(run.len(), 16 | 24 | 32) && !out.contains(run) {
                out.push(run.clone());
            }
            run.clear();
        };
        for pair in dll.get(shift..).unwrap_or_default().chunks_exact(2) {
            if pair[1] == 0 && (0x21..0x7f).contains(&pair[0]) {
                run.push(pair[0]);
            } else {
                flush(&mut run);
            }
        }
        flush(&mut run);
    }
    out
}

fn aes_ecb(key: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if data.is_empty() || data.len() % 16 != 0 {
        return None;
    }
    let mut out = data.to_vec();
    macro_rules! run {
        ($c:ty) => {{
            let c = <$c>::new_from_slice(key).ok()?;
            for blk in out.chunks_exact_mut(16) {
                c.decrypt_block(GenericArray::from_mut_slice(blk));
            }
        }};
    }
    match key.len() {
        16 => run!(aes::Aes128),
        24 => run!(aes::Aes192),
        32 => run!(aes::Aes256),
        _ => return None,
    }
    // Bỏ phần đệm PKCS7
    let pad = *out.last()? as usize;
    if pad == 0 || pad > 16 || out.len() < pad || out[out.len() - pad..].iter().any(|&x| x as usize != pad) {
        return None;
    }
    out.truncate(out.len() - pad);
    Some(out)
}

fn looks_like_text(b: &[u8]) -> bool {
    let head = &b[..b.len().min(64)];
    !head.is_empty() && head.iter().all(|&c| c == b'\t' || c == b'\n' || c == b'\r' || (0x20..0x7f).contains(&c) || c >= 0x80)
}

/// Bộ giải mã TextAsset của một game: nhớ khoá đã dùng được để không dò lại
pub struct Decoder {
    keys: Vec<Vec<u8>>,
    good: Option<Vec<u8>>,
}

impl Decoder {
    pub fn new(keys: Vec<Vec<u8>>) -> Self {
        Self { keys, good: None }
    }

    /// Khoá trong các file dll của game (bỏ thư viện của Unity và .NET)
    pub fn for_game(managed: &Path) -> Self {
        let mut keys = Vec::new();
        if let Ok(rd) = std::fs::read_dir(managed) {
            let mut dlls: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dll"))).collect();
            dlls.sort();
            for p in dlls {
                let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                if ["unity", "system", "mscorlib", "mono.", "netstandard", "microsoft.", "newtonsoft"].iter().any(|s| n.starts_with(s)) {
                    continue;
                }
                if std::fs::metadata(&p).map(|m| m.len() > 64 << 20).unwrap_or(true) {
                    continue;
                }
                if let Ok(b) = std::fs::read(&p) {
                    for k in key_candidates(&b) {
                        if !keys.contains(&k) {
                            keys.push(k);
                        }
                    }
                }
            }
        }
        Self::new(keys)
    }

    fn decrypt(&mut self, data: &[u8]) -> Option<String> {
        if data.len() < 16 || data.len() % 16 != 0 {
            return None;
        }
        let ok = |k: &[u8]| -> Option<String> {
            // Thử khối đầu trước cho nhanh: khoá sai gần như chắc chắn ra byte rác
            let mut first = data[..16].to_vec();
            match k.len() {
                16 => aes::Aes128::new_from_slice(k).ok()?.decrypt_block(GenericArray::from_mut_slice(&mut first)),
                24 => aes::Aes192::new_from_slice(k).ok()?.decrypt_block(GenericArray::from_mut_slice(&mut first)),
                32 => aes::Aes256::new_from_slice(k).ok()?.decrypt_block(GenericArray::from_mut_slice(&mut first)),
                _ => return None,
            }
            if data.len() > 16 && !looks_like_text(&first) {
                return None;
            }
            String::from_utf8(aes_ecb(k, data)?).ok().filter(|s| looks_like_text(s.as_bytes()))
        };
        if let Some(s) = self.good.clone().and_then(|k| ok(&k)) {
            return Some(s);
        }
        for i in 0..self.keys.len() {
            if let Some(s) = ok(&self.keys[i]) {
                self.good = Some(self.keys[i].clone());
                return Some(s);
            }
        }
        None
    }

    /// Nội dung chữ của một TextAsset: chữ thường, base64 của chữ, hoặc base64 của chữ đã mã AES
    pub fn text(&mut self, body: &[u8]) -> Option<String> {
        let s = std::str::from_utf8(body).ok()?.trim_start_matches('\u{feff}');
        let t = s.trim();
        if t.len() >= 24 && t.len() % 4 == 0 && t.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=') {
            if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(t) {
                if let Some(x) = self.decrypt(&raw) {
                    return Some(x);
                }
                if let Some(x) = String::from_utf8(raw).ok().filter(|x| looks_like_text(x.as_bytes())) {
                    return Some(x);
                }
            }
            return None;
        }
        Some(s.to_string())
    }
}

fn unescape_xml(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"&(#x[0-9A-Fa-f]{1,6}|#[0-9]{1,7}|lt|gt|amp|quot|apos);").unwrap());
    re.replace_all(s, |c: &regex::Captures| {
        let e = &c[1];
        let ch = match e {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if e.starts_with("#x") => u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32),
            _ => e[1..].parse::<u32>().ok().and_then(char::from_u32),
        };
        ch.map(String::from).unwrap_or_else(|| c[0].to_string())
    })
    .into_owned()
}

/// Các cặp (khoá, chữ) trong một TextAsset dạng bảng. Rỗng nếu không phải bảng chữ.
pub fn entries(text: &str) -> Vec<(String, String)> {
    static XML: OnceLock<Regex> = OnceLock::new();
    let t = text.trim_start();
    if t.starts_with('<') {
        let re = XML.get_or_init(|| Regex::new(r#"(?s)<entry\s+name\s*=\s*"([^"]*)"\s*>(.*?)</entry>"#).unwrap());
        return re.captures_iter(t).map(|c| (unescape_xml(&c[1]), unescape_xml(&c[2]))).collect();
    }
    if t.starts_with('{') {
        if let Ok(serde_json::Value::Object(m)) = serde_json::from_str::<serde_json::Value>(t) {
            // Chỉ nhận JSON phẳng toàn chuỗi (bảng ngôn ngữ); JSON cấu hình có số, mảng, object lồng thì bỏ
            if m.len() >= 3 && m.values().all(|v| v.is_string()) {
                return m.into_iter().map(|(k, v)| (k, v.as_str().unwrap_or_default().to_string())).collect();
            }
            // Bảng `{"KHOÁ": ["tiếng Anh", "tiếng Pháp", ...]}`: mỗi khoá một mảng chuỗi dài bằng nhau, một dòng ghi tên
            // các ngôn ngữ (lấy cột English; không thấy thì cột đầu)
            let arrays: Vec<(&String, Vec<&str>)> = m.iter().filter_map(|(k, v)| v.as_array().and_then(|a| a.iter().map(|x| x.as_str()).collect::<Option<Vec<_>>>()).map(|a| (k, a))).collect();
            if arrays.len() >= 3 && arrays.len() * 10 >= m.len() * 9 {
                let width = arrays[0].1.len();
                if width >= 2 && arrays.iter().filter(|a| a.1.len() == width).count() * 10 >= arrays.len() * 9 {
                    let col = arrays.iter().find_map(|(_, a)| a.iter().position(|x| is_english_header(x)).filter(|_| a.iter().filter(|x| super::unity::is_language_name(x)).count() >= 2)).unwrap_or(0);
                    return arrays.into_iter().filter_map(|(k, a)| a.get(col).filter(|s| !s.is_empty()).map(|s| (k.clone(), s.to_string()))).collect();
                }
            }
        }
        return Vec::new();
    }
    // Bảng CSV/TSV có dòng đầu ghi tên ngôn ngữ: cột đầu là khoá, lấy cột English
    let rows = csv_rows(t.trim_start_matches('\u{feff}'));
    if let Some(col) = rows.first().filter(|h| h.len() >= 2).and_then(|h| h.iter().position(|x| is_english_header(x))).filter(|c| *c > 0) {
        return rows.iter().skip(1).filter_map(|r| Some((r.first()?.trim().to_string(), r.get(col)?.replace("\\n", "\n")))).filter(|(k, v)| !k.is_empty() && !v.trim().is_empty()).collect();
    }
    Vec::new()
}

fn is_english_header(s: &str) -> bool {
    ["english", "en", "en-us", "en_us", "english (us)", "english(us)"].contains(&s.trim().to_ascii_lowercase().as_str())
}

/// Tách bảng CSV (ô có thể nằm trong ngoặc kép, chứa dấu phân cách và xuống dòng; `""` là một dấu ngoặc kép).
/// Dấu phân cách đoán theo dòng đầu: tab, phẩy hoặc chấm phẩy.
pub fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or("");
    let sep = ['\t', ',', ';'].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap_or(',');
    if !first.contains(sep) {
        return Vec::new();
    }
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                cell.push('"');
                it.next();
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                if row.iter().any(|x: &String| !x.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                }
                row.clear();
            }
            c => cell.push(c),
        }
    }
    row.push(cell);
    if row.iter().any(|x| !x.is_empty()) {
        rows.push(row);
    }
    rows
}

/// Game có bảng riêng cho từng ngôn ngữ (`EN_Menu`, `FR_Menu`, `ZH_TW_Menu`...): chỉ giữ bảng tiếng Anh.
/// Bảng phụ cùng tên với tiền tố khác (`Word Count_Menu`, `Type_Menu`: số liệu của người làm game) cũng bỏ.
fn keep_source_language(sheets: Vec<Sheet>) -> Vec<Sheet> {
    let en: std::collections::HashSet<String> = sheets.iter().filter_map(|s| s.name.strip_prefix("EN_").map(str::to_string)).collect();
    if en.is_empty() {
        return sheets;
    }
    sheets
        .into_iter()
        .filter(|s| {
            !en.iter().any(|x| {
                s.name.len() > x.len() + 1 && s.name.ends_with(x.as_str()) && {
                    let head = &s.name[..s.name.len() - x.len()];
                    head.ends_with('_') && head != "EN_"
                }
            })
        })
        .collect()
}

/// Các file dữ liệu nên quét trong thư mục `<Game>_Data`
fn data_files(data: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(data) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            if e.path().is_file() && (n.ends_with(".assets") || n == "globalgamemanagers") {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

/// Quét thư mục `<Game>_Data`: mọi bảng chữ đọc được, đã bỏ bảng của ngôn ngữ khác tiếng Anh
pub fn scan(data: &Path) -> Vec<Sheet> {
    let mut dec = Decoder::for_game(&data.join("Managed"));
    let mut sheets: Vec<Sheet> = Vec::new();
    // Bảng của Unity Localization, kèm mã ngôn ngữ của bảng
    let mut tables: Vec<(String, Sheet)> = Vec::new();
    let mut feed = |b: &[u8], sheets: &mut Vec<Sheet>, tables: &mut Vec<(String, Sheet)>| {
        for (name, body) in text_assets(b) {
            let Some(text) = dec.text(body) else { continue };
            let entries = entries(&text);
            if !entries.is_empty() && !sheets.iter().any(|s| s.name == name) {
                sheets.push(Sheet { name, entries });
            }
        }
        for (name, body) in mono_behaviours(b) {
            if let Some((code, entries)) = string_table(body) {
                if !tables.iter().any(|(c, s)| *c == code && s.name == name) {
                    tables.push((code, Sheet { name, entries }));
                }
                continue;
            }
            // Bảng chữ riêng của game, đặt tên theo ngôn ngữ (vd. `AssetItemEnglish` của My Time at Sandrock):
            // lấy mọi chuỗi có chữ trong đó
            if english_named(&name) && !sheets.iter().any(|s| s.name == name) {
                let entries: Vec<(String, String)> = strings_in(body, 1).into_iter().filter(|(_, s)| s.chars().any(char::is_alphabetic) && !s.starts_with("Assets/")).map(|(p, s)| (format!("{p}"), s)).collect();
                if entries.len() >= 50 {
                    sheets.push(Sheet { name, entries });
                }
            }
        }
    };
    for f in data_files(data) {
        if std::fs::metadata(&f).map(|m| m.len() > MAX_FILE).unwrap_or(true) {
            continue;
        }
        let Ok(b) = std::fs::read(&f) else { continue };
        feed(&b, &mut sheets, &mut tables);
    }
    for f in bundle_files(data) {
        for (_, b) in super::unity_bundle::files(&f, MAX_FILE) {
            feed(&b, &mut sheets, &mut tables);
        }
    }
    let mut sheets = keep_source_language(sheets);
    sheets.extend(source_tables(tables));
    for s in loose_sheets(&data.join("StreamingAssets")) {
        if !sheets.iter().any(|x| x.name == s.name) {
            sheets.push(s);
        }
    }
    sheets
}

/// Mã ngôn ngữ kiểu `en`, `en-US`, `zh-Hans`, `pt-BR`
fn is_locale_code(s: &str) -> bool {
    let mut parts = s.split(['-', '_']);
    let first = parts.next().unwrap_or("");
    (2..=3).contains(&first.len()) && first.bytes().all(|c| c.is_ascii_lowercase()) && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_alphanumeric())) && s.len() <= 16
}

/// Bảng chữ của gói Unity Localization (object `StringTable`): mã ngôn ngữ và các cặp (mã mục, chữ).
/// Bố cục: mã ngôn ngữ, con trỏ tới bảng khoá dùng chung (12 byte), rồi các mục, mỗi mục có mã 8 byte đứng ngay
/// trước chuỗi. `body` là phần dữ liệu sau tên object.
pub fn string_table(body: &[u8]) -> Option<(String, Vec<(String, String)>)> {
    let n = u32::from_le_bytes(body.get(..4)?.try_into().ok()?) as usize;
    let code = std::str::from_utf8(body.get(4..4 + n)?).ok()?;
    if !is_locale_code(code) {
        return None;
    }
    let start = ((4 + n + 3) & !3) + 12;
    let rest = body.get(start..)?;
    let entries: Vec<(String, String)> = strings_in(rest, 1)
        .into_iter()
        .filter(|(p, _)| *p >= 8)
        .map(|(p, s)| (format!("{:016x}", u64::from_le_bytes(rest[p - 8..p].try_into().unwrap())), s))
        .collect();
    (!entries.is_empty()).then(|| (code.to_string(), entries))
}

/// Trong các bảng của mọi ngôn ngữ, giữ bảng của ngôn ngữ nguồn: tiếng Anh, không có thì ngôn ngữ có nhiều chữ nhất
fn source_tables(tables: Vec<(String, Sheet)>) -> Vec<Sheet> {
    let mut size: std::collections::BTreeMap<String, usize> = Default::default();
    for (code, s) in &tables {
        *size.entry(code.clone()).or_default() += s.entries.len();
    }
    let english = |c: &str| c == "en" || c.starts_with("en-") || c.starts_with("en_");
    let pick: Option<String> = ["en", "en-US"].iter().find(|c| size.contains_key(**c)).map(|c| c.to_string()).or_else(|| size.keys().find(|c| english(c)).cloned()).or_else(|| size.iter().max_by_key(|(_, n)| **n).map(|(c, _)| c.clone()));
    let Some(pick) = pick else { return vec![] };
    tables.into_iter().filter(|(c, _)| *c == pick).map(|(_, s)| s).collect()
}

/// Các gói UnityFS của game đáng quét: `data.unity3d` và các gói trong StreamingAssets. Game có gói mang tên bảng chữ
/// (localization, string-tables, lang, text, dialog) thì chỉ quét các gói đó; không thì quét mọi gói, nhỏ trước, trong
/// một giới hạn tổng dung lượng để không treo với game hàng chục GB.
fn bundle_files(data: &Path) -> Vec<std::path::PathBuf> {
    const MAX_ONE: u64 = 400 << 20;
    const MAX_TOTAL: u64 = 2 << 30;
    let mut out = Vec::new();
    let main = data.join("data.unity3d");
    if main.is_file() {
        out.push(main);
    }
    let sa = data.join("StreamingAssets");
    let mut all: Vec<(u64, String)> = Vec::new();
    fn go(base: &Path, dir: &Path, depth: usize, out: &mut Vec<(u64, String)>) {
        if depth > 8 || out.len() > 200_000 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                go(base, &p, depth + 1, out);
            } else if let (Ok(m), Ok(rel)) = (e.metadata(), p.strip_prefix(base)) {
                let low = rel.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
                let ext = low.rsplit('/').next().and_then(|n| n.rsplit_once('.')).map(|x| x.1).unwrap_or("");
                if m.len() > 64 && ["", "bundle", "unity3d", "ab", "assetbundle", "uab"].contains(&ext) {
                    out.push((m.len(), low));
                }
            }
        }
    }
    go(&sa, &sa, 0, &mut all);
    let hinted = |n: &str| ["locali", "string-table", "stringtable", "lang", "text", "dialog", "subtitle", "i18n", "translat"].iter().any(|h| n.contains(h));
    let english = |n: &str| ["english", "(en)", "(en-", "_en.", "_en_", "-en."].iter().any(|h| n.contains(h));
    let other_lang = |n: &str| n.contains("string-tables-") && !english(n);
    let mut pick: Vec<&(u64, String)> = all.iter().filter(|(_, n)| hinted(n) && !other_lang(n)).collect();
    if pick.is_empty() {
        pick = all.iter().collect();
    }
    pick.sort();
    let mut total = 0u64;
    for (size, rel) in pick {
        if *size > MAX_ONE || total + size > MAX_TOTAL {
            continue;
        }
        let p = sa.join(rel);
        if super::unity_bundle::is_bundle(&p) {
            total += size;
            out.push(p);
        }
    }
    out
}

/// Bảng chữ để rời trong StreamingAssets (không đóng gói): file `.json` phẳng (cho phép chú thích `//`) và `.tsv`/`.csv`
/// hai cột khoá, chữ. Chỉ nhận file nằm ở chỗ có tên gợi ý là bảng ngôn ngữ; thư mục có file theo từng ngôn ngữ
/// (`English.json`, `Russian.json`) thì chỉ lấy bản tiếng Anh.
fn loose_sheets(sa: &Path) -> Vec<Sheet> {
    let files: Vec<String> = crate::loc::walk(sa, &["json", "tsv", "csv"]);
    let hinted = |n: &str| ["locali", "lang", "i18n", "translat", "strings", "dialog", "subtitle"].iter().any(|h| n.contains(h));
    let stem = |f: &str| f.rsplit('/').next().unwrap_or("").rsplit_once('.').map(|x| x.0.to_ascii_lowercase()).unwrap_or_default();
    let dir = |f: &str| f.rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default();
    let english = |s: &str| ["english", "en", "en-us", "en_us", "eng", "en-gb"].contains(&s);
    let mut out = Vec::new();
    for f in &files {
        let low = f.to_ascii_lowercase();
        if !hinted(&low) || low.starts_with("aa/") || low.contains("catalog") || low.contains("soundbank") {
            continue;
        }
        let s = stem(f);
        // Thư mục có file tiếng Anh (English.json, en.json) thì các file còn lại trong đó là của ngôn ngữ khác
        if !english(&s) && files.iter().any(|g| dir(g) == dir(f) && english(&stem(g))) {
            continue;
        }
        if std::fs::metadata(sa.join(f)).map(|m| m.len() > 64 << 20).unwrap_or(true) {
            continue;
        }
        let Ok(raw) = std::fs::read(sa.join(f)) else { continue };
        let text = String::from_utf8_lossy(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw)).to_string();
        let entries = if low.ends_with(".json") { loose_json(&text) } else { loose_table(&text, if low.ends_with(".tsv") { '\t' } else { ',' }) };
        if entries.len() >= 3 {
            out.push(Sheet { name: f.clone(), entries });
        }
    }
    out
}

/// JSON phẳng `{"khoá": "chữ"}`, cho phép dòng chú thích `//` và dấu phẩy thừa
fn loose_json(text: &str) -> Vec<(String, String)> {
    let clean: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    static TRAILING: OnceLock<Regex> = OnceLock::new();
    // Ký tự xuống dòng, tab viết thẳng trong chuỗi (sai chuẩn JSON nhưng nhiều game dùng): đổi sang dạng thoát
    let mut fixed = String::with_capacity(clean.len());
    let (mut inside, mut escaped) = (false, false);
    for c in clean.chars() {
        match c {
            '\n' if inside => fixed.push_str("\\n"),
            '\t' if inside => fixed.push_str("\\t"),
            '\r' if inside => {}
            c => {
                if inside && !escaped && c == '\\' {
                    escaped = true;
                } else {
                    if c == '"' && !escaped {
                        inside = !inside;
                    }
                    escaped = false;
                }
                fixed.push(c);
            }
        }
    }
    let clean = TRAILING.get_or_init(|| Regex::new(r",(\s*[}\]])").unwrap()).replace_all(&fixed, "$1");
    match serde_json::from_str::<serde_json::Value>(&clean) {
        Ok(serde_json::Value::Object(m)) if m.len() >= 3 && m.values().filter(|v| v.is_string()).count() * 10 >= m.len() * 9 => m.into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect(),
        Ok(_) => Vec::new(),
        // File không đúng chuẩn JSON (vd. có ký tự xuống dòng thật trong chuỗi): đọc từng dòng "khoá": "chữ"
        Err(_) => {
            static LINE: OnceLock<Regex> = OnceLock::new();
            let re = LINE.get_or_init(|| Regex::new(r#"^\s*"((?:[^"\\]|\\.)*)"\s*:\s*("(?:[^"\\]|\\.)*")\s*,?\s*$"#).unwrap());
            let lines: Vec<&str> = clean.lines().filter(|l| !matches!(l.trim(), "" | "{" | "}")).collect();
            let got: Vec<(String, String)> = lines.iter().filter_map(|l| re.captures(l)).filter_map(|c| Some((c[1].to_string(), serde_json::from_str::<String>(&c[2]).ok().or_else(|| serde_json::from_str::<String>(&c[2].replace('\t', "\\t")).ok())?))).collect();
            if got.len() >= 3 && got.len() * 10 >= lines.len() * 8 {
                got
            } else {
                Vec::new()
            }
        }
    }
}

/// Bảng hai cột khoá, chữ; hoặc bảng nhiều cột có dòng đầu ghi tên ngôn ngữ (lấy cột tiếng Anh)
fn loose_table(text: &str, sep: char) -> Vec<(String, String)> {
    let rows: Vec<Vec<&str>> = text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.split(sep).collect()).collect();
    let Some(head) = rows.first() else { return vec![] };
    let col = head.iter().position(|h| ["english", "en", "en-us", "en_us"].contains(&h.trim().trim_matches('"').to_ascii_lowercase().as_str()));
    let (col, skip) = match col {
        Some(c) if c > 0 => (c, 1),
        _ if rows.iter().all(|r| r.len() == 2) => (1, 0),
        _ => return vec![],
    };
    rows.iter().skip(skip).filter_map(|r| Some((r.first()?.trim().to_string(), r.get(col)?.trim().trim_matches('"').replace("\\n", "\n")))).filter(|(k, v)| !k.is_empty() && !v.is_empty()).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use aes::cipher::BlockEncrypt;

    /// Dựng một file SerializedFile bản 22 (Unity 2020 trở lên), không có cây kiểu, chứa các TextAsset cho trước
    pub(crate) fn fake_assets(items: &[(&str, &[u8])]) -> Vec<u8> {
        let mut meta = Vec::new();
        meta.extend_from_slice(b"6000.0.61f1\0");
        meta.extend_from_slice(&19i32.to_le_bytes());
        meta.push(0); // không có cây kiểu
        meta.extend_from_slice(&2i32.to_le_bytes());
        for class in [114i32, 49] {
            meta.extend_from_slice(&class.to_le_bytes());
            meta.push(0);
            meta.extend_from_slice(&(-1i16).to_le_bytes());
            if class == 114 {
                meta.extend_from_slice(&[0; 16]);
            }
            meta.extend_from_slice(&[0; 16]);
        }
        let mut data = Vec::new();
        let mut table = Vec::new();
        for (i, (name, body)) in items.iter().enumerate() {
            while data.len() % 8 != 0 {
                data.push(0);
            }
            let start = data.len();
            data.extend_from_slice(&(name.len() as u32).to_le_bytes());
            data.extend_from_slice(name.as_bytes());
            while data.len() % 4 != 0 {
                data.push(0);
            }
            data.extend_from_slice(&(body.len() as u32).to_le_bytes());
            data.extend_from_slice(body);
            table.push((i as u64 + 1, start as u64, (data.len() - start) as u32));
        }
        meta.extend_from_slice(&(items.len() as i32).to_le_bytes());
        for (id, start, size) in table {
            while (48 + meta.len()) % 4 != 0 {
                meta.push(0);
            }
            meta.extend_from_slice(&id.to_le_bytes());
            meta.extend_from_slice(&start.to_le_bytes());
            meta.extend_from_slice(&size.to_le_bytes());
            meta.extend_from_slice(&1i32.to_le_bytes()); // kiểu thứ 1 = TextAsset
        }
        let data_off = (48 + meta.len() + 15) / 16 * 16;
        let mut f = Vec::new();
        f.extend_from_slice(&[0; 8]);
        f.extend_from_slice(&22u32.to_be_bytes());
        f.extend_from_slice(&[0; 4]);
        f.extend_from_slice(&[0, 0, 0, 0]); // little endian
        f.extend_from_slice(&(meta.len() as u32).to_be_bytes());
        f.extend_from_slice(&((data_off + data.len()) as u64).to_be_bytes());
        f.extend_from_slice(&(data_off as u64).to_be_bytes());
        f.extend_from_slice(&[0; 8]);
        f.extend_from_slice(&meta);
        f.resize(data_off, 0);
        f.extend_from_slice(&data);
        f
    }

    pub(crate) fn encrypt(key: &[u8], plain: &str) -> Vec<u8> {
        let mut b = plain.as_bytes().to_vec();
        let pad = 16 - b.len() % 16;
        b.extend(std::iter::repeat(pad as u8).take(pad));
        let c = aes::Aes256::new_from_slice(key).unwrap();
        for blk in b.chunks_exact_mut(16) {
            c.encrypt_block(GenericArray::from_mut_slice(blk));
        }
        base64::engine::general_purpose::STANDARD.encode(b).into_bytes()
    }

    pub(crate) fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect()
    }

    #[test]
    fn reads_plain_and_encrypted_sheets() {
        let key = b"0123456789abcdefGHIJKLMNOPQRSTUV";
        let xml = "<entries>\n<entry name=\"HELLO\">Hi &amp; welcome&lt;page&gt;It&#8217;s late.</entry>\n<entry name=\"EMPTY\"></entry>\n</entries>";
        let enc = encrypt(key, xml);
        let fr = encrypt(key, "<entries><entry name=\"HELLO\">Salut</entry></entries>");
        let b64 = base64::engine::general_purpose::STANDARD.encode("{\"a\":\"One\",\"b\":\"Two\",\"c\":\"Three\"}");
        let f = fake_assets(&[("EN_Talk", &enc), ("FR_Talk", &fr), ("ZH_TW_Talk", &fr), ("Word Count_Talk", &fr), ("Menu", b"<entries><entry name=\"START\">Start Game</entry></entries>"), ("Flat", b64.as_bytes()), ("config", b"{\"speed\": 3}"), ("notes", b"just some text")]);
        let names: Vec<String> = text_assets(&f).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["EN_Talk", "FR_Talk", "ZH_TW_Talk", "Word Count_Talk", "Menu", "Flat", "config", "notes"]);

        // Khoá nằm giữa các chuỗi khác trong dll; chuỗi dài 32 nhưng sai thì bị loại
        let mut dll = b"MZ junk".to_vec();
        dll.extend(utf16("short"));
        dll.push(1);
        dll.push(7);
        dll.extend(utf16("AnotherStringOfThirtyTwoChars!!!"));
        dll.extend_from_slice(&[0, 0, 9, 9]);
        dll.extend(utf16(std::str::from_utf8(key).unwrap()));
        dll.extend_from_slice(&[0, 0]);
        let keys = key_candidates(&dll);
        assert!(keys.contains(&key.to_vec()) && keys.len() >= 2);

        let dir = std::env::temp_dir().join(format!("gentrans-uassets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Managed")).unwrap();
        std::fs::write(dir.join("Managed/Game.Shared.dll"), &dll).unwrap();
        std::fs::write(dir.join("Managed/UnityEngine.dll"), utf16("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz")).unwrap();
        std::fs::write(dir.join("resources.assets"), &f).unwrap();
        std::fs::write(dir.join("sharedassets0.assets"), b"not a unity file").unwrap();
        let sheets = scan(&dir);
        let names: Vec<&str> = sheets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["EN_Talk", "Menu", "Flat"]);
        assert_eq!(sheets[0].entries, vec![("HELLO".to_string(), "Hi & welcome<page>It\u{2019}s late.".to_string()), ("EMPTY".to_string(), String::new())]);
        assert_eq!(sheets[2].entries.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);

        // Không có khoá đúng: bảng mã hoá bị bỏ qua, không ra chữ rác
        let mut d = Decoder::new(vec![b"AnotherStringOfThirtyTwoChars!!!".to_vec()]);
        assert!(d.text(&enc).is_none());
        assert_eq!(d.text(b"\xef\xbb\xbfplain").as_deref(), Some("plain"));
        assert!(objects_of(b"short", 49).is_none() && text_assets(&[0u8; 64]).is_empty());
    }
}

/// Mọi MonoBehaviour (và ScriptableObject) trong một file dữ liệu Unity: (tên, phần dữ liệu sau tên)
pub fn mono_behaviours(b: &[u8]) -> Vec<(String, &[u8])> {
    let mut out = Vec::new();
    for (start, size) in objects_of(b, 114).unwrap_or_default() {
        let o = &b[start..start + size];
        // m_GameObject (12 byte), m_Enabled (1 + 3 đệm), m_Script (12 byte), rồi m_Name
        let mut r = Rd { b: o, p: 28, be: false };
        let Some(name) = r.u32().filter(|n| *n < 512).and_then(|n| r.take(n as usize)) else { continue };
        r.align4();
        if let Ok(name) = std::str::from_utf8(name) {
            out.push((name.to_string(), &o[r.p..]));
        }
    }
    out
}

/// Các chuỗi có độ dài đứng trước (cách Unity ghi chuỗi) trong một khối dữ liệu: (vị trí, chuỗi). Chỉ nhận chuỗi UTF-8
/// hợp lệ, không có ký tự điều khiển lạ, và đứng ở vị trí chia hết cho 4.
pub fn strings_in(o: &[u8], min_len: usize) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 4 <= o.len() {
        let n = u32::from_le_bytes(o[p..p + 4].try_into().unwrap()) as usize;
        if n >= min_len && n <= 1 << 20 && p + 4 + n <= o.len() {
            if let Ok(s) = std::str::from_utf8(&o[p + 4..p + 4 + n]) {
                if !s.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
                    out.push((p, s.to_string()));
                    p = (p + 4 + n + 3) & !3;
                    continue;
                }
            }
        }
        p += 4;
    }
    out
}

#[cfg(test)]
mod explore {
    use super::*;

    /// Xem bên trong file dữ liệu hoặc gói của một game: `GENTRANS_UNITY_FILES=a;b;c [GENTRANS_UNITY_GREP=chuỗi]`
    #[test]
    fn real_files() {
        let Ok(list) = std::env::var("GENTRANS_UNITY_FILES") else { return };
        let grep = std::env::var("GENTRANS_UNITY_GREP").unwrap_or_default().to_lowercase();
        for f in list.split(';').filter(|s| !s.is_empty()) {
            let p = Path::new(f);
            let inner: Vec<(String, Vec<u8>)> = if crate::loc::unity_bundle::is_bundle(p) { crate::loc::unity_bundle::files(p, 1 << 30) } else { vec![(f.to_string(), std::fs::read(p).unwrap_or_default())] };
            println!("FILE {f}: {} file bên trong", inner.len());
            for (name, b) in &inner {
                let (ta, mb) = (text_assets(b), mono_behaviours(b));
                println!("  {name}: {} byte, {} TextAsset, {} MonoBehaviour", b.len(), ta.len(), mb.len());
                for (n, body) in ta.iter().filter(|t| grep.is_empty() || t.0.to_lowercase().contains(&grep)).take(12) {
                    println!("    T {n} ({}): {:?}", body.len(), String::from_utf8_lossy(&body[..body.len().min(100)]));
                }
                let mut big: Vec<&(String, &[u8])> = mb.iter().filter(|t| grep.is_empty() || t.0.to_lowercase().contains(&grep)).collect();
                big.sort_by_key(|m| std::cmp::Reverse(m.1.len()));
                for (n, body) in big.into_iter().take(8) {
                    let ss = strings_in(body, 2);
                    println!("    M {n} ({} byte, {} chuỗi): {:?}", body.len(), ss.len(), ss.iter().take(14).map(|s| (s.0, s.1.chars().take(40).collect::<String>())).collect::<Vec<_>>());
                    println!("      hex {}", body.iter().take(96).map(|x| format!("{x:02x}")).collect::<String>());
                }
            }
        }
    }
}

/// Chuỗi trông như câu chữ cho người đọc (không phải tên file, tên lớp, mã định danh)
pub fn natural(s: &str) -> bool {
    let t = s.trim();
    let n = t.chars().count();
    if !(4..=4000).contains(&n) || !t.contains(' ') {
        return false;
    }
    let first = t.chars().next().unwrap_or(' ');
    if !(first.is_alphabetic() || matches!(first, '"' | '\'' | '<' | '[' | '(' | '{' | '.' | '¡' | '¿') || first.is_ascii_digit()) {
        return false;
    }
    const JUNK: &[&str] = &["UnityEngine", "Assets/", "Version=", "PublicKeyToken", ".prefab", ".unity", ".png", ".asset", "System.", "Assembly-CSharp", "://", "\\", "GUID", "_MainTex", "Hidden/", "Shader ", "Packages/", ".cs", "0x", "{fileID"];
    if JUNK.iter().any(|j| t.contains(j)) {
        return false;
    }
    let letters = t.chars().filter(|c| c.is_alphabetic()).count();
    let odd = t.chars().filter(|c| !(c.is_alphanumeric() || c.is_whitespace() || ".,!?'\"-:;()[]{}<>/=#%&+*…’“”–—$".contains(*c))).count();
    let words = t.split_whitespace().count();
    // Ít nhất hai từ có chữ thường (tên object kiểu "Left Stick X" hay "Axis 10" bị loại bớt nhờ đòi có từ dài)
    let lower_words = t.split_whitespace().filter(|w| w.chars().filter(|c| c.is_lowercase()).count() >= 2).count();
    // Phần gom dự phòng chỉ lấy câu tiếng Anh: bảng nhiều ngôn ngữ kiểu riêng của game thường trộn mọi thứ tiếng vào
    // một object, và tên tay cầm, tên vật thể ("Blue Button 16") thì không có từ nối nào
    const COMMON: &[&str] = &["the", "you", "your", "and", "this", "that", "with", "are", "not", "can", "will", "have", "from", "to", "for", "it", "is", "of", "be", "was", "my", "me", "we", "what", "don't", "i'm", "it's", "all", "no", "yes"];
    let english = t.chars().all(|c| c.is_ascii() || "…’‘“”–—\u{a0}".contains(c)) && t.split(|c: char| !(c.is_ascii_alphabetic() || c == '\'')).any(|w| COMMON.contains(&w.to_ascii_lowercase().as_str()));
    english && letters * 10 >= n * 6 && odd * 20 <= n && words >= 2 && lower_words >= 2 && !t.split_whitespace().all(|w| w.contains('_') || w.contains('.'))
}

/// Dự phòng cho game không có bảng ngôn ngữ (game chỉ có tiếng Anh, chữ viết thẳng trong cảnh và trong dữ liệu):
/// gom những chuỗi trông như câu chữ trong mọi MonoBehaviour của một file. Chỉ dùng để dịch trước; phần còn thiếu vẫn
/// được thu lúc chơi.
pub fn harvest(file: &str, b: &[u8]) -> Option<Sheet> {
    let mut seen = std::collections::HashSet::new();
    let mut entries = Vec::new();
    for (i, (name, body)) in mono_behaviours(b).into_iter().enumerate() {
        for (p, s) in strings_in(body, 4) {
            if natural(&s) && seen.insert(s.clone()) {
                entries.push((format!("{name}#{i}.{p}"), s));
            }
        }
    }
    (!entries.is_empty()).then(|| Sheet { name: format!("Chữ trong {file}"), entries })
}

/// Mọi file dữ liệu để gom chữ dự phòng: cả các file cảnh `level*`
fn harvest_files(data: &Path) -> Vec<std::path::PathBuf> {
    let mut out: Vec<(u64, std::path::PathBuf)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(data) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            let len = e.metadata().map(|m| m.len()).unwrap_or(0);
            if e.path().is_file() && len <= MAX_FILE && (n.ends_with(".assets") || n == "globalgamemanagers" || (n.starts_with("level") && !n.contains('.'))) {
                out.push((len, e.path()));
            }
        }
    }
    out.sort();
    // Giới hạn tổng dung lượng đọc để không treo với game rất lớn
    let mut total = 0u64;
    out.into_iter().filter(|(len, _)| { total += len; total <= 3 << 30 }).map(|x| x.1).collect()
}

/// Gom chữ dự phòng cho cả game (xem `harvest`)
pub fn scan_harvest(data: &Path) -> Vec<Sheet> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |name: &str, b: &[u8], out: &mut Vec<Sheet>| {
        if let Some(mut s) = harvest(name, b) {
            s.entries.retain(|(_, t)| seen.insert(t.clone()));
            if !s.entries.is_empty() {
                out.push(s);
            }
        }
    };
    for f in harvest_files(data) {
        let Ok(b) = std::fs::read(&f) else { continue };
        add(&f.file_name().unwrap_or_default().to_string_lossy(), &b, &mut out);
    }
    let main = data.join("data.unity3d");
    if main.is_file() {
        for (name, b) in super::unity_bundle::files(&main, MAX_FILE) {
            add(&name, &b, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod more_tests {
    use super::*;

    #[test]
    fn csv_and_json_array_tables() {
        let csv = "\u{feff}\"\",\"English\",\"Swedish\"\n\"menu_start\",\"Start, now\",\"Starta\"\nline2,\"He said \"\"hi\"\"\nthere\",x\n";
        assert_eq!(entries(csv), vec![("menu_start".to_string(), "Start, now".to_string()), ("line2".to_string(), "He said \"hi\"\nthere".to_string())]);
        let json = r#"{"CURRENT_LANGUAGE":["Français","English","Deutsch"],"A":["Oui","Yes","Ja"],"B":["Non","No","Nein"]}"#;
        let mut got = entries(json);
        got.sort();
        assert_eq!(got, vec![("A".to_string(), "Yes".to_string()), ("B".to_string(), "No".to_string()), ("CURRENT_LANGUAGE".to_string(), "English".to_string())]);
        assert!(entries("a,b\n1,2\n").is_empty());
    }

    #[test]
    fn string_table_and_natural_text() {
        let mut body = Vec::new();
        let put = |b: &mut Vec<u8>, s: &str| {
            b.extend_from_slice(&(s.len() as u32).to_le_bytes());
            b.extend_from_slice(s.as_bytes());
            while b.len() % 4 != 0 {
                b.push(0);
            }
        };
        put(&mut body, "en-US");
        body.extend_from_slice(&[2, 0, 0, 0, 9, 9, 9, 9, 9, 9, 9, 9]);
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&2u32.to_le_bytes());
        for (id, s) in [(7u64, "New Game"), (8, "Quit")] {
            body.extend_from_slice(&id.to_le_bytes());
            put(&mut body, s);
            body.extend_from_slice(&0u32.to_le_bytes());
        }
        let (code, e) = string_table(&body).unwrap();
        assert_eq!(code, "en-US");
        assert_eq!(e, vec![("0000000000000007".to_string(), "New Game".to_string()), ("0000000000000008".to_string(), "Quit".to_string())]);
        assert!(string_table(b"\x05\0\0\0Hello\0\0\0").is_none());
        assert!(natural("Hey dumbass, maybe don't leave your stuff here."));
        for junk in ["Assets/8_SCENES/Generated/Level_0.unity", "UnityEngine.Rendering.DebugUI+Value, Unity", "unity-base-slider__dragger", "Axis 10", "d74a350e-fe8b-4e9e-bbcd-efff16d34115"] {
            assert!(!natural(junk), "{junk}");
        }
    }
}

#[cfg(test)]
mod sheets_dump {
    /// Liệt kê các bảng chữ đọc được của một game: `GENTRANS_UNITY_DATA=<thư mục _Data>`
    #[test]
    fn real_sheets() {
        let Ok(d) = std::env::var("GENTRANS_UNITY_DATA") else { return };
        let mut sheets = super::scan(std::path::Path::new(&d));
        let n: usize = sheets.iter().map(|s| s.entries.len()).sum();
        if n < 100 {
            sheets.extend(super::scan_harvest(std::path::Path::new(&d)));
        }
        sheets.sort_by_key(|s| std::cmp::Reverse(s.entries.len()));
        for s in sheets.iter().take(8) {
            println!("SHEET {} ({}): {:?}", s.name, s.entries.len(), s.entries.iter().step_by((s.entries.len() / 5).max(1)).take(5).map(|e| e.1.chars().take(50).collect::<String>()).collect::<Vec<_>>());
        }
    }
}

#[cfg(test)]
mod loose_dump {
    /// Thử đọc một file chữ để rời: `GENTRANS_LOOSE=<file .json>`
    #[test]
    fn real_loose() {
        let Ok(f) = std::env::var("GENTRANS_LOOSE") else { return };
        let raw = std::fs::read(&f).unwrap();
        let text = String::from_utf8_lossy(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw)).to_string();
        let clean: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("
");
        println!("LOOSE {} mục; lỗi JSON sau khi bỏ chú thích: {:?}", super::loose_json(&text).len(), serde_json::from_str::<serde_json::Value>(&clean).err());
    }
}

/// Tên object cho biết nó là bảng chữ tiếng Anh: `AssetItemEnglish`, `Text_EN`, `Strings_en-US`
fn english_named(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with("english") || n.contains("english_") || n.ends_with("_en") || n.ends_with("-en") || n.ends_with("_en-us") || n.ends_with("_en_us") || n.ends_with("_eng")
}
