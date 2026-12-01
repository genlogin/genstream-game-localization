//! Unreal Engine: đọc gói `.pak` (bản 4 tới 11) để lấy file ra mà không cần UnrealPak, FModel, và ghi gói mod nhỏ
//! chứa file đã Việt hoá. Game không bị sửa: gói mod đặt trong `Content/Paks/~mods`, Unreal nạp sau nên đè lên file gốc.
//!
//! - Gói mã hoá AES: cần khoá của game do người dùng nhập (chuỗi hex 64 ký tự). Studio không dò hay bẻ khoá.
//! - Nén Zlib đọc được. Nén Oodle (độc quyền của Epic) chưa đọc được.

use aes::cipher::{generic_array::GenericArray, BlockDecrypt, KeyInit};
use sha1::{Digest, Sha1};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAGIC: u32 = 0x5A6F_12E1;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Đường dẫn đầy đủ (điểm gắn + tên trong gói), dùng dấu "/"
    pub path: String,
    offset: u64,
    size: u64,
    pub uncompressed: u64,
    method: u32,
    encrypted: bool,
    block_size: u32,
    /// Khối nén: (bắt đầu, kết thúc) tính từ đầu file gói
    blocks: Vec<(u64, u64)>,
    /// Mục dạng mã hoá gọn (bản 10 trở lên): vị trí khối được suy ra từ độ dài phần đầu chuẩn
    encoded: bool,
}

#[derive(Debug)]
pub struct Pak {
    pub version: u32,
    pub mount: String,
    pub encrypted_index: bool,
    pub compression: Vec<String>,
    pub entries: Vec<Entry>,
    /// Số byte thêm trong phần đầu trước dữ liệu mỗi file (biến thể của Black Myth: Wukong: 1)
    extra_header: u64,
    /// Số byte thêm ở phần cuối file, giữa số phiên bản và vị trí mục lục
    footer_extra: usize,
    /// Chính các byte thêm đó (để ghi gói mod đúng biến thể)
    footer_bytes: Vec<u8>,
}

/// Khoá AES-256 người dùng nhập: 64 ký tự hex, có hoặc không có "0x"
pub fn parse_key(s: &str) -> Result<[u8; 32], String> {
    let h: String = s.trim().trim_start_matches("0x").trim_start_matches("0X").chars().filter(|c| !c.is_whitespace()).collect();
    if h.len() != 64 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Khoá AES phải là 64 ký tự hex (vd. 0x1A2B...), đúng như cộng đồng mod của game công bố".into());
    }
    let mut k = [0u8; 32];
    for (i, b) in k.iter_mut().enumerate() {
        *b = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).map_err(|e| e.to_string())?;
    }
    Ok(k)
}

pub(super) fn decrypt(key: &[u8; 32], data: &mut [u8]) {
    let c = aes::Aes256::new(GenericArray::from_slice(key));
    for blk in data.chunks_exact_mut(16) {
        c.decrypt_block(GenericArray::from_mut_slice(blk));
    }
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let s = self.p.checked_add(n).and_then(|e| self.b.get(self.p..e)).ok_or("Mục lục .pak bị cụt hoặc sai khoá AES")?;
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.i32()?;
        if n == 0 {
            return Ok(String::new());
        }
        if n > 0 {
            if n > 4096 {
                return Err("Mục lục .pak sai (thường do sai khoá AES)".into());
            }
            let raw = self.take(n as usize)?;
            Ok(String::from_utf8_lossy(raw.strip_suffix(&[0]).unwrap_or(raw)).to_string())
        } else {
            let n = n.unsigned_abs() as usize;
            if n > 4096 {
                return Err("Mục lục .pak sai (thường do sai khoá AES)".into());
            }
            let raw = self.take(n * 2)?;
            let mut u: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            if u.last() == Some(&0) {
                u.pop();
            }
            Ok(String::from_utf16_lossy(&u))
        }
    }
}

/// Phần đầu FPakEntry (trong mục lục kiểu cũ và ngay trước dữ liệu mỗi file)
fn read_record(r: &mut Rd, version: u32, v8a: bool) -> Result<Entry, String> {
    let offset = r.u64()?;
    let size = r.u64()?;
    let uncompressed = r.u64()?;
    let method = if version == 8 && v8a { r.u8()? as u32 } else { r.u32()? };
    if version <= 1 {
        r.u64()?;
    }
    r.take(20)?;
    let mut blocks = Vec::new();
    let (mut encrypted, mut block_size) = (false, 0);
    if version >= 3 {
        if method != 0 {
            let n = r.u32()?;
            if n > 1 << 20 {
                return Err("Mục lục .pak sai".into());
            }
            for _ in 0..n {
                blocks.push((r.u64()?, r.u64()?));
            }
        }
        encrypted = r.u8()? != 0;
        block_size = r.u32()?;
    }
    // Từ bản 5, vị trí khối tính từ đầu mục của file
    if version >= 5 {
        for b in &mut blocks {
            *b = (b.0 + offset, b.1 + offset);
        }
    }
    Ok(Entry { path: String::new(), offset, size, uncompressed, method, encrypted, block_size, blocks, encoded: false })
}

