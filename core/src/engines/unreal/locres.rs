//! Unreal Engine: đọc và ghi file bản địa hoá `.locres` (mọi phiên bản định dạng: cũ, Compact, Optimized).
//! Chỉ thay chuỗi chữ; namespace, khoá và các mã băm giữ nguyên nên game vẫn tra đúng.
//! File `.locres` nằm trong `.pak`: cần giải nén ra trước và đóng lại sau bằng UnrealPak hoặc repak.

use crate::loc::{Detected, EngineKind, OutFile, Project, Unit};
use std::path::Path;

const MAGIC: [u8; 16] = [0x0E, 0x14, 0x74, 0x75, 0x67, 0x4A, 0x03, 0xFC, 0x4A, 0x15, 0x90, 0x9D, 0xC3, 0x37, 0x7F, 0x1B];
const COMPACT: u8 = 1;
const OPTIMIZED: u8 = 2;

#[derive(Debug, Clone, PartialEq)]
struct Key {
    hash: u32,
    name: String,
    source_hash: u64,
    index: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct Namespace {
    hash: u32,
    name: String,
    keys: Vec<Key>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Locres {
    /// None = định dạng cũ không có phần đầu
    version: Option<u8>,
    entries_count: u32,
    namespaces: Vec<Namespace>,
    /// Chuỗi chữ và số lần được dùng (bản Optimized)
    pub strings: Vec<(String, i32)>,
}

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).filter(|e| *e <= self.b.len()).ok_or("File .locres bị cụt hoặc không đúng định dạng")?;
        let s = &self.b[self.pos..end];
        self.pos = end;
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
    fn i64(&mut self) -> Result<i64, String> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    /// FString: độ dài dương = 1 byte mỗi ký tự, âm = UTF-16; tính cả ký tự kết thúc
    fn string(&mut self) -> Result<String, String> {
        let len = self.i32()?;
        if len == 0 {
            return Ok(String::new());
        }
        if len > 0 {
            let raw = self.take(len as usize)?;
            let raw = raw.strip_suffix(&[0]).unwrap_or(raw);
            // Chuỗi 1 byte của Unreal là Latin-1
            Ok(raw.iter().map(|&c| c as char).collect())
        } else {
            let n = len.checked_neg().ok_or("File .locres hỏng")? as usize;
            let raw = self.take(n.checked_mul(2).ok_or("File .locres hỏng")?)?;
            let mut units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            if units.last() == Some(&0) {
                units.pop();
            }
            Ok(String::from_utf16_lossy(&units))
        }
    }
}

fn put_string(out: &mut Vec<u8>, s: &str) {
    if s.is_empty() {
        out.extend(0i32.to_le_bytes());
    } else if s.is_ascii() {
        out.extend((s.len() as i32 + 1).to_le_bytes());
        out.extend(s.as_bytes());
        out.push(0);
    } else {
        let units: Vec<u16> = s.encode_utf16().collect();
        out.extend((-(units.len() as i32 + 1)).to_le_bytes());
        for u in units {
            out.extend(u.to_le_bytes());
        }
        out.extend([0, 0]);
    }
}

