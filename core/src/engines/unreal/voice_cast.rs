//! Chia tiếng gốc của game theo nhân vật, làm câu mẫu cho Xưởng giọng (luyện giọng từng nhân vật trên server giọng riêng).
//!
//! Studio lấy mọi đoạn tiếng thoại của game, giải mã thành WAV một kênh 24 kHz rồi xếp vào từng nhân vật:
//! - đoạn đã ghép chắc với câu thoại: người nói ghi trong bảng thoại của game;
//! - đoạn một người nói (tên sự kiện chứa tên nhân vật, xem `voicemap::event_speaker`): theo tên đó, rồi đổi sang tên
//!   người nói trong bảng thoại khi nghe thử vài đoạn thấy khớp;
//! - tiếng của cả đoạn phim (nhiều người nói): nghe ra từng câu kèm mốc thời gian, ghép với câu thoại, cắt riêng từng
//!   câu theo người nói. Câu không ghép được nằm lại ở phần chưa rõ người nói.
//!
//! Kết quả nằm trong `<thư mục tiếng của dự án>/cast/`: mỗi nhân vật một thư mục WAV và sổ `cast.json`.

use super::wwise;
use crate::loc::wave;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Tần số mẫu của câu mẫu (đủ cho luyện giọng, nhẹ hơn một nửa so với 48 kHz)
pub const RATE: u32 = 24_000;
/// Thư mục con trong thư mục tiếng của dự án
pub const DIR: &str = "cast";
pub const FILE: &str = "cast.json";
/// Câu mẫu dùng được cho server: từ 1 tới 25 giây
pub const MIN_MS: u32 = 1_000;
pub const MAX_MS: u32 = 25_000;

