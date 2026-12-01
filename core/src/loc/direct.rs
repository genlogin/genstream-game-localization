//! Chỉ đạo giọng AI: chỉnh cách máy đọc từng câu như đạo diễn lồng tiếng. Mỗi câu có kiểu diễn (mệt, giận, thì thầm,
//! hét…), mức cảm xúc, độ ổn định, tốc độ, khoảng nghỉ, thẻ chèn vào câu ([thở dài], [ngừng 0,4 s], [nhấn: chữ]…),
//! đọc liền mạch với câu trước và sau. Studio tạo vài bản (mỗi bản một hạt giống), tự nghe lại để chấm, người làm chọn
//! một bản; bản chọn được khoá bằng hạt giống nên tạo lại vẫn ra đúng bản đó.
//!
//! Câu chọn bản `X` mang giọng riêng `dir:X` trong `DubPlan::lines`; `dub::spoken` đổi nó thành giọng nội bộ
//! `dir:{…}` (JSON của `Spec`), nên đổi bất cứ chỉ đạo nào thì file tiếng đổi theo.
//!
//! ElevenLabs (mô hình v3) hiểu thẻ cảm xúc trực tiếp. server giọng riêng và giọng khác không hiểu thẻ: Studio đổi kiểu
//! diễn thành tốc độ và cao độ, [ngừng] thành chỗ ngừng thật, còn thẻ tiếng động thì bỏ (và báo cho người làm).

use super::{dub, Project};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DIR: &str = "dir:";

/// Kiểu diễn: (mã, tên, thẻ ElevenLabs, tốc độ và cao độ khi máy không hiểu thẻ, ở mức cảm xúc 100)
pub const STYLES: [(&str, &str, &str, f32, f32); 9] = [
    ("", "Bình thường", "", 1.0, 0.0),
    ("tired", "Mệt, khinh", "tired", 0.88, -1.5),
    ("angry", "Giận", "angry", 1.08, 1.5),
    ("sad", "Buồn", "sad", 0.86, -2.0),
    ("whisper", "Thì thầm", "whispers", 0.92, -1.0),
    ("shout", "Hét", "shouts", 1.1, 3.0),
    ("story", "Kể chuyện", "storytelling", 0.94, 0.0),
    ("aside", "Tự nhủ", "thoughtful", 0.95, -1.0),
    ("excited", "Phấn khích", "excited", 1.1, 2.0),
];

/// Thẻ chèn vào câu: (thẻ tiếng Việt, thẻ ElevenLabs). [ngừng …] và [nhấn: …] xử lý riêng.
pub const TAGS: [(&str, &str); 9] = [
    ("thì thầm", "whispers"),
    ("hét", "shouts"),
    ("cười", "laughs"),
    ("thở dài", "sighs"),
    ("khịt mũi", "scoffs"),
    ("run giọng", "nervous"),
    ("mỉa mai", "sarcastic"),
    ("khóc", "crying"),
    ("hắng giọng", "clears throat"),
];

/// Chỉ đạo của một câu
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Direct {
    /// Kiểu diễn (`STYLES`), rỗng = bình thường
    pub style: String,
    /// Mức cảm xúc 0..100
    pub level: u8,
    /// Độ ổn định 0..100: thấp thì giọng lên xuống nhiều, cao thì đều
    pub stability: u8,
    /// Tốc độ (nhân với tốc độ của vai), 0,7..1,3
    pub speed: f32,
    /// Thêm khoảng nghỉ ở dấu câu (giây), 0..1
    pub pause: f32,
    /// Câu đọc có thẻ; rỗng = đọc như bản dịch
    pub text: String,
    /// Gửi kèm câu trước và câu sau để giọng liền mạch
    pub context: bool,
    /// Máy đọc riêng cho câu này (rỗng = giọng của vai)
    pub voice: String,
    /// Các bản đã tạo
    pub takes: Vec<Variant>,
}

impl Default for Direct {
    fn default() -> Self {
        Self { style: String::new(), level: 50, stability: 50, speed: 1.0, pause: 0.0, text: String::new(), context: true, voice: String::new(), takes: vec![] }
    }
}

/// Một bản đọc đã tạo
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Variant {
    /// "A", "B", …
    pub id: String,
    pub seed: u32,
    pub ms: u32,
    /// Rõ chữ 0..1 (server nghe lại), giống giọng mẫu 0..1 (chỉ giọng xưởng)
    pub clarity: Option<f32>,
    pub similarity: Option<f32>,
    pub heard: String,
    /// Tên file tiếng lúc tạo (khác tên file hiện tại = chỉ đạo đã đổi sau khi tạo)
    pub file: String,
    pub peaks: Vec<u8>,
}