impl Locres {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut r = Reader { b: bytes, pos: 0 };
        let version = if bytes.starts_with(&MAGIC) {
            r.pos = 16;
            Some(r.u8()?)
        } else {
            None
        };
        let v = version.unwrap_or(0);
        // Bản 4 (Stellar Blade, Unreal 5 đời mới) có bố cục giống bản 3
        if v > 4 {
            return Err(format!("File .locres phiên bản {v} chưa được hỗ trợ"));
        }
        let mut strings: Vec<(String, i32)> = Vec::new();
        if v >= COMPACT {
            let offset = r.i64()?;
            if offset >= 0 {
                let back = r.pos;
                r.pos = usize::try_from(offset).map_err(|_| "File .locres hỏng")?;
                let n = r.i32()?.max(0) as usize;
                for _ in 0..n {
                    let s = r.string()?;
                    let refs = if v >= OPTIMIZED { r.i32()? } else { 1 };
                    strings.push((s, refs));
                }
                r.pos = back;
            }
        }
        let entries_count = if v >= OPTIMIZED { r.u32()? } else { 0 };
        let ns_count = r.u32()? as usize;
        if ns_count > bytes.len() {
            return Err("File .locres hỏng".into());
        }
        let mut namespaces = Vec::with_capacity(ns_count);
        for _ in 0..ns_count {
            let hash = if v >= OPTIMIZED { r.u32()? } else { 0 };
            let name = r.string()?;
            let key_count = r.u32()? as usize;
            if key_count > bytes.len() {
                return Err("File .locres hỏng".into());
            }
            let mut keys = Vec::with_capacity(key_count);
            for _ in 0..key_count {
                let khash = if v >= OPTIMIZED { r.u32()? } else { 0 };
                let kname = r.string()?;
                let source_hash = r.u32()? as u64;
                let index = if v >= COMPACT {
                    let i = r.i32()?;
                    usize::try_from(i).ok().filter(|i| *i < strings.len()).ok_or("File .locres hỏng: chỉ số chuỗi sai")?
                } else {
                    // Định dạng cũ: chuỗi nằm ngay trong mục
                    strings.push((r.string()?, 1));
                    strings.len() - 1
                };
                // Bản 4 (Stellar Blade): thêm một số 4 byte sau chỉ số chuỗi, giữ nguyên khi ghi lại
                let source_hash = if v >= 4 { source_hash | (r.u32()? as u64) << 32 } else { source_hash };
                keys.push(Key { hash: khash, name: kname, source_hash, index });
            }
            namespaces.push(Namespace { hash, name, keys });
        }
        Ok(Self { version, entries_count, namespaces, strings })
    }

    pub fn write(&self) -> Vec<u8> {
        let v = self.version.unwrap_or(0);
        let mut out = Vec::new();
        let mut offset_at = None;
        if let Some(ver) = self.version {
            out.extend(MAGIC);
            out.push(ver);
            if ver >= COMPACT {
                offset_at = Some(out.len());
                out.extend((-1i64).to_le_bytes());
            }
        }
        if v >= OPTIMIZED {
            out.extend(self.entries_count.to_le_bytes());
        }
        out.extend((self.namespaces.len() as u32).to_le_bytes());
        for ns in &self.namespaces {
            if v >= OPTIMIZED {
                out.extend(ns.hash.to_le_bytes());
            }
            put_string(&mut out, &ns.name);
            out.extend((ns.keys.len() as u32).to_le_bytes());
            for k in &ns.keys {
                if v >= OPTIMIZED {
                    out.extend(k.hash.to_le_bytes());
                }
                put_string(&mut out, &k.name);
                out.extend((k.source_hash as u32).to_le_bytes());
                if v >= COMPACT {
                    out.extend((k.index as i32).to_le_bytes());
                } else {
                    put_string(&mut out, &self.strings[k.index].0);
                }
                if v >= 4 {
                    out.extend(((k.source_hash >> 32) as u32).to_le_bytes());
                }
            }
        }
        if let Some(at) = offset_at {
            let offset = out.len() as i64;
            out[at..at + 8].copy_from_slice(&offset.to_le_bytes());
            out.extend((self.strings.len() as i32).to_le_bytes());
            for (s, refs) in &self.strings {
                put_string(&mut out, s);
                if v >= OPTIMIZED {
                    out.extend(refs.to_le_bytes());
                }
            }
        }
        out
    }

    /// Khoá đầu tiên dùng chuỗi thứ `i` (để người dịch biết câu ở đâu)
    fn owner(&self, i: usize) -> String {
        for ns in &self.namespaces {
            if let Some(k) = ns.keys.iter().find(|k| k.index == i) {
                return if ns.name.is_empty() { k.name.clone() } else { format!("{}/{}", ns.name, k.name) };
            }
        }
        String::new()
    }

    pub fn units(&self, file: &str) -> Vec<Unit> {
        self.strings.iter().enumerate().filter(|(_, (s, _))| crate::loc::worth_translating(EngineKind::Unreal, s)).map(|(i, (s, _))| Unit::new(file, i.to_string(), &self.owner(i), s.clone())).collect()
    }
}

fn locres_files(root: &Path) -> Vec<String> {
    crate::loc::walk(root, &["locres"])
}

/// Tên gói mod Studio ghi vào `Content/Paks/~mods` (đuôi _P và tên bắt đầu bằng z để Unreal nạp sau cùng)
pub const MOD_PAK: &str = "~mods/zz_GentransVietHoa_9999_P.pak";
const MOUNT: &str = "../../../";

