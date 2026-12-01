//! Game Bethesda dùng Creation Engine (Skyrim Special Edition, Fallout 4...): chữ nằm trong các file `.STRINGS`,
//! `.DLSTRINGS`, `.ILSTRINGS` (thư mục `Strings`), thường đóng trong gói `.bsa`. Studio đọc chúng từ gói và ghi bản
//! dịch ra file rời cùng tên trong `Data/Strings`: game ưu tiên file rời hơn file trong gói, gỡ ra là về như cũ.
//!
//! Lưu ý: bản gốc của game chỉ hiện được bảng mã Windows-1252; chữ tiếng Việt cần thêm bản vá font/UTF-8 của cộng đồng.

use std::io::Read;

fn u32le(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

/// Danh sách file trong gói BSA bản 103 tới 105: (đường dẫn viết thường, vị trí, cỡ, có nén không)
pub fn bsa_list(b: &[u8]) -> Option<Vec<(String, usize, usize, bool)>> {
    if b.get(..4)? != b"BSA\0" {
        return None;
    }
    let version = u32le(b, 4)?;
    if !(103..=105).contains(&version) {
        return None;
    }
    let flags = u32le(b, 12)?;
    let folders = u32le(b, 16)? as usize;
    let files = u32le(b, 20)? as usize;
    let folder_names = flags & 1 != 0;
    let compressed_default = flags & 4 != 0;
    let embed = flags & 0x100 != 0 && version >= 104;
    let rec = if version == 105 { 24 } else { 16 };
    let mut p = 36 + folders * rec;
    let mut names: Vec<(String, usize, usize, bool)> = Vec::new();
    // Đọc lại cho đúng: bản ghi thư mục cho biết số file; các khối tên thư mục và bản ghi file xen kẽ nhau
    p = 36 + folders * rec;
    let mut file_recs = Vec::new();
    for i in 0..folders {
        let count = u32le(b, 36 + i * rec + 8)? as usize;
        let dir = if folder_names {
            let n = *b.get(p)? as usize;
            let s = String::from_utf8_lossy(b.get(p + 1..p + n)?).trim_end_matches('\0').to_string();
            p += 1 + n;
            s
        } else {
            String::new()
        };
        for _ in 0..count {
            let size = u32le(b, p + 8)?;
            let off = u32le(b, p + 12)? as usize;
            file_recs.push((dir.clone(), size, off));
            p += 16;
        }
    }

    // Khối tên file
    let mut q = p;
    for (dir, size, off) in file_recs.iter().take(files) {
        let end = q + b.get(q..)?.iter().position(|&c| c == 0)?;
        let name = String::from_utf8_lossy(&b[q..end]).to_string();
        q = end + 1;
        let comp = (size & 0x4000_0000 != 0) != compressed_default;
        let mut start = *off;
        let mut len = (size & 0x3FFF_FFFF) as usize;
        if embed {
            let n = *b.get(start)? as usize;
            start += 1 + n;
            len -= 1 + n;
        }
        names.push((format!("{}/{}", dir.replace('\\', "/"), name).to_ascii_lowercase(), start, len, comp));
    }
    Some(names)
}

/// Khung LZ4 (định dạng frame) như Skyrim SE dùng
fn lz4_frame(src: &[u8], out_len: usize) -> Option<Vec<u8>> {
    if src.get(..4)? != [0x04, 0x22, 0x4D, 0x18] {
        return None;
    }
    let flg = src[4];
    let mut p = 6 + if flg & 0x08 != 0 { 8 } else { 0 } + if flg & 0x01 != 0 { 4 } else { 0 } + 1;
    let mut out = Vec::with_capacity(out_len);
    loop {
        let n = u32le(src, p)?;
        p += 4;
        if n == 0 {
            break;
        }
        let size = (n & 0x7FFF_FFFF) as usize;
        let block = src.get(p..p + size)?;
        if n & 0x8000_0000 != 0 {
            out.extend_from_slice(block);
        } else {
            // Khối có thể tham chiếu dữ liệu của khối trước: giải nối tiếp vào cùng bộ đệm
            let before = out.len();
            let mut tmp = out.clone();
            let got = lz4_with_prefix(block, &mut tmp, out_len)?;
            out = got;
            let _ = before;
        }
        p += size;
        if flg & 0x10 != 0 {
            p += 4;
        }
    }
    (out.len() == out_len).then_some(out)
}

/// Giải một khối LZ4 nối vào sau `prefix` (cho phép tham chiếu ngược vào phần đã có)
fn lz4_with_prefix(src: &[u8], prefix: &mut Vec<u8>, max: usize) -> Option<Vec<u8>> {
    let out = prefix;
    let mut p = 0;
    while p < src.len() {
        let token = src[p];
        p += 1;
        let mut lit = (token >> 4) as usize;
        if lit == 15 {
            loop {
                let c = *src.get(p)?;
                p += 1;
                lit += c as usize;
                if c != 255 {
                    break;
                }
            }
        }
        out.extend_from_slice(src.get(p..p + lit)?);
        p += lit;
        if p >= src.len() {
            break;
        }
        let off = u16::from_le_bytes([*src.get(p)?, *src.get(p + 1)?]) as usize;
        p += 2;
        let mut len = (token & 15) as usize;
        if len == 15 {
            loop {
                let c = *src.get(p)?;
                p += 1;
                len += c as usize;
                if c != 255 {
                    break;
                }
            }
        }
        len += 4;
        if off == 0 || off > out.len() || out.len() + len > max {
            return None;
        }
        let start = out.len() - off;
        for i in 0..len {
            out.push(out[start + i]);
        }
    }
    Some(std::mem::take(out))
}

/// Nội dung một file trong gói BSA
pub fn bsa_read(b: &[u8], start: usize, len: usize, compressed: bool, version: u32) -> Option<Vec<u8>> {
    let data = b.get(start..start + len)?;
    if !compressed {
        return Some(data.to_vec());
    }
    let size = u32le(data, 0)? as usize;
    if version == 105 {
        lz4_frame(&data[4..], size)
    } else {
        let mut out = Vec::with_capacity(size);
        flate2::read::ZlibDecoder::new(&data[4..]).read_to_end(&mut out).ok()?;
        Some(out)
    }
}

fn decode_text(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        // Windows-1252: phần lớn trùng Latin-1
        Err(_) => b.iter().map(|&c| c as char).collect(),
    }
}

