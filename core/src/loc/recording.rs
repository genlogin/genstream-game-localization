//! Phòng thu: người làm tự thu tiếng từng câu. Mỗi câu giữ mọi lần thu; lần được chọn (gắn sao) thành tiếng của câu,
//! đi qua các bước xử lý (lọc ồn, cắt lặng, cân âm lượng, khớp độ dài tiếng gốc) và có thể đổi sang giọng nhân vật
//! (server giọng riêng hoặc ElevenLabs) mà vẫn giữ nhịp, cảm xúc của người thu.
//!
//! Câu chọn lần thu `n` mang giọng riêng `rec:<n>` trong `DubPlan::lines`. `dub::spoken` đổi nó thành giọng nội bộ
//! `rec:{…}` (JSON của `Spec`) để tên file tiếng đổi theo mọi lựa chọn xử lý: đổi lựa chọn thì tiếng được làm lại.
//!
//! Bản thu gốc nằm ở `<thư mục tiếng>/rec/<mã câu>/<n>.wav`, kèm `takes.json`.

use super::{dub, voicemap, Project};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const REC: &str = "rec:";
/// Bản thu dài nhất (giây): server đổi giọng nhận tối đa 60 giây
pub const MAX_SECONDS: u32 = 60;

/// Thiết lập Phòng thu của dự án
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecPlan {
    /// Lọc ồn phòng
    pub denoise: bool,
    /// Cắt khoảng lặng đầu và cuối
    pub trim: bool,
    /// Cân âm lượng về -16 LUFS
    pub loud: bool,
    /// Co giãn cho khớp độ dài tiếng gốc (tối đa ±15%, giữ cao độ). Chỉ câu có tiếng gốc đã ghép.
    pub fit: bool,
    /// Người nói -> giọng ra của bản thu
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub out: BTreeMap<String, RecOut>,
}

impl Default for RecPlan {
    fn default() -> Self {
        Self { denoise: true, trim: true, loud: true, fit: false, out: BTreeMap::new() }
    }
}

impl RecPlan {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Giọng ra của bản thu cho một nhân vật
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecOut {
    /// "convert" = đổi sang giọng nhân vật; còn lại = giữ giọng người thu
    pub mode: String,
    /// Giọng đích: "gt:lab-…#…" (giọng xưởng trên server giọng riêng) hoặc "el:<voice_id>" (ElevenLabs).
    /// Rỗng = giọng đang gán cho nhân vật, nếu giọng đó đổi giọng được.
    pub target: String,
    /// Dịch cao độ sau khi đổi giọng, bán cung (-12 đến 12)
    pub pitch: f32,
}

/// Giọng có đổi giọng được từ bản thu không (giọng xưởng của server, hoặc giọng ElevenLabs)
pub fn convertible(voice: &str) -> bool {
    voice.strip_prefix(crate::voiceserver::PREFIX).is_some_and(|v| crate::voiceserver::lab_id_ok(crate::voiceserver::split(v).0)) || voice.strip_prefix("el:").is_some_and(|v| !v.is_empty())
}

/// Giọng ra thật của một nhân vật: (đổi giọng?, giọng đích, cao độ). Không có giọng đích dùng được thì giữ giọng.
pub fn out_of(p: &Project, speaker: &str) -> (bool, String, f32) {
    let o = p.dub.rec.out.get(speaker).cloned().unwrap_or_default();
    if o.mode != "convert" {
        return (false, String::new(), 0.0);
    }
    let target = if o.target.is_empty() { dub::voice_of(&p.dub, speaker).unwrap_or_default().to_string() } else { o.target };
    if convertible(&target) {
        (true, target, o.pitch.clamp(-12.0, 12.0))
    } else {
        (false, String::new(), 0.0)
    }
}

/// Lần thu đã chọn của một câu, từ giọng riêng `rec:<n>`
pub fn take_of(voice: &str) -> Option<u32> {
    voice.strip_prefix(REC)?.parse().ok()
}

/// Mọi thứ cần để dựng tiếng của câu từ bản thu; nằm trong giọng nội bộ của `dub::Line`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    /// Mã thư mục bản thu của câu
    pub u: String,
    /// Lần thu
    pub t: u32,
    /// Giọng đích khi đổi giọng ("" = giữ giọng người thu)
    pub v: String,
    /// Cao độ sau khi đổi giọng
    pub p: f32,
    pub d: bool,
    pub tr: bool,
    pub l: bool,
    /// Độ dài tiếng gốc cần khớp (ms), 0 = không khớp
    pub f: u32,
}

