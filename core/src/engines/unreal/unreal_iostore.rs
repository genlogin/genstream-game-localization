//! Kho IoStore của Unreal Engine 5 (`.utoc` + `.ucas`): đọc mục lục, cây thư mục và nội dung file để lấy chữ (.locres)
//! nằm trong đó. Chỉ đọc. Bản Việt hoá vẫn ghi vào một gói .pak mod (Unreal nạp file không phải asset từ gói .pak).
//!
//! Hỗ trợ: mục lục bản 2 tới 8, nén Zlib và Oodle, cây thư mục mã hoá AES (cần khoá như với .pak).

use super::unreal_pak::decrypt;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 16] = b"-==--==--==--==-";

#[derive(Debug, Clone)]
pub struct Toc {
    pub path: PathBuf,
    pub version: u8,
    pub encrypted: bool,
    pub mount: String,
    /// (đường dẫn đầy đủ, chỉ số mục trong mục lục)
    pub files: Vec<(String, usize)>,
    offlens: Vec<(u64, u64)>,
    /// (vị trí trong kho, cỡ nén, cỡ gốc, chỉ số bộ nén)
    blocks: Vec<(u64, u32, u32, u8)>,
    methods: Vec<String>,
    block_size: u64,
    partition_size: u64,
}

fn u32le(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(b[p..p + 4].try_into().unwrap())
}

fn u64le(b: &[u8], p: usize) -> u64 {
    u64::from_le_bytes(b[p..p + 8].try_into().unwrap())
}

/// Số 5 byte kiểu big-endian (cách IoStore ghi vị trí và độ dài)
fn be40(b: &[u8]) -> u64 {
    b[..5].iter().fold(0u64, |a, &x| (a << 8) | x as u64)
}