fn record_size(version: u32, v8a: bool, method: u32, blocks: usize) -> u64 {
    let mut n = 8 + 8 + 8 + if version == 8 && v8a { 1 } else { 4 } + 20;
    if version <= 1 {
        n += 8;
    }
    if version >= 3 {
        if method != 0 {
            n += 4 + 16 * blocks as u64;
        }
        n += 1 + 4;
    }
    n
}

/// Một mục đã mã hoá gọn trong mục lục bản 10 trở lên
fn read_encoded(r: &mut Rd, version: u32, extra_header: u64) -> Result<Entry, String> {
    let flags = r.u32()?;
    let method = (flags >> 23) & 0x3f;
    let encrypted = flags & (1 << 22) != 0;
    let n_blocks = ((flags >> 6) & 0xffff) as usize;
    let mut block_size = flags & 0x3f;
    block_size = if block_size == 0x3f { r.u32()? } else { block_size << 11 };
    let mut var = |bit: u32, r: &mut Rd| -> Result<u64, String> { if flags & (1 << bit) != 0 { Ok(r.u32()? as u64) } else { r.u64() } };
    let offset = var(31, r)?;
    let uncompressed = var(30, r)?;
    let size = if method != 0 { var(29, r)? } else { uncompressed };
    let header = record_size(version, false, method, n_blocks) + extra_header;
    let mut blocks = Vec::new();
    if n_blocks == 1 && !encrypted {
        blocks.push((offset + header, offset + header + size));
    } else if n_blocks > 0 {
        let mut at = offset + header;
        for _ in 0..n_blocks {
            let len = r.u32()? as u64;
            blocks.push((at, at + len));
            // Khối mã hoá được đệm cho tròn 16 byte
            at += if encrypted { (len + 15) & !15 } else { len };
        }
    }
    Ok(Entry { path: String::new(), offset, size, uncompressed, method, encrypted, block_size, blocks, encoded: true })
}

/// Dò xem phần đầu đứng trước dữ liệu mỗi file dài hơn chuẩn bao nhiêu byte (game sửa engine hay thêm trường riêng).
/// Cách 1, chắc chắn: với file nén, phần đầu đó chứa bảng khối, và vị trí bắt đầu của khối đầu tiên chính là độ dài
/// phần đầu. Tìm cặp số (bắt đầu, kết thúc) có hiệu đúng bằng cỡ khối đầu đã biết từ mục lục.
/// Cách 2, khi gói không có file nén: thử từng độ lệch và nhận độ lệch làm lộ ra số hiệu quen thuộc của loại file.
fn detect_header_extra(f: &mut std::fs::File, version: u32, entries: &[Entry], key: Option<&[u8; 32]>) -> u64 {
    let mut votes: std::collections::BTreeMap<u64, usize> = Default::default();
    for e in entries.iter().filter(|e| e.encoded && e.method != 0 && !e.blocks.is_empty()).take(7) {
        let len0 = e.blocks[0].1 - e.blocks[0].0;
        let std_len = record_size(version, false, e.method, e.blocks.len());
        let mut head = [0u8; 320];
        if f.seek(SeekFrom::Start(e.offset)).is_err() || f.read_exact(&mut head).is_err() {
            continue;
        }
        let u = |p: usize| u64::from_le_bytes(head[p..p + 8].try_into().unwrap());
        if let Some(a) = (24..300).find_map(|p| {
            let (a, b) = (u(p), u(p + 8));
            (b > a && b - a == len0 && a >= p as u64 + 16 && a >= std_len && a < std_len + 64).then_some(a)
        }) {
            *votes.entry(a - std_len).or_default() += 1;
        }
    }
    if let Some((&d, _)) = votes.iter().max_by_key(|(_, n)| **n) {
        return d;
    }
    const MAGICS: [(&str, &[u8]); 5] = [(".locres", &[0x0E, 0x14, 0x74, 0x75]), (".uasset", &[0xC1, 0x83, 0x2A, 0x9E]), (".bnk", b"BKHD"), (".wem", b"RIFF"), (".png", &[0x89, b'P', b'N', b'G'])];
    for e in entries.iter().filter(|e| e.encoded && e.method == 0 && e.uncompressed >= 16).take(400) {
        let Some((_, magic)) = MAGICS.iter().find(|(ext, _)| e.path.to_ascii_lowercase().ends_with(ext)) else { continue };
        if e.encrypted && key.is_none() {
            continue;
        }
        let base = e.offset + record_size(version, false, 0, 0);
        for d in 0..=16u64 {
            let mut b = [0u8; 16];
            if f.seek(SeekFrom::Start(base + d)).is_err() || f.read_exact(&mut b).is_err() {
                break;
            }
            if let (true, Some(k)) = (e.encrypted, key) {
                decrypt(k, &mut b);
            }
            if b.starts_with(magic) {
                return d;
            }
        }
    }
    0
}

