//! Bàn chỉnh âm: chỉnh tiếng của từng câu sau khi đã có tiếng (giọng máy, bản thu hay bản chỉ đạo). Chuỗi hiệu ứng
//! (lọc ồn, EQ, nén, độ gắt, khử xì, không gian), âm lượng, khớp độ dài tiếng gốc, và sửa riêng từng đoạn trong câu
//! (to nhỏ, cao độ, nhanh chậm, hoặc nhờ máy đọc lại đúng cụm chữ đó rồi ghép vào, chồng mép cho liền).
//!
//! Chỉnh sửa không đụng vào tiếng gốc của câu: `dub::spoken` bọc giọng của câu thành giọng nội bộ `mix:{…}` gồm
//! tiếng gốc (giọng, chữ, file) và mọi chỉnh sửa, nên đổi bất cứ chỉnh sửa nào thì file tiếng đổi theo, bỏ chỉnh
//! sửa thì câu quay về đúng tiếng cũ. Chuỗi hiệu ứng đặt được cho cả vai (mẫu hiệu ứng của nhân vật).

use super::{deskfx, dub, recfx};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MIX: &str = "mix:";

/// Chuỗi hiệu ứng
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chain {
    pub denoise: bool,
    pub eq: bool,
    /// Lọc ù dưới chừng này Hz
    pub low_cut: f32,
    /// Vùng rõ tiếng 2–4 kHz, dB
    pub presence: f32,
    pub comp: bool,
    pub ratio: f32,
    /// Ngưỡng nén, dB
    pub threshold: f32,
    /// Độ gắt, khàn
    pub grit: bool,
    pub drive: u8,
    pub tone: u8,
    pub grit_mix: u8,
    pub deess: bool,
    pub deess_amount: u8,
    /// Không gian (`deskfx::ROOMS`)
    pub space: bool,
    pub room: String,
    pub space_mix: u8,
    /// Âm lượng đích (LUFS) và chặn đỉnh −1 dB
    pub loud: bool,
    pub lufs: f32,
    /// Khớp độ dài tiếng gốc (game thay tiếng gốc), co giãn tối đa ±15%
    pub fit: bool,
}

impl Default for Chain {
    fn default() -> Self {
        Self { denoise: false, eq: false, low_cut: 90.0, presence: 0.0, comp: false, ratio: 4.0, threshold: -18.0, grit: false, drive: 45, tone: 50, grit_mix: 75, deess: false, deess_amount: 50, space: false, room: "room".into(), space_mix: 18, loud: true, lufs: recfx::TARGET_LUFS as f32, fit: false }
    }
}

impl Chain {
    /// Giữ các số trong khoảng dùng được
    pub fn tidy(&mut self) {
        self.low_cut = self.low_cut.clamp(20.0, 300.0).round();
        self.presence = (self.presence.clamp(-6.0, 9.0) * 2.0).round() / 2.0;
        self.ratio = (self.ratio.clamp(1.0, 20.0) * 2.0).round() / 2.0;
        self.threshold = self.threshold.clamp(-40.0, 0.0).round();
        self.drive = self.drive.min(100);
        self.tone = self.tone.min(100);
        self.grit_mix = self.grit_mix.min(100);
        self.deess_amount = self.deess_amount.min(100);
        self.space_mix = self.space_mix.min(100);
        if !deskfx::ROOMS.iter().any(|r| r.0 == self.room) {
            self.room = "room".into();
        }
        self.lufs = self.lufs.clamp(-30.0, -10.0).round();
    }

    /// Không làm gì ngoài cân âm lượng mặc định
    pub fn is_plain(&self) -> bool {
        let d = Chain::default();
        !self.denoise && !self.eq && !self.comp && !self.grit && !self.deess && !self.space && !self.fit && self.loud == d.loud && self.lufs == d.lufs
    }
}

/// Một đoạn sửa riêng trong câu (ms tính trên tiếng gốc của câu)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Region {
    pub a: u32,
    pub b: u32,
    /// To nhỏ, dB
    pub gain: f32,
    /// Cao độ, bán cung
    pub pitch: f32,
    /// Tốc độ, > 1 là nhanh hơn
    pub speed: f32,
    /// Cụm chữ nhờ máy đọc lại rồi ghép vào chỗ này (rỗng = giữ tiếng cũ)
    pub text: String,
    /// Máy đọc lại (giọng Studio, kể cả `dir:{…}`) và file tiếng đã đọc (trong thư mục `desk/`)
    pub voice: String,
    pub take: String,
    /// Co giãn đoạn đọc lại cho vừa chỗ cũ
    pub fit: bool,
}

impl Default for Region {
    fn default() -> Self {
        Self { a: 0, b: 0, gain: 0.0, pitch: 0.0, speed: 1.0, text: String::new(), voice: String::new(), take: String::new(), fit: true }
    }
}

