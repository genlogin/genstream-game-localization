//! RE Engine của Capcom (Resident Evil 2, 7, Devil May Cry 5, Street Fighter 6...): chữ nằm trong file `.msg.<bản>`
//! trong gói `re_chunk_000.pak`. Gói chỉ ghi mã băm của đường dẫn, nên Studio nhận file chữ theo dấu hiệu `GMSG` ở
//! đầu nội dung. Chuỗi chữ trong file MSG được che bằng phép XOR cố định (cách mô tả công khai của cộng đồng mod).
//!
//! Chỉ đọc gói có mục lục không mã hoá (cờ 0). Gói của các game RE Engine đời mới mã hoá mục lục: Studio báo không
//! đọc được.
//!
//! Bản dịch đóng thành một gói vá mới `re_chunk_000.pak.patch_<số>.pak` (số kế tiếp số lớn nhất game đang có), chứa
//! các file MSG đã sửa với đúng mã băm đường dẫn cũ: game nạp gói vá sau gói gốc. **Cách ghi này chưa thử trong game.**

use std::io::Read;

#[derive(Debug, Clone)]
pub struct Entry {
    pub hash_lower: u32,
    pub hash_upper: u32,
    offset: u64,
    csize: u64,
    usize_: u64,
    attr: u64,
    checksum: u64,
}

fn u32le(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

fn u64le(b: &[u8], p: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(p..p + 8)?.try_into().ok()?))
}

/// Mục lục gói. Lỗi nếu mục lục bị mã hoá hoặc không phải gói RE Engine.
pub fn list(path: &std::path::Path) -> Result<Vec<Entry>, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut head = [0u8; 16];
    f.read_exact(&mut head).map_err(|e| e.to_string())?;
    if &head[..4] != b"KPKA" {
        return Err("Không phải gói của RE Engine".into());
    }
    let (major, flags) = (head[4], u16::from_le_bytes([head[6], head[7]]));
    if major != 4 {
        return Err(format!("Gói RE Engine bản {major} chưa được hỗ trợ"));
    }
    if flags & 0x08 != 0 {
        return Err("Gói RE Engine này mã hoá mục lục: Studio chưa đọc được".into());
    }
    let n = u32::from_le_bytes(head[8..12].try_into().unwrap()) as usize;
    let mut table = vec![0u8; n * 48];
    f.read_exact(&mut table).map_err(|e| e.to_string())?;
    Ok(table
        .chunks_exact(48)
        .map(|c| Entry {
            hash_lower: u32le(c, 0).unwrap(),
            hash_upper: u32le(c, 4).unwrap(),
            offset: u64le(c, 8).unwrap(),
            csize: u64le(c, 16).unwrap(),
            usize_: u64le(c, 24).unwrap(),
            attr: u64le(c, 32).unwrap(),
            checksum: u64le(c, 40).unwrap(),
        })
        .collect())
}

/// Nội dung một file trong gói (giải nén deflate hoặc zstd). `limit`: chỉ cần chừng ấy byte đầu (để dò loại file).
pub fn read(f: &mut std::fs::File, e: &Entry, limit: Option<usize>) -> Option<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    if e.usize_ > 256 << 20 || e.attr >> 16 != 0 {
        return None;
    }
    let want = limit.map(|l| l.min(e.usize_ as usize)).unwrap_or(e.usize_ as usize);
    f.seek(SeekFrom::Start(e.offset)).ok()?;
    // Chỉ cần vài byte đầu (dò loại file): đọc một phần dữ liệu nén, đủ cho khối đầu tiên
    let take = if e.attr & 0xF == 0 { want as u64 } else if limit.is_some() { e.csize.min(256 << 10) } else { e.csize };
    let mut raw = vec![0u8; take as usize];
    f.read_exact(&mut raw).ok()?;
    let mut out = vec![0u8; want];
    match e.attr & 0xF {
        0 => return Some(raw),
        1 => flate2::read::DeflateDecoder::new(&raw[..]).read_exact(&mut out).ok()?,
        2 => {
            let mut d = ruzstd::decoding::StreamingDecoder::new(&raw[..]).ok()?;
            ruzstd::io::Read::read_exact(&mut d, &mut out).ok()?;
        }
        _ => return None,
    }
    Some(out)
}

