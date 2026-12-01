//! Bảng chữ `.gxt` của Grand Theft Auto đời cũ (định dạng bản 4): San Andreas (8 bit mỗi ký tự) và GTA IV (16 bit).
//! Đọc từng bảng (MAIN và các bảng nhiệm vụ), ghi lại cả file với chữ đã dịch. Mã khoá là CRC32 của tên câu nên giữ
//! nguyên.
//!
//! Lưu ý: phông chữ gốc của game có bảng ký tự riêng, chữ tiếng Việt cần phông do cộng đồng vá.

fn u32le(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

/// Một bảng: (tên bảng, các câu (mã băm khoá, chữ thô))
pub type Table = (String, Vec<(u32, Vec<u8>)>);

/// Đọc file: (số byte mỗi ký tự: 1 với San Andreas, 2 với GTA IV; các bảng)
pub fn read(b: &[u8]) -> Option<(usize, Vec<Table>)> {
    let width = match b.get(2..4)? {
        [8, 0] => 1,
        [16, 0] => 2,
        _ => return None,
    };
    if u16::from_le_bytes([*b.first()?, *b.get(1)?]) != 4 || b.get(4..8)? != b"TABL" {
        return None;
    }
    let size = u32le(b, 8)? as usize;
    let mut tables = Vec::new();
    for i in 0..size / 12 {
        let at = 12 + i * 12;
        let name = String::from_utf8_lossy(b.get(at..at + 8)?).trim_end_matches('\0').to_string();
        let mut p = u32le(b, at + 8)? as usize;
        if name != "MAIN" {
            p += 8;
        }
        if b.get(p..p + 4)? != b"TKEY" {
            return None;
        }
        let ksize = u32le(b, p + 4)? as usize;
        let keys = p + 8;
        let dat = keys + ksize;
        if b.get(dat..dat + 4)? != b"TDAT" {
            return None;
        }
        let data = dat + 8;
        let mut rows = Vec::with_capacity(ksize / 8);
        for k in 0..ksize / 8 {
            let off = u32le(b, keys + k * 8)? as usize;
            let hash = u32le(b, keys + k * 8 + 4)?;
            let s = data + off;
            let mut end = s;
            while b.get(end..end + width)?.iter().any(|&c| c != 0) {
                end += width;
            }
            rows.push((hash, b[s..end].to_vec()));
        }
        tables.push((name, rows));
    }
    Some((width, tables))
}

pub fn write(width: usize, tables: &[Table]) -> Vec<u8> {
    let mut out = vec![4, 0, (width * 8) as u8, 0];
    out.extend(b"TABL");
    out.extend(((tables.len() * 12) as u32).to_le_bytes());
    let dir = out.len();
    out.resize(dir + tables.len() * 12, 0);
    for (i, (name, rows)) in tables.iter().enumerate() {
        let at = dir + i * 12;
        let mut n = [0u8; 8];
        n[..name.len().min(8)].copy_from_slice(&name.as_bytes()[..name.len().min(8)]);
        out[at..at + 8].copy_from_slice(&n);
        let here = out.len() as u32;
        out[at + 8..at + 12].copy_from_slice(&here.to_le_bytes());
        if name != "MAIN" {
            out.extend(n);
        }
        let mut data = Vec::new();
        let mut keys = Vec::new();
        for (hash, s) in rows {
            keys.extend((data.len() as u32).to_le_bytes());
            keys.extend(hash.to_le_bytes());
            data.extend(s);
            data.extend(std::iter::repeat_n(0u8, width));
        }
        out.extend(b"TKEY");
        out.extend((keys.len() as u32).to_le_bytes());
        out.extend(keys);
        out.extend(b"TDAT");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    out
}

/// File `.gxt` tiếng Anh của game (`text/american.gxt`, `text/english.gxt`)
pub fn english_files(root: &std::path::Path) -> Vec<String> {
    crate::loc::walk(root, &["gxt"])
        .into_iter()
        .filter(|f| {
            let n = f.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
            n == "american.gxt" || n == "english.gxt"
        })
        .collect()
}

pub fn decode(width: usize, s: &[u8]) -> String {
    if width == 2 {
        return String::from_utf16_lossy(&s.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
    }
    s.iter().map(|&c| c as char).collect()
}

/// Chữ mới dạng byte theo độ rộng ký tự của file
pub fn encode(width: usize, s: &str) -> Vec<u8> {
    if width == 2 {
        return s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    }
    s.as_bytes().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let t: Vec<Table> = vec![("MAIN".into(), vec![(1, b"Hello".to_vec()), (2, b"Bye".to_vec())]), ("INTRO".into(), vec![(3, b"Go to ~y~Grove Street".to_vec())])];
        assert_eq!(read(&write(1, &t)).unwrap(), (1, t.clone()));
        let w: Vec<Table> = vec![("MAIN".into(), vec![(1, encode(2, "Niko")), (2, encode(2, "Roman"))])];
        let (width, back) = read(&write(2, &w)).unwrap();
        assert_eq!((width, decode(2, &back[0].1[1].1)), (2, "Roman".to_string()));
    }

    /// Đọc một file thật: `GENTRANS_GXT=<file>`
    #[test]
    fn real_gxt() {
        let Ok(f) = std::env::var("GENTRANS_GXT") else { return };
        let b = std::fs::read(&f).unwrap();
        match read(&b) {
            None => println!("GXT không đọc được"),
            Some((w, t)) => println!("GXT {} bảng, {} câu: {:?}", t.len(), t.iter().map(|x| x.1.len()).sum::<usize>(), t[0].1.iter().take(3).map(|r| decode(w, &r.1)).collect::<Vec<_>>()),
        }
    }
}
