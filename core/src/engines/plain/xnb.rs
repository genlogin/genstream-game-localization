//! File `.xnb` của XNA và MonoGame (Stardew Valley và nhiều game indie): đọc bảng chữ dạng `Dictionary<string, string>`
//! và ghi lại bản đã dịch. File nén LZX hoặc LZ4 được giải nén khi đọc; bản ghi lại để không nén (game đọc được cả hai).

const MAGIC: &[u8; 3] = b"XNB";
const DICT: &str = "Microsoft.Xna.Framework.Content.DictionaryReader";
const STRING: &str = "Microsoft.Xna.Framework.Content.StringReader";

fn lzx(src: &[u8], out_len: usize) -> Option<Vec<u8>> {
    let mut dec = lzxd::Lzxd::new(lzxd::WindowSize::KB64);
    let mut out = Vec::with_capacity(out_len);
    let mut p = 0;
    while p + 2 <= src.len() && out.len() < out_len {
        let (mut hi, mut lo) = (src[p], src[p + 1]);
        p += 2;
        let mut block = (hi as usize) << 8 | lo as usize;
        let mut frame = 0x8000usize;
        if hi == 0xFF {
            hi = lo;
            lo = *src.get(p)?;
            p += 1;
            frame = (hi as usize) << 8 | lo as usize;
            hi = *src.get(p)?;
            lo = *src.get(p + 1)?;
            p += 2;
            block = (hi as usize) << 8 | lo as usize;
        }
        if block == 0 || frame == 0 {
            break;
        }
        let chunk = src.get(p..p + block)?;
        out.extend_from_slice(dec.decompress_next(chunk, frame.min(out_len - out.len())).ok()?);
        p += block;
    }
    (out.len() == out_len).then_some(out)
}

/// Nội dung đã giải nén của file `.xnb` (phần sau phần đầu 10 byte)
fn content(raw: &[u8]) -> Option<(u8, u8, Vec<u8>)> {
    if raw.len() < 10 || &raw[..3] != MAGIC {
        return None;
    }
    let (platform, version, flags) = (raw[3], raw[4], raw[5]);
    let _ = version;
    if flags & 0x80 != 0 || flags & 0x40 != 0 {
        let size = u32::from_le_bytes(raw.get(10..14)?.try_into().ok()?) as usize;
        if size > 64 << 20 {
            return None;
        }
        let body = &raw[14..];
        let out = if flags & 0x80 != 0 { lzx(body, size)? } else { crate::loc::unity_bundle::lz4_block(body, size)? };
        return Some((platform, flags & 0x3f, out));
    }
    Some((platform, flags, raw[10..].to_vec()))
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl Rd<'_> {
    fn u7(&mut self) -> Option<usize> {
        let (mut v, mut shift) = (0usize, 0);
        loop {
            let c = *self.b.get(self.p)?;
            self.p += 1;
            v |= ((c & 0x7f) as usize) << shift;
            if c & 0x80 == 0 {
                return Some(v);
            }
            shift += 7;
            if shift > 28 {
                return None;
            }
        }
    }
    fn string(&mut self) -> Option<String> {
        let n = self.u7()?;
        let s = std::str::from_utf8(self.b.get(self.p..self.p + n)?).ok()?.to_string();
        self.p += n;
        Some(s)
    }
}

fn put_u7(out: &mut Vec<u8>, mut v: usize) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_string(out: &mut Vec<u8>, s: &str) {
    put_u7(out, s.len());
    out.extend_from_slice(s.as_bytes());
}

/// Bảng (khoá, chữ) của một file `.xnb` kiểu `Dictionary<string, string>`. `None` nếu file thuộc kiểu khác.
pub fn read(raw: &[u8]) -> Option<Vec<(String, String)>> {
    let (_, _, c) = content(raw)?;
    let mut r = Rd { b: &c, p: 0 };
    let readers = r.u7()?;
    let mut names = Vec::new();
    for _ in 0..readers.min(64) {
        names.push(r.string()?);
        r.p += 4;
    }
    if !names.first()?.starts_with(DICT) || !names.first()?.contains("System.String") || !names.iter().any(|n| n.starts_with(STRING)) {
        return None;
    }
    r.u7()?; // tài nguyên dùng chung
    if r.u7()? != 1 {
        return None;
    }
    let n = u32::from_le_bytes(r.b.get(r.p..r.p + 4)?.try_into().ok()?) as usize;
    r.p += 4;
    let mut out = Vec::with_capacity(n.min(1 << 20));
    for _ in 0..n {
        let key = if r.u7()? == 0 { String::new() } else { r.string()? };
        let val = if r.u7()? == 0 { String::new() } else { r.string()? };
        out.push((key, val));
    }
    (r.p == r.b.len()).then_some(out)
}

