//! Gói UnityFS của Unity (`data.unity3d`, AssetBundle `*.bundle` của Addressables): mở gói để lấy các file dữ liệu
//! (SerializedFile) nằm bên trong, cho `unity_assets` đọc chữ. Chỉ đọc.
//!
//! Đọc được gói không nén, nén LZ4, LZ4HC và LZMA.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Giải nén một khối LZ4 (dạng khối thô, không có khung) ra đúng `out_len` byte
pub fn lz4_block(src: &[u8], out_len: usize) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::with_capacity(out_len);
    let mut p = 0;
    while p < src.len() {
        let token = src[p];
        p += 1;
        let mut lit = (token >> 4) as usize;
        if lit == 15 {
            loop {
                let b = *src.get(p)?;
                p += 1;
                lit += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        out.extend_from_slice(src.get(p..p.checked_add(lit)?)?);
        p += lit;
        if p >= src.len() {
            break;
        }
        let off = u16::from_le_bytes([*src.get(p)?, *src.get(p + 1)?]) as usize;
        p += 2;
        let mut len = (token & 15) as usize;
        if len == 15 {
            loop {
                let b = *src.get(p)?;
                p += 1;
                len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        len += 4;
        if off == 0 || off > out.len() || out.len() + len > out_len {
            return None;
        }
        let start = out.len() - off;
        for i in 0..len {
            out.push(out[start + i]);
        }
    }
    (out.len() == out_len).then_some(out)
}

/// Khối LZMA của Unity: 5 byte thông số rồi dữ liệu nén, không ghi cỡ gốc
fn lzma(src: &[u8], out_len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(out_len);
    let opts = lzma_rs::decompress::Options { unpacked_size: lzma_rs::decompress::UnpackedSize::UseProvided(Some(out_len as u64)), ..Default::default() };
    lzma_rs::lzma_decompress_with_options(&mut std::io::BufReader::new(src), &mut out, &opts).ok()?;
    (out.len() == out_len).then_some(out)
}

fn unpack(kind: u32, src: &[u8], out_len: usize) -> Option<Vec<u8>> {
    match kind {
        0 => (src.len() == out_len).then(|| src.to_vec()),
        1 => lzma(src, out_len),
        2 | 3 => lz4_block(src, out_len),
        _ => None,
    }
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.p..self.p.checked_add(n)?)?;
        self.p += n;
        Some(s)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_be_bytes(self.take(8)?.try_into().ok()?))
    }
    fn cstr(&mut self) -> Option<String> {
        let n = self.b.get(self.p..)?.iter().position(|&c| c == 0)?;
        let s = String::from_utf8_lossy(&self.b[self.p..self.p + n]).to_string();
        self.p += n + 1;
        Some(s)
    }
}

/// File này có phải gói UnityFS không (xem 8 byte đầu)
pub fn is_bundle(path: &Path) -> bool {
    let mut head = [0u8; 8];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"UnityFS\0"
}

/// Các file dữ liệu bên trong một gói UnityFS: (tên, nội dung). Bỏ file tài nguyên thô (`.resS`, `.resource`: hình, tiếng)
/// và bỏ file lớn hơn `max_file` byte. Trả về rỗng nếu không phải gói UnityFS hoặc gói nén kiểu chưa đọc được.
pub fn files(path: &Path, max_file: u64) -> Vec<(String, Vec<u8>)> {
    read(path, max_file).unwrap_or_default()
}