const KEY: [u8; 16] = [0xCF, 0xCE, 0xFB, 0xF8, 0xEC, 0x0A, 0x33, 0x66, 0x93, 0xA9, 0x1D, 0x93, 0x50, 0x39, 0x5F, 0x09];

/// Bỏ lớp che của vùng chuỗi trong file MSG
pub fn unmask(data: &[u8]) -> Vec<u8> {
    let mut prev = 0u8;
    data.iter().enumerate().map(|(i, &c)| {
        let x = c ^ prev ^ KEY[i & 15];
        prev = c;
        x
    }).collect()
}

/// Che lại vùng chuỗi (ngược với `unmask`)
pub fn mask(data: &[u8]) -> Vec<u8> {
    let mut prev = 0u8;
    data.iter().enumerate().map(|(i, &x)| {
        let c = x ^ prev ^ KEY[i & 15];
        prev = c;
        c
    }).collect()
}

/// Các gói của game theo thứ tự nạp (gói gốc rồi các gói vá tăng dần)
pub fn paks(root: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("re_chunk_000.pak") && n.ends_with(".pak") && !n.contains("sub_")).collect();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_round_trip() {
        let d = b"H\0e\0l\0l\0o\0\0\0".to_vec();
        assert_eq!(unmask(&mask(&d)), d);
    }

    /// Dò file chữ trong gói của một game thật: `GENTRANS_RE=<thư mục game>`
    #[test]
    fn real_re() {
        let Ok(root) = std::env::var("GENTRANS_RE") else { return };
        let root = std::path::Path::new(&root);
        for p in paks(root) {
            let path = root.join(&p);
            let entries = match list(&path) {
                Ok(e) => e,
                Err(e) => {
                    println!("RE {p}: {e}");
                    continue;
                }
            };
            let mut f = std::fs::File::open(&path).unwrap();
            let mut msgs = Vec::new();
            for e in &entries {
                if let Some(h) = read(&mut f, e, Some(8)) {
                    if h.get(4..8) == Some(b"GMSG") {
                        msgs.push(e.clone());
                    }
                }
            }
            println!("RE {p}: {} file, {} file chữ", entries.len(), msgs.len());
            if let Some(e) = msgs.iter().max_by_key(|e| e.usize_) {
                let b = read(&mut f, e, None).unwrap();
                println!("  lớn nhất {} byte, bản {}, đầu {:02x?}", b.len(), u32le(&b, 0).unwrap(), &b[..96.min(b.len())]);
            }
        }
    }
}

#[cfg(test)]
mod attr_dump {
    /// Phân bố cờ của các mục trong gói: `GENTRANS_RE_PAK=<file .pak>`
    #[test]
    fn real_attrs() {
        let Ok(p) = std::env::var("GENTRANS_RE_PAK") else { return };
        let entries = super::list(std::path::Path::new(&p)).unwrap();
        let mut by: std::collections::BTreeMap<u64, (usize, u64)> = Default::default();
        for e in &entries {
            let x = by.entry(e.attr).or_default();
            x.0 += 1;
            x.1 = x.1.max(e.usize_);
        }
        println!("ATTR {:x?}", by);
        let mut f = std::fs::File::open(&p).unwrap();
        let mut fails = 0;
        let mut magics: std::collections::BTreeMap<String, usize> = Default::default();
        for e in entries.iter() {
            match super::read(&mut f, e, Some(8)) {
                Some(h) => *magics.entry(String::from_utf8_lossy(&h[4..8.min(h.len())]).chars().filter(|c| c.is_ascii_alphanumeric()).collect()).or_default() += 1,
                None => fails += 1,
            }
        }
        let mut top: Vec<_> = magics.into_iter().collect();
        top.sort_by_key(|x| std::cmp::Reverse(x.1));
        println!("MAGIC lỗi {fails}, {:?}", &top[..top.len().min(25)]);
    }
}

