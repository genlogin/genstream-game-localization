//! File dữ liệu `.esm`/`.esp` của The Elder Scrolls IV: Oblivion (bản gốc 2006): chữ nằm thẳng trong bản ghi (tên
//! `FULL`, mô tả `DESC`, lời thoại `NAM1` của bản ghi `INFO`). Studio đọc các chuỗi đó và ghi lại file với chữ đã dịch,
//! sửa lại cỡ của bản ghi và của mọi nhóm chứa nó; bản ghi nén (zlib) đã sửa được ghi lại dạng không nén.
//!
//! Lưu ý: game gốc chỉ hiện bảng mã Windows-1252, chữ Việt cần phông vá của cộng đồng.

use std::io::Read;

const HEADER: usize = 20;
const TEXT: &[&[u8; 4]] = &[b"FULL", b"DESC", b"NAM1"];

fn u32le(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

/// Gọi `f` với mỗi bản ghi (không kể nhóm): (loại, mã, dữ liệu đã giải nén)
fn walk(b: &[u8], f: &mut dyn FnMut([u8; 4], u32, &[u8])) -> Option<()> {
    let mut p = 0;
    while p + HEADER <= b.len() {
        let tag: [u8; 4] = b[p..p + 4].try_into().ok()?;
        let size = u32le(b, p + 4)? as usize;
        if &tag == b"GRUP" {
            walk(b.get(p + HEADER..p + size)?, f)?;
            p += size;
            continue;
        }
        let flags = u32le(b, p + 8)?;
        let id = u32le(b, p + 12)?;
        let data = b.get(p + HEADER..p + HEADER + size)?;
        if flags & 0x0004_0000 != 0 {
            let n = u32le(data, 0)? as usize;
            let mut out = Vec::with_capacity(n);
            flate2::read::ZlibDecoder::new(&data[4..]).read_to_end(&mut out).ok()?;
            f(tag, id, &out);
        } else {
            f(tag, id, data);
        }
        p += HEADER + size;
    }
    Some(())
}

/// Các chuỗi chữ trong dữ liệu một bản ghi: (loại trường, thứ tự trong bản ghi, chữ)
fn texts(tag: [u8; 4], data: &[u8]) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    let mut p = 0;
    let mut n = 0;
    while p + 6 <= data.len() {
        let sub: [u8; 4] = data[p..p + 4].try_into().unwrap();
        let size = u16::from_le_bytes([data[p + 4], data[p + 5]]) as usize;
        let Some(body) = data.get(p + 6..p + 6 + size) else { break };
        if TEXT.contains(&&sub) && (&sub != b"NAM1" || &tag == b"INFO") {
            let s = body.strip_suffix(&[0]).unwrap_or(body);
            if !s.is_empty() && !s.contains(&0) {
                out.push((String::from_utf8_lossy(&sub).to_string(), n, s.iter().map(|&c| c as char).collect()));
            }
        }
        n += 1;
        p += 6 + size;
    }
    out
}

/// Mọi câu trong file: (khoá `mã bản ghi:trường:thứ tự`, chữ)
pub fn rows(b: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let _ = walk(b, &mut |tag, id, data| {
        for (sub, n, s) in texts(tag, data) {
            out.push((format!("{id:08X}:{sub}:{n}"), s));
        }
    });
    out
}

fn encode(s: &str) -> Vec<u8> {
    // Giữ ký tự Latin-1 như cũ; chữ ngoài bảng ghi dạng UTF-8 (cần phông vá)
    if s.chars().all(|c| (c as u32) < 256) {
        s.chars().map(|c| c as u8).collect()
    } else {
        s.as_bytes().to_vec()
    }
}

fn patch_record(data: &[u8], id: u32, dst: &std::collections::HashMap<&str, &str>) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    let (mut p, mut n, mut changed) = (0, 0, false);
    while p + 6 <= data.len() {
        let sub = &data[p..p + 4];
        let size = u16::from_le_bytes([data[p + 4], data[p + 5]]) as usize;
        let body = data.get(p + 6..p + 6 + size)?;
        let key = format!("{id:08X}:{}:{n}", String::from_utf8_lossy(sub));
        match dst.get(key.as_str()) {
            Some(t) => {
                let mut v = encode(t);
                v.push(0);
                if v.len() > u16::MAX as usize {
                    v.truncate(u16::MAX as usize - 1);
                    v.push(0);
                }
                out.extend(sub);
                out.extend((v.len() as u16).to_le_bytes());
                out.extend(v);
                changed = true;
            }
            None => out.extend(&data[p..p + 6 + size]),
        }
        n += 1;
        p += 6 + size;
    }
    out.extend(&data[p..]);
    changed.then_some(out)
}

