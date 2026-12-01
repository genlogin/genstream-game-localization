//! Chữ của game Unreal nằm trong asset (bảng StringTable, DataTable, chữ gắn thẳng trong màn chơi) thay vì trong file
//! .locres: Studio tìm trong các asset có tên gợi ý là chữ (trong gói .pak và kho IoStore) những đoạn dữ liệu có
//! dạng FText (namespace, khoá, câu gốc) và bảng StringTable, rồi đọc ra câu cần dịch.
//!
//! Bản dịch không sửa asset: Studio dựng một file `Game.locres` cho ngôn ngữ của game, với đúng namespace, khoá và mã
//! băm câu gốc, đặt trong gói mod. Unreal tra bản dịch theo namespace và khoá nên chữ trong asset hiện tiếng Việt.
//! **Cách ghi này chưa thử trong game.**

use super::locres::{source_hash, MOD_PAK};
use super::unreal_iostore::{tocs, Toc};
use super::unreal_pak::{parse_key, Pak};
use crate::loc::{EngineKind, Unit};
use std::path::Path;

/// Tiền tố tên file của các câu đọc từ asset, để phân biệt với câu đọc từ .locres
pub const ASSET_FILE: &str = "Asset:";
const MAX_ASSET: u64 = 32 << 20;
const MAX_TOTAL: u64 = 1536 << 20;

/// Đoạn đường dẫn gợi ý asset chứa chữ (viết thường)
const HINTS: &[&str] = &["locali", "stringtable", "/text/", "/texts/", "/message", "/msg/", "subtitle", "dialog", "/l10n/", "/string", "/strings/", "/talk", "/script/", "/caption", "/lang"];

fn read_fstring(b: &[u8], p: usize) -> Option<(String, usize)> {
    let n = i32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?);
    if n == 0 {
        return Some((String::new(), p + 4));
    }
    if n > 0 {
        let n = n as usize;
        if n > 1 << 20 {
            return None;
        }
        let s = b.get(p + 4..p + 4 + n)?;
        if *s.last()? != 0 {
            return None;
        }
        let t = std::str::from_utf8(&s[..n - 1]).ok()?;
        return (!t.contains('\0')).then(|| (t.to_string(), p + 4 + n));
    }
    let n = n.checked_neg()? as usize;
    if n > 1 << 20 {
        return None;
    }
    let s = b.get(p + 4..p + 4 + n * 2)?;
    let u: Vec<u16> = s.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    if *u.last()? != 0 {
        return None;
    }
    let t = String::from_utf16(&u[..n - 1]).ok()?;
    (!t.contains('\0')).then(|| (t, p + 4 + n * 2))
}

fn is_key(s: &str) -> bool {
    (1..=200).contains(&s.len()) && !s.contains(char::is_whitespace) && s.chars().all(|c| c.is_ascii_graphic())
}

fn is_ns(s: &str) -> bool {
    s.is_empty() || ((1..=200).contains(&s.len()) && s.chars().all(|c| c.is_ascii_graphic() || c == ' '))
}

/// Các bộ (namespace, khoá, câu gốc) trong dữ liệu một asset: FText kiểu cơ bản và mục của bảng StringTable
pub fn texts(b: &[u8]) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 17 < b.len() {
        // StringTable: namespace, số mục, rồi từng cặp khoá, câu gốc
        if let Some((ns, q)) = read_fstring(b, p).filter(|(ns, _)| !ns.is_empty() && is_key(ns)) {
            if let Some(count) = b.get(q..q + 4).map(|x| i32::from_le_bytes(x.try_into().unwrap())).filter(|c| (1..=500_000).contains(c)) {
                let mut r = q + 4;
                let mut rows = Vec::new();
                for _ in 0..count {
                    let Some((k, r2)) = read_fstring(b, r).filter(|(k, _)| is_key(k)) else { break };
                    let Some((v, r3)) = read_fstring(b, r2) else { break };
                    rows.push((k, v));
                    r = r3;
                }
                if rows.len() == count as usize && rows.iter().any(|(_, v)| v.chars().any(char::is_alphabetic)) {
                    out.extend(rows.into_iter().map(|(k, v)| (ns.clone(), k, v)));
                    p = r;
                    continue;
                }
            }
        }
        // FText cơ bản: cờ (4 byte), kiểu lịch sử 0, namespace, khoá, câu gốc
        if b[p + 4] == 0 && u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) < 0x100 {
            if let Some((ns, q)) = read_fstring(b, p + 5).filter(|(ns, _)| is_ns(ns)) {
                if let Some((key, q2)) = read_fstring(b, q).filter(|(k, _)| is_key(k)) {
                    if let Some((src, q3)) = read_fstring(b, q2).filter(|(s, _)| !s.trim().is_empty() && s.chars().any(char::is_alphabetic)) {
                        out.push((ns, key, src));
                        p = q3;
                        continue;
                    }
                }
            }
        }
        p += 1;
    }
    out
}