/// Một câu mẫu đã giải mã
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CastClip {
    /// Đường dẫn file WAV, tương đối so với thư mục `cast`
    pub file: String,
    pub ms: u32,
    /// Lời (chữ nghe ra hoặc câu gốc đã ghép), có thể rỗng
    #[serde(default)]
    pub text: String,
    /// Sự kiện tiếng của game chứa câu này
    pub event: String,
    /// Lúc bắt đầu trong sự kiện (đoạn phim), mili giây
    #[serde(default)]
    pub start: u32,
    /// Người làm bỏ câu này khỏi câu mẫu (ồn, có nhạc, sai người nói)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

/// Một nhân vật và các câu mẫu của nó
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CastGroup {
    /// Tên hiển thị, vd. `猪八戒 (zhubajie)`
    pub name: String,
    /// Tên người nói trong bảng thoại của game (rỗng = chưa biết)
    #[serde(default)]
    pub speaker: String,
    /// Tên nhân vật đoán từ tên sự kiện (vd. `zhubajie`)
    #[serde(default)]
    pub keys: Vec<String>,
    pub clips: Vec<CastClip>,
    /// Giọng xưởng đã tạo trên server (lab-…), rỗng = chưa tạo
    #[serde(default)]
    pub voice: String,
    /// Cách luyện -> mã lần luyện trên server
    #[serde(default)]
    pub jobs: BTreeMap<String, String>,
    /// Cách luyện -> tình trạng lần luyện (queued, running, done, error)
    #[serde(default)]
    pub job_state: BTreeMap<String, String>,
    /// Lỗi gần nhất khi tạo hay luyện giọng
    #[serde(default)]
    pub error: String,
    /// Cách đọc người làm chọn cho vai: clone | finetune | vc ("" = chưa chọn)
    #[serde(default)]
    pub pick: String,
    /// Ngày người làm duyệt giọng (YYYY-MM-DD, "" = chưa duyệt); giọng đã duyệt nằm trong Kho giọng
    #[serde(default)]
    pub approved: String,
}

impl CastGroup {
    /// Tên vai dùng khi lồng tiếng: người nói trong bảng thoại, không có thì tên đoán từ tên sự kiện
    pub fn role(&self) -> String {
        if self.speaker.is_empty() {
            self.keys.join(", ")
        } else {
            self.speaker.clone()
        }
    }

    pub fn seconds(&self) -> f32 {
        self.clips.iter().map(|c| c.ms as f32 / 1000.0).sum()
    }
}

/// Sổ chia vai của một dự án
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Cast {
    /// Ngôn ngữ tiếng gốc đã lấy, vd. `English(US)`
    #[serde(default)]
    pub lang: String,
    pub groups: Vec<CastGroup>,
    /// Câu chưa biết người nói (đoạn phim không ghép được, sự kiện không đoán được tên)
    #[serde(default)]
    pub unassigned: Vec<CastClip>,
    /// Số đoạn tiếng của game đã xét, số đoạn không giải mã được
    #[serde(default)]
    pub events: usize,
    #[serde(default)]
    pub failed: usize,
    /// Người làm sửa chia vai: tên người nói hoặc tên đoán từ tên sự kiện -> tên nhân vật đúng. Giá trị rỗng = bỏ tên
    /// Studio đổi theo bảng thoại, giữ tên đoán từ tên sự kiện. Giữ qua các lần chia lại.
    #[serde(default)]
    pub rename: BTreeMap<String, String>,
    /// Phiếu đổi tên: tên đoán từ tên sự kiện -> (tên người nói trong bảng thoại -> số đoạn nghe thử khớp)
    #[serde(default)]
    pub votes: BTreeMap<String, BTreeMap<String, usize>>,
}

/// Xếp lại các câu mẫu theo `c.rename` (gộp hai nhân vật, đổi tên, bỏ tên đổi sai). Mỗi câu giữ tên đoán từ tên sự
/// kiện của nó (`key_of`), nên sửa tên của một nhóm không kéo theo các câu của người nói khác trong cùng nhóm.
/// Giọng xưởng của nhóm cũ đi theo nhóm mới nếu nhóm mới chưa có giọng.
pub fn regroup(c: &mut Cast, key_of: impl Fn(&str) -> Option<String>) {
    let old = std::mem::take(&mut c.groups);
    let mut by: BTreeMap<String, CastGroup> = BTreeMap::new();
    for g in old {
        for clip in g.clips {
            let key = key_of(&clip.event).filter(|k| g.keys.contains(k)).unwrap_or_default();
            let mut speaker = g.speaker.clone();
            if let Some(t) = c.rename.get(&key).filter(|_| !key.is_empty()) {
                speaker = t.clone();
            } else if let Some(t) = c.rename.get(&speaker).filter(|_| !speaker.is_empty()) {
                speaker = t.clone();
            }
            if speaker.is_empty() && key.is_empty() {
                c.unassigned.push(clip);
                continue;
            }
            let label = if speaker.is_empty() { key.clone() } else { speaker.clone() };
            let n = by.entry(label).or_insert_with(|| CastGroup { speaker: speaker.clone(), ..Default::default() });
            if !key.is_empty() && !n.keys.contains(&key) {
                n.keys.push(key.clone());
            }
            if n.voice.is_empty() && !g.voice.is_empty() {
                n.voice = g.voice.clone();
                n.jobs = g.jobs.clone();
                n.job_state = g.job_state.clone();
                n.pick = g.pick.clone();
                n.approved = g.approved.clone();
            }
            n.clips.push(clip);
        }
    }
    c.groups = by
        .into_values()
        .map(|mut g| {
            g.name = match (g.speaker.is_empty(), g.keys.is_empty()) {
                (false, false) => format!("{} ({})", g.speaker, g.keys.join(", ")),
                (false, true) => g.speaker.clone(),
                _ => g.keys.join(", "),
            };
            g
        })
        .collect();
    c.groups.sort_by(|a, b| b.seconds().total_cmp(&a.seconds()));
}

pub fn load(dir: &Path) -> Cast {
    std::fs::read(dir.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(dir: &Path, c: &Cast) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Không tạo được thư mục {}: {e}", dir.display()))?;
    std::fs::write(dir.join(FILE), serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?).map_err(|e| format!("Không lưu được sổ chia vai: {e}"))
}

/// Tên thư mục an toàn cho một nhân vật (giữ chữ Hán, bỏ ký tự Windows không cho)
pub fn folder_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches('.').trim().to_string();
    if s.is_empty() {
        "_".into()
    } else {
        s
    }
}

/// Tên người nói được nhiều phiếu nhất, khi có ít nhất 3 phiếu và chiếm từ 60% số phiếu trở lên (ít hơn thì dễ đổi nhầm:
/// hai nhân vật cùng cảnh hay đối đáp nhau)
pub fn pick_speaker(votes: &BTreeMap<String, usize>) -> Option<String> {
    let total: usize = votes.values().sum();
    let (name, &n) = votes.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))?;
    (n >= 3 && n * 5 >= total * 3).then(|| name.clone())
}