/// Một câu trong file MSG
#[derive(Debug, Clone, PartialEq)]
pub struct MsgEntry {
    pub name: String,
    /// Chữ theo từng ngôn ngữ, cùng thứ tự với `Msg::langs`
    pub texts: Vec<String>,
    /// Vị trí (trong file) của các ô trỏ tới chữ, để ghi lại
    slots: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Msg {
    pub version: u32,
    pub langs: Vec<i32>,
    pub entries: Vec<MsgEntry>,
    data_offset: usize,
}

fn utf16z(b: &[u8], p: usize) -> Option<String> {
    let mut u = Vec::new();
    let mut q = p;
    loop {
        let c = u16::from_le_bytes([*b.get(q)?, *b.get(q + 1)?]);
        if c == 0 {
            break;
        }
        u.push(c);
        q += 2;
    }
    Some(String::from_utf16_lossy(&u))
}

/// Đọc file MSG (bản 12 trở lên, kiểu có danh sách ngôn ngữ)
pub fn msg_read(raw: &[u8]) -> Option<Msg> {
    if raw.get(4..8)? != b"GMSG" {
        return None;
    }
    let version = u32le(raw, 0)? & 0xFFFF;
    let count = u32le(raw, 16)? as usize;
    let attrs = u32le(raw, 20)? as usize;
    let nlang = u32le(raw, 24)? as usize;
    if count > 1 << 20 || nlang > 64 {
        return None;
    }
    let data_offset = u64le(raw, 32)? as usize;
    let lang_offset = u64le(raw, 48)? as usize;
    let mut b = raw.to_vec();
    let pool = unmask(raw.get(data_offset..)?);
    b[data_offset..].copy_from_slice(&pool);
    let langs: Vec<i32> = (0..nlang).filter_map(|i| u32le(&b, lang_offset + i * 4).map(|x| x as i32)).collect();
    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let e = u64le(&b, 72 + i * 8)? as usize;
        // GUID (16), mã (4), chỉ số hoặc mã băm (4), tên, thuộc tính, rồi chữ theo ngôn ngữ
        let name_off = u64le(&b, e + 24)? as usize;
        let first = e + 32 + 8;
        let _ = attrs;
        let name = utf16z(&b, name_off)?;
        let mut texts = Vec::with_capacity(nlang);
        let mut slots = Vec::with_capacity(nlang);
        for l in 0..nlang {
            let at = first + l * 8;
            let off = u64le(&b, at)? as usize;
            texts.push(utf16z(&b, off)?);
            slots.push(at);
        }
        entries.push(MsgEntry { name, texts, slots });
    }
    Some(Msg { version, langs, entries, data_offset })
}

#[cfg(test)]
mod msg_dump {
    /// Đọc file chữ lớn nhất trong gói: `GENTRANS_RE_PAK=<file .pak>`
    #[test]
    fn real_msg() {
        let Ok(p) = std::env::var("GENTRANS_RE_PAK") else { return };
        let entries = super::list(std::path::Path::new(&p)).unwrap();
        let mut f = std::fs::File::open(&p).unwrap();
        let mut best = None;
        for e in &entries {
            if super::read(&mut f, e, Some(8)).is_some_and(|h| h.get(4..8) == Some(b"GMSG")) && best.as_ref().is_none_or(|b: &super::Entry| e.usize_ > b.usize_) {
                best = Some(e.clone());
            }
        }
        let raw = super::read(&mut f, &best.unwrap(), None).unwrap();
        match super::msg_read(&raw) {
            None => println!("MSG không đọc được"),
            Some(m) => {
                println!("MSG bản {}, ngôn ngữ {:?}, {} câu", m.version, m.langs, m.entries.len());
                for e in m.entries.iter().take(3) {
                    println!("  {} | {:?}", e.name, e.texts.iter().take(3).collect::<Vec<_>>());
                }
            }
        }
    }
}