impl Region {
    pub fn tidy(&mut self) {
        if self.b < self.a {
            std::mem::swap(&mut self.a, &mut self.b);
        }
        self.gain = (self.gain.clamp(-24.0, 12.0) * 2.0).round() / 2.0;
        self.pitch = (self.pitch.clamp(-12.0, 12.0) * 2.0).round() / 2.0;
        self.speed = (self.speed.clamp(0.6, 1.6) * 100.0).round() / 100.0;
        self.text = self.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.text.is_empty() {
            self.voice.clear();
            self.take.clear();
        }
    }

    pub fn touch(&self) -> deskfx::Touch {
        deskfx::Touch { gain: self.gain, pitch: self.pitch, speed: self.speed }
    }

    /// Không sửa gì
    pub fn is_noop(&self) -> bool {
        self.gain.abs() < 0.05 && self.pitch.abs() < 0.05 && (self.speed - 1.0).abs() < 0.005 && self.text.is_empty()
    }
}

/// Chỉnh sửa của một câu
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desk {
    /// Chuỗi riêng của câu (None = theo mẫu của vai)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chain: Option<Chain>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<Region>,
}

impl Desk {
    pub fn is_empty(&self) -> bool {
        self.chain.is_none() && self.regions.is_empty()
    }
}

/// Bàn chỉnh âm của dự án: chỉnh sửa từng câu (khoá `unit_id`) và mẫu hiệu ứng của từng vai
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeskPlan {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub lines: BTreeMap<String, Desk>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub presets: BTreeMap<String, Chain>,
}

impl DeskPlan {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.presets.is_empty()
    }
}

/// Chuỗi đang áp cho câu, và nó từ đâu: "line" (riêng câu), "speaker" (mẫu của vai), "" (chưa có)
pub fn chain_of<'a>(plan: &'a DeskPlan, uid: &str, speaker: &str) -> (Option<&'a Chain>, &'static str) {
    match plan.lines.get(uid).and_then(|d| d.chain.as_ref()) {
        Some(c) => (Some(c), "line"),
        None => match plan.presets.get(speaker) {
            Some(c) => (Some(c), "speaker"),
            None => (None, ""),
        },
    }
}

/// Tiếng gốc của câu trước khi chỉnh: đủ để dựng lại nó
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Base {
    pub v: String,
    pub t: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tone: String,
    pub sp: f32,
    pub f: String,
}

impl Base {
    pub fn of(l: &dub::Line) -> Self {
        Self { v: l.voice.clone(), t: l.text.clone(), tone: l.tone.clone(), sp: l.speed, f: l.file.clone() }
    }
    pub fn line(&self, i: usize) -> dub::Line {
        dub::Line { i, voice: self.v.clone(), text: self.t.clone(), file: self.f.clone(), tone: self.tone.clone(), speed: self.sp, rate: 1.0, volume: 100 }
    }
}

/// Mọi thứ để dựng tiếng đã chỉnh của một câu; nằm trong giọng nội bộ của `dub::Line`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub b: Base,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c: Option<Chain>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub r: Vec<Region>,
    /// Độ dài tiếng gốc của game để khớp (0 = không khớp)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub o: u32,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

impl Spec {
    pub fn voice(&self) -> String {
        format!("{MIX}{}", serde_json::to_string(self).unwrap_or_default())
    }
    pub fn file(&self) -> String {
        format!("{:016x}.mp3", dub::fnv64(&self.voice()))
    }
}

pub fn spec_of(voice: &str) -> Option<Spec> {
    serde_json::from_str(voice.strip_prefix(MIX)?).ok()
}

/// Tên file tiếng đọc lại một cụm chữ
pub fn take_name(voice: &str, text: &str) -> String {
    format!("{:016x}.mp3", dub::fnv64(&format!("{voice}\n{text}")))
}

/// Thư mục tiếng đọc lại các cụm chữ, trong thư mục tiếng của dự án
pub const TAKES_DIR: &str = "desk";

/// Dựng tiếng đã chỉnh từ tiếng gốc `x` của câu. `phrase(k)`: tiếng đọc lại của đoạn thứ k (đã cùng tần số mẫu).
pub fn render(x: &[f32], rate: u32, s: &Spec, phrase: &dyn Fn(usize) -> Option<Vec<f32>>) -> Vec<f32> {
    let mut y = x.to_vec();
    // Sửa từ đoạn cuối về đầu: đoạn sau đổi độ dài thì mốc của đoạn trước vẫn đúng
    let mut order: Vec<usize> = (0..s.r.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(s.r[k].a));
    for k in order {
        let r = &s.r[k];
        let p = if r.text.is_empty() { None } else { phrase(k) };
        y = deskfx::touch(&y, rate, r.a, r.b, r.touch(), p.as_deref(), r.fit);
    }
    let Some(c) = &s.c else {
        return recfx::finish(&y, rate, &recfx::Fx { denoise: false, trim: false, loud: true, fit_ms: s.o });
    };
    if c.denoise {
        y = recfx::denoise(&y, rate);
    }
    if c.eq {
        y = deskfx::eq(&y, rate, c.low_cut, c.presence);
    }
    if c.comp {
        y = deskfx::compress(&y, rate, c.ratio, c.threshold);
    }
    if c.deess {
        y = deskfx::deess(&y, rate, c.deess_amount);
    }
    if c.grit {
        y = deskfx::grit(&y, rate, c.drive, c.tone, c.grit_mix);
    }
    if c.space {
        y = deskfx::space(&y, rate, &c.room, c.space_mix);
    }
    if c.fit && s.o > 0 {
        y = recfx::stretch(&y, rate, recfx::fit_ratio(y.len(), rate, s.o));
    }
    if c.loud {
        y = recfx::normalize(&y, rate, c.lufs as f64);
    }
    recfx::limit(&y, rate, recfx::PEAK_DB)
}

