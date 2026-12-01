//! Game của FromSoftware dùng định dạng Souls (Dark Souls Remastered và các game cùng đời): chữ nằm trong file
//! `msg/ENGLISH/*.msgbnd.dcx`, tức một gói BND3 nén DCX (zlib) chứa các bảng chữ FMG. Studio đọc từng bảng FMG và ghi
//! lại cả gói với bảng đã dịch, giữ nguyên mọi thứ khác.

use std::io::{Read, Write};

fn be32(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

fn le32(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

/// Giải nén DCX kiểu DFLT (zlib). Trả về (phần đầu DCX giữ để ghi lại, dữ liệu đã giải nén)
pub fn dcx_unpack(raw: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    if raw.get(..4)? != b"DCX\0" || raw.get(0x28..0x2c)? != b"DFLT" {
        return None;
    }
    let size = be32(raw, 0x1c)? as usize;
    let at = raw.windows(4).position(|w| w == b"DCA\0")? + 8;
    let mut out = Vec::with_capacity(size);
    flate2::read::ZlibDecoder::new(raw.get(at..)?).take(size as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() == size).then(|| (raw[..at].to_vec(), out))
}

/// Nén lại DCX với phần đầu cũ (sửa hai ô cỡ)
pub fn dcx_pack(head: &[u8], data: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let _ = z.write_all(data);
    let comp = z.finish().unwrap_or_default();
    let mut out = head.to_vec();
    out[0x1c..0x20].copy_from_slice(&(data.len() as u32).to_be_bytes());
    out[0x20..0x24].copy_from_slice(&(comp.len() as u32).to_be_bytes());
    out.extend(comp);
    out
}

/// Một file trong gói BND3: vị trí các ô trong bảng mục lục để sửa khi ghi lại
#[derive(Debug, Clone)]
pub struct BndFile {
    pub name: String,
    pub data: Vec<u8>,
    /// Vị trí ô cỡ, ô vị trí dữ liệu, ô cỡ gốc (nếu có) trong phần đầu
    size_at: usize,
    offset_at: usize,
    usize_at: Option<usize>,
}

/// Đọc gói BND3 (little-endian, kiểu của bản PC). Trả về (phần đầu tới hết mục lục và tên, các file)
pub fn bnd3_read(b: &[u8]) -> Option<(Vec<u8>, Vec<BndFile>)> {
    if b.get(..4)? != b"BND3" || b[0xd] != 0 {
        return None;
    }
    let raw_fmt = b[0xc];
    // Byte định dạng có thể viết ngược thứ tự bit
    let fmt = if b[0xe] == 0 { raw_fmt.reverse_bits() } else { raw_fmt };
    let (ids, names, long_off, comp) = (fmt & 2 != 0, fmt & 0xc != 0, fmt & 0x10 != 0, fmt & 0x20 != 0);
    let count = le32(b, 0x10)? as usize;
    if count > 100_000 {
        return None;
    }
    let mut p = 0x20;
    let mut files = Vec::new();
    let mut first_data = b.len();
    for _ in 0..count {
        p += 4; // cờ của file
        let size_at = p;
        let size = le32(b, p)? as usize;
        p += 4;
        let offset_at = p;
        let offset = if long_off { u64::from_le_bytes(b.get(p..p + 8)?.try_into().ok()?) as usize } else { le32(b, p)? as usize };
        p += if long_off { 8 } else { 4 };
        if ids {
            p += 4;
        }
        let name = if names {
            let at = le32(b, p)? as usize;
            p += 4;
            let end = at + b.get(at..)?.iter().position(|&c| c == 0)?;
            b[at..end].iter().map(|&c| c as char).collect()
        } else {
            String::new()
        };
        let usize_at = if comp {
            let at = p;
            p += if long_off { 8 } else { 4 };
            Some(at)
        } else {
            None
        };
        first_data = first_data.min(offset);
        files.push(BndFile { name, data: b.get(offset..offset + size)?.to_vec(), size_at, offset_at, usize_at });
        let _ = long_off;
    }
    Some((b[..first_data].to_vec(), files))
}

/// Ghi lại gói BND3 với nội dung file mới (giữ thứ tự, căn mỗi file theo 16 byte)
pub fn bnd3_write(head: &[u8], files: &[BndFile]) -> Vec<u8> {
    let mut out = head.to_vec();
    let mut offsets = Vec::new();
    for f in files {
        while out.len() % 16 != 0 {
            out.push(0);
        }
        offsets.push(out.len());
        out.extend(&f.data);
    }
    for (f, off) in files.iter().zip(offsets) {
        out[f.size_at..f.size_at + 4].copy_from_slice(&(f.data.len() as u32).to_le_bytes());
        out[f.offset_at..f.offset_at + 4].copy_from_slice(&(off as u32).to_le_bytes());
        if let Some(u) = f.usize_at {
            out[u..u + 4].copy_from_slice(&(f.data.len() as u32).to_le_bytes());
        }
    }
    out
}

/// Bảng chữ FMG (bản 1, Dark Souls): (mã câu, chữ). Câu trống bị bỏ qua.
pub fn fmg_read(b: &[u8]) -> Option<Vec<(i32, String)>> {
    if b.get(1)? != &0 || !matches!(b.get(2)?, 0 | 1) {
        return None;
    }
    let groups = le32(b, 0xc)? as usize;
    let strings = le32(b, 0x10)? as usize;
    let table = le32(b, 0x14)? as usize;
    if groups > 1 << 20 || strings > 1 << 22 {
        return None;
    }
    let mut out = Vec::new();
    for g in 0..groups {
        let at = 0x1c + g * 12;
        let (index, first, last) = (le32(b, at)? as usize, le32(b, at + 4)? as i32, le32(b, at + 8)? as i32);
        for (k, id) in (first..=last).enumerate() {
            let off = le32(b, table + (index + k) * 4)? as usize;
            if off == 0 {
                continue;
            }
            let mut u = Vec::new();
            let mut q = off;
            loop {
                let c = u16::from_le_bytes([*b.get(q)?, *b.get(q + 1)?]);
                if c == 0 {
                    break;
                }
                u.push(c);
                q += 2;
            }
            out.push((id, String::from_utf16_lossy(&u)));
        }
    }
    Some(out)
}

/// Ghi lại bảng FMG với chữ đã thay theo `dst` (mã câu -> chữ mới): giữ nguyên nhóm, bảng vị trí dựng lại
pub fn fmg_write(b: &[u8], dst: &std::collections::HashMap<i32, String>) -> Option<Vec<u8>> {
    let groups = le32(b, 0xc)? as usize;
    let strings = le32(b, 0x10)? as usize;
    let table = le32(b, 0x14)? as usize;
    let rows = fmg_read(b)?;
    let text: std::collections::HashMap<i32, String> = rows.into_iter().collect();
    let mut ids = vec![None; strings];
    for g in 0..groups {
        let at = 0x1c + g * 12;
        let (index, first, last) = (le32(b, at)? as usize, le32(b, at + 4)? as i32, le32(b, at + 8)? as i32);
        for (k, id) in (first..=last).enumerate() {
            if let Some(slot) = ids.get_mut(index + k) {
                *slot = Some(id);
            }
        }
    }
    let mut out = b[..table].to_vec();
    let strings_at = table + strings * 4;
    out.resize(strings_at, 0);
    for (i, id) in ids.iter().enumerate() {
        let Some(id) = id else { continue };
        let Some(s) = dst.get(id).or_else(|| text.get(id)) else { continue };
        let off = out.len();
        out[table + i * 4..table + i * 4 + 4].copy_from_slice(&(off as u32).to_le_bytes());
        out.extend(s.encode_utf16().flat_map(|u| u.to_le_bytes()));
        out.extend([0, 0]);
    }
    let size = out.len() as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmg(rows: &[(i32, &str)]) -> Vec<u8> {
        let mut b = vec![0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0];
        b.extend(1u32.to_le_bytes());
        b.extend((rows.len() as u32).to_le_bytes());
        let table = 0x1c + 12;
        b.extend((table as u32).to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend((rows[0].0).to_le_bytes());
        b.extend((rows[rows.len() - 1].0).to_le_bytes());
        b.resize(table + rows.len() * 4, 0);
        for (i, (_, s)) in rows.iter().enumerate() {
            if s.is_empty() {
                continue;
            }
            let off = b.len() as u32;
            b[table + i * 4..table + i * 4 + 4].copy_from_slice(&off.to_le_bytes());
            b.extend(s.encode_utf16().flat_map(|u| u.to_le_bytes()));
            b.extend([0, 0]);
        }
        let n = b.len() as u32;
        b[4..8].copy_from_slice(&n.to_le_bytes());
        b
    }

    #[test]
    fn fmg_round_trip() {
        let b = fmg(&[(10, "Dagger"), (11, ""), (12, "Longsword")]);
        assert_eq!(fmg_read(&b).unwrap(), vec![(10, "Dagger".to_string()), (12, "Longsword".to_string())]);
        let dst: std::collections::HashMap<i32, String> = [(12, "Trường kiếm".to_string())].into_iter().collect();
        let out = fmg_write(&b, &dst).unwrap();
        assert_eq!(fmg_read(&out).unwrap(), vec![(10, "Dagger".to_string()), (12, "Trường kiếm".to_string())]);
        assert_eq!(fmg_write(&b, &Default::default()).unwrap(), b);
    }

    /// Đọc một file thật: `GENTRANS_SOULS=<file .msgbnd.dcx>`
    #[test]
    fn real_msgbnd() {
        let Ok(f) = std::env::var("GENTRANS_SOULS") else { return };
        let raw = std::fs::read(&f).unwrap();
        let Some((head, data)) = dcx_unpack(&raw) else { return println!("SOULS không giải nén được DCX") };
        println!("SOULS DCX {} byte, đầu {:02x?}", data.len(), &data[..32.min(data.len())]);
        let Some((bh, files)) = bnd3_read(&data) else { return println!("SOULS không đọc được BND3") };
        println!("SOULS BND3 {} file, phần đầu {} byte, ghi lại giống hệt: {}", files.len(), bh.len(), bnd3_write(&bh, &files) == data);
        for fl in files.iter().take(30) {
            let rows = fmg_read(&fl.data);
            println!("  {} ({} byte): {:?}", fl.name, fl.data.len(), rows.as_ref().map(|r| (r.len(), r.iter().take(2).cloned().collect::<Vec<_>>(), fmg_write(&fl.data, &Default::default()).as_deref() == Some(&fl.data[..]))));
        }
        let _ = (head, dcx_pack);
    }
}

/// Các gói chữ tiếng Anh của game Souls trong thư mục cài (vd. `msg/ENGLISH/item.msgbnd.dcx`)
pub fn english_bundles(root: &std::path::Path) -> Vec<String> {
    crate::loc::walk(root, &["dcx"]).into_iter().filter(|f| {
        let l = f.to_ascii_lowercase();
        l.ends_with(".msgbnd.dcx") && (l.contains("/english/") || l.contains("engus") || l.contains("/en/"))
    }).collect()
}

/// Các câu trong một gói chữ: (khoá `tên bảng#mã câu`, chữ)
pub fn bundle_rows(raw: &[u8]) -> Vec<(String, String)> {
    let Some((_, data)) = dcx_unpack(raw) else { return vec![] };
    let Some((_, files)) = bnd3_read(&data) else { return vec![] };
    let mut out = Vec::new();
    for f in files {
        let name = f.name.rsplit(|c| c == '/' || c == char::from(92)).next().unwrap_or("").to_string();
        for (id, s) in fmg_read(&f.data).unwrap_or_default() {
            out.push((format!("{name}#{id}"), s));
        }
    }
    out
}

/// Gói chữ mới với chữ đã thay theo `dst` (khoá `tên bảng#mã câu` -> chữ mới)
pub fn bundle_write(raw: &[u8], dst: &std::collections::HashMap<&str, &str>) -> Option<Vec<u8>> {
    let (head, data) = dcx_unpack(raw)?;
    let (bh, mut files) = bnd3_read(&data)?;
    for f in &mut files {
        let name = f.name.rsplit(|c| c == '/' || c == char::from(92)).next().unwrap_or("").to_string();
        let mine: std::collections::HashMap<i32, String> = dst.iter().filter_map(|(k, v)| {
            let (n, id) = k.rsplit_once('#')?;
            (n == name).then(|| Some((id.parse().ok()?, v.to_string()))).flatten()
        }).collect();
        if !mine.is_empty() {
            f.data = fmg_write(&f.data, &mine)?;
        }
    }
    Some(dcx_pack(&head, &bnd3_write(&bh, &files)))
}