/// Các gói .pak của game (trong thư mục `Content/Paks`), bỏ gói mod của chính Studio
fn game_paks(root: &Path) -> Vec<String> {
    // Bỏ gói của công cụ đi kèm engine (vd. Engine/Programs/CrashReportClient/Content/Paks): không phải nội dung game,
    // và gói mod đặt nhầm vào đó thì game không nạp
    crate::loc::walk(root, &["pak"]).into_iter().filter(|f| f.contains("Content/Paks/") && !f.starts_with("Engine/") && !f.contains("zz_GentransVietHoa")).collect()
}

/// Các gói của game theo thứ tự ưu tiên của Unreal: gói vá (đuôi _P) trước, rồi tên xếp sau trước
pub(super) fn game_paks_by_priority(root: &Path) -> Vec<String> {
    let mut paks = game_paks(root);
    paks.sort_by(|a, b| {
        let patch = |s: &str| s.to_ascii_lowercase().ends_with("_p.pak");
        patch(b).cmp(&patch(a)).then_with(|| b.cmp(a))
    });
    paks
}

/// Thư mục `.../Content/Paks` của game, tương đối so với thư mục cài
fn paks_dir(root: &Path) -> Option<String> {
    game_paks(root).into_iter().next().and_then(|f| f.find("Content/Paks/").map(|i| f[..i + "Content/Paks".len()].to_string()))
}

/// Mã ngôn ngữ (viết thường) của một file .locres của game, vd. `en`, `zh-hans`. Bỏ chữ của engine (hàng nghìn chuỗi
/// của trình biên tập).
pub(super) fn culture_of(path: &str) -> Option<String> {
    let p = path.to_ascii_lowercase();
    if !p.ends_with(".locres") || p.contains("engine/content/") || p.contains("engine/plugins/") {
        return None;
    }
    let mut parts = p.rsplit('/');
    parts.next()?;
    parts.next().map(str::to_string)
}

/// Ngôn ngữ nguồn để dịch, chọn trong các ngôn ngữ game có: tiếng Anh nếu có, không thì ngôn ngữ gốc quen thuộc nhất
/// của game (Nhật, Trung, Hàn...). Bản Việt hoá thay cho đúng ngôn ngữ này, nên người chơi để game ở ngôn ngữ đó.
pub fn pick_cultures(available: &[String]) -> Vec<String> {
    let has = |c: &str| available.iter().any(|a| a == c);
    let en: Vec<String> = ["en", "en-us"].iter().filter(|c| has(c)).map(|c| c.to_string()).collect();
    if !en.is_empty() {
        return en;
    }
    if let Some(c) = available.iter().filter(|a| a.starts_with("en-")).min() {
        return vec![c.clone()];
    }
    for c in ["ja", "ja-jp", "zh-hans", "zh-cn", "zh", "zh-hant", "zh-tw", "ko", "ko-kr", "fr", "de", "es", "ru"] {
        if has(c) {
            return vec![c.to_string()];
        }
    }
    available.iter().filter(|a| !a.starts_with("vi")).min().cloned().into_iter().collect()
}

/// File .locres của game (không kể engine) thuộc một trong các ngôn ngữ cho trước (mã viết thường)
fn wanted_in(path: &str, cultures: &[&str]) -> bool {
    culture_of(path).is_some_and(|c| cultures.contains(&c.as_str()))
}

/// Mọi file .locres cần dịch nằm trong các gói .pak: (đường dẫn như file rời, nội dung). Kèm các lỗi gặp phải.
/// Ngôn ngữ nguồn do `pick_cultures` chọn.
fn packed_locres(root: &Path, key: &str) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    packed_locres_in(root, key, &[])
}