/// Câu gốc trông như chữ cho người đọc, không phải tên lớp, đường dẫn hay chỗ trống
fn readable(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || !t.chars().any(char::is_alphabetic) || t.starts_with('/') || t.starts_with("[empty]") || t.eq_ignore_ascii_case("none") {
        return false;
    }
    if !t.contains(' ') {
        // Một từ: loại tên kiểu Mã_Lập_Trình, đường dẫn, TênLớpGhépNhiềuTừ
        let humps = t.chars().zip(t.chars().skip(1)).filter(|(a, b)| a.is_lowercase() && b.is_uppercase()).count();
        if t.contains('_') || t.contains('/') || t.contains("::") || (t.contains('.') && !t.ends_with('.')) || humps >= 2 {
            return false;
        }
    }
    true
}

fn hinted(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    (p.ends_with(".uasset") || p.ends_with(".uexp")) && !p.contains("/engine/") && HINTS.iter().any(|h| p.contains(h)) && !p.contains("/font")
}

/// Ngôn ngữ của một asset theo thư mục chứa nó (`.../en/...`, `.../L10N/ja/...`), nếu có
fn culture_dir(path: &str) -> Option<String> {
    let p = path.to_ascii_lowercase();
    p.split('/').rev().skip(1).find(|s| {
        let mut parts = s.split(['-', '_']);
        let first = parts.next().unwrap_or("");
        (first.len() == 2 && first.bytes().all(|c| c.is_ascii_lowercase()) && parts.all(|x| (2..=4).contains(&x.len()))) || ["eng", "int", "enu"].contains(s)
    }).map(str::to_string)
}

/// Đọc chữ từ asset của game. `key`: khoá AES (trống nếu không mã hoá).
pub fn extract(root: &Path, key: &str) -> Vec<Unit> {
    let k = parse_key(key).ok();
    let mut assets: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total = 0u64;
    let mut take = |path: String, read: &dyn Fn() -> Result<Vec<u8>, String>, assets: &mut Vec<(String, Vec<u8>)>| {
        if total > MAX_TOTAL || assets.iter().any(|(p, _)| *p == path) {
            return;
        }
        if let Ok(b) = read() {
            total += b.len() as u64;
            assets.push((path, b));
        }
    };
    for rel in tocs(root) {
        let Ok(t) = Toc::open(&root.join(&rel), k.as_ref()) else { continue };
        for (path, i) in t.files.iter().filter(|(p, _)| hinted(p)) {
            take(path.clone(), &|| t.read(*i, k.as_ref()), &mut assets);
        }
    }
    for rel in super::locres::game_paks_by_priority(root) {
        let pp = root.join(&rel);
        let Ok(pak) = Pak::open(&pp, k.as_ref()) else { continue };
        for e in pak.entries.iter().filter(|e| hinted(&e.path) && e.uncompressed <= MAX_ASSET) {
            take(e.path.clone(), &|| pak.read(&pp, e, k.as_ref()), &mut assets);
        }
    }
    // Game có asset theo từng ngôn ngữ: chỉ lấy bản tiếng Anh (hoặc asset không thuộc ngôn ngữ nào)
    let english = |c: &str| c == "en" || c.starts_with("en-") || c.starts_with("en_") || ["us", "eng", "int", "enu"].contains(&c);
    let has_en = assets.iter().any(|(p, _)| culture_dir(p).is_some_and(|c| english(&c)));
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (path, b) in &assets {
        if let Some(c) = culture_dir(path) {
            if has_en && !english(&c) {
                continue;
            }
        }
        let file = format!("{ASSET_FILE}{}", path.trim_start_matches("../../../").trim_end_matches(".uexp").trim_end_matches(".uasset"));
        for (ns, key, src) in texts(b) {
            if readable(&src) && crate::loc::worth_translating(EngineKind::Unreal, &src) && seen.insert((ns.clone(), key.clone())) {
                let owner = if ns.is_empty() { key.clone() } else { format!("{ns}/{key}") };
                out.push(Unit::new(&file, format!("{ns}\u{1}{key}"), &owner, src));
            }
        }
    }
    out
}

/// Thư mục gốc của nội dung game trong gói (vd. `Polaris`), lấy theo đường dẫn asset đầu tiên
fn game_dir(units: &[&Unit]) -> Option<String> {
    units.iter().find_map(|u| u.file.strip_prefix(ASSET_FILE)?.split('/').next().map(str::to_string))
}

