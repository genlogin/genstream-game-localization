//! Gói `.pck` của Godot: đọc danh sách file và nội dung (gói không mã hoá), để tìm bảng chữ của game.

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: String,
    pub offset: u64,
    pub size: u64,
}

fn u32le(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

fn u64le(b: &[u8], p: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(p..p + 8)?.try_into().ok()?))
}

/// Mục lục của gói. `head`: phần đầu file đủ chứa mục lục (với bản 3 là cả file). Trả về None nếu gói mã hoá.
pub fn list(b: &[u8]) -> Option<Vec<Entry>> {
    if b.get(..4)? != b"GDPC" {
        return None;
    }
    let version = u32le(b, 4)?;
    let (mut p, base, flags) = match version {
        1 => (20 + 64, 0u64, 0u32),
        2 => {
            let flags = u32le(b, 20)?;
            (32 + 64, if flags & 2 != 0 { u64le(b, 24)? } else { 0 }, flags)
        }
        3 => {
            let flags = u32le(b, 20)?;
            let base = if flags & 2 != 0 { u64le(b, 24)? } else { 0 };
            (u64le(b, 32)? as usize, base, flags)
        }
        _ => return None,
    };
    if flags & 1 != 0 {
        return None;
    }
    let n = u32le(b, p)? as usize;
    p += 4;
    let mut out = Vec::with_capacity(n.min(1 << 20));
    for _ in 0..n {
        let len = u32le(b, p)? as usize;
        p += 4;
        let path = String::from_utf8_lossy(b.get(p..p + len)?).trim_end_matches('\0').to_string();
        p += len;
        let offset = u64le(b, p)? + base;
        let size = u64le(b, p + 8)?;
        p += 16 + 16;
        if version >= 2 {
            p += 4;
        }
        out.push(Entry { path, offset, size });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    /// Liệt kê file trong một gói thật: `GENTRANS_PCK=<file .pck> [GENTRANS_PAK_FIND=a,b]`
    #[test]
    fn real_pck() {
        let Ok(f) = std::env::var("GENTRANS_PCK") else { return };
        let b = std::fs::read(&f).unwrap();
        let finds: Vec<String> = std::env::var("GENTRANS_PAK_FIND").unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(str::to_lowercase).collect();
        let Some(list) = super::list(&b) else { return println!("PCK không đọc được (có thể mã hoá)") };
        println!("PCK {} file", list.len());
        for e in list.iter().filter(|e| finds.iter().any(|x| e.path.to_lowercase().contains(x))).take(30) {
            let head = b.get(e.offset as usize..(e.offset as usize + 160).min(b.len())).unwrap_or(&[]);
            println!("    {:?}", String::from_utf8_lossy(head));
            println!("  {} ({} byte) {:02x?}", e.path, e.size, head);
        }
    }
}