fn join(mount: &str, name: &str) -> String {
    format!("{}{}", mount, name.trim_start_matches('/')).replace('\\', "/")
}

impl Pak {
    /// Đọc mục lục. `key`: khoá AES nếu mục lục bị mã hoá.
    pub fn open(path: &Path, key: Option<&[u8; 32]>) -> Result<Pak, String> {
        let mut f = std::fs::File::open(path).map_err(|e| format!("Không mở được file .pak: {e}"))?;
        let len = f.metadata().map_err(|e| e.to_string())?.len();
        let tail_len = len.min(512) as usize;
        let mut tail = vec![0u8; tail_len];
        f.seek(SeekFrom::End(-(tail_len as i64))).map_err(|e| e.to_string())?;
        f.read_exact(&mut tail).map_err(|e| e.to_string())?;
        // Dò phần cuối file thay vì tin vào một bố cục cố định: nhiều game sửa engine nên chèn thêm vài byte.
        // 1) Tìm số hiệu ở bất kỳ đâu trong 512 byte cuối, miễn số phiên bản đi sau hợp lệ.
        let at = (1..tail_len.saturating_sub(44))
            .find(|&at| u32::from_le_bytes(tail[at..at + 4].try_into().unwrap()) == MAGIC && (1..=11).contains(&u32::from_le_bytes(tail[at + 4..at + 8].try_into().unwrap())))
            .ok_or("Đây không phải gói .pak của Unreal (không thấy số hiệu ở cuối file)")?;
        let from_end = tail_len - at;
        let version = u32::from_le_bytes(tail[at + 4..at + 8].try_into().unwrap());
        // 2) Game có thể chèn byte lạ giữa số phiên bản và vị trí mục lục (Black Myth: Wukong chèn 2 byte):
        //    thử lần lượt, nhận cách đầu tiên cho ra mục lục nằm gọn trong file, ngay trước phần cuối.
        let footer_start = len - from_end as u64;
        let footer_extra = (0..=8usize)
            .find(|&x| {
                let Some(b) = tail.get(at + 8 + x..at + 24 + x) else { return false };
                let off = u64::from_le_bytes(b[..8].try_into().unwrap());
                let size = u64::from_le_bytes(b[8..].try_into().unwrap());
                // Gói rỗng (gói đi kèm IoStore) có mục lục ngay đầu file, nên vị trí 0 cũng hợp lệ
                size >= 8 && size <= 2 << 30 && off.checked_add(size).is_some_and(|e| e <= footer_start)
            })
            .ok_or_else(|| format!("Gói .pak bản {version}: không xác định được vị trí mục lục (định dạng riêng của game)"))?;
        let extra = footer_extra;
        let index_off = u64::from_le_bytes(tail[at + 8 + extra..at + 16 + extra].try_into().unwrap());
        let index_size = u64::from_le_bytes(tail[at + 16 + extra..at + 24 + extra].try_into().unwrap());
        let encrypted_index = version >= 4 && tail[at - 1] != 0;
        let names_at = at + 44 + extra + usize::from(version == 9);
        let v8a = version == 8 && (tail_len.saturating_sub(names_at)) / 32 == 4;
        // Phần đầu trước dữ liệu mỗi file cũng có thể dài hơn chuẩn: dò sau khi đọc xong mục lục
        let extra_header: u64 = 0;
        let compression: Vec<String> = if version >= 8 {
            tail[names_at.min(tail_len)..].chunks_exact(32).map(|c| String::from_utf8_lossy(c).trim_end_matches('\0').to_string()).filter(|s| !s.is_empty()).collect()
        } else {
            vec!["Zlib".into()]
        };
        let load = |f: &mut std::fs::File, off: u64, size: u64| -> Result<Vec<u8>, String> {
            let mut b = vec![0u8; size as usize];
            f.seek(SeekFrom::Start(off)).map_err(|e| e.to_string())?;
            f.read_exact(&mut b).map_err(|e| e.to_string())?;
            if encrypted_index {
                decrypt(key.ok_or("Gói .pak này mã hoá mục lục: cần nhập khoá AES của game")?, &mut b);
            }
            Ok(b)
        };
        let index = load(&mut f, index_off, index_size)?;
        let mut r = Rd { b: &index, p: 0 };
        let mount = r.string().map_err(|_| "Không đọc được mục lục .pak: khoá AES không đúng".to_string())?;
        if encrypted_index && !(mount.starts_with("../") || mount.starts_with('/') || mount.is_empty()) {
            return Err("Khoá AES không đúng với gói .pak này".into());
        }
        let count = r.u32()? as usize;
        let mut entries = Vec::new();
        if version >= 10 {
            r.u64()?;
            let mut section = |r: &mut Rd| -> Result<Option<(u64, u64)>, String> {
                if r.u32()? == 0 {
                    return Ok(None);
                }
                let v = (r.u64()?, r.u64()?);
                r.take(20)?;
                Ok(Some(v))
            };
            let _path_hash = section(&mut r)?;
            let full = section(&mut r)?.ok_or("Gói .pak không có mục lục thư mục đầy đủ: chưa đọc được tên file")?;
            let enc_size = r.u32()? as usize;
            let encoded = r.take(enc_size)?;
            let n_plain = r.u32()? as usize;
            let mut plain = Vec::new();
            for _ in 0..n_plain.min(1 << 20) {
                plain.push(read_record(&mut r, version, false)?);
            }
            let dirs = load(&mut f, full.0, full.1)?;
            let mut d = Rd { b: &dirs, p: 0 };
            let n_dirs = d.u32()?;
            for _ in 0..n_dirs {
                let dir = d.string()?;
                let n_files = d.u32()?;
                for _ in 0..n_files {
                    let name = d.string()?;
                    let off = d.i32()?;
                    let mut e = if off >= 0 {
                        read_encoded(&mut Rd { b: encoded, p: off as usize }, version, extra_header)?
                    } else {
                        plain.get((-(off + 1)) as usize).cloned().ok_or("Mục lục .pak sai")?
                    };
                    e.path = join(&mount, &format!("{}{}", dir.trim_start_matches('/'), name));
                    entries.push(e);
                }
            }
        } else {
            for _ in 0..count.min(1 << 24) {
                let name = r.string()?;
                let mut e = read_record(&mut r, version, v8a)?;
                e.path = join(&mount, &name);
                entries.push(e);
            }
        }
        let extra_header = detect_header_extra(&mut f, version, &entries, key);
        if extra_header > 0 {
            for e in entries.iter_mut().filter(|e| e.encoded) {
                for b in &mut e.blocks {
                    *b = (b.0 + extra_header, b.1 + extra_header);
                }
            }
        }
        let footer_bytes = tail[at + 8..at + 8 + footer_extra].to_vec();
        Ok(Pak { version, mount, encrypted_index, compression, entries, extra_header, footer_extra, footer_bytes })
    }

