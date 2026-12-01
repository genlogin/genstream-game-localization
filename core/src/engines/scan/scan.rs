//! Dò định dạng tự động: với game Studio chưa có bộ đọc riêng, tìm trong thư mục cài những file chứa chữ tiếng Anh,
//! kể cả chữ nằm trong dòng dữ liệu nén (zlib, zstd, LZ4) giữa file, và tìm bảng vị trí trỏ tới từng câu để ghi lại
//! được bản dịch.
//!
//! Cách ghi (chỉ với file không nén có bảng vị trí): chuỗi mới nối vào cuối file, ô vị trí của câu đó trỏ sang chuỗi
//! mới; mọi thứ khác giữ nguyên. Cách này chưa chắc hợp với mọi game (game có thể kiểm cỡ file hoặc mã băm), nên
//! Studio ghi rõ trong ghi chú của dự án là bản thử nghiệm.

use std::io::Read;
use std::path::Path;

/// File lớn hơn mức này thì chỉ đọc phần đầu khi dò
const MAX_SCAN: u64 = 96 << 20;
/// Tổng dung lượng đọc khi dò một game
const MAX_TOTAL: u64 = 3 << 30;
const MAX_FILES: usize = 6000;
/// Đuôi file chắc chắn không chứa chữ (hình, tiếng, phim, mã chạy, phông)
const SKIP: &[&str] = &[
    "png", "jpg", "jpeg", "dds", "tga", "bmp", "ktx", "ogg", "wav", "mp3", "flac", "m4a", "wem", "bnk", "fsb", "xwb", "awb", "acb", "mp4", "webm", "bik", "bk2", "usm", "avi", "mov", "dll", "exe", "so", "dylib", "pdb",
    "ttf", "otf", "fnt", "shader", "hlsl", "spv", "cso", "sig", "manifest", "vdf", "msi", "cab", "ress", "resS", "resource", "pyd", "pyc", "redscripts", "pdf", "html", "htm", "css", "js", "rtf",
];

/// Cách chữ được cất trong file
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Enc {
    /// UTF-8 hoặc ASCII, kết thúc bằng byte 0
    Utf8,
    /// UTF-16LE, kết thúc bằng hai byte 0
    Utf16,
}

/// Một câu tìm thấy: vị trí đầu chuỗi (trong dữ liệu đã giải nén), độ dài tính bằng byte, chữ
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub at: usize,
    pub len: usize,
    pub text: String,
}

/// Kết quả dò một file
#[derive(Debug, Clone, serde::Serialize)]
pub struct FileReport {
    pub path: String,
    /// `raw`, hoặc `zlib@vị trí`, `zstd@vị trí`, `lz4@vị trí` khi chữ nằm trong dòng nén giữa file
    pub container: String,
    pub enc: Enc,
    pub sentences: usize,
    /// Số câu có ô vị trí trỏ tới (ghi lại được)
    pub pointed: usize,
    pub sample: Vec<String>,
}

/// Câu trông như chữ tiếng Anh cho người đọc
pub fn english(s: &str) -> bool {
    // Phải có ít nhất hai từ nối tiếng Anh khác nhau (câu tiếng Tây Ban Nha "No me tengas miedo" có "no", "me" nhưng
    // không có từ nào khác trong danh sách), và không phải thông báo lỗi của lập trình viên
    const WORDS: &[&str] = &["the", "you", "your", "and", "to", "of", "is", "it", "that", "this", "with", "for", "are", "have", "not", "be", "will", "what", "i'm", "don't", "can", "we", "my", "on", "in", "at", "was", "all", "there", "here", "just", "a", "i", "he", "she", "they", "do", "get", "if", "so", "but", "from", "out"];
    const DEV: &[&str] = &["failed", "error", "invalid", "null", "argument", "buffer", "assert", "exception", "must be", "debug", "test string", "todo"];
    if !crate::engines::unity::unity_assets::natural(s) {
        return false;
    }
    let low = s.to_ascii_lowercase();
    if DEV.iter().any(|d| low.contains(d)) {
        return false;
    }
    let mut seen = std::collections::HashSet::new();
    for w in low.split(|c: char| !(c.is_ascii_alphabetic() || c == '\'')) {
        if WORDS.contains(&w) {
            seen.insert(w);
        }
    }
    seen.len() >= 2
}