impl Spec {
    pub fn voice(&self) -> String {
        format!("{REC}{}", serde_json::to_string(self).unwrap_or_default())
    }

    pub fn fx(&self) -> super::recfx::Fx {
        super::recfx::Fx { denoise: self.d, trim: self.tr, loud: self.l, fit_ms: self.f }
    }
}

/// Đọc giọng nội bộ của `dub::Line`
pub fn spec_of(voice: &str) -> Option<Spec> {
    serde_json::from_str(voice.strip_prefix(REC)?).ok()
}

/// Mã thư mục bản thu của một câu (theo `unit_id`, nên không đổi khi bản dịch đổi)
pub fn key(uid: &str) -> String {
    format!("{:016x}", dub::fnv64(uid))
}

pub fn dir(audio_dir: &Path, key: &str) -> PathBuf {
    audio_dir.join("rec").join(key)
}

/// Độ dài tiếng gốc đã ghép với câu (ms), 0 nếu câu không có tiếng gốc hoặc chưa đo
pub fn orig_ms(p: &Project, uid: &str) -> u32 {
    voicemap::targets(p).get(uid).map_or(0, |c| c.ms)
}

/// Spec cho lần thu `take` của câu `i`
pub fn spec(p: &Project, i: usize, speaker: &str, take: u32) -> Option<Spec> {
    let uid = dub::unit_id(p.units.get(i)?);
    let (conv, v, pitch) = out_of(p, speaker);
    let r = &p.dub.rec;
    Some(Spec { u: key(&uid), t: take, v: if conv { v } else { String::new() }, p: if conv { pitch } else { 0.0 }, d: r.denoise, tr: r.trim, l: r.loud, f: if r.fit { orig_ms(p, &uid) } else { 0 } })
}

/// Tên file tiếng đã xử lý của một spec
pub fn file_of(spec: &Spec) -> String {
    format!("{:016x}.mp3", dub::fnv64(&spec.voice()))
}

/// Một lần thu
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Take {
    pub n: u32,
    /// Độ dài bản thu gốc, ms
    pub ms: u32,
    /// Lúc thu, giây kể từ 1970
    pub at: u64,
    /// Câu đang hiện lúc thu (để biết bản dịch đã đổi sau khi thu)
    pub text: String,
    /// Rõ chữ 0..1 (server nghe lại so với câu), None = chưa chấm
    pub clarity: Option<f32>,
    /// Chữ server nghe ra
    pub heard: String,
    /// Đỉnh sóng để vẽ
    pub peaks: Vec<u8>,
    /// Nguồn: "mic" hoặc tên file đã nhập
    pub from: String,
}

const TAKES: &str = "takes.json";