/// Các câu trong một file STRINGS: (mã câu, chữ). `lengths`: bản DL/IL có 4 byte độ dài trước mỗi chuỗi.
pub fn strings_read(b: &[u8], lengths: bool) -> Option<Vec<(u32, String)>> {
    let n = u32le(b, 0)? as usize;
    let data = 8 + n * 8;
    let mut out = Vec::with_capacity(n.min(1 << 20));
    for i in 0..n {
        let id = u32le(b, 8 + i * 8)?;
        let mut off = data + u32le(b, 12 + i * 8)? as usize;
        if lengths {
            off += 4;
        }
        let end = off + b.get(off..)?.iter().position(|&c| c == 0)?;
        out.push((id, decode_text(&b[off..end])));
    }
    Some(out)
}

pub fn strings_write(rows: &[(u32, String)], lengths: bool) -> Vec<u8> {
    let mut dir = Vec::new();
    let mut data = Vec::new();
    for (id, s) in rows {
        dir.extend(id.to_le_bytes());
        dir.extend((data.len() as u32).to_le_bytes());
        if lengths {
            data.extend(((s.len() + 1) as u32).to_le_bytes());
        }
        data.extend(s.as_bytes());
        data.push(0);
    }
    let mut out = Vec::new();
    out.extend((rows.len() as u32).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(dir);
    out.extend(data);
    out
}

/// Các file STRINGS tiếng Anh của game: (tên file, nội dung gốc). Lấy file rời trong `Data/Strings` (bản sao lưu nếu
/// đang cài bản vá) rồi tới file trong các gói `.bsa`.
pub fn english_strings(root: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let mut loose: Vec<(String, String)> = Vec::new();
    let is_en = |n: &str| {
        let l = n.to_ascii_lowercase();
        l.contains("_english.") && (l.ends_with(".strings") || l.ends_with(".dlstrings") || l.ends_with(".ilstrings"))
    };
    for f in crate::loc::walk(root, &["strings", "dlstrings", "ilstrings"]) {
        let name = f.rsplit('/').next().unwrap_or("").to_string();
        if is_en(&name) && f.to_ascii_lowercase().starts_with("data/strings/") {
            let backup = root.join(crate::loc::installer::BACKUP_DIR).join(&f);
            // File rời không có bản sao lưu có thể là bản dịch Studio đã cài: chỉ dùng khi gói .bsa không có file đó
            if backup.is_file() {
                if let Ok(b) = std::fs::read(backup) {
                    out.push((name, b));
                }
            } else {
                loose.push((name, f.clone()));
            }
        }
    }
    for bsa in crate::loc::walk(root, &["bsa"]) {
        let l = bsa.to_ascii_lowercase();
        if !(l.contains("interface") || l.contains("strings") || l.contains("misc") || l.contains("cc")) {
            continue;
        }
        let Ok(b) = std::fs::read(root.join(&bsa)) else { continue };
        let version = u32le(&b, 4).unwrap_or(0);
        for (path, start, len, comp) in bsa_list(&b).unwrap_or_default() {
            let name = path.rsplit('/').next().unwrap_or("").to_string();
            if path.starts_with("strings/") && is_en(&name) && !out.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                if let Some(d) = bsa_read(&b, start, len, comp, version) {
                    out.push((name, d));
                }
            }
        }
    }
    for (name, f) in loose {
        if !out.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
            if let Ok(b) = std::fs::read(root.join(&f)) {
                out.push((name, b));
            }
        }
    }
    out
}