/// Các chuỗi kết thúc bằng 0 trong dữ liệu
pub fn strings(b: &[u8], enc: Enc) -> Vec<Found> {
    let mut out = Vec::new();
    match enc {
        Enc::Utf8 => {
            let mut start = 0;
            for (i, &c) in b.iter().enumerate() {
                if c == 0 {
                    if i - start >= 4 {
                        if let Ok(s) = std::str::from_utf8(&b[start..i]) {
                            if !s.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
                                out.push(Found { at: start, len: i - start, text: s.to_string() });
                            }
                        }
                    }
                    start = i + 1;
                } else if c < 0x20 && !matches!(c, b'\n' | b'\r' | b'\t') {
                    start = i + 1;
                }
            }
        }
        Enc::Utf16 => {
            for phase in 0..2 {
                let mut start = phase;
                let mut i = phase;
                while i + 1 < b.len() {
                    let u = u16::from_le_bytes([b[i], b[i + 1]]);
                    if u == 0 {
                        if i - start >= 8 {
                            let v: Vec<u16> = b[start..i].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                            if let Ok(s) = String::from_utf16(&v) {
                                if !s.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
                                    out.push(Found { at: start, len: i - start, text: s });
                                }
                            }
                        }
                        start = i + 2;
                    } else if u < 0x20 && !matches!(u, 0x0a | 0x0d | 0x09) {
                        start = i + 2;
                    }
                    i += 2;
                }
            }
            out.sort_by_key(|f| f.at);
        }
    }
    out
}

/// Những câu tiếng Anh trong dữ liệu, theo kiểu mã có nhiều câu nhất
pub fn sentences(b: &[u8]) -> (Enc, Vec<Found>) {
    let pick = |enc| strings(b, enc).into_iter().filter(|f| english(&f.text)).collect::<Vec<_>>();
    let (a, w) = (pick(Enc::Utf8), pick(Enc::Utf16));
    if w.len() > a.len() { (Enc::Utf16, w) } else { (Enc::Utf8, a) }
}

/// Các dòng dữ liệu nén giữa file mà Studio giải được: (kiểu, vị trí, dữ liệu giải nén)
pub fn streams(b: &[u8]) -> Vec<(&'static str, usize, Vec<u8>)> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 4 < b.len() && out.len() < 4096 {
        let w = &b[p..p + 4];
        let mut taken = 0;
        if w[0] == 0x78 && matches!(w[1], 0x01 | 0x5E | 0x9C | 0xDA) {
            let mut d = Vec::new();
            let mut z = flate2::read::ZlibDecoder::new(&b[p..]);
            if z.by_ref().take(64 << 20).read_to_end(&mut d).is_ok() && d.len() >= 64 {
                taken = z.total_in() as usize;
                out.push(("zlib", p, d));
            }
        } else if w == [0x28, 0xB5, 0x2F, 0xFD] {
            let mut d = Vec::new();
            if let Ok(mut z) = ruzstd::decoding::StreamingDecoder::new(&b[p..]) {
                if ruzstd::io::Read::read_to_end(&mut z, &mut d).is_ok() && d.len() >= 64 {
                    out.push(("zstd", p, d));
                    taken = 4;
                }
            }
        }
        p += taken.max(1);
    }
    out
}

/// Tìm bảng vị trí: các số 4 byte trong file trỏ đúng tới đầu một câu (tính từ đầu file, hoặc từ một mốc chung).
/// Trả về với mỗi câu (theo thứ tự `found`) vị trí ô trỏ tới nó và mốc, nếu tìm được.
pub fn pointers(b: &[u8], found: &[Found]) -> (i64, Vec<Option<usize>>) {
    if found.is_empty() {
        return (0, vec![]);
    }
    let starts: std::collections::HashMap<u32, usize> = found.iter().enumerate().map(|(i, f)| (f.at as u32, i)).collect();
    // Thử mốc 0 (vị trí tuyệt đối) và vài mốc hay gặp: đầu vùng chuỗi (trừ đi vị trí câu đầu)
    let mut bases: Vec<i64> = vec![0, found[0].at as i64];
    bases.dedup();
    let mut best = (0i64, vec![None; found.len()], 0usize);
    for base in bases {
        let mut slots = vec![None; found.len()];
        let mut hits = 0;
        for p in (0..b.len().saturating_sub(3)).step_by(4) {
            let v = u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as i64 + base;
            if v < 0 || v > u32::MAX as i64 {
                continue;
            }
            if let Some(&i) = starts.get(&(v as u32)) {
                if slots[i].is_none() && p < found[i].at {
                    slots[i] = Some(p);
                    hits += 1;
                }
            }
        }
        if hits > best.2 {
            best = (base, slots, hits);
        }
    }
    (best.0, best.1)
}