    /// Biến thể gói của game này, để ghi gói mod cùng kiểu
    pub fn variant(&self) -> Variant {
        Variant { footer: self.footer_bytes.clone(), header_extra: self.extra_header as usize }
    }

    /// Số file trong gói có nội dung bị mã hoá (cần khoá AES mới đọc được, dù mục lục để mở)
    pub fn encrypted_files(&self) -> usize {
        self.entries.iter().filter(|e| e.encrypted).count()
    }

    /// Mô tả ngắn những điểm gói này khác chuẩn Unreal (để báo cho người dùng và ghi vào báo cáo)
    pub fn quirks(&self) -> Vec<String> {
        let mut q = Vec::new();
        if self.footer_extra > 0 {
            q.push(format!("phần cuối file có thêm {} byte so với chuẩn", self.footer_extra));
        }
        if self.extra_header > 0 {
            q.push(format!("phần đầu trước dữ liệu mỗi file dài hơn chuẩn {} byte", self.extra_header));
        }
        q
    }

    /// Nội dung một file trong gói
    pub fn read(&self, path: &Path, e: &Entry, key: Option<&[u8; 32]>) -> Result<Vec<u8>, String> {
        if e.uncompressed > 1 << 30 {
            return Err("File trong .pak quá lớn".into());
        }
        let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut chunk = |off: u64, len: u64| -> Result<Vec<u8>, String> {
            let padded = if e.encrypted { (len + 15) & !15 } else { len };
            let mut b = vec![0u8; padded as usize];
            f.seek(SeekFrom::Start(off)).map_err(|x| x.to_string())?;
            f.read_exact(&mut b).map_err(|x| x.to_string())?;
            if e.encrypted {
                decrypt(key.ok_or("File này mã hoá: cần nhập khoá AES của game")?, &mut b);
            }
            b.truncate(len as usize);
            Ok(b)
        };
        if e.method == 0 {
            let v8a = false;
            return chunk(e.offset + record_size(self.version, v8a, 0, 0) + self.extra_header, e.uncompressed);
        }
        // Tên bộ nén: chỉ số 1 là tên đầu tiên trong bảng (bản 8 trở lên); bản cũ: 1 = Zlib
        let name = if self.version >= 8 { self.compression.get(e.method as usize - 1).cloned().unwrap_or_default() } else { "Zlib".into() };
        let oodle = name.eq_ignore_ascii_case("oodle");
        if !oodle && !name.eq_ignore_ascii_case("zlib") {
            return Err(format!("File này nén bằng {name}, Studio chưa giải nén được (hiện đọc Zlib và Oodle)"));
        }
        let mut out = Vec::with_capacity(e.uncompressed as usize);
        for &(a, b) in &e.blocks {
            let raw = chunk(a, b.saturating_sub(a))?;
            if oodle {
                // Mỗi khối giải ra đúng cỡ khối, riêng khối cuối là phần còn lại. Dùng oozextract (mã nguồn mở, MIT),
                // không dùng thư viện Oodle của Epic.
                let left = (e.uncompressed as usize).saturating_sub(out.len());
                let want = if e.block_size > 0 { left.min(e.block_size as usize) } else { left };
                let mut buf = vec![0u8; want];
                oozextract::Extractor::new().read_from_slice(&raw, &mut buf).map_err(|x| format!("Không giải nén Oodle được (có thể sai khoá AES): {x:?}"))?;
                out.extend(buf);
            } else {
                flate2::read::ZlibDecoder::new(&raw[..]).take(e.uncompressed + 1).read_to_end(&mut out).map_err(|x| format!("Không giải nén được (có thể sai khoá AES): {x}"))?;
            }
        }
        out.truncate(e.uncompressed as usize);
        Ok(out)
    }
}