fn read(path: &Path, max_file: u64) -> Option<Vec<(String, Vec<u8>)>> {
    let mut f = std::fs::File::open(path).ok()?;
    let total = f.metadata().ok()?.len();
    let mut head = vec![0u8; total.min(4096) as usize];
    f.read_exact(&mut head).ok()?;
    let mut r = Rd { b: &head, p: 0 };
    if r.cstr()? != "UnityFS" {
        return None;
    }
    let version = r.u32()?;
    r.cstr()?;
    r.cstr()?;
    let _size = r.u64()?;
    let (c_info, u_info, flags) = (r.u32()? as usize, r.u32()? as usize, r.u32()?);
    let mut pos = r.p as u64;
    if version >= 7 {
        pos = (pos + 15) & !15;
    }
    if u_info > 64 << 20 || c_info > 64 << 20 {
        return None;
    }
    let mut info = vec![0u8; c_info];
    let at_end = flags & 0x80 != 0;
    f.seek(SeekFrom::Start(if at_end { total.checked_sub(c_info as u64)? } else { pos })).ok()?;
    f.read_exact(&mut info).ok()?;
    let info = unpack(flags & 0x3f, &info, u_info)?;
    let mut data_pos = if at_end { pos } else { pos + c_info as u64 };
    if flags & 0x200 != 0 {
        data_pos = (data_pos + 15) & !15;
    }
    let mut r = Rd { b: &info, p: 16 };
    let n_blocks = r.u32()? as usize;
    let mut blocks = Vec::with_capacity(n_blocks.min(1 << 20));
    for _ in 0..n_blocks {
        blocks.push((r.u32()? as u64, r.u32()? as u64, r.u16()?));
    }
    let n_nodes = r.u32()? as usize;
    let mut nodes = Vec::new();
    for _ in 0..n_nodes {
        let (off, size, _flags, name) = (r.u64()?, r.u64()?, r.u32()?, r.cstr()?);
        nodes.push((off, size, name));
    }
    let wanted: Vec<&(u64, u64, String)> = nodes
        .iter()
        .filter(|(_, size, name)| {
            let n = name.to_ascii_lowercase();
            *size <= max_file && !n.ends_with(".ress") && !n.ends_with(".resource")
        })
        .collect();
    let mut out: Vec<(String, Vec<u8>)> = wanted.iter().map(|(_, size, name)| (name.clone(), Vec::with_capacity(*size as usize))).collect();
    // Chỉ giải nén những khối có chứa phần của file cần lấy
    let (mut u_at, mut c_at) = (0u64, data_pos);
    for (u_size, c_size, bflags) in blocks {
        let (b_start, b_end) = (u_at, u_at + u_size);
        if wanted.iter().any(|(off, size, _)| *off < b_end && off + size > b_start) {
            let mut raw = vec![0u8; c_size as usize];
            f.seek(SeekFrom::Start(c_at)).ok()?;
            f.read_exact(&mut raw).ok()?;
            let block = unpack(u32::from(bflags & 0x3f), &raw, u_size as usize)?;
            for (i, (off, size, _)) in wanted.iter().enumerate() {
                let (s, e) = ((*off).max(b_start), (off + size).min(b_end));
                if s < e {
                    out[i].1.extend_from_slice(&block[(s - b_start) as usize..(e - b_start) as usize]);
                }
            }
        }
        u_at = b_end;
        c_at += c_size;
    }
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Dựng một gói UnityFS bản 7 không nén chứa các file cho trước
    pub(crate) fn fake_bundle(items: &[(&str, &[u8])]) -> Vec<u8> {
        let mut info = vec![0u8; 16];
        let total: usize = items.iter().map(|i| i.1.len()).sum();
        info.extend_from_slice(&1u32.to_be_bytes());
        info.extend_from_slice(&(total as u32).to_be_bytes());
        info.extend_from_slice(&(total as u32).to_be_bytes());
        info.extend_from_slice(&0u16.to_be_bytes());
        info.extend_from_slice(&(items.len() as u32).to_be_bytes());
        let mut off = 0u64;
        for (name, body) in items {
            info.extend_from_slice(&off.to_be_bytes());
            info.extend_from_slice(&(body.len() as u64).to_be_bytes());
            info.extend_from_slice(&4u32.to_be_bytes());
            info.extend_from_slice(name.as_bytes());
            info.push(0);
            off += body.len() as u64;
        }
        let mut out = b"UnityFS\0".to_vec();
        out.extend_from_slice(&7u32.to_be_bytes());
        out.extend_from_slice(b"5.x.x\0");
        out.extend_from_slice(b"2022.3.1f1\0");
        out.extend_from_slice(&0u64.to_be_bytes());
        out.extend_from_slice(&(info.len() as u32).to_be_bytes());
        out.extend_from_slice(&(info.len() as u32).to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        while out.len() % 16 != 0 {
            out.push(0);
        }
        out.extend_from_slice(&info);
        for (_, body) in items {
            out.extend_from_slice(body);
        }
        out
    }

    #[test]
    fn reads_files_and_skips_raw_resources() {
        let path = std::env::temp_dir().join(format!("gentrans-bundle-{}.bundle", std::process::id()));
        std::fs::write(&path, fake_bundle(&[("CAB-1", b"hello world"), ("CAB-1.resS", b"xxxxxxxx"), ("CAB-2", b"second")])).unwrap();
        assert!(is_bundle(&path));
        let got = files(&path, 1 << 20);
        assert_eq!(got, vec![("CAB-1".to_string(), b"hello world".to_vec()), ("CAB-2".to_string(), b"second".to_vec())]);
        assert_eq!(files(&path, 6), vec![("CAB-2".to_string(), b"second".to_vec())]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn lz4_literals_and_matches() {
        // "abcabcabcabc": 3 ký tự thường rồi lặp lại 9 ký tự từ cách đó 3
        let src = [0x35, b'a', b'b', b'c', 3, 0];
        assert_eq!(lz4_block(&src, 12).unwrap(), b"abcabcabcabc");
        assert!(lz4_block(&src, 11).is_none());
        assert!(lz4_block(&[0x10, b'a', 9, 0], 8).is_none());
    }

    /// Xem một gói thật: `GENTRANS_BUNDLE=<file>`
    #[test]
    fn real_bundle() {
        let Ok(p) = std::env::var("GENTRANS_BUNDLE") else { return };
        for (name, body) in files(Path::new(&p), 1 << 30) {
            println!("{name}: {} byte", body.len());
        }
    }
}