/// Mọi thứ cần để đọc một câu theo chỉ đạo; nằm trong giọng nội bộ của `dub::Line`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    /// Máy đọc (mã giọng Studio)
    pub v: String,
    /// Câu đọc, có thẻ
    pub t: String,
    pub st: String,
    pub lv: u8,
    pub sb: u8,
    pub sp: f32,
    pub pa: f32,
    pub seed: u32,
    /// Câu trước, câu sau (khi đọc liền mạch)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prev: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub next: String,
}

impl Spec {
    pub fn voice(&self) -> String {
        format!("{DIR}{}", serde_json::to_string(self).unwrap_or_default())
    }
    pub fn file(&self) -> String {
        format!("{:016x}.mp3", dub::fnv64(&self.voice()))
    }
}

pub fn spec_of(voice: &str) -> Option<Spec> {
    serde_json::from_str(voice.strip_prefix(DIR)?).ok()
}

/// Bản đã chọn của một câu, từ giọng riêng `dir:X`
pub fn take_of(voice: &str) -> Option<&str> {
    voice.strip_prefix(DIR).filter(|v| !v.is_empty() && !v.starts_with('{'))
}

pub fn style_name(s: &str) -> &'static str {
    STYLES.iter().find(|x| x.0 == s).map_or("Bình thường", |x| x.1)
}

/// Câu thoại liền trước và liền sau trong cùng cảnh (chữ sẽ đọc)
pub fn neighbours(p: &Project, i: usize) -> (String, String) {
    let file = &p.units[i].file;
    let find = |range: &mut dyn Iterator<Item = usize>| range.filter(|&k| p.units[k].file == *file && dub::is_dialogue(p.kind, &p.units[k]) && !p.units[k].dst.is_empty()).map(|k| dub::speech_text(p.kind, &p.units[k].dst)).next().unwrap_or_default();
    (find(&mut (0..i).rev()), find(&mut (i + 1..p.units.len())))
}

/// Spec để đọc câu `i` với chỉ đạo `d` và hạt giống `seed`. `voice`: máy đọc (đã tính giọng riêng của câu và của vai).
pub fn spec(p: &Project, i: usize, d: &Direct, voice: &str, text: &str, seed: u32) -> Spec {
    let (prev, next) = if d.context { neighbours(p, i) } else { (String::new(), String::new()) };
    let t = if d.text.trim().is_empty() { text.to_string() } else { d.text.split_whitespace().collect::<Vec<_>>().join(" ") };
    Spec { v: voice.to_string(), t, st: d.style.clone(), lv: d.level.min(100), sb: d.stability.min(100), sp: (d.speed.clamp(0.7, 1.3) * 100.0).round() / 100.0, pa: (d.pause.clamp(0.0, 1.0) * 20.0).round() / 20.0, seed, prev, next }
}

/// Một mẩu của câu có thẻ
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    /// Thẻ cảm xúc / tiếng động (tiếng Việt như người làm gõ)
    Tag(String),
    /// Ngừng, giây
    Pause(f32),
    /// Nhấn mạnh một chữ
    Stress(String),
}

/// Tách câu có thẻ `[...]` thành từng mẩu
pub fn pieces(text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(a) = rest.find('[') {
        let Some(b) = rest[a..].find(']').map(|b| a + b) else { break };
        if a > 0 {
            out.push(Piece::Text(rest[..a].to_string()));
        }
        let inner = rest[a + 1..b].trim();
        let low = inner.to_lowercase();
        if let Some(x) = low.strip_prefix("ngừng").or_else(|| low.strip_prefix("nghỉ")) {
            let secs = x.trim().trim_end_matches('s').trim().replace(',', ".").parse::<f32>().unwrap_or(0.5);
            out.push(Piece::Pause(secs.clamp(0.1, 3.0)));
        } else if let Some(w) = inner.strip_prefix("nhấn:").or_else(|| inner.strip_prefix("nhấn :")) {
            out.push(Piece::Stress(w.trim().to_string()));
        } else if !inner.is_empty() {
            out.push(Piece::Tag(inner.to_string()));
        }
        rest = &rest[b + 1..];
    }
    if !rest.is_empty() {
        out.push(Piece::Text(rest.to_string()));
    }
    out
}

fn tidy(s: &str) -> String {
    let mut t = s.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",").replace(" .", ".");
    while t.contains(",,") {
        t = t.replace(",,", ",");
    }
    t.trim_start_matches([',', ' ']).to_string()
}