/// File mới với chữ đã thay theo `dst` (khoá như `rows`)
pub fn write(b: &[u8], dst: &std::collections::HashMap<&str, &str>) -> Option<Vec<u8>> {
    fn go(b: &[u8], dst: &std::collections::HashMap<&str, &str>) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(b.len());
        let mut p = 0;
        while p + HEADER <= b.len() {
            let tag = &b[p..p + 4];
            let size = u32le(b, p + 4)? as usize;
            if tag == b"GRUP" {
                let inner = go(b.get(p + HEADER..p + size)?, dst)?;
                out.extend(&b[p..p + 4]);
                out.extend(((inner.len() + HEADER) as u32).to_le_bytes());
                out.extend(&b[p + 8..p + HEADER]);
                out.extend(inner);
                p += size;
                continue;
            }
            let flags = u32le(b, p + 8)?;
            let id = u32le(b, p + 12)?;
            let raw = b.get(p + HEADER..p + HEADER + size)?;
            let data = if flags & 0x0004_0000 != 0 {
                let mut d = Vec::new();
                flate2::read::ZlibDecoder::new(raw.get(4..)?).read_to_end(&mut d).ok()?;
                Some(d)
            } else {
                None
            };
            match patch_record(data.as_deref().unwrap_or(raw), id, dst) {
                Some(new) => {
                    out.extend(tag);
                    out.extend((new.len() as u32).to_le_bytes());
                    out.extend((flags & !0x0004_0000).to_le_bytes());
                    out.extend(&b[p + 12..p + HEADER]);
                    out.extend(new);
                }
                None => out.extend(&b[p..p + HEADER + size]),
            }
            p += HEADER + size;
        }
        Some(out)
    }
    go(b, dst)
}

/// File dữ liệu của game Oblivion bản gốc (Data/*.esm, *.esp)
pub fn plugins(root: &std::path::Path) -> Vec<String> {
    let data = root.join("Data");
    let is_tes4 = |p: &std::path::Path| {
        let mut h = [0u8; 4];
        std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut h)).is_ok() && &h == b"TES4"
    };
    if !data.join("Oblivion.esm").is_file() || !is_tes4(&data.join("Oblivion.esm")) {
        return vec![];
    }
    let mut v: Vec<String> = std::fs::read_dir(&data).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| {
        let l = n.to_ascii_lowercase();
        (l.ends_with(".esm") || l.ends_with(".esp")) && is_tes4(&data.join(n))
    }).map(|n| format!("Data/{n}")).collect();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(tag: &[u8; 4], id: u32, subs: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut d = Vec::new();
        for (s, body) in subs {
            d.extend(*s);
            d.extend((body.len() as u16).to_le_bytes());
            d.extend(*body);
        }
        let mut r = tag.to_vec();
        r.extend((d.len() as u32).to_le_bytes());
        r.extend(0u32.to_le_bytes());
        r.extend(id.to_le_bytes());
        r.extend(0u32.to_le_bytes());
        r.extend(d);
        r
    }

    #[test]
    fn reads_and_rewrites_with_group_sizes() {
        let weap = record(b"WEAP", 0x10, &[(b"EDID", b"IronSword\0"), (b"FULL", b"Iron Sword\0")]);
        let info = record(b"INFO", 0x20, &[(b"NAM1", b"Hail, traveler.\0")]);
        let mut grup = b"GRUP".to_vec();
        grup.extend(((HEADER + weap.len() + info.len()) as u32).to_le_bytes());
        grup.extend([0u8; 12]);
        grup.extend(&weap);
        grup.extend(&info);
        let file = [record(b"TES4", 0, &[(b"HEDR", &[0u8; 12])]), grup].concat();
        assert_eq!(rows(&file), vec![("00000010:FULL:1".to_string(), "Iron Sword".to_string()), ("00000020:NAM1:0".to_string(), "Hail, traveler.".to_string())]);
        let dst: std::collections::HashMap<&str, &str> = [("00000010:FULL:1", "Kiếm sắt tốt")].into_iter().collect();
        let out = write(&file, &dst).unwrap();
        assert_eq!(rows(&out)[0].1.chars().count(), "Kiếm sắt tốt".len());
        assert_eq!(rows(&out)[1].1, "Hail, traveler.");
        assert_eq!(write(&file, &Default::default()).unwrap(), file);
    }

    /// Đọc một file thật: `GENTRANS_TES4=<file .esm>`
    #[test]
    fn real_tes4() {
        let Ok(f) = std::env::var("GENTRANS_TES4") else { return };
        let b = std::fs::read(&f).unwrap();
        let r = rows(&b);
        println!("TES4 {} câu: {:?}", r.len(), r.iter().step_by((r.len() / 5).max(1)).take(5).collect::<Vec<_>>());
        println!("TES4 ghi lại giống hệt khi không đổi gì: {}", write(&b, &Default::default()).as_deref() == Some(&b[..]));
    }
}