// ---- ghi gói mod ------------------------------------------------------------------------------

fn put_string(out: &mut Vec<u8>, s: &str) {
    if s.is_ascii() {
        out.extend((s.len() as i32 + 1).to_le_bytes());
        out.extend(s.as_bytes());
        out.push(0);
    } else {
        let u: Vec<u16> = s.encode_utf16().collect();
        out.extend((-(u.len() as i32 + 1)).to_le_bytes());
        out.extend(u.iter().flat_map(|c| c.to_le_bytes()));
        out.extend([0, 0]);
    }
}

fn fnv64_path(path: &str, seed: u64) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325u64.wrapping_add(seed);
    for b in path.to_lowercase().encode_utf16().flat_map(|c| c.to_le_bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn sha(b: &[u8]) -> [u8; 20] {
    Sha1::digest(b).into()
}

/// Dựng một gói `.pak` bản 11, không nén, không mã hoá. `files`: (đường dẫn đầy đủ như trong gói gốc, vd.
/// `../../../Game/Content/Localization/Game/en/Game.locres`, nội dung).
pub fn write(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    write_like(files, &Variant::default())
}

/// Những chỗ gói của một game khác chuẩn Unreal. Game sửa engine chỉ đọc được gói đúng biến thể của nó, nên gói mod
/// phải ghi theo đúng biến thể đó (thấy trên Black Myth: Wukong: gói chuẩn bị game bỏ qua, không nạp).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Variant {
    /// Các byte game chèn ở phần cuối file, giữa số phiên bản và vị trí mục lục (chép nguyên từ gói của game)
    pub footer: Vec<u8>,
    /// Số byte thêm trong phần đầu trước dữ liệu mỗi file, ngay sau trường vị trí
    pub header_extra: usize,
}