/// Dấu Studio ghi vào ô "fingerprint" của gói vá do Studio tạo, để lần sau nhận ra và bỏ qua khi đọc
const OURS: u32 = 0x544E_4547; // "GENT"

fn is_ours(path: &std::path::Path) -> bool {
    let mut head = [0u8; 16];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && u32le(&head, 12) == Some(OURS)
}

/// File MSG mới: chữ của ngôn ngữ `lang` thay theo `dst` (tên câu -> chữ mới). Chuỗi mới nối vào cuối vùng chuỗi.
pub fn msg_write(raw: &[u8], lang: i32, dst: &std::collections::HashMap<&str, &str>) -> Option<Vec<u8>> {
    let m = msg_read(raw)?;
    let li = m.langs.iter().position(|&l| l == lang)?;
    let mut b = raw.to_vec();
    let mut pool = unmask(&raw[m.data_offset..]);
    for e in &m.entries {
        if let Some(t) = dst.get(e.name.as_str()) {
            let off = m.data_offset + pool.len();
            pool.extend(t.encode_utf16().flat_map(|u| u.to_le_bytes()));
            pool.extend([0, 0]);
            let at = e.slots[li];
            b[at..at + 8].copy_from_slice(&(off as u64).to_le_bytes());
        }
    }
    b.truncate(m.data_offset);
    b.extend(mask(&pool));
    Some(b)
}

/// Mã ngôn ngữ tiếng Anh trong file MSG của RE Engine
pub const ENGLISH: i32 = 1;

/// Mọi file chữ của game (gói vá sau đè gói trước): (mã băm thấp, mã băm cao, nội dung)
pub fn msgs(root: &std::path::Path) -> Vec<(u32, u32, Vec<u8>)> {
    let mut by: std::collections::BTreeMap<(u32, u32), Vec<u8>> = Default::default();
    for p in paks(root) {
        let backup = root.join(crate::loc::installer::BACKUP_DIR).join(&p);
        let path = if backup.is_file() { backup } else { root.join(&p) };
        if is_ours(&path) {
            continue;
        }
        let Ok(entries) = list(&path) else { continue };
        let Ok(mut f) = std::fs::File::open(&path) else { continue };
        for e in &entries {
            // File chữ MSG nhỏ: bỏ qua file lớn (hình, tiếng) để dò nhanh
            if e.usize_ <= 16 << 20 && read(&mut f, e, Some(8)).is_some_and(|h| h.get(4..8) == Some(b"GMSG")) {
                if let Some(b) = read(&mut f, e, None) {
                    by.insert((e.hash_lower, e.hash_upper), b);
                }
            }
        }
    }
    by.into_iter().map(|((a, b), d)| (a, b, d)).collect()
}

/// Tên "file" của một file chữ trong dự án: mã băm đường dẫn của nó
pub fn file_id(lo: u32, hi: u32) -> String {
    format!("re_chunk_000.pak#{lo:08x}{hi:08x}")
}

pub fn parse_file_id(s: &str) -> Option<(u32, u32)> {
    let h = s.strip_prefix("re_chunk_000.pak#")?;
    (h.len() == 16).then(|| Some((u32::from_str_radix(&h[..8], 16).ok()?, u32::from_str_radix(&h[8..], 16).ok()?))).flatten()
}

/// Tên gói vá cho bản Việt hoá: chỗ trống đầu tiên sau gói vá cuối cùng có nội dung của game
pub fn patch_name(root: &std::path::Path) -> String {
    let mut last = 0;
    for p in paks(root) {
        let Some(n) = p.strip_prefix("re_chunk_000.pak.patch_").and_then(|x| x.strip_suffix(".pak")).and_then(|x| x.parse::<u32>().ok()) else { continue };
        let path = root.join(&p);
        let real = std::fs::metadata(&path).map(|m| m.len() > 0).unwrap_or(false) && !is_ours(&path);
        if real {
            last = last.max(n);
        }
    }
    format!("re_chunk_000.pak.patch_{:03}.pak", last + 1)
}