/// Giải mã Ogg Vorbis thành một kênh: tiếng nhiều kênh (đoạn phim của game để lời thoại riêng một kênh) thì lấy kênh
/// to nhất; hai kênh thì trộn đều.
pub fn ogg_mono(ogg: &[u8]) -> Result<(Vec<i16>, u32), String> {
    let mut r = lewton::inside_ogg::OggStreamReader::new(std::io::Cursor::new(ogg)).map_err(|e| format!("Không đọc được Ogg: {e}"))?;
    let ch = (r.ident_hdr.audio_channels as usize).max(1);
    let rate = r.ident_hdr.audio_sample_rate;
    let mut all: Vec<i16> = Vec::new();
    while let Some(p) = r.read_dec_packet_itl().map_err(|e| format!("Lỗi giải mã Vorbis: {e}"))? {
        all.extend(p);
    }
    if ch == 1 {
        return Ok((all, rate));
    }
    if ch == 2 {
        return Ok((all.chunks_exact(2).map(|f| ((f[0] as i32 + f[1] as i32) / 2) as i16).collect(), rate));
    }
    let mut energy = vec![0f64; ch];
    for f in all.chunks_exact(ch) {
        for (i, &s) in f.iter().enumerate() {
            energy[i] += (s as f64) * (s as f64);
        }
    }
    let best = (0..ch).max_by(|&a, &b| energy[a].total_cmp(&energy[b])).unwrap_or(0);
    Ok((all.chunks_exact(ch).map(|f| f[best]).collect(), rate))
}

/// Tiếng gốc của một sự kiện (file `.wem`) thành mẫu một kênh `RATE` Hz
pub fn wem_mono(wem: &[u8]) -> Result<Vec<i16>, String> {
    let (audio, kind) = wwise::wem_to_audio(wem)?;
    let (pcm, rate) = match kind {
        "ogg" => ogg_mono(&audio)?,
        _ => wave::decode_any(&audio).ok_or("Không giải mã được tiếng")?,
    };
    Ok(super::unreal_voice::resample(&pcm, rate, RATE))
}

/// Cắt một câu ra khỏi đoạn dài (mốc tính bằng mili giây), chừa thêm chút đầu và cuối cho khỏi mất hơi
pub fn cut(pcm: &[i16], start_ms: u32, end_ms: u32) -> Vec<i16> {
    let at = |ms: u32| ((ms as u64 * RATE as u64 / 1000) as usize).min(pcm.len());
    let (a, b) = (at(start_ms.saturating_sub(120)), at(end_ms + 250));
    pcm[a..b.max(a)].to_vec()
}

pub fn ms_of(pcm: &[i16]) -> u32 {
    (pcm.len() as u64 * 1000 / RATE as u64) as u32
}