/// File `Game.locres` (định dạng Compact) chứa bản dịch của các câu đọc từ asset, và đường dẫn đặt nó trong gói mod.
/// Đặt cho ngôn ngữ `en` (ngôn ngữ người chơi để game).
pub fn locres_for(units: &[&Unit]) -> Option<(String, Vec<u8>)> {
    let dir = game_dir(units)?;
    let mut by_ns: std::collections::BTreeMap<&str, Vec<(&str, &Unit)>> = Default::default();
    for u in units {
        let (ns, key) = u.key.split_once('\u{1}')?;
        by_ns.entry(ns).or_default().push((key, u));
    }
    let mut strings: Vec<String> = Vec::new();
    let mut index: std::collections::HashMap<&str, usize> = Default::default();
    let mut body = Vec::new();
    let put = |out: &mut Vec<u8>, s: &str| {
        if s.is_ascii() {
            out.extend(((s.len() + 1) as i32).to_le_bytes());
            out.extend(s.as_bytes());
            out.push(0);
        } else {
            let u: Vec<u16> = s.encode_utf16().collect();
            out.extend((-((u.len() + 1) as i32)).to_le_bytes());
            out.extend(u.iter().flat_map(|x| x.to_le_bytes()));
            out.extend([0, 0]);
        }
    };
    body.extend((by_ns.len() as u32).to_le_bytes());
    for (ns, keys) in &by_ns {
        put(&mut body, ns);
        body.extend((keys.len() as u32).to_le_bytes());
        for (key, u) in keys {
            put(&mut body, key);
            body.extend(source_hash(&u.src).to_le_bytes());
            let i = *index.entry(u.dst.as_str()).or_insert_with(|| {
                strings.push(u.dst.clone());
                strings.len() - 1
            });
            body.extend((i as i32).to_le_bytes());
        }
    }
    let mut out = vec![0x0E, 0x14, 0x74, 0x75, 0x67, 0x4A, 0x03, 0xFC, 0x4A, 0x15, 0x90, 0x9D, 0xC3, 0x37, 0x7F, 0x1B, 1];
    let offset = out.len() + 8 + body.len();
    out.extend((offset as i64).to_le_bytes());
    out.extend(body);
    out.extend((strings.len() as i32).to_le_bytes());
    for s in &strings {
        put(&mut out, s);
    }
    let _ = MOD_PAK;
    // Tên riêng để không đè file Game.locres sẵn có: Unreal nạp mọi file .locres trong thư mục ngôn ngữ
    Some((format!("../../../{dir}/Content/Localization/Game/en/GentransVietHoa.locres"), out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fs(s: &str) -> Vec<u8> {
        [&((s.len() + 1) as i32).to_le_bytes()[..], s.as_bytes(), &[0]].concat()
    }

    #[test]
    fn finds_ftext_and_string_tables() {
        let mut b = vec![9u8, 9, 9];
        b.extend(2u32.to_le_bytes());
        b.push(0);
        b.extend(fs("UI"));
        b.extend(fs("8F3A2B10C0FFEE00"));
        b.extend(fs("Start the game"));
        b.extend([1, 2, 3]);
        b.extend(fs("ST_Menu"));
        b.extend(2i32.to_le_bytes());
        b.extend(fs("Quit"));
        b.extend(fs("Quit to desktop"));
        b.extend(fs("Back"));
        b.extend(fs("Go back"));
        assert_eq!(
            texts(&b),
            vec![("UI".into(), "8F3A2B10C0FFEE00".into(), "Start the game".into()), ("ST_Menu".into(), "Quit".into(), "Quit to desktop".into()), ("ST_Menu".into(), "Back".into(), "Go back".into())]
        );
    }

    #[test]
    fn builds_a_compact_locres_that_reads_back() {
        let mut a = Unit::new("Asset:Game/Text/ST_Menu", "ST_Menu\u{1}Quit", "ST_Menu/Quit", "Quit to desktop");
        a.dst = "Thoát ra màn hình".into();
        let mut b = Unit::new("Asset:Game/Text/ST_Menu", "\u{1}KEY1", "KEY1", "Start");
        b.dst = "Bắt đầu".into();
        let (path, bytes) = locres_for(&[&a, &b]).unwrap();
        assert_eq!(path, "../../../Game/Content/Localization/Game/en/GentransVietHoa.locres");
        let l = super::super::locres::Locres::parse(&bytes).unwrap();
        let got: Vec<String> = l.units("x").into_iter().map(|u| format!("{}={}", u.ctx, u.src)).collect();
        assert_eq!(got, vec!["KEY1=Bắt đầu".to_string(), "ST_Menu/Quit=Thoát ra màn hình".to_string()]);
    }

    /// Đọc chữ trong asset của một game thật: `GENTRANS_UASSET_GAME=<thư mục game> [GENTRANS_PAK_KEY=..]`
    #[test]
    fn real_game() {
        let Ok(root) = std::env::var("GENTRANS_UASSET_GAME") else { return };
        let t = std::time::Instant::now();
        let units = extract(Path::new(&root), &std::env::var("GENTRANS_PAK_KEY").unwrap_or_default());
        let mut files: Vec<&str> = units.iter().map(|u| u.file.as_str()).collect();
        files.dedup();
        println!("UASSET {} câu trong {} asset ({:?})", units.len(), files.len(), t.elapsed());
        for u in units.iter().step_by((units.len() / 8).max(1)).take(8) {
            println!("  [{}] {} = {}", u.file, u.ctx, u.src.chars().take(70).collect::<String>());
        }
    }
}