/// Gói vá chứa các file (mã băm thấp, cao, nội dung), không nén
pub fn pak_write(files: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = b"KPKA".to_vec();
    out.extend([4, 0, 0, 0]);
    out.extend((files.len() as u32).to_le_bytes());
    out.extend(OURS.to_le_bytes());
    let mut offset = 16 + files.len() as u64 * 48;
    for (lo, hi, d) in files {
        out.extend(lo.to_le_bytes());
        out.extend(hi.to_le_bytes());
        out.extend(offset.to_le_bytes());
        out.extend((d.len() as u64).to_le_bytes());
        out.extend((d.len() as u64).to_le_bytes());
        out.extend(0u64.to_le_bytes());
        out.extend(0u64.to_le_bytes());
        offset += d.len() as u64;
    }
    for (_, _, d) in files {
        out.extend(d);
    }
    out
}

#[cfg(test)]
mod write_tests {
    use super::*;

    fn sample() -> Vec<u8> {
        // Phần đầu 72 byte, 1 câu, 2 ngôn ngữ (0, 1)
        let mut b = vec![0u8; 72];
        b[..4].copy_from_slice(&17u32.to_le_bytes());
        b[4..8].copy_from_slice(b"GMSG");
        b[16..20].copy_from_slice(&1u32.to_le_bytes());
        b[24..28].copy_from_slice(&2u32.to_le_bytes());
        b.extend(0u64.to_le_bytes()); // vị trí câu, sửa sau
        let entry = b.len();
        b[72..80].copy_from_slice(&(entry as u64).to_le_bytes());
        b.extend([0u8; 56]);
        let lang = b.len();
        b[48..56].copy_from_slice(&(lang as u64).to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        let data = b.len();
        b[32..40].copy_from_slice(&(data as u64).to_le_bytes());
        let mut pool = Vec::new();
        let mut put = |s: &str| {
            let at = data + pool.len();
            pool.extend(s.encode_utf16().flat_map(|u| u.to_le_bytes()));
            pool.extend([0, 0]);
            at as u64
        };
        let (n, ja, en) = (put("ITEM_01"), put("ナイフ"), put("Knife"));
        b[entry + 24..entry + 32].copy_from_slice(&n.to_le_bytes());
        b[entry + 40..entry + 48].copy_from_slice(&ja.to_le_bytes());
        b[entry + 48..entry + 56].copy_from_slice(&en.to_le_bytes());
        b.extend(mask(&pool));
        b
    }

    #[test]
    fn msg_read_and_write() {
        let raw = sample();
        let m = msg_read(&raw).unwrap();
        assert_eq!(m.langs, vec![0, 1]);
        assert_eq!(m.entries[0].texts, vec!["ナイフ".to_string(), "Knife".to_string()]);
        let dst: std::collections::HashMap<&str, &str> = [("ITEM_01", "Dao găm")].into_iter().collect();
        let out = msg_write(&raw, ENGLISH, &dst).unwrap();
        assert_eq!(msg_read(&out).unwrap().entries[0].texts, vec!["ナイフ".to_string(), "Dao găm".to_string()]);
        let pak = pak_write(&[(1, 2, out.clone())]);
        let path = std::env::temp_dir().join(format!("gentrans-re-{}.pak", std::process::id()));
        std::fs::write(&path, &pak).unwrap();
        let e = list(&path).unwrap();
        assert_eq!((e[0].hash_lower, e[0].hash_upper), (1, 2));
        assert_eq!(read(&mut std::fs::File::open(&path).unwrap(), &e[0], None).unwrap(), out);
        assert!(is_ours(&path));
        let _ = std::fs::remove_file(&path);
        assert_eq!(parse_file_id(&file_id(0xdeadbeef, 7)), Some((0xdeadbeef, 7)));
    }
}