pub fn takes(dir: &Path) -> Vec<Take> {
    std::fs::read(dir.join(TAKES)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_takes(dir: &Path, t: &[Take]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Không tạo được thư mục bản thu: {e}"))?;
    let tmp = dir.join(format!("{TAKES}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(t).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, dir.join(TAKES))).map_err(|e| format!("Không lưu được danh sách bản thu: {e}"))
}

/// Lưu một bản thu mới (WAV 16 bit hoặc MP3). Trả về lần thu vừa thêm.
pub fn add(dir: &Path, audio: &[u8], text: &str, from: &str, at: u64) -> Result<Take, String> {
    let (pcm, rate) = super::wave::decode_any(audio).ok_or("Không đọc được bản thu: cần WAV PCM 16 bit hoặc MP3")?;
    let ms = (pcm.len() as u64 * 1000 / rate.max(1) as u64) as u32;
    if ms < 300 {
        return Err("Bản thu ngắn quá (dưới 0,3 giây)".into());
    }
    if ms > MAX_SECONDS * 1000 {
        return Err(format!("Bản thu dài quá {MAX_SECONDS} giây"));
    }
    let x = super::recfx::from_i16(&pcm);
    if super::recfx::peak_db(&x) < -50.0 {
        return Err("Bản thu gần như im lặng: kiểm tra micro".into());
    }
    let mut list = takes(dir);
    // Số lần thu không bao giờ dùng lại (kể cả số đã xoá): tiếng đã xử lý đặt tên theo số này
    let last: u32 = std::fs::read_to_string(dir.join("last")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let n = list.iter().map(|t| t.n).max().unwrap_or(0).max(last) + 1;
    std::fs::create_dir_all(dir).map_err(|e| format!("Không tạo được thư mục bản thu: {e}"))?;
    std::fs::write(dir.join("last"), n.to_string()).map_err(|e| format!("Không lưu được bản thu: {e}"))?;
    std::fs::write(dir.join(format!("{n}.wav")), super::recfx::wav(&x, rate)).map_err(|e| format!("Không lưu được bản thu: {e}"))?;
    let t = Take { n, ms, at, text: text.to_string(), clarity: None, heard: String::new(), peaks: super::recfx::peaks(&x, 120), from: from.to_string() };
    list.push(t.clone());
    save_takes(dir, &list)?;
    Ok(t)
}

/// Xoá một lần thu
pub fn remove(dir: &Path, n: u32) -> Result<(), String> {
    let mut list = takes(dir);
    let before = list.len();
    list.retain(|t| t.n != n);
    if list.len() == before {
        return Err("Không thấy lần thu này".into());
    }
    let _ = std::fs::remove_file(dir.join(format!("{n}.wav")));
    save_takes(dir, &list)
}

/// Đọc bản thu gốc: (mẫu, tần số)
pub fn load(dir: &Path, n: u32) -> Result<(Vec<f32>, u32), String> {
    let b = std::fs::read(dir.join(format!("{n}.wav"))).map_err(|_| format!("Không thấy bản thu lần {n}"))?;
    let (pcm, rate) = super::wave::decode_any(&b).ok_or("Bản thu hỏng")?;
    Ok((super::recfx::from_i16(&pcm), rate))
}

/// Các câu có bản thu: mã thư mục -> số lần thu
pub fn counts(audio_dir: &Path) -> BTreeMap<String, usize> {
    std::fs::read_dir(audio_dir.join("rec"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = takes(&e.path()).len();
            (n > 0).then(|| e.file_name().into_string().ok().map(|k| (k, n)))?
        })
        .collect()
}

/// Xoá thư mục bản thu của các câu không còn trong dự án (trả về số thư mục đã xoá)
pub fn prune(p: &Project, audio_dir: &Path) -> usize {
    let alive: std::collections::HashSet<String> = p.units.iter().map(|u| key(&dub::unit_id(u))).collect();
    counts(audio_dir).into_keys().filter(|k| !alive.contains(k) && std::fs::remove_dir_all(dir(audio_dir, k)).is_ok()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_round_trips_and_changes_file_with_options() {
        let s = Spec { u: "00ff".into(), t: 2, v: String::new(), p: 0.0, d: true, tr: true, l: true, f: 0 };
        assert_eq!(spec_of(&s.voice()), Some(s.clone()));
        assert_eq!(take_of("rec:2"), Some(2));
        assert_eq!(take_of("gt:x"), None);
        let mut s2 = s.clone();
        s2.d = false;
        assert_ne!(file_of(&s), file_of(&s2));
    }

    #[test]
    fn convertible_voices() {
        assert!(convertible("gt:lab-0123456789#vc"));
        assert!(convertible("el:abc"));
        assert!(!convertible("gt:vi-north-female"));
        assert!(!convertible("google"));
    }

    #[test]
    fn takes_are_added_numbered_and_removed() {
        let dir = std::env::temp_dir().join(format!("gt-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let x: Vec<f32> = (0..24000).map(|i| (i as f32 * 0.06).sin() * 0.4).collect();
        let w = super::super::recfx::wav(&x, 24000);
        let a = add(&dir, &w, "Xin chào", "mic", 1).unwrap();
        let b = add(&dir, &w, "Xin chào", "mic", 2).unwrap();
        assert_eq!((a.n, b.n, a.ms), (1, 2, 1000));
        assert_eq!(takes(&dir).len(), 2);
        assert!(add(&dir, &super::super::recfx::wav(&vec![0.0; 24000], 24000), "", "mic", 3).is_err());
        assert!(add(&dir, &super::super::recfx::wav(&x[..2000], 24000), "", "mic", 3).is_err());
        remove(&dir, 1).unwrap();
        assert_eq!(takes(&dir).iter().map(|t| t.n).collect::<Vec<_>>(), vec![2]);
        assert_eq!(load(&dir, 2).unwrap().1, 24000);
        // Số lần thu không dùng lại số đã xoá, kể cả số cuối
        remove(&dir, 2).unwrap();
        assert_eq!(add(&dir, &w, "", "mic", 4).unwrap().n, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