/// `cultures` trống = tự chọn ngôn ngữ nguồn
fn packed_locres_in(root: &Path, key: &str, cultures: &[&str]) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    use super::unreal_pak::{parse_key, Pak};
    let (mut out, mut errs) = (Vec::new(), Vec::new());
    let key = match key.trim() {
        "" => None,
        k => match parse_key(k) {
            Ok(k) => Some(k),
            Err(e) => return (out, vec![e]),
        },
    };
    // Cùng một file có thể nằm trong nhiều gói: Unreal lấy bản trong gói vá (đuôi _P), rồi tới gói có tên xếp sau.
    // Duyệt theo đúng thứ tự ưu tiên đó và giữ bản gặp đầu tiên.
    let mut paks = Vec::new();
    for rel in game_paks_by_priority(root) {
        let path = root.join(&rel);
        match Pak::open(&path, key.as_ref()) {
            Ok(p) => paks.push((path, p)),
            Err(e) => errs.push(e),
        }
    }
    let picked: Vec<String> = if cultures.is_empty() {
        let mut all: Vec<String> = paks.iter().flat_map(|(_, p)| p.entries.iter().filter_map(|e| culture_of(&e.path))).collect();
        all.sort();
        all.dedup();
        pick_cultures(&all)
    } else {
        cultures.iter().map(|c| c.to_string()).collect()
    };
    let picked: Vec<&str> = picked.iter().map(String::as_str).collect();
    for (path, pak) in &paks {
        for e in pak.entries.iter().filter(|e| wanted_in(&e.path, &picked)) {
            let name = e.path.trim_start_matches(MOUNT).to_string();
            if out.iter().any(|(n, _): &(String, Vec<u8>)| *n == name) {
                continue;
            }
            match pak.read(path, e, key.as_ref()) {
                Ok(b) => out.push((name, b)),
                Err(e) => errs.push(e),
            }
        }
    }
    errs.sort();
    errs.dedup();
    (out, errs)
}

/// Tham số mở game để Unreal chấp nhận gói không có chữ ký (cách cộng đồng mod dùng; xác nhận trên Black Myth: Wukong)
pub const SIGNED_LAUNCH_ARG: &str = "-fileopenlog";

/// Game ký gói: cạnh các gói .pak của game có file .sig cùng tên. Game như vậy bỏ qua gói mod không ký.
pub fn signed_paks(root: &Path) -> bool {
    game_paks(root).iter().any(|p| root.join(p).with_extension("sig").is_file())
}

pub fn detect(root: &Path, name: &str) -> Option<Detected> {
    let files = locres_files(root);
    // Nhiều engine khác cũng dùng đuôi .pak (RE Engine, Forza, Dead Cells...): chỉ nhận là Unreal khi gói nằm trong
    // Content/Paks hoặc game có file IoStore .utoc
    let has_paks = !game_paks(root).is_empty() || !crate::loc::walk(root, &["utoc"]).is_empty();
    if files.is_empty() && !has_paks {
        return None;
    }
    let mut notes = vec![
        "Game Unreal: Studio đọc file .locres tiếng Anh trong các gói .pak của game. Gói mã hoá thì cần khoá AES của game (64 ký tự hex, cộng đồng mod của game thường công bố): nhập ở khung Dự án rồi bấm Lấy chữ lại từ game.".to_string(),
        "Bản Việt hoá là một gói mod nhỏ đặt trong Content/Paks/~mods, file gốc của game không bị sửa. Chữ tiếng Việt thay cho tiếng Anh (game không có tiếng Anh thì thay cho ngôn ngữ gốc của game), nên để game ở ngôn ngữ đó.".to_string(),
    ];
    if signed_paks(root) {
        notes.push(format!("Game này ký từng gói .pak (có file .sig đi kèm) nên mặc định không nạp gói mod. Phải mở game với tham số {SIGNED_LAUNCH_ARG}: trong Steam, bấm chuột phải vào game, Properties, Launch Options, gõ {SIGNED_LAUNCH_ARG}. Không có tham số này thì bản Việt hoá không hiện, dù đã cài đúng."));
    }
    let marker = files.first().cloned().or_else(|| game_paks(root).into_iter().next()).or_else(|| crate::loc::walk(root, &["pak", "utoc"]).into_iter().next()).unwrap_or_default();
    Some(Detected { kind: EngineKind::Unreal, root: root.into(), prefix: String::new(), name: name.to_string(), marker, notes })
}

/// Nội dung gốc của một file .locres: file rời trong thư mục game (bản sao lưu nếu đang cài bản vá), không có thì lấy trong gói .pak
fn source(root: &Path, f: &str, packed: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let backup = root.join(crate::loc::installer::BACKUP_DIR).join(f);
    let path = if backup.is_file() { backup } else { root.join(f) };
    if path.is_file() {
        return std::fs::read(&path).map_err(|e| format!("Không đọc được {f}: {e}"));
    }
    packed.iter().find(|(n, _)| n == f).map(|(_, b)| b.clone()).ok_or_else(|| format!("Không còn thấy {f} trong game"))
}

