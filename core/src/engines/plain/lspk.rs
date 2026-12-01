//! Gói LSPK của Larian (Baldur's Gate 3, Divinity: Original Sin 2): đọc file chữ `.loca` trong gói ngôn ngữ (vd.
//! `Data/Localization/English.pak`) và ghi lại gói với bản đã dịch. Đọc gói bản 15 tới 18, nén LZ4 hoặc zlib.

use crate::loc::unity_bundle::lz4_block;
use std::io::Read;

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    offset: u64,
    flags: u8,
    disk: u32,
    size: u32,
}

/// Khối LZ4 chỉ gồm chữ thường (không nén): hợp lệ với mọi bộ giải LZ4, dùng khi ghi lại
fn lz4_store(src: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len() + src.len() / 255 + 16);
    let n = src.len();
    if n >= 15 {
        out.push(0xF0);
        let mut left = n - 15;
        while left >= 255 {
            out.push(255);
            left -= 255;
        }
        out.push(left as u8);
    } else {
        out.push((n as u8) << 4);
    }
    out.extend_from_slice(src);
    out
}

fn le32(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

/// Mục lục của gói. `raw`: cả file gói.
pub fn list(raw: &[u8]) -> Option<(u32, Vec<Entry>)> {
    if raw.get(..4)? != b"LSPK" {
        return None;
    }
    let version = le32(raw, 4)?;
    if !(15..=18).contains(&version) {
        return None;
    }
    let list_at = u64::from_le_bytes(raw.get(8..16)?.try_into().ok()?) as usize;
    let n = le32(raw, list_at)? as usize;
    let csize = le32(raw, list_at + 4)? as usize;
    let entry_size = if version >= 18 { 272 } else { 296 };
    let table = lz4_block(raw.get(list_at + 8..list_at + 8 + csize)?, n * entry_size)?;
    let mut out = Vec::with_capacity(n);
    for c in table.chunks_exact(entry_size) {
        let end = c[..256].iter().position(|&x| x == 0).unwrap_or(256);
        let name = String::from_utf8_lossy(&c[..end]).to_string();
        let (offset, flags, disk, size) = if version >= 18 {
            (le32(c, 256)? as u64 | (u16::from_le_bytes([c[260], c[261]]) as u64) << 32, c[263], le32(c, 264)?, le32(c, 268)?)
        } else {
            (u64::from_le_bytes(c[256..264].try_into().ok()?), c[265], le32(c, 268)?, le32(c, 272)?)
        };
        out.push(Entry { name, offset, flags, disk, size });
    }
    Some((version, out))
}

/// Nội dung một file trong gói
pub fn read(raw: &[u8], e: &Entry) -> Option<Vec<u8>> {
    let data = raw.get(e.offset as usize..e.offset as usize + e.disk as usize)?;
    match e.flags & 0x0f {
        0 => Some(data.to_vec()),
        1 => {
            let mut out = Vec::with_capacity(e.size as usize);
            flate2::read::ZlibDecoder::new(data).read_to_end(&mut out).ok()?;
            Some(out)
        }
        2 => lz4_block(data, e.size as usize),
        _ => None,
    }
}

/// Gói mới (bản 18, một phần, không nén file) với các file cho trước thay thế file cùng tên; file khác chép nguyên
pub fn rewrite(raw: &[u8], replace: &std::collections::HashMap<String, Vec<u8>>) -> Option<Vec<u8>> {
    let (_, entries) = list(raw)?;
    let mut out = raw.get(..40)?.to_vec();
    out[4..8].copy_from_slice(&18u32.to_le_bytes());
    let mut table = Vec::with_capacity(entries.len() * 272);
    for e in &entries {
        let (data, flags, size) = match replace.get(&e.name) {
            Some(d) => (d.clone(), 0u8, d.len() as u32),
            None => (raw.get(e.offset as usize..e.offset as usize + e.disk as usize)?.to_vec(), e.flags, e.size),
        };
        let off = out.len() as u64;
        out.extend(&data);
        let mut name = [0u8; 256];
        let nb = e.name.as_bytes();
        name[..nb.len().min(255)].copy_from_slice(&nb[..nb.len().min(255)]);
        table.extend(name);
        table.extend((off as u32).to_le_bytes());
        table.extend(((off >> 32) as u16).to_le_bytes());
        table.push(0); // phần gói
        table.push(flags);
        table.extend((data.len() as u32).to_le_bytes());
        table.extend((if flags & 0x0f == 0 { 0 } else { size }).to_le_bytes());
    }
    let list_at = out.len() as u64;
    let packed = lz4_store(&table);
    out.extend((entries.len() as u32).to_le_bytes());
    out.extend((packed.len() as u32).to_le_bytes());
    out.extend(packed);
    let list_size = (out.len() as u64 - list_at) as u32;
    out[8..16].copy_from_slice(&list_at.to_le_bytes());
    out[16..20].copy_from_slice(&list_size.to_le_bytes());
    out[22..38].fill(0); // MD5 không bắt buộc
    out[38..40].copy_from_slice(&1u16.to_le_bytes());
    Some(out)
}

/// File chữ `.loca`: (khoá, bản, chữ)
pub fn loca_read(b: &[u8]) -> Option<Vec<(String, u16, String)>> {
    if b.get(..4)? != b"LOCA" {
        return None;
    }
    let n = le32(b, 4)? as usize;
    let mut text_at = le32(b, 8)? as usize;
    let mut out = Vec::with_capacity(n.min(1 << 22));
    for i in 0..n {
        let e = 12 + i * 70;
        let k = b.get(e..e + 64)?;
        let key = String::from_utf8_lossy(&k[..k.iter().position(|&x| x == 0).unwrap_or(64)]).to_string();
        let version = u16::from_le_bytes([b[e + 64], b[e + 65]]);
        let len = le32(b, e + 66)? as usize;
        let s = b.get(text_at..text_at + len)?;
        let s = s.strip_suffix(&[0]).unwrap_or(s);
        out.push((key, version, String::from_utf8_lossy(s).to_string()));
        text_at += len;
    }
    Some(out)
}

pub fn loca_write(rows: &[(String, u16, String)]) -> Vec<u8> {
    let mut out = b"LOCA".to_vec();
    out.extend((rows.len() as u32).to_le_bytes());
    out.extend(((12 + rows.len() * 70) as u32).to_le_bytes());
    for (k, v, s) in rows {
        let mut key = [0u8; 64];
        key[..k.len().min(63)].copy_from_slice(&k.as_bytes()[..k.len().min(63)]);
        out.extend(key);
        out.extend(v.to_le_bytes());
        out.extend(((s.len() + 1) as u32).to_le_bytes());
    }
    for (_, _, s) in rows {
        out.extend(s.as_bytes());
        out.push(0);
    }
    out
}

/// Gói ngôn ngữ tiếng Anh của game Larian trong thư mục cài
pub fn english_paks(root: &std::path::Path) -> Vec<String> {
    crate::loc::walk(root, &["pak"]).into_iter().filter(|f| f.to_ascii_lowercase().ends_with("localization/english.pak")).collect()
}

/// Các câu trong gói: (khoá, chữ), lấy từ mọi file .loca
pub fn pak_rows(raw: &[u8]) -> Vec<(String, String)> {
    let Some((_, entries)) = list(raw) else { return vec![] };
    let mut seen = std::collections::HashSet::new();
    entries.iter().filter(|e| e.name.to_ascii_lowercase().ends_with(".loca")).filter_map(|e| read(raw, e).and_then(|b| loca_read(&b))).flatten().filter(|(k, _, _)| seen.insert(k.clone())).map(|(k, _, s)| (k, s)).collect()
}

/// Gói mới với chữ đã thay theo `dst` (khoá -> chữ mới)
pub fn pak_write(raw: &[u8], dst: &std::collections::HashMap<&str, &str>) -> Option<Vec<u8>> {
    let (_, entries) = list(raw)?;
    let mut replace = std::collections::HashMap::new();
    for e in entries.iter().filter(|e| e.name.to_ascii_lowercase().ends_with(".loca")) {
        let rows = loca_read(&read(raw, e)?)?;
        let rows: Vec<(String, u16, String)> = rows.into_iter().map(|(k, v, s)| {
            let t = dst.get(k.as_str()).map(|x| x.to_string()).unwrap_or(s);
            (k, v, t)
        }).collect();
        replace.insert(e.name.clone(), loca_write(&rows));
    }
    rewrite(raw, &replace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_lz4_reads_back() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 7) as u8).collect();
        assert_eq!(lz4_block(&lz4_store(&data), data.len()).unwrap(), data);
        assert_eq!(lz4_block(&lz4_store(b"abc"), 3).unwrap(), b"abc");
    }

    #[test]
    fn loca_round_trip() {
        let rows = vec![("h1".to_string(), 1u16, "Hello".to_string()), ("h2".to_string(), 3, "Bye".to_string())];
        assert_eq!(loca_read(&loca_write(&rows)).unwrap(), rows);
    }

    /// Đọc và ghi lại một gói thật: `GENTRANS_LSPK=<English.pak>`
    #[test]
    fn real_lspk() {
        let Ok(f) = std::env::var("GENTRANS_LSPK") else { return };
        let raw = std::fs::read(&f).unwrap();
        let (v, entries) = list(&raw).unwrap();
        println!("LSPK bản {v}, {} file: {:?}", entries.len(), entries.iter().take(4).map(|e| (&e.name, e.flags, e.size)).collect::<Vec<_>>());
        let rows = pak_rows(&raw);
        println!("LSPK {} câu: {:?}", rows.len(), rows.iter().take(3).collect::<Vec<_>>());
        let dst: std::collections::HashMap<&str, &str> = rows.first().map(|r| (r.0.as_str(), "Xin chào")).into_iter().collect();
        let out = pak_write(&raw, &dst).unwrap();
        let back = pak_rows(&out);
        println!("LSPK ghi lại {} byte, đọc lại {} câu, câu đầu: {:?}", out.len(), back.len(), back.first());
    }
}