/// Như `write`, theo biến thể gói của game
pub fn write_like(files: &[(String, Vec<u8>)], variant: &Variant) -> Result<Vec<u8>, String> {
    const MOUNT: &str = "../../../";
    let mut out: Vec<u8> = Vec::new();
    let mut encoded: Vec<u8> = Vec::new();
    // thư mục -> (tên file, vị trí trong phần mã hoá gọn)
    let mut dirs: std::collections::BTreeMap<String, Vec<(String, i32)>> = Default::default();
    let mut hashes: Vec<(u64, i32)> = Vec::new();
    for (path, data) in files {
        let rel = path.strip_prefix(MOUNT).ok_or_else(|| format!("Đường dẫn trong gói phải bắt đầu bằng {MOUNT}: {path}"))?;
        if rel.is_empty() || rel.contains("..") || data.len() > u32::MAX as usize / 2 {
            return Err(format!("Không ghi được {path} vào gói mod"));
        }
        let offset = out.len() as u64;
        // Phần đầu ngay trước dữ liệu: vị trí ghi 0 như Unreal
        out.extend(0u64.to_le_bytes());
        out.extend(std::iter::repeat(0u8).take(variant.header_extra));
        out.extend((data.len() as u64).to_le_bytes());
        out.extend((data.len() as u64).to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(sha(data));
        out.push(0);
        out.extend(0u32.to_le_bytes());
        out.extend(data);
        let at = encoded.len() as i32;
        let small = offset <= u32::MAX as u64;
        // cờ: kích thước và kích thước gốc vừa 32 bit; vị trí vừa 32 bit nếu được
        let flags: u32 = (1 << 30) | (1 << 29) | if small { 1 << 31 } else { 0 };
        encoded.extend(flags.to_le_bytes());
        if small {
            encoded.extend((offset as u32).to_le_bytes());
        } else {
            encoded.extend(offset.to_le_bytes());
        }
        encoded.extend((data.len() as u32).to_le_bytes());
        hashes.push((fnv64_path(rel, 0), at));
        let (dir, name) = match rel.rfind('/') {
            Some(i) => (format!("{}/", &rel[..i]), &rel[i + 1..]),
            None => ("/".to_string(), rel),
        };
        // Unreal ghi cả các thư mục cha (rỗng)
        let mut parent = dir.trim_end_matches('/');
        while let Some(i) = parent.rfind('/') {
            parent = &parent[..i];
            dirs.entry(format!("{parent}/")).or_default();
        }
        dirs.entry("/".into()).or_default();
        dirs.entry(dir).or_default().push((name.to_string(), at));
    }
    let mut phi: Vec<u8> = Vec::new();
    phi.extend((hashes.len() as u32).to_le_bytes());
    for (h, at) in &hashes {
        phi.extend(h.to_le_bytes());
        phi.extend(at.to_le_bytes());
    }
    phi.extend(0u32.to_le_bytes()); // mục lục thư mục rút gọn: rỗng
    let mut fdi: Vec<u8> = Vec::new();
    fdi.extend((dirs.len() as u32).to_le_bytes());
    for (dir, list) in &dirs {
        put_string(&mut fdi, dir);
        fdi.extend((list.len() as u32).to_le_bytes());
        for (name, at) in list {
            put_string(&mut fdi, name);
            fdi.extend(at.to_le_bytes());
        }
    }
    let mut index: Vec<u8> = Vec::new();
    put_string(&mut index, MOUNT);
    index.extend((files.len() as u32).to_le_bytes());
    index.extend(0u64.to_le_bytes());
    let index_off = out.len() as u64;
    // Mục lục chính dài cố định sau hai khối dưới, nên tính trước được vị trí của chúng
    let index_len = index.len() as u64 + 2 * (4 + 8 + 8 + 20) + 4 + encoded.len() as u64 + 4;
    let phi_off = index_off + index_len;
    let fdi_off = phi_off + phi.len() as u64;
    for (off, block) in [(phi_off, &phi), (fdi_off, &fdi)] {
        index.extend(1u32.to_le_bytes());
        index.extend(off.to_le_bytes());
        index.extend((block.len() as u64).to_le_bytes());
        index.extend(sha(block));
    }
    index.extend((encoded.len() as u32).to_le_bytes());
    index.extend(&encoded);
    index.extend(0u32.to_le_bytes());
    debug_assert_eq!(index.len() as u64, index_len);
    out.extend(&index);
    out.extend(&phi);
    out.extend(&fdi);
    // Phần cuối file
    out.extend([0u8; 16]);
    out.push(0);
    out.extend(MAGIC.to_le_bytes());
    out.extend(11u32.to_le_bytes());
    out.extend(&variant.footer);
    out.extend(index_off.to_le_bytes());
    out.extend(index_len.to_le_bytes());
    out.extend(sha(&index));
    out.extend([0u8; 32 * 5]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::BlockEncrypt;
    use std::io::Write;

    #[test]
    fn key_and_roundtrip() {
        assert!(parse_key("0x12").is_err() && parse_key(&"zz".repeat(32)).is_err());
        let key = parse_key(&format!("0x{}", "A1".repeat(32))).unwrap();
        assert_eq!(key, [0xA1; 32]);

        let dir = std::env::temp_dir().join(format!("gentrans-pak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let files = vec![("../../../Game/Content/Localization/Game/en/Game.locres".to_string(), b"LOCRES-EN".to_vec()), ("../../../Game/Config/Tiếng Việt.ini".to_string(), vec![7u8; 5000]), ("../../../root.txt".to_string(), b"r".to_vec())];
        let bytes = write(&files).unwrap();
        let p = dir.join("zz_gentrans_vi_P.pak");
        std::fs::write(&p, &bytes).unwrap();
        let pak = Pak::open(&p, None).unwrap();
        assert_eq!((pak.version, pak.mount.as_str(), pak.encrypted_index, pak.entries.len()), (11, "../../../", false, 3));
        for (path, data) in &files {
            let e = pak.entries.iter().find(|e| &e.path == path).unwrap_or_else(|| panic!("thiếu {path}"));
            assert_eq!(&pak.read(&p, e, None).unwrap(), data);
        }
        assert!(write(&[("Game/x".into(), vec![])]).is_err());

        // Gói bản 11 có mục lục mã hoá và một file nén Zlib, mã hoá: đúng khoá đọc được, sai khoá báo rõ
        let plain = b"Hello Unreal ".repeat(40);
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&plain).unwrap();
        let comp = z.finish().unwrap();
        let enc = |mut b: Vec<u8>| {
            b.resize((b.len() + 15) & !15, 0);
            let c = aes::Aes256::new(GenericArray::from_slice(&key));
            for blk in b.chunks_exact_mut(16) {
                c.encrypt_block(GenericArray::from_mut_slice(blk));
            }
            b
        };
        let header = record_size(11, false, 1, 1) as usize;
        let mut out = vec![0u8; header];
        out.extend(enc(comp.clone()));
        let mut encoded = Vec::new();
        // 1 khối, mã hoá, bộ nén số 1, cỡ khối đọc riêng, mọi số vừa 32 bit
        let flags: u32 = (1 << 31) | (1 << 30) | (1 << 29) | (1 << 23) | (1 << 22) | (1 << 6) | 0x3f;
        encoded.extend(flags.to_le_bytes());
        encoded.extend(65536u32.to_le_bytes());
        encoded.extend(0u32.to_le_bytes());
        encoded.extend((plain.len() as u32).to_le_bytes());
        encoded.extend((comp.len() as u32).to_le_bytes());
        encoded.extend((comp.len() as u32).to_le_bytes());
        let mut fdi = Vec::new();
        fdi.extend(1u32.to_le_bytes());
        put_string(&mut fdi, "Game/Content/");
        fdi.extend(1u32.to_le_bytes());
        put_string(&mut fdi, "a.txt");
        fdi.extend(0i32.to_le_bytes());
        let fdi = enc(fdi);
        let mut index = Vec::new();
        put_string(&mut index, "../../../");
        index.extend(1u32.to_le_bytes());
        index.extend(0u64.to_le_bytes());
        index.extend(0u32.to_le_bytes());
        let index_off = out.len() as u64;
        let index_len = ((index.len() + 4 + 36 + 4 + encoded.len() + 4 + 15) & !15) as u64;
        index.extend(1u32.to_le_bytes());
        index.extend((index_off + index_len).to_le_bytes());
        index.extend((fdi.len() as u64).to_le_bytes());
        index.extend([0u8; 20]);
        index.extend((encoded.len() as u32).to_le_bytes());
        index.extend(&encoded);
        index.extend(0u32.to_le_bytes());
        let index = enc(index);
        assert_eq!(index.len() as u64, index_len);
        out.extend(&index);
        out.extend(&fdi);
        out.extend([0u8; 16]);
        out.push(1);
        out.extend(MAGIC.to_le_bytes());
        out.extend(11u32.to_le_bytes());
        out.extend(index_off.to_le_bytes());
        out.extend(index_len.to_le_bytes());
        out.extend([0u8; 20]);
        let mut names = [0u8; 160];
        names[..4].copy_from_slice(b"Zlib");
        out.extend(names);
        let p2 = dir.join("enc.pak");
        std::fs::write(&p2, &out).unwrap();
        assert!(Pak::open(&p2, None).unwrap_err().contains("khoá AES"));
        assert!(Pak::open(&p2, Some(&[9u8; 32])).is_err());
        let pak = Pak::open(&p2, Some(&key)).unwrap();
        assert_eq!((pak.entries.len(), pak.entries[0].path.as_str(), pak.compression.clone()), (1, "../../../Game/Content/a.txt", vec!["Zlib".to_string()]));
        assert_eq!(pak.read(&p2, &pak.entries[0], Some(&key)).unwrap(), plain);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Khảo sát cả thư mục Paks của một game: `GENTRANS_PAK_DIR=<thư mục> [GENTRANS_PAK_KEY=..] [GENTRANS_PAK_FIND=a,b]`
    #[test]
    fn real_pak_dir() {
        let Ok(dir) = std::env::var("GENTRANS_PAK_DIR") else { return };
        let key = std::env::var("GENTRANS_PAK_KEY").ok().map(|k| parse_key(&k).unwrap());
        let finds: Vec<String> = std::env::var("GENTRANS_PAK_FIND").unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(str::to_lowercase).collect();
        let mut tops: std::collections::BTreeMap<String, usize> = Default::default();
        let mut paks: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pak")).collect();
        paks.sort();
        for p in paks {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            let pak = match Pak::open(&p, key.as_ref()) {
                Ok(x) => x,
                Err(e) => {
                    println!("{name}: {e}");
                    continue;
                }
            };
            let mut ext: std::collections::BTreeMap<String, usize> = Default::default();
            for e in &pak.entries {
                *ext.entry(e.path.rsplit('.').next().unwrap_or("").to_lowercase()).or_default() += 1;
                let parts: Vec<&str> = e.path.trim_start_matches("../../../").split('/').collect();
                *tops.entry(parts.iter().take(4.min(parts.len().saturating_sub(1))).cloned().collect::<Vec<_>>().join("/")).or_default() += 1;
                let low = e.path.to_lowercase();
                if finds.iter().any(|f| low.contains(f)) {
                    let head = pak.read(&p, e, key.as_ref()).map(|b| b.iter().take(16).map(|x| format!("{x:02x}")).collect::<String>()).unwrap_or_else(|e| e);
                    println!("  [{name}] {} ({} byte) {head}", e.path, e.uncompressed);
                }
            }
            println!("{name}: {} file {ext:?}", pak.entries.len());
        }
        for (t, n) in tops {
            println!("DIR {n:>7} {t}");
        }
    }

    /// Chạy trên gói thật: `GENTRANS_PAK=<file .pak> [GENTRANS_PAK_KEY=0x...] cargo test -p gentrans-core real_pak -- --nocapture`
    #[test]
    fn real_pak() {
        let Ok(p) = std::env::var("GENTRANS_PAK") else { return };
        let key = std::env::var("GENTRANS_PAK_KEY").ok().map(|k| parse_key(&k).unwrap());
        let t = std::time::Instant::now();
        let pak = match Pak::open(Path::new(&p), key.as_ref()) {
            Ok(p) => p,
            Err(e) => return println!("KHÔNG MỞ ĐƯỢC: {e}"),
        };
        println!("bản {}, gắn tại {}, mã hoá mục lục {}, nén {:?}, {} file, {:?}", pak.version, pak.mount, pak.encrypted_index, pak.compression, pak.entries.len(), t.elapsed());
        println!("khác chuẩn: {:?}", pak.quirks());
        let loc: Vec<&Entry> = pak.entries.iter().filter(|e| e.path.ends_with(".locres")).collect();
        println!("{} file .locres", loc.len());
        // Tìm theo chuỗi: GENTRANS_PAK_FIND=<đoạn đường dẫn, viết thường>
        if let Ok(find) = std::env::var("GENTRANS_PAK_FIND") {
            let hits: Vec<&Entry> = pak.entries.iter().filter(|e| e.path.to_lowercase().contains(&find)).collect();
            println!("{} file khớp '{find}'", hits.len());
            let max = std::env::var("GENTRANS_PAK_MAX").ok().and_then(|x| x.parse().ok()).unwrap_or(40usize);
            for e in hits.iter().take(max) {
                // GENTRANS_PAK_OUT=<thư mục>: lưu các file khớp ra đó để xem
                if let (Ok(dir), Ok(b)) = (std::env::var("GENTRANS_PAK_OUT"), pak.read(Path::new(&p), e, key.as_ref())) {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::write(Path::new(&dir).join(e.path.rsplit('/').next().unwrap_or("x")), b);
                }
                let head = pak.read(Path::new(&p), e, key.as_ref()).map(|b| b.iter().take(24).map(|x| format!("{x:02x}")).collect::<String>()).unwrap_or_else(|e| e);
                println!("  {} ({} byte, nén {}, mã hoá {}) {head}", e.path, e.uncompressed, e.method, e.encrypted);
            }
            let mut ext: std::collections::BTreeMap<String, usize> = Default::default();
            for e in &pak.entries {
                *ext.entry(e.path.rsplit('.').next().unwrap_or("").to_lowercase()).or_default() += 1;
            }
            println!("đuôi file: {ext:?}");
        }
        for e in loc.iter().take(12) {
            let r = pak.read(Path::new(&p), e, key.as_ref());
            println!("  {} ({} byte, nén {}, mã hoá {}): {}", e.path, e.uncompressed, e.method, e.encrypted, match r {
                Ok(b) => format!("đọc được {} byte, {}", b.len(), super::super::locres::Locres::parse(&b).map(|l| format!("{} chuỗi", l.strings.len())).unwrap_or_else(|e| e)),
                Err(e) => e,
            });
        }
    }
}

#[cfg(test)]
mod variant_tests {
    use super::*;

    /// Gói ghi theo biến thể (thêm 2 byte ở cuối file, 1 byte ở phần đầu mỗi file) đọc lại đúng, và trình đọc tự dò ra biến thể đó
    #[test]
    fn writes_and_detects_variant() {
        let dir = std::env::temp_dir().join(format!("gentrans-pakvar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut locres = vec![0x0E, 0x14, 0x74, 0x75, 0x67, 0x4A, 0x03, 0xFC];
        locres.extend([7u8; 300]);
        let files = vec![("../../../G/Content/Localization/Game/en/Game.locres".to_string(), locres), ("../../../G/a.bnk".to_string(), b"BKHDxxxxxxxxxxxxxxxxxxxx".to_vec())];
        let v = Variant { footer: vec![0x10, 0x00], header_extra: 1 };
        let p = dir.join("v.pak");
        std::fs::write(&p, write_like(&files, &v).unwrap()).unwrap();
        let pak = Pak::open(&p, None).unwrap();
        assert_eq!(pak.variant(), v);
        assert_eq!(pak.quirks().len(), 2);
        for (path, data) in &files {
            let e = pak.entries.iter().find(|e| &e.path == path).unwrap();
            assert_eq!(&pak.read(&p, e, None).unwrap(), data);
        }
        // Gói chuẩn: không có gì khác
        std::fs::write(&p, write(&files).unwrap()).unwrap();
        assert_eq!(Pak::open(&p, None).unwrap().variant(), Variant::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