/// Các câu mẫu gửi lên server cho một nhân vật: chỉ câu dài 1–25 giây, ưu tiên câu có lời, câu dài vừa (3–12 giây)
/// trước; tối đa `max_n` câu và `max_s` giây.
pub fn pick_samples(g: &CastGroup, max_n: usize, max_s: f32) -> Vec<&CastClip> {
    let mut v: Vec<&CastClip> = g.clips.iter().filter(|c| !c.off && (MIN_MS..=MAX_MS).contains(&c.ms)).collect();
    let rank = |c: &CastClip| {
        let mid = if (3_000..=12_000).contains(&c.ms) { 0 } else { 1 };
        (mid, c.text.trim().is_empty() as u8, std::cmp::Reverse(c.ms))
    };
    v.sort_by_key(|c| rank(c));
    let mut out = Vec::new();
    let mut total = 0.0;
    for c in v {
        if out.len() >= max_n || total >= max_s {
            break;
        }
        total += c.ms as f32 / 1000.0;
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_votes_and_samples() {
        assert_eq!(folder_name("猪八戒 (zhubajie)"), "猪八戒 (zhubajie)");
        assert_eq!(folder_name("a/b:c?."), "a_b_c_");
        assert_eq!(folder_name("  "), "_");
        let v = |l: &[(&str, usize)]| l.iter().map(|(k, n)| (k.to_string(), *n)).collect::<BTreeMap<_, _>>();
        assert_eq!(pick_speaker(&v(&[("猪八戒", 3), ("八戒", 1)])).as_deref(), Some("猪八戒"));
        assert_eq!(pick_speaker(&v(&[("猪八戒", 2)])), None, "hai phiếu chưa đủ");
        assert_eq!(pick_speaker(&v(&[("a", 3), ("b", 3)])), None, "chưa tới 60%");
        assert_eq!(pick_speaker(&v(&[("a", 2), ("b", 2), ("c", 2)])), None, "không ai chiếm nửa số phiếu");
        let clip = |ms: u32, text: &str| CastClip { file: format!("{ms}.wav"), ms, text: text.into(), event: "e".into(), start: 0, off: false };
        let g = CastGroup { clips: vec![clip(500, "x"), clip(20_000, "long"), clip(5_000, ""), clip(6_000, "mid"), clip(30_000, "too long")], ..Default::default() };
        let p: Vec<u32> = pick_samples(&g, 10, 1000.0).iter().map(|c| c.ms).collect();
        assert_eq!(p, vec![6_000, 5_000, 20_000]);
        assert_eq!(pick_samples(&g, 1, 1000.0).len(), 1);
        assert_eq!(pick_samples(&g, 10, 5.0).len(), 1, "đủ giây thì dừng");
        assert!((g.seconds() - 61.5).abs() < 0.01);
    }

    #[test]
    fn cuts_with_padding() {
        let pcm: Vec<i16> = (0..RATE as usize * 2).map(|i| i as i16).collect();
        let c = cut(&pcm, 1000, 1500);
        assert_eq!(c.len(), (RATE as usize) * 870 / 1000);
        assert_eq!(cut(&pcm, 1900, 5000).len(), pcm.len() - (RATE as usize * 1780 / 1000));
        assert_eq!(ms_of(&pcm), 2000);
    }

    #[test]
    fn regroups_by_rename() {
        let clip = |ev: &str| CastClip { file: format!("{ev}.wav"), ms: 2000, text: String::new(), event: ev.into(), start: 0, off: false };
        let g = |sp: &str, keys: &[&str], evs: &[&str]| CastGroup { speaker: sp.into(), keys: keys.iter().map(|k| k.to_string()).collect(), clips: evs.iter().map(|e| clip(e)).collect(), ..Default::default() };
        let mut c = Cast {
            groups: vec![
                g("八戒", &["zhubajie"], &["EVT_zhubajie_1", "EVT_seq_1"]),
                g("猪八戒", &[], &["EVT_seq_2"]),
                // tên đổi sai theo phiếu: câu theo tên sự kiện quay về tên đoán, câu đoạn phim của người nói thật giữ nguyên
                g("青面獠牙兽", &["erlangshen"], &["EVT_erlangshen_1", "EVT_seq_3"]),
                g("", &["honglinmang"], &["EVT_honglinmang_1"]),
            ],
            rename: [("八戒", "猪八戒"), ("erlangshen", "杨戬"), ("honglinmang", "")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            ..Default::default()
        };
        c.groups[0].voice = "lab-0000000001".into();
        let key_of = |ev: &str| ev.strip_prefix("EVT_").and_then(|r| r.split('_').next()).filter(|k| *k != "seq").map(str::to_string);
        regroup(&mut c, key_of);
        let names: Vec<(&str, usize)> = c.groups.iter().map(|g| (g.name.as_str(), g.clips.len())).collect();
        assert_eq!(names, vec![("猪八戒 (zhubajie)", 3), ("honglinmang", 1), ("杨戬 (erlangshen)", 1), ("青面獠牙兽", 1)]);
        assert_eq!(c.groups[0].voice, "lab-0000000001");
        assert!(c.unassigned.is_empty());
    }
}