/// Game Creation Engine có chữ trong file STRINGS
pub fn detect_files(root: &std::path::Path) -> bool {
    root.join("Data").is_dir() && crate::loc::walk(&root.join("Data"), &["esm"]).iter().any(|_| true) && !english_strings(root).is_empty()
}

/// Các câu: (tên file, mã câu, chữ)
pub fn rows(root: &std::path::Path) -> Vec<(String, u32, String)> {
    english_strings(root).into_iter().flat_map(|(name, b)| {
        let dl = !name.to_ascii_lowercase().ends_with(".strings");
        strings_read(&b, dl).unwrap_or_default().into_iter().map(move |(id, s)| (name.clone(), id, s))
    }).collect()
}

/// File STRINGS mới cho từng file gốc có câu đã dịch: (tên file, nội dung). `dst`: (tên file, mã câu) -> chữ mới
pub fn build(root: &std::path::Path, dst: &std::collections::HashMap<(String, u32), String>) -> Vec<(String, Vec<u8>)> {
    english_strings(root).into_iter().filter(|(name, _)| dst.keys().any(|(n, _)| n == name)).filter_map(|(name, b)| {
        let dl = !name.to_ascii_lowercase().ends_with(".strings");
        let rows: Vec<(u32, String)> = strings_read(&b, dl)?.into_iter().map(|(id, s)| {
            let t = dst.get(&(name.clone(), id)).cloned().unwrap_or(s);
            (id, t)
        }).collect();
        Some((name, strings_write(&rows, dl)))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_round_trip() {
        let rows = vec![(1u32, "Iron Sword".to_string()), (7, "Whiterun".to_string())];
        for dl in [false, true] {
            assert_eq!(strings_read(&strings_write(&rows, dl), dl).unwrap(), rows);
        }
    }

    /// Đọc chữ của một game thật: `GENTRANS_BETHESDA=<thư mục game>`
    #[test]
    fn real_game() {
        let Ok(root) = std::env::var("GENTRANS_BETHESDA") else { return };
        for (name, b) in english_strings(std::path::Path::new(&root)) {
            let dl = !name.to_ascii_lowercase().ends_with(".strings");
            let rows = strings_read(&b, dl).unwrap_or_default();
            println!("BETH {name}: {} câu, ghi lại giống hệt {}: {:?}", rows.len(), strings_write(&rows, dl) == b, rows.iter().take(3).collect::<Vec<_>>());
        }
    }
}

#[cfg(test)]
mod list_dump {
    /// Liệt kê file trong một gói BSA: `GENTRANS_BSA=<file> [GENTRANS_PAK_FIND=a]`
    #[test]
    fn real_bsa() {
        let Ok(f) = std::env::var("GENTRANS_BSA") else { return };
        let b = std::fs::read(&f).unwrap();
        let find = std::env::var("GENTRANS_PAK_FIND").unwrap_or_default();
        let l = super::bsa_list(&b);
        println!("BSA {:?} file", l.as_ref().map(|x| x.len()));
        for (p, s, n, c) in l.unwrap_or_default().iter().filter(|x| x.0.contains(&find)).take(20) {
            println!("  {p} {s} {n} {c}");
        }
    }
}