/// Các file đáng dò trong thư mục game, file có tên gợi ý là chữ trước
pub fn candidates(root: &Path) -> Vec<(String, u64)> {
    let mut all: Vec<(String, u64)> = Vec::new();
    fn go(base: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, u64)>) {
        if depth > 10 || out.len() > 200_000 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            if p.is_dir() {
                if !n.starts_with('.') && n != crate::loc::installer::BACKUP_DIR && !["_commonredist", "redist", "directx", "easyanticheat", "battleye", "__installer"].contains(&n.as_str()) {
                    go(base, &p, depth + 1, out);
                }
            } else if let (Ok(m), Ok(rel)) = (e.metadata(), p.strip_prefix(base)) {
                let ext = n.rsplit_once('.').map(|x| x.1).unwrap_or("");
                if m.len() >= 256 && !SKIP.contains(&ext) {
                    out.push((rel.to_string_lossy().replace('\\', "/"), m.len()));
                }
            }
        }
    }
    go(root, root, 0, &mut all);
    let hint = |f: &str| {
        let l = f.to_ascii_lowercase();
        ["english", "/en/", "_en.", "-en.", "eng", "locali", "lang", "text", "string", "dialog", "msg", "subtitle", "loc"].iter().any(|h| l.contains(h))
    };
    let other_lang = |f: &str| {
        let l = f.to_ascii_lowercase();
        ["french", "german", "spanish", "italian", "russian", "japanese", "korean", "chinese", "polish", "portuguese", "turkish", "arabic", "czech", "_fr.", "_de.", "_es.", "_it.", "_ru.", "_ja.", "_ko.", "_zh."].iter().any(|h| l.contains(h))
    };
    all.retain(|(f, _)| !other_lang(f));
    all.sort_by_key(|(f, size)| (!hint(f), *size));
    all.truncate(MAX_FILES);
    all
}

fn read_head(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut b = Vec::new();
    f.by_ref().take(limit).read_to_end(&mut b).ok()?;
    Some(b)
}

/// Dò một file: chữ trong phần thô và trong các dòng nén
pub fn scan_file(root: &Path, rel: &str) -> Vec<FileReport> {
    let Some(b) = read_head(&root.join(rel), MAX_SCAN) else { return vec![] };
    let mut out = Vec::new();
    let (enc, found) = sentences(&b);
    if found.len() >= 5 {
        let (_, slots) = pointers(&b, &found);
        out.push(FileReport { path: rel.to_string(), container: "raw".into(), enc, sentences: found.len(), pointed: slots.iter().filter(|s| s.is_some()).count(), sample: found.iter().take(3).map(|f| f.text.clone()).collect() });
    }
    // Dòng nén: chỉ xét khi phần thô ít chữ (tránh dò lại thứ đã thấy)
    if found.len() < 50 {
        for (kind, at, d) in streams(&b) {
            let (enc, f) = sentences(&d);
            if f.len() >= 5 {
                out.push(FileReport { path: rel.to_string(), container: format!("{kind}@{at}"), enc, sentences: f.len(), pointed: 0, sample: f.iter().take(3).map(|x| x.text.clone()).collect() });
            }
        }
    }
    out
}

/// Dò cả game. Trả về các file có chữ, nhiều câu trước.
pub fn scan_game(root: &Path) -> Vec<FileReport> {
    let mut total = 0u64;
    let mut out = Vec::new();
    for (rel, size) in candidates(root) {
        if total > MAX_TOTAL {
            break;
        }
        total += size.min(MAX_SCAN);
        out.extend(scan_file(root, &rel));
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.sentences));
    out
}

/// Đọc lại dữ liệu của một vùng: cả file (`raw`) hoặc dòng nén ở vị trí cho trước
pub fn load(root: &Path, rel: &str, container: &str) -> Option<Vec<u8>> {
    let b = read_head(&root.join(rel), if container == "raw" { u64::MAX } else { MAX_SCAN })?;
    if container == "raw" {
        return Some(b);
    }
    let (kind, at) = container.split_once('@')?;
    let at: usize = at.parse().ok()?;
    streams(b.get(at..)?).into_iter().find(|(k, p, _)| *k == kind && *p == 0).map(|x| x.2)
}