/// Câu không thẻ (để đọc bằng giọng không hiểu thẻ, và để chấm rõ chữ)
pub fn plain(text: &str) -> String {
    tidy(&pieces(text).into_iter().map(|p| match p {
        Piece::Text(t) => t,
        Piece::Stress(w) => format!(" {w} "),
        _ => " ".into(),
    }).collect::<String>())
}

/// Thẻ người làm gõ mà máy đọc này sẽ bỏ qua
pub fn ignored_tags(spec: &Spec) -> Vec<String> {
    if spec.v.starts_with("el:") {
        return vec![];
    }
    pieces(&spec.t).into_iter().filter_map(|p| if let Piece::Tag(t) = p { Some(t) } else { None }).collect()
}

/// Mô hình ElevenLabs hiểu thẻ âm thanh
pub const ELEVEN_V3: &str = "eleven_v3";

/// Thân yêu cầu ElevenLabs cho một spec. `model`: mô hình người dùng chọn; có kiểu diễn hoặc thẻ thì dùng v3.
pub fn eleven_body(s: &Spec, model: &str, lang: &str) -> serde_json::Value {
    let ps = pieces(&s.t);
    let tagged = !s.st.is_empty() || ps.iter().any(|p| matches!(p, Piece::Tag(_)));
    let v3 = tagged || model == ELEVEN_V3;
    let mut text = String::new();
    if let Some(st) = STYLES.iter().find(|x| x.0 == s.st && !x.2.is_empty()) {
        // Mức cảm xúc cao thì nhắc thẻ mạnh hơn
        text.push_str(&format!("[{}{}] ", if s.lv >= 80 { "very " } else { "" }, st.2));
    }
    for p in ps {
        match p {
            Piece::Text(t) => text.push_str(&add_pauses(&t, s.pa, v3)),
            Piece::Tag(t) => {
                let low = t.to_lowercase();
                let en = TAGS.iter().find(|x| x.0 == low).map_or(t.as_str(), |x| x.1);
                text.push_str(&format!(" [{en}] "));
            }
            Piece::Pause(x) => text.push_str(&if v3 { " … ".to_string() } else { format!(" <break time=\"{x:.1}s\"/> ") }),
            Piece::Stress(w) => text.push_str(&format!(" {} ", w.to_uppercase())),
        }
    }
    let mut b = serde_json::json!({ "text": tidy(&text), "model_id": if v3 { ELEVEN_V3 } else { model }, "language_code": lang, "seed": s.seed });
    // v3 chỉ nhận độ ổn định 0 (sáng tạo), 0,5 (tự nhiên), 1 (vững)
    let stability = if v3 { [0.0, 0.5, 1.0][(s.sb as usize * 3 / 101).min(2)] } else { s.sb as f64 / 100.0 };
    let style = (s.lv as f64 / 100.0 * if s.st.is_empty() { 0.4 } else { 0.9 }).min(1.0);
    b["voice_settings"] = serde_json::json!({ "stability": stability, "similarity_boost": 0.75, "style": (style * 100.0).round() / 100.0, "use_speaker_boost": true, "speed": s.sp.clamp(0.7, 1.2) });
    if !v3 {
        if !s.prev.is_empty() {
            b["previous_text"] = serde_json::json!(s.prev);
        }
        if !s.next.is_empty() {
            b["next_text"] = serde_json::json!(s.next);
        }
    }
    b
}

/// Thêm khoảng nghỉ sau dấu câu giữa câu
fn add_pauses(t: &str, pause: f32, v3: bool) -> String {
    if pause < 0.05 {
        return t.to_string();
    }
    let mark = if v3 { "…".to_string() } else { format!(" <break time=\"{pause:.1}s\"/>") };
    let mut out = String::new();
    let cs: Vec<char> = t.chars().collect();
    for (k, c) in cs.iter().enumerate() {
        out.push(*c);
        // Chỉ nghỉ giữa câu: dấu câu cuối mẩu thì thôi (sau nó là hết câu, hoặc là thẻ [ngừng] người làm đã đặt)
        let more = cs[k + 1..].iter().any(|x| x.is_alphanumeric());
        if more && (",;:".contains(*c) || (".!?…".contains(*c) && cs.get(k + 1).is_some_and(|n| n.is_whitespace()))) {
            if v3 {
                if *c == ',' {
                    out.pop();
                    out.push_str(&mark);
                }
            } else {
                out.push_str(&mark);
            }
        }
    }
    out
}