pub fn extract(root: &Path) -> Result<Vec<Unit>, String> {
    extract_with(root, "")
}

/// Trích chữ. `key`: khoá AES của game (chuỗi hex), để trống nếu gói không mã hoá.
pub fn extract_with(root: &Path, key: &str) -> Result<Vec<Unit>, String> {
    let mut out = Vec::new();
    let loose = locres_files(root);
    for f in &loose {
        let raw = std::fs::read(root.join(f)).map_err(|e| format!("Không đọc được {f}: {e}"))?;
        out.extend(Locres::parse(&raw).map_err(|e| format!("{f}: {e}"))?.units(f));
    }
    let (packed, errs) = packed_locres(root, key);
    for (f, raw) in &packed {
        if !loose.contains(f) {
            out.extend(Locres::parse(raw).map_err(|e| format!("{f}: {e}"))?.units(f));
        }
    }
    // Game để chữ trong asset (StringTable, DataTable, FText) thay vì file .locres, hoặc .locres gần như trống
    if out.len() < 100 {
        out.extend(super::unreal_text::extract(root, key));
    }
    if out.is_empty() {
        return Err(match errs.first() {
            Some(e) => e.clone(),
            None if loose.is_empty() && packed.is_empty() => "Không thấy file .locres nào trong các gói .pak của game. Game có thể để chữ ở chỗ khác (bảng dữ liệu .uasset, IoStore .utoc/.ucas) mà Studio chưa đọc được.".into(),
            None => "Các file .locres không có chữ nào để dịch".into(),
        });
    }
    Ok(out)
}

/// Ngôn ngữ lồng tiếng của game sẽ bị thay bằng tiếng Việt (tên thư mục của Wwise)
pub const VOICE_LANG: &str = "English(US)";

pub fn build(p: &Project) -> Result<Vec<OutFile>, String> {
    build_with_voice(p, None)
}