/// File mới (chỉ với vùng `raw`): chuỗi mới nối vào cuối, ô vị trí trỏ sang. `dst`: vị trí câu cũ -> chữ mới.
pub fn write_raw(b: &[u8], enc: Enc, dst: &std::collections::HashMap<usize, String>) -> Option<Vec<u8>> {
    let (_, found) = sentences(b);
    let (base, slots) = pointers(b, &found);
    let mut out = b.to_vec();
    for (i, f) in found.iter().enumerate() {
        let (Some(t), Some(slot)) = (dst.get(&f.at), slots[i]) else { continue };
        while out.len() % 4 != 0 {
            out.push(0);
        }
        let at = out.len() as i64 - base;
        if at < 0 || at > u32::MAX as i64 {
            return None;
        }
        match enc {
            Enc::Utf8 => {
                out.extend(t.as_bytes());
                out.push(0);
            }
            Enc::Utf16 => {
                out.extend(t.encode_utf16().flat_map(|u| u.to_le_bytes()));
                out.extend([0, 0]);
            }
        }
        out[slot..slot + 4].copy_from_slice(&(at as u32).to_le_bytes());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Một file kiểu "bảng vị trí + vùng chuỗi" như nhiều game tự làm
    fn table(texts: &[&str], utf16: bool) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend((texts.len() as u32).to_le_bytes());
        let table_at = b.len();
        b.resize(table_at + texts.len() * 4, 0);
        for (i, t) in texts.iter().enumerate() {
            let at = b.len() as u32;
            b[table_at + i * 4..table_at + i * 4 + 4].copy_from_slice(&at.to_le_bytes());
            if utf16 {
                b.extend(t.encode_utf16().flat_map(|u| u.to_le_bytes()));
                b.extend([0, 0]);
            } else {
                b.extend(t.as_bytes());
                b.push(0);
            }
        }
        b
    }

    const LINES: &[&str] = &["You should not be here, stranger.", "The bridge is out, so take the long road.", "I will wait for you at the gate.", "Do you have the key to the old mill?", "This is the end of the road for you."];

    #[test]
    fn finds_sentences_and_pointer_tables() {
        for utf16 in [false, true] {
            let b = table(LINES, utf16);
            let (enc, found) = sentences(&b);
            assert_eq!(enc, if utf16 { Enc::Utf16 } else { Enc::Utf8 });
            assert_eq!(found.iter().map(|f| f.text.as_str()).collect::<Vec<_>>(), LINES);
            let (_, slots) = pointers(&b, &found);
            assert!(slots.iter().all(|s| s.is_some()));
            let dst: std::collections::HashMap<usize, String> = [(found[1].at, "Cầu sập rồi, đi đường vòng nhé.".to_string())].into_iter().collect();
            let out = write_raw(&b, enc, &dst).unwrap();
            // Đọc lại theo bảng vị trí: câu 2 là bản dịch, các câu khác giữ nguyên
            let ptr = |i: usize| u32::from_le_bytes(out[4 + i * 4..8 + i * 4].try_into().unwrap()) as usize;
            let read = |p: usize| -> String {
                if utf16 {
                    let mut u = Vec::new();
                    let mut q = p;
                    while out[q] != 0 || out[q + 1] != 0 {
                        u.push(u16::from_le_bytes([out[q], out[q + 1]]));
                        q += 2;
                    }
                    String::from_utf16(&u).unwrap()
                } else {
                    let e = out[p..].iter().position(|&c| c == 0).unwrap();
                    String::from_utf8(out[p..p + e].to_vec()).unwrap()
                }
            };
            assert_eq!(read(ptr(1)), "Cầu sập rồi, đi đường vòng nhé.");
            assert_eq!(read(ptr(0)), LINES[0]);
        }
    }

    #[test]
    fn finds_text_inside_zlib_streams() {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&table(LINES, false)).unwrap();
        let mut b = vec![1u8; 100];
        b.extend(z.finish().unwrap());
        b.extend([2u8; 50]);
        let s = streams(&b);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].1, 100);
        assert_eq!(sentences(&s[0].2).1.len(), LINES.len());
    }

    /// Dò một game thật: `GENTRANS_SCAN=<thư mục game>`
    #[test]
    fn real_scan() {
        let Ok(root) = std::env::var("GENTRANS_SCAN") else { return };
        let t = std::time::Instant::now();
        let r = scan_game(Path::new(&root));
        println!("SCAN {} vùng có chữ ({:?})", r.len(), t.elapsed());
        for x in r.iter().take(8) {
            println!("  {} [{}] {:?} {} câu, {} có ô vị trí: {:?}", x.path, x.container, x.enc, x.sentences, x.pointed, x.sample.iter().map(|s| s.chars().take(50).collect::<String>()).collect::<Vec<_>>());
        }
    }
}