/// Đọc bằng server giọng riêng hoặc giọng khác không hiểu thẻ: (câu, tốc độ, cao độ). `breaks`: máy hiểu `<break>`.
pub fn plain_render(s: &Spec, breaks: bool) -> (String, f32, f32) {
    let st = STYLES.iter().find(|x| x.0 == s.st).copied().unwrap_or(STYLES[0]);
    let k = s.lv as f32 / 100.0;
    let speed = (s.sp * (1.0 + (st.3 - 1.0) * k)).clamp(0.6, 1.5);
    let pitch = st.4 * k;
    let mut text = String::new();
    for p in pieces(&s.t) {
        match p {
            Piece::Text(t) => text.push_str(&if breaks { add_pauses(&t, s.pa, false) } else { t }),
            Piece::Pause(x) => text.push_str(&if breaks { format!(" <break time=\"{x:.1}s\"/> ") } else { ", ".into() }),
            Piece::Stress(w) => text.push_str(&format!(" {w} ")),
            Piece::Tag(_) => text.push(' '),
        }
    }
    (tidy(&text), (speed * 100.0).round() / 100.0, (pitch * 10.0).round() / 10.0)
}

/// Các từ điển cách đọc áp vào câu: (chữ, đọc là)
pub fn says_in(p: &Project, text: &str) -> Vec<(String, String)> {
    let low = text.to_lowercase();
    p.dub.says.iter().filter(|(k, _)| low.contains(&k.to_lowercase())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Chỉ đạo của các câu, khoá là `unit_id`
pub type Directs = BTreeMap<String, Direct>;

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(t: &str, st: &str) -> Spec {
        Spec { v: "el:x".into(), t: t.into(), st: st.into(), lv: 65, sb: 40, sp: 0.92, pa: 0.0, seed: 7, prev: "Cây cầu đã sập rồi…".into(), next: String::new() }
    }

    #[test]
    fn parses_tags() {
        let p = pieces("[khịt mũi] Hừ. Bọn trẻ… [ngừng 0,4 s] chẳng bao giờ [nhấn: chịu] nghe.");
        assert_eq!(p[0], Piece::Tag("khịt mũi".into()));
        assert_eq!(p[2], Piece::Pause(0.4));
        assert_eq!(p[4], Piece::Stress("chịu".into()));
        assert_eq!(plain("[khịt mũi] Hừ. Bọn trẻ… [ngừng 0,4 s] chẳng bao giờ [nhấn: chịu] nghe."), "Hừ. Bọn trẻ… chẳng bao giờ chịu nghe.");
    }

    #[test]
    fn eleven_uses_v3_for_tags_and_maps_them() {
        let b = eleven_body(&spec("[khịt mũi] Hừ. [ngừng 0,4 s] Đi.", "tired"), "eleven_multilingual_v2", "vi");
        assert_eq!(b["model_id"], "eleven_v3");
        assert_eq!(b["text"], "[tired] [scoffs] Hừ. … Đi.");
        assert_eq!(b["voice_settings"]["stability"], 0.5);
        assert_eq!(b["seed"], 7);
        assert!(b.get("previous_text").is_none());
        // Không thẻ, không kiểu diễn: giữ mô hình đang dùng, gửi câu trước để liền mạch, ngừng bằng <break>
        let b = eleven_body(&spec("Hừ. [ngừng 0,4 s] Đi.", ""), "eleven_multilingual_v2", "vi");
        assert_eq!(b["model_id"], "eleven_multilingual_v2");
        assert_eq!(b["text"], "Hừ. <break time=\"0.4s\"/> Đi.");
        assert_eq!(b["previous_text"], "Cây cầu đã sập rồi…");
    }

    #[test]
    fn server_maps_style_to_speed_and_pitch() {
        let mut s = spec("[thở dài] Đi đi, [ngừng 1 s] trời tối rồi.", "shout");
        s.lv = 100;
        s.sp = 1.0;
        let (t, sp, pi) = plain_render(&s, true);
        assert_eq!(t, "Đi đi, <break time=\"1.0s\"/> trời tối rồi.");
        assert_eq!((sp, pi), (1.1, 3.0));
        assert_eq!(ignored_tags(&Spec { v: "gt:lab-0123456789#vc".into(), ..s.clone() }), vec!["thở dài".to_string()]);
        s.pa = 0.3;
        assert_eq!(plain_render(&s, true).0, "Đi đi, <break time=\"1.0s\"/> trời tối rồi.");
        s.t = "Đi đi, trời tối rồi. Về thôi.".into();
        assert_eq!(plain_render(&s, true).0, "Đi đi, <break time=\"0.3s\"/> trời tối rồi. <break time=\"0.3s\"/> Về thôi.");
        assert_eq!(plain_render(&s, false).0, "Đi đi, trời tối rồi. Về thôi.");
    }
}