/// Chữ của câu tách thành từng chữ (để gắn mốc thời gian)
pub fn words(text: &str) -> Vec<String> {
    text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).map(str::to_string).collect()
}

fn norm(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Gắn mốc cho chữ của câu từ chữ máy nghe ra (có mốc): khớp hai dãy chữ (dãy con chung dài nhất), chữ khớp lấy mốc
/// của chữ nghe ra, chữ không khớp chia đều khoảng giữa hai chữ khớp theo số chữ cái. None khi khớp được dưới một nửa.
pub fn map_words(ours: &[String], heard: &[(String, u32, u32)], total_ms: u32) -> Option<Vec<(u32, u32)>> {
    let (a, b): (Vec<String>, Vec<String>) = (ours.iter().map(|w| norm(w)).collect(), heard.iter().map(|w| norm(&w.0)).collect());
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 {
        return None;
    }
    let mut l = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            l[i][j] = if a[i] == b[j] && !a[i].is_empty() { l[i + 1][j + 1] + 1 } else { l[i + 1][j].max(l[i][j + 1]) };
        }
    }
    let mut hit: Vec<Option<(u32, u32)>> = vec![None; n];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] && !a[i].is_empty() {
            hit[i] = Some((heard[j].1, heard[j].2));
            i += 1;
            j += 1;
        } else if l[i + 1][j] >= l[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    if hit.iter().filter(|h| h.is_some()).count() * 2 < n {
        return None;
    }
    let mut out = vec![(0u32, 0u32); n];
    let mut k = 0;
    while k < n {
        if let Some(t) = hit[k] {
            out[k] = t;
            k += 1;
            continue;
        }
        // Dãy chữ không khớp [k, e): chia khoảng giữa chữ khớp trước và sau
        let e = (k..n).find(|&x| hit[x].is_some()).unwrap_or(n);
        let lo = if k == 0 { heard[0].1.min(hit[e.min(n - 1)].map_or(0, |t| t.0)) } else { out[k - 1].1 };
        let hi = if e < n { hit[e].unwrap().0 } else { heard.last().map_or(total_ms, |h| h.2).max(lo) };
        let w: Vec<f64> = (k..e).map(|x| ours[x].chars().filter(|c| c.is_alphanumeric()).count().max(1) as f64).collect();
        let sum: f64 = w.iter().sum();
        let mut at = lo as f64;
        for (q, x) in (k..e).enumerate() {
            let d = (hi.saturating_sub(lo)) as f64 * w[q] / sum;
            out[x] = (at as u32, (at + d) as u32);
            at += d;
        }
        k = e;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_heard_words_onto_ours() {
        let ours = words("Lên hết đi, cả lũ các ngươi!");
        let heard = vec![("lên".to_string(), 100, 300), ("hết".into(), 320, 500), ("đi".into(), 520, 700), ("cả".into(), 1000, 1150), ("lũ".into(), 1160, 1400), ("cát".into(), 1420, 1600), ("ngươi".into(), 1620, 2000)];
        let t = map_words(&ours, &heard, 2100).unwrap();
        assert_eq!(t[0], (100, 300));
        assert_eq!(t[4], (1160, 1400));
        assert_eq!(t[5], (1400, 1620));
        assert_eq!(t[6], (1620, 2000));
        assert!(map_words(&ours, &[("xin".into(), 0, 100), ("chào".into(), 100, 200)], 300).is_none());
    }

    #[test]
    fn spec_round_trip_and_file_changes_with_edits() {
        let b = Base { v: "gt:lab-0123456789#vc".into(), t: "Lên hết đi, cả lũ các ngươi!".into(), tone: String::new(), sp: 1.0, f: "a.mp3".into() };
        let mut s = Spec { b, c: None, r: vec![Region { a: 900, b: 1300, gain: 6.0, ..Default::default() }], o: 0 };
        assert_eq!(spec_of(&s.voice()), Some(s.clone()));
        let f = s.file();
        s.r[0].pitch = 2.0;
        assert_ne!(f, s.file());
        let mut r = Region { a: 50, b: 10, gain: 40.0, speed: 3.0, text: "  cả   lũ ".into(), ..Default::default() };
        r.tidy();
        assert_eq!((r.a, r.b, r.gain, r.speed, r.text.as_str()), (10, 50, 12.0, 1.6, "cả lũ"));
        assert_eq!(words("Lên hết đi, — cả lũ!"), vec!["Lên", "hết", "đi,", "cả", "lũ!"]);
    }
}