/// File `.xnb` mới với chữ đã thay theo `dst` (khoá -> chữ mới), không nén
pub fn write(raw: &[u8], dst: &std::collections::HashMap<&str, &str>) -> Option<Vec<u8>> {
    let (platform, flags, c) = content(raw)?;
    let rows = read(raw)?;
    let mut r = Rd { b: &c, p: 0 };
    let readers = r.u7()?;
    for _ in 0..readers {
        r.string()?;
        r.p += 4;
    }
    r.u7()?;
    let head = c[..r.p].to_vec();
    let string_id = {
        let mut rr = Rd { b: &c, p: 0 };
        let n = rr.u7()?;
        let mut id = 0;
        for i in 0..n {
            if rr.string()?.starts_with(STRING) {
                id = i + 1;
            }
            rr.p += 4;
        }
        id
    };
    let mut body = head;
    put_u7(&mut body, 1);
    body.extend((rows.len() as u32).to_le_bytes());
    for (k, v) in &rows {
        put_u7(&mut body, string_id);
        put_string(&mut body, k);
        put_u7(&mut body, string_id);
        put_string(&mut body, dst.get(k.as_str()).copied().unwrap_or(v));
    }
    let mut out = vec![b'X', b'N', b'B', platform, raw[4], flags & !0xC0];
    out.extend(((body.len() + 10) as u32).to_le_bytes());
    out.extend(body);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut c = Vec::new();
        put_u7(&mut c, 2);
        put_string(&mut c, "Microsoft.Xna.Framework.Content.DictionaryReader`2[[System.String, mscorlib],[System.String, mscorlib]]");
        c.extend(0i32.to_le_bytes());
        put_string(&mut c, "Microsoft.Xna.Framework.Content.StringReader");
        c.extend(0i32.to_le_bytes());
        put_u7(&mut c, 0);
        put_u7(&mut c, 1);
        c.extend(2u32.to_le_bytes());
        for (k, v) in [("Hello", "Hello there!"), ("Bye", "See you tomorrow.")] {
            put_u7(&mut c, 2);
            put_string(&mut c, k);
            put_u7(&mut c, 2);
            put_string(&mut c, v);
        }
        let mut out = b"XNBw\x05\x01".to_vec();
        out.extend(((c.len() + 10) as u32).to_le_bytes());
        out.extend(c);
        out
    }

    #[test]
    fn reads_and_writes_string_dictionaries() {
        let raw = sample();
        assert_eq!(read(&raw).unwrap(), vec![("Hello".to_string(), "Hello there!".to_string()), ("Bye".to_string(), "See you tomorrow.".to_string())]);
        let dst: std::collections::HashMap<&str, &str> = [("Bye", "Hẹn mai gặp lại.")].into_iter().collect();
        let out = write(&raw, &dst).unwrap();
        assert_eq!(read(&out).unwrap()[1].1, "Hẹn mai gặp lại.");
        assert_eq!(write(&raw, &Default::default()).unwrap(), raw);
    }

    /// Đọc một file thật: `GENTRANS_XNB=<file .xnb>`
    #[test]
    fn real_xnb() {
        let Ok(f) = std::env::var("GENTRANS_XNB") else { return };
        let raw = std::fs::read(&f).unwrap();
        match read(&raw) {
            Some(rows) => println!("XNB {} mục: {:?}", rows.len(), rows.iter().take(3).collect::<Vec<_>>()),
            None => println!("XNB không phải bảng chữ (giải nén {})", content(&raw).is_some()),
        }
    }
}