/// Như `build`, kèm tiếng thay thế trong thư mục tiếng của dự án (xem `unreal_voice`)
pub fn build_with_voice(p: &Project, voice_dir: Option<&Path>) -> Result<Vec<OutFile>, String> {
    let mut by_file: std::collections::BTreeMap<&str, Vec<&Unit>> = Default::default();
    // Câu đọc từ asset (không có file .locres riêng): gom lại dựng một file .locres mới
    let mut from_assets: Vec<&Unit> = Vec::new();
    for u in p.units.iter().filter(|u| !u.dst.is_empty() && u.dst != u.src) {
        if u.file.starts_with(super::unreal_text::ASSET_FILE) {
            from_assets.push(u);
        } else {
            by_file.entry(&u.file).or_default().push(u);
        }
    }
    let mut out = Vec::new();
    let (packed, _) = packed_locres(&p.root, &p.settings.pak_key);
    for (f, units) in by_file {
        // Luôn đọc từ bản gốc (bản sao lưu nếu game đang cài bản vá, hoặc trong gói .pak), để không dịch chồng lên bản đã dịch
        let raw = source(&p.root, f, &packed)?;
        let mut l = Locres::parse(&raw).map_err(|e| format!("{f}: {e}"))?;
        for u in units {
            if let Some(slot) = u.key.parse::<usize>().ok().and_then(|i| l.strings.get_mut(i)) {
                if slot.0 == u.src {
                    slot.0 = u.dst.clone();
                }
            }
        }
        out.push(OutFile { rel: f.to_string(), data: l.write() });
    }
    // Game có thư mục Content/Paks: đóng các file đã dịch thành một gói mod để game tự nạp, không ghi đè gì
    if let Some(dir) = paks_dir(&p.root) {
        let mut files: Vec<(String, Vec<u8>)> = out.into_iter().map(|f| (format!("{MOUNT}{}", f.rel), f.data)).collect();
        files.extend(super::unreal_text::locres_for(&from_assets));
        if let Some(vd) = voice_dir {
            let (voice, failed) = super::unreal_voice::replacement_files(&p.root, &p.settings.pak_key, vd)?;
            for f in &failed {
                log::warn!("Thay tiếng Unreal: {f}");
            }
            files.extend(voice);
        }
        // Ghi gói mod theo đúng biến thể gói của chính game (game sửa engine không nạp gói chuẩn)
        let key = super::unreal_pak::parse_key(&p.settings.pak_key).ok();
        let variant = game_paks_by_priority(&p.root).iter().find_map(|rel| super::unreal_pak::Pak::open(&p.root.join(rel), key.as_ref()).ok()).map(|pak| pak.variant()).unwrap_or_default();
        return Ok(vec![OutFile { rel: format!("{dir}/{MOD_PAK}"), data: super::unreal_pak::write_like(&files, &variant)? }]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(version: Option<u8>) -> Locres {
        let v = version.unwrap_or(0);
        // Mã băm của namespace và khoá chỉ có từ bản Optimized
        let h = |x: u32| if v >= OPTIMIZED { x } else { 0 };
        Locres {
            version,
            entries_count: if v >= OPTIMIZED { 3 } else { 0 },
            namespaces: vec![
                Namespace { hash: 0, name: String::new(), keys: vec![Key { hash: h(11), name: "Menu_Start".into(), source_hash: 0xAABB, index: 0 }] },
                Namespace { hash: h(77), name: "UI".into(), keys: vec![Key { hash: h(12), name: "Quit".into(), source_hash: 1, index: 1 }, Key { hash: h(13), name: "Start2".into(), source_hash: 0xAABB, index: if v >= COMPACT { 0 } else { 2 } }] },
            ],
            strings: if v >= COMPACT { vec![("Start {0}".into(), 2), ("Quit — now".into(), 1)] } else { vec![("Start {0}".into(), 1), ("Quit — now".into(), 1), ("Start {0}".into(), 1)] },
        }
    }

    #[test]
    fn roundtrip_all_versions() {
        for version in [None, Some(1), Some(2), Some(3)] {
            let mut l = sample(version);
            if version == Some(1) {
                l.strings.iter_mut().for_each(|s| s.1 = 1);
            }
            let bytes = l.write();
            let back = Locres::parse(&bytes).unwrap();
            assert_eq!(back, l, "version {version:?}");
            assert_eq!(back.write(), bytes);
        }
        assert!(Locres::parse(&MAGIC).is_err());
        assert!(Locres::parse(&[MAGIC.to_vec(), vec![9]].concat()).is_err());
    }

    #[test]
    fn translate_keeps_keys_and_hashes() {
        let dir = std::env::temp_dir().join(format!("gentrans-locres-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let rel = "Game/Content/Localization/Game/en/Game.locres";
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(dir.join(rel), sample(Some(3)).write()).unwrap();
        let d = detect(&dir, "Game").unwrap();
        assert_eq!((d.kind, d.marker.as_str()), (EngineKind::Unreal, rel));
        let mut units = extract(&dir).unwrap();
        assert_eq!(units.iter().map(|u| (u.key.as_str(), u.ctx.as_str(), u.src.as_str())).collect::<Vec<_>>(), vec![("0", "Menu_Start", "Start {0}"), ("1", "UI/Quit", "Quit — now")]);
        units[0].dst = "Bắt đầu {0}".into();
        let p = Project { id: "g".into(), name: "Game".into(), kind: EngineKind::Unreal, root: dir.clone(), prefix: String::new(), marker: d.marker, notes: vec![], units, replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        let out = build(&p).unwrap();
        assert_eq!(out[0].rel, rel);
        let l = Locres::parse(&out[0].data).unwrap();
        assert_eq!(l.strings, vec![("Bắt đầu {0}".to_string(), 2), ("Quit — now".to_string(), 1)]);
        assert_eq!(l.namespaces, sample(Some(3)).namespaces);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Chạy trên game thật: `GENTRANS_UNREAL_GAME=<thư mục game> [GENTRANS_PAK_KEY=0x..] cargo test -p gentrans-core real_unreal -- --nocapture`
    #[test]
    fn real_unreal() {
        let Ok(root) = std::env::var("GENTRANS_UNREAL_GAME") else { return };
        let key = std::env::var("GENTRANS_PAK_KEY").unwrap_or_default();
        let t = std::time::Instant::now();
        match extract_with(Path::new(&root), &key) {
            Err(e) => println!("LỖI: {e}"),
            Ok(units) => {
                let mut files: Vec<&str> = units.iter().map(|u| u.file.as_str()).collect();
                files.dedup();
                println!("{} câu, {} ký tự, file {:?}, {:?}", units.len(), units.iter().map(|u| u.src.chars().count()).sum::<usize>(), files, t.elapsed());
                for u in units.iter().step_by((units.len() / 14).max(1)) {
                    println!("[{}] {}", u.ctx, u.src.chars().take(110).collect::<String>().replace('\n', " / "));
                }
            }
        }
    }

    /// Chữ nằm trong gói .pak: đọc thẳng từ gói, bản vá là một gói mod trong ~mods, cài và gỡ không đụng file gốc
    #[test]
    fn reads_pak_and_writes_mod_pak() {
        use crate::loc::unreal_pak::{write, Pak};
        let dir = std::env::temp_dir().join(format!("gentrans-locres-pak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paks = dir.join("Game/Content/Paks");
        std::fs::create_dir_all(&paks).unwrap();
        let en = "../../../Game/Content/Localization/Game/en/Game.locres".to_string();
        let original = write(&[(en.clone(), sample(Some(3)).write()), ("../../../Game/Content/Localization/Game/fr/Game.locres".into(), sample(Some(3)).write()), ("../../../Engine/Content/Localization/Engine/en/Engine.locres".into(), sample(Some(3)).write())]).unwrap();
        std::fs::write(paks.join("pakchunk0-Windows.pak"), &original).unwrap();
        // Gói của công cụ báo lỗi đi kèm engine đứng trước theo thứ tự tên: không được chọn làm nơi đặt gói mod
        std::fs::create_dir_all(dir.join("Engine/Programs/CrashReportClient/Content/Paks")).unwrap();
        std::fs::write(dir.join("Engine/Programs/CrashReportClient/Content/Paks/CrashReportClient.pak"), write(&[]).unwrap()).unwrap();
        let d = detect(&dir, "Game").unwrap();
        assert_eq!(d.marker, "Game/Content/Paks/pakchunk0-Windows.pak");
        // Game ký gói: có file .sig cạnh gói thì báo người dùng tham số mở game
        assert!(!signed_paks(&dir) && !d.notes.iter().any(|n| n.contains(SIGNED_LAUNCH_ARG)));
        std::fs::write(paks.join("pakchunk0-Windows.sig"), b"sig").unwrap();
        assert!(signed_paks(&dir) && detect(&dir, "Game").unwrap().notes.iter().any(|n| n.contains("-fileopenlog")));
        std::fs::remove_file(paks.join("pakchunk0-Windows.sig")).unwrap();
        let mut units = extract(&dir).unwrap();
        // Chỉ lấy bản tiếng Anh của game, bỏ chữ của engine và ngôn ngữ khác
        assert_eq!(units.iter().map(|u| (u.file.as_str(), u.src.as_str())).collect::<Vec<_>>(), vec![("Game/Content/Localization/Game/en/Game.locres", "Start {0}"), ("Game/Content/Localization/Game/en/Game.locres", "Quit — now")]);
        assert!(extract_with(&dir, "khoá sai").unwrap_err().contains("64 ký tự hex"));
        units[1].dst = "Thoát ngay".into();
        let p = Project { id: "g".into(), name: "Game".into(), kind: EngineKind::Unreal, root: dir.clone(), prefix: String::new(), marker: d.marker, notes: vec![], units, replace_font: true, loader_zips: vec![], dub: Default::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        let out = build(&p).unwrap();
        assert_eq!(out.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), ["Game/Content/Paks/~mods/zz_GentransVietHoa_9999_P.pak"]);
        crate::loc::installer::apply(&dir, "Game", &out).unwrap();
        let mod_path = paks.join("~mods/zz_GentransVietHoa_9999_P.pak");
        let m = Pak::open(&mod_path, None).unwrap();
        assert_eq!(m.entries.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), [en.as_str()]);
        let l = Locres::parse(&m.read(&mod_path, &m.entries[0], None).unwrap()).unwrap();
        assert_eq!(l.strings, vec![("Start {0}".to_string(), 2), ("Thoát ngay".to_string(), 1)]);
        // Đang cài gói mod: trích lại vẫn lấy chữ gốc, không lấy chữ trong gói mod của chính mình
        assert_eq!(extract(&dir).unwrap().len(), 2);
        assert_eq!(extract(&dir).unwrap()[1].src, "Quit — now");
        crate::loc::installer::uninstall(&dir).unwrap();
        assert!(!mod_path.exists());
        assert_eq!(std::fs::read(paks.join("pakchunk0-Windows.pak")).unwrap(), original);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Chữ của game ở một ngôn ngữ khác, theo khoá (namespace/khoá, giống `Unit::ctx` của câu tiếng Anh).
/// Dùng để so tiếng gốc (vd. tiếng Trung) với đúng câu thoại rồi suy ra câu tiếng Anh, tiếng Việt tương ứng.
pub fn culture_texts(root: &Path, key: &str, cultures: &[&str]) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for (_, raw) in packed_locres_in(root, key, cultures).0 {
        if let Ok(l) = Locres::parse(&raw) {
            for ns in &l.namespaces {
                for k in &ns.keys {
                    if let Some((s, _)) = l.strings.get(k.index) {
                        let owner = if ns.name.is_empty() { k.name.clone() } else { format!("{}/{}", ns.name, k.name) };
                        out.entry(owner).or_insert_with(|| s.clone());
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod real_file {
    /// Đọc thử một file .locres thật: `GENTRANS_LOCRES=<file>` (kiểm tra cả ghi lại đúng từng byte)
    #[test]
    fn real_locres() {
        let Ok(f) = std::env::var("GENTRANS_LOCRES") else { return };
        let raw = std::fs::read(&f).unwrap();
        let l = super::Locres::parse(&raw).unwrap();
        let units = l.units("x");
        println!("bản {:?}, {} namespace, {} chuỗi, {} câu, ghi lại giống hệt: {}", l.version, l.namespaces.len(), l.strings.len(), units.len(), l.write() == raw);
        for u in units.iter().step_by((units.len() / 6).max(1)).take(6) {
            println!("  {} = {}", u.ctx, u.src.chars().take(80).collect::<String>());
        }
    }
}

/// Mã băm câu gốc mà Unreal ghi trong file .locres (`FTextLocalizationResource::HashString`): CRC32 chuẩn của câu
/// viết dạng mỗi ký tự 4 byte. Unreal dùng nó để biết bản dịch có còn khớp với câu gốc không.
pub fn source_hash(s: &str) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *v = c;
        }
        t
    });
    let mut crc = !0u32;
    for u in s.encode_utf16() {
        let mut ch = u as u32;
        for _ in 0..4 {
            crc = (crc >> 8) ^ t[((crc ^ ch) & 0xFF) as usize];
            ch >>= 8;
        }
    }
    !crc
}

#[cfg(test)]
mod hash_check {
    /// So mã băm với một file .locres thật: `GENTRANS_LOCRES=<file>`
    #[test]
    fn real_hashes() {
        let Ok(f) = std::env::var("GENTRANS_LOCRES") else { return };
        let l = super::Locres::parse(&std::fs::read(&f).unwrap()).unwrap();
        let (mut ok, mut all) = (0, 0);
        for ns in &l.namespaces {
            for k in &ns.keys {
                all += 1;
                ok += usize::from(super::source_hash(&l.strings[k.index].0) == k.source_hash as u32);
            }
        }
        println!("khớp mã băm {ok}/{all}");
    }
}

#[cfg(test)]
mod roundtrip_check {
    /// Chỗ đầu tiên ghi lại khác file gốc: `GENTRANS_LOCRES=<file>`
    #[test]
    fn real_diff() {
        let Ok(f) = std::env::var("GENTRANS_LOCRES") else { return };
        let raw = std::fs::read(&f).unwrap();
        let out = super::Locres::parse(&raw).unwrap().write();
        let at = raw.iter().zip(&out).position(|(a, b)| a != b).unwrap_or(raw.len().min(out.len()));
        println!("DIFF dài {} và {}, khác từ byte {at}: gốc {:02x?} ghi {:02x?}", raw.len(), out.len(), &raw[at.saturating_sub(8)..(at + 24).min(raw.len())], &out[at.saturating_sub(8)..(at + 24).min(out.len())]);
    }
}