fn le_n(b: &[u8]) -> u64 {
    b.iter().rev().fold(0u64, |a, &x| (a << 8) | x as u64)
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl Rd<'_> {
    fn u32(&mut self) -> Result<u32, String> {
        let v = self.b.get(self.p..self.p + 4).ok_or("Cây thư mục IoStore bị cụt")?;
        self.p += 4;
        Ok(u32::from_le_bytes(v.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.u32()? as i32;
        if n == 0 {
            return Ok(String::new());
        }
        if n < 0 {
            let len = (-n) as usize * 2;
            let v = self.b.get(self.p..self.p + len).ok_or("Chuỗi IoStore bị cụt")?;
            self.p += len;
            let u: Vec<u16> = v.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            return Ok(String::from_utf16_lossy(&u).trim_end_matches('\0').to_string());
        }
        let v = self.b.get(self.p..self.p + n as usize).ok_or("Chuỗi IoStore bị cụt")?;
        self.p += n as usize;
        Ok(String::from_utf8_lossy(v).trim_end_matches('\0').to_string())
    }
}

impl Toc {
    /// Đọc file `.utoc`. `key`: khoá AES nếu cây thư mục bị mã hoá.
    pub fn open(path: &Path, key: Option<&[u8; 32]>) -> Result<Toc, String> {
        let b = std::fs::read(path).map_err(|e| format!("Không đọc được {}: {e}", path.display()))?;
        if b.len() < 144 || &b[..16] != MAGIC {
            return Err("Không phải file .utoc của Unreal".into());
        }
        let version = b[16];
        let header = u32le(&b, 20) as usize;
        let n = u32le(&b, 24) as usize;
        let n_blocks = u32le(&b, 28) as usize;
        let n_methods = u32le(&b, 36) as usize;
        let method_len = u32le(&b, 40) as usize;
        let block_size = u32le(&b, 44) as u64;
        let dir_size = u32le(&b, 48) as usize;
        let flags = b[80];
        let seeds = u32le(&b, 84) as usize;
        let partition_size = u64le(&b, 88);
        let without_hash = u32le(&b, 96) as usize;
        if version < 2 || n > 10_000_000 || n_blocks > 50_000_000 {
            return Err(format!("Mục lục IoStore bản {version} chưa được hỗ trợ"));
        }
        let mut p = header;
        let take = |p: &mut usize, len: usize| -> Result<std::ops::Range<usize>, String> {
            let r = *p..p.checked_add(len).filter(|&e| e <= b.len()).ok_or("File .utoc bị cụt")?;
            *p += len;
            Ok(r)
        };
        take(&mut p, n * 12)?; // mã các khối dữ liệu
        let ol = take(&mut p, n * 10)?;
        let offlens: Vec<(u64, u64)> = b[ol].chunks_exact(10).map(|c| (be40(&c[..5]), be40(&c[5..]))).collect();
        if version >= 4 {
            take(&mut p, seeds * 4)?;
        }
        if version >= 5 {
            take(&mut p, without_hash * 4)?;
        }
        let bl = take(&mut p, n_blocks * 12)?;
        let blocks: Vec<(u64, u32, u32, u8)> = b[bl].chunks_exact(12).map(|c| (le_n(&c[..5]), le_n(&c[5..8]) as u32, le_n(&c[8..11]) as u32, c[11])).collect();
        let mr = take(&mut p, n_methods * method_len)?;
        let methods: Vec<String> = b[mr].chunks_exact(method_len.max(1)).map(|c| String::from_utf8_lossy(c).trim_end_matches('\0').to_string()).collect();
        if flags & 4 != 0 {
            let hash = u32le(&b, p) as usize;
            take(&mut p, 4 + hash * 2 + n_blocks * 20)?;
        }
        let encrypted = flags & 2 != 0;
        let mut files = Vec::new();
        let mut mount = String::new();
        if flags & 8 != 0 && dir_size > 0 {
            let r = take(&mut p, dir_size)?;
            let mut dir = b[r].to_vec();
            if encrypted {
                decrypt(key.ok_or("Kho IoStore này mã hoá cây thư mục: cần nhập khoá AES của game")?, &mut dir);
            }
            let mut r = Rd { b: &dir, p: 0 };
            mount = r.string().map_err(|_| "Không đọc được cây thư mục IoStore: khoá AES không đúng".to_string())?;
            if encrypted && !(mount.starts_with("../") || mount.starts_with('/') || mount.is_empty()) {
                return Err("Khoá AES không đúng với kho IoStore này".into());
            }
            let nd = r.u32()? as usize;
            let mut dirs = Vec::with_capacity(nd.min(1 << 22));
            for _ in 0..nd.min(1 << 22) {
                dirs.push((r.u32()?, r.u32()?, r.u32()?, r.u32()?));
            }
            let nf = r.u32()? as usize;
            let mut fents = Vec::with_capacity(nf.min(1 << 24));
            for _ in 0..nf.min(1 << 24) {
                fents.push((r.u32()?, r.u32()?, r.u32()?));
            }
            let ns = r.u32()? as usize;
            let mut names = Vec::with_capacity(ns.min(1 << 24));
            for _ in 0..ns.min(1 << 24) {
                names.push(r.string()?);
            }
            const NONE: u32 = u32::MAX;
            let name = |i: u32| names.get(i as usize).cloned().unwrap_or_default();
            // Duyệt cây thư mục từ gốc (mục 0)
            let mut stack: Vec<(u32, String)> = vec![(0, String::new())];
            let mut guard = 0usize;
            while let Some((d, prefix)) = stack.pop() {
                guard += 1;
                if guard > 4_000_000 {
                    break;
                }
                let Some(&(_, first_child, _, first_file)) = dirs.get(d as usize) else { continue };
                let mut f = first_file;
                while f != NONE {
                    let Some(&(fname, next, idx)) = fents.get(f as usize) else { break };
                    files.push((format!("{mount}{prefix}{}", name(fname)), idx as usize));
                    f = next;
                }
                let mut c = first_child;
                while c != NONE {
                    let Some(&(cname, _, sibling, _)) = dirs.get(c as usize) else { break };
                    stack.push((c, format!("{prefix}{}/", name(cname))));
                    c = sibling;
                }
            }
        }
        Ok(Toc { path: path.to_path_buf(), version, encrypted, mount, files, offlens, blocks, methods, block_size, partition_size })
    }

    fn partition(&self, i: u64) -> PathBuf {
        let stem = self.path.with_extension("");
        if i == 0 {
            stem.with_extension("ucas")
        } else {
            PathBuf::from(format!("{}_s{i}.ucas", stem.display()))
        }
    }

    /// Nội dung một file theo chỉ số mục trong mục lục
    pub fn read(&self, index: usize, key: Option<&[u8; 32]>) -> Result<Vec<u8>, String> {
        let &(offset, len) = self.offlens.get(index).ok_or("Chỉ số file IoStore sai")?;
        if len > 1 << 30 || self.block_size == 0 {
            return Err("File trong IoStore quá lớn".into());
        }
        let first = (offset / self.block_size) as usize;
        let last = ((offset + len).saturating_sub(1) / self.block_size) as usize;
        let mut out = Vec::with_capacity(len as usize);
        let mut handles: std::collections::HashMap<u64, std::fs::File> = Default::default();
        for bi in first..=last.min(self.blocks.len().saturating_sub(1)) {
            let (at, csize, usize_, method) = self.blocks[bi];
            let part = if self.partition_size > 0 && self.partition_size != u64::MAX { at / self.partition_size } else { 0 };
            let local = if part > 0 { at % self.partition_size } else { at };
            let f = match handles.entry(part) {
                std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
                std::collections::hash_map::Entry::Vacant(v) => v.insert(std::fs::File::open(self.partition(part)).map_err(|e| format!("Không mở được file .ucas: {e}"))?),
            };
            let padded = if self.encrypted { (csize as usize + 15) & !15 } else { csize as usize };
            let mut raw = vec![0u8; padded];
            f.seek(SeekFrom::Start(local)).map_err(|e| e.to_string())?;
            f.read_exact(&mut raw).map_err(|e| e.to_string())?;
            if self.encrypted {
                decrypt(key.ok_or("Kho IoStore này mã hoá: cần nhập khoá AES của game")?, &mut raw);
            }
            raw.truncate(csize as usize);
            let block = if method == 0 {
                raw
            } else {
                let name = self.methods.get(method as usize - 1).cloned().unwrap_or_default();
                let mut buf = vec![0u8; usize_ as usize];
                if name.eq_ignore_ascii_case("oodle") {
                    oozextract::Extractor::new().read_from_slice(&raw, &mut buf).map_err(|x| format!("Không giải nén Oodle được: {x:?}"))?;
                } else if name.eq_ignore_ascii_case("zlib") {
                    flate2::read::ZlibDecoder::new(&raw[..]).read_exact(&mut buf).map_err(|x| format!("Không giải nén được: {x}"))?;
                } else {
                    return Err(format!("Kho IoStore nén bằng {name}, Studio chưa giải nén được"));
                }
                buf
            };
            let block_start = bi as u64 * self.block_size;
            let s = offset.saturating_sub(block_start) as usize;
            let e = ((offset + len) - block_start).min(block.len() as u64) as usize;
            out.extend_from_slice(block.get(s..e).ok_or("Khối dữ liệu IoStore sai cỡ")?);
        }
        if out.len() as u64 != len {
            return Err("Đọc file trong IoStore không đủ dữ liệu".into());
        }
        Ok(out)
    }
}

/// Mọi kho IoStore của game (bỏ thư mục Engine), theo thứ tự ưu tiên giống gói .pak: kho vá (_P) trước
pub fn tocs(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = crate::loc::walk(root, &["utoc"]).into_iter().filter(|f| f.contains("Content/Paks/") && !f.starts_with("Engine/") && !f.contains("zz_GentransVietHoa")).collect();
    v.sort_by(|a, b| {
        let patch = |s: &str| s.to_ascii_lowercase().ends_with("_p.utoc");
        patch(b).cmp(&patch(a)).then_with(|| b.cmp(a))
    });
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_helpers() {
        assert_eq!(be40(&[0, 0, 0, 1, 2]), 258);
        assert_eq!(le_n(&[2, 1, 0]), 258);
    }

    /// Xem một game thật: `GENTRANS_UTOC_DIR=<thư mục Paks> [GENTRANS_PAK_KEY=..] [GENTRANS_PAK_FIND=a,b]`
    #[test]
    fn real_utoc_dir() {
        let Ok(dir) = std::env::var("GENTRANS_UTOC_DIR") else { return };
        let key = std::env::var("GENTRANS_PAK_KEY").ok().map(|k| super::super::unreal_pak::parse_key(&k).unwrap());
        let finds: Vec<String> = std::env::var("GENTRANS_PAK_FIND").unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(str::to_lowercase).collect();
        let mut v: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "utoc")).collect();
        v.sort();
        for p in v {
            match Toc::open(&p, key.as_ref()) {
                Err(e) => println!("{}: {e}", p.display()),
                Ok(t) => {
                    let mut ext: std::collections::BTreeMap<String, usize> = Default::default();
                    for (f, _) in &t.files {
                        *ext.entry(f.rsplit('.').next().unwrap_or("").to_lowercase()).or_default() += 1;
                    }
                    println!("{}: bản {}, mã hoá {}, {} file {:?}", p.file_name().unwrap().to_string_lossy(), t.version, t.encrypted, t.files.len(), ext.iter().take(12).collect::<Vec<_>>());
                    for (f, i) in t.files.iter().filter(|(f, _)| finds.iter().any(|x| f.to_lowercase().contains(x))).take(20) {
                        let head = t.read(*i, key.as_ref()).map(|b| format!("{} byte {:02x?}", b.len(), &b[..b.len().min(16)])).unwrap_or_else(|e| e);
                        println!("  {f}: {head}");
                    }
                }
            }
        }
    }
}
