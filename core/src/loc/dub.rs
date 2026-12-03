//! Lồng tiếng cho bản Việt hoá: gom lời thoại theo nhân vật, mỗi nhân vật một giọng, mỗi câu một
//! file tiếng MP3. File tiếng lưu cạnh dự án (thư mục `<id>.voice`), tên file suy ra từ giọng và
//! câu đọc, nên sửa bản dịch hay đổi giọng thì câu đó tự thành "chưa có tiếng".
//!
//! Chỉ Ren'Py và RPG Maker MV/MZ chèn được tiếng vào game. Unity và Unreal thì không.

use super::{EngineKind, OutFile, Project, Unit};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// Thư mục chứa tiếng trong game (tương đối so với thư mục nội dung)
pub const VOICE_DIR: &str = "gentrans_voice";
/// Giọng Google miễn phí (một giọng nữ cho mọi nhân vật)
pub const GOOGLE: &str = "google";
/// Nhân vật này không lồng tiếng
pub const OFF: &str = "off";
/// Tên hiện cho lời dẫn (câu không có người nói)
pub const NARRATOR: &str = "Lời dẫn";

/// Lựa chọn lồng tiếng của một dự án
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DubPlan {
    /// Đóng tiếng vào bản cài và bộ cài
    pub include: bool,
    /// Giọng cho nhân vật chưa gán riêng: "google", "el:<voice_id>" (ElevenLabs), "ai:<voice_id>" (AI máy này). Rỗng = google.
    pub default_voice: String,
    /// Người nói -> giọng (cùng dạng như trên, hoặc "off")
    pub voices: BTreeMap<String, String>,
    /// Cách đọc cho nhân vật chưa chỉnh riêng
    pub default_style: Style,
    /// Người nói -> cách đọc riêng
    pub styles: BTreeMap<String, Style>,
    /// Từ điển cách đọc: chữ trong bản dịch -> đọc thành (tên riêng, từ viết tắt)
    pub says: BTreeMap<String, String>,
    /// Chỉnh riêng từng câu, khoá là `unit_id`
    pub lines: BTreeMap<String, LineOpt>,
    /// Cách phát tiếng trong game
    pub mix: Mix,
    /// Bỏ qua câu quá ngắn: câu có ít hơn chừng này chữ cái và chữ số thì không lồng tiếng (0 = không bỏ câu nào).
    /// Dùng cho tiếng kêu, tiếng thở kiểu "A!", "...", "Hả?" mà giọng máy đọc không tự nhiên.
    pub skip_short: u8,
    /// Phân vai: vai đã ghi cho từng câu (người làm chọn hoặc AI đoán), khoá là `unit_id`
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub picks: BTreeMap<String, super::casting::Pick>,
    /// Phân vai: quy tắc nhận vai theo đoạn đầu của khoá
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<super::casting::Rule>,
    /// Người nói ghi trong dữ liệu của game mà bảng chữ không mang theo (Unreal: mã câu thoại -> tên người nói)
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub game_speakers: BTreeMap<String, String>,
    /// Ghép tiếng gốc (game phát tiếng thoại từ file tiếng có sẵn): đoạn tiếng nào là câu nào
    #[serde(skip_serializing_if = "super::voicemap::VoiceMap::is_empty")]
    pub voicemap: super::voicemap::VoiceMap,
    /// Phòng thu: xử lý bản thu và giọng ra theo nhân vật
    #[serde(skip_serializing_if = "super::recording::RecPlan::is_default")]
    pub rec: super::recording::RecPlan,
    /// Chỉ đạo giọng AI từng câu, khoá là `unit_id`
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub direct: super::direct::Directs,
    /// Bàn chỉnh âm: chỉnh sửa từng câu và mẫu hiệu ứng của vai
    #[serde(skip_serializing_if = "super::desk::DeskPlan::is_empty")]
    pub desk: super::desk::DeskPlan,
}

/// Sắc thái đọc: "" (tự nhiên), "calm" (điềm tĩnh), "lively" (sôi nổi), "dramatic" (kịch tính)
pub const TONES: [&str; 4] = ["", "calm", "lively", "dramatic"];

/// Cách đọc của một nhân vật
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub tone: String,
    /// Tốc độ đọc, 1.0 là bình thường (0.7 đến 1.3)
    pub speed: f32,
    /// Âm lượng so với các nhân vật khác, phần trăm (chỉ RPG Maker)
    pub volume: u8,
}

impl Default for Style {
    fn default() -> Self {
        Self { tone: String::new(), speed: 1.0, volume: 100 }
    }
}

/// Chỉnh riêng một câu. Trường rỗng = theo nhân vật.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LineOpt {
    /// Giọng riêng cho câu này, hoặc "off" để câu này không có tiếng
    pub voice: String,
    /// Chữ đọc thay cho bản dịch (khi cần đọc khác chữ hiện trên màn hình)
    pub text: String,
    pub tone: String,
    /// Số lần đã bấm tạo lại: đổi số này thì tiếng cũ không còn được dùng
    pub take: u32,
}

impl LineOpt {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Cách phát tiếng trong game
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mix {
    /// Âm lượng tiếng Việt, phần trăm (RPG Maker)
    pub volume: u8,
    /// Giảm nhạc nền bao nhiêu phần trăm trong lúc có tiếng (0 = không giảm)
    pub duck: u8,
    /// Câu nào game đã có tiếng gốc thì giữ tiếng gốc, không phát tiếng Việt (Ren'Py)
    pub keep_original: bool,
    /// Sang câu khác thì ngắt tiếng đang đọc (RPG Maker)
    pub cut: bool,
}

impl Default for Mix {
    fn default() -> Self {
        Self { volume: 100, duck: 0, keep_original: false, cut: true }
    }
}

/// Khoá của một câu trong `DubPlan::lines`
pub fn unit_id(u: &Unit) -> String {
    format!("{}\t{}", u.file, u.key)
}

/// Cách đọc của một người nói
pub fn style_of<'a>(plan: &'a DubPlan, speaker: &str) -> &'a Style {
    plan.styles.get(speaker).unwrap_or(&plan.default_style)
}

fn tone_ok(t: &str) -> &str {
    if TONES.contains(&t) {
        t
    } else {
        ""
    }
}

/// Tốc độ hợp lệ, làm tròn tới 0,05
pub fn clamp_speed(v: f32) -> f32 {
    if !v.is_finite() {
        return 1.0;
    }
    (v.clamp(0.7, 1.3) * 20.0).round() / 20.0
}

/// Thay chữ theo từ điển cách đọc: khớp nguyên từ, không phân biệt hoa thường, từ dài xét trước
pub fn apply_says(text: &str, says: &BTreeMap<String, String>) -> String {
    let mut keys: Vec<(Vec<char>, &str)> = says.iter().filter(|(k, _)| !k.trim().is_empty()).map(|(k, v)| (k.trim().chars().collect(), v.trim())).collect();
    if keys.is_empty() {
        return text.to_string();
    }
    keys.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    let t: Vec<char> = text.chars().collect();
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    'outer: while i < t.len() {
        if i == 0 || !t[i - 1].is_alphanumeric() {
            for (k, v) in &keys {
                let end = i + k.len();
                if end <= t.len() && k.iter().zip(&t[i..end]).all(|(a, b)| same(*a, *b)) && (end == t.len() || !t[end].is_alphanumeric()) {
                    out.push_str(v);
                    i = end;
                    continue 'outer;
                }
            }
        }
        out.push(t[i]);
        i += 1;
    }
    out
}

/// Engine này thêm được tiếng Việt vào game không
pub fn supported(kind: EngineKind) -> bool {
    super::engine::of(kind).caps().add_voice
}

/// Câu này có phải lời thoại đọc lên được không (không tính lựa chọn, tên vật phẩm, chữ giao diện)
pub fn is_dialogue(kind: EngineKind, u: &Unit) -> bool {
    super::engine::of(kind).dialogue(u)
}

/// Chữ để đọc: bỏ mã của game (màu, tên biến, xuống dòng), gọn khoảng trắng. Rỗng nếu không còn gì để đọc.
pub fn speech_text(kind: EngineKind, dst: &str) -> String {
    let (plain, found) = super::protect(kind, dst);
    // Mã xuống dòng thành khoảng trắng, các mã khác bỏ hẳn
    let blanks: Vec<String> = found.iter().map(|c| if c.trim().is_empty() { " ".to_string() } else { String::new() }).collect();
    let plain = super::restore(&plain, &blanks);
    let mut text = String::new();
    for w in plain.split_whitespace() {
        // Bỏ mã đi có thể để lại dấu câu đứng riêng: dính nó vào chữ trước
        if !text.is_empty() && w.chars().any(char::is_alphanumeric) {
            text.push(' ');
        }
        text.push_str(w);
    }
    if text.chars().any(char::is_alphanumeric) {
        text
    } else {
        String::new()
    }
}

/// Giọng của một người nói; None nếu đã tắt tiếng cho người đó
pub fn voice_of<'a>(plan: &'a DubPlan, speaker: &str) -> Option<&'a str> {
    let v = plan.voices.get(speaker).map(String::as_str).filter(|v| !v.is_empty()).unwrap_or(plan.default_voice.as_str());
    match v {
        OFF => None,
        "" => Some(GOOGLE),
        v => Some(v),
    }
}

pub fn fnv64(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Một câu cần tiếng
/// Câu có đọc thành tiếng Việt được không: bỏ phần trong ngoặc ([ho], (cười)...) mà không còn chữ cái Latin nào
/// (vd. chữ Hán chưa dịch, chỉ có tiếng động) thì server đọc ra tiếng rỗng. Trả lý do khi không đọc được.
pub fn unspeakable(text: &str) -> Option<&'static str> {
    let mut depth = 0i32;
    let mut latin = false;
    for c in text.chars() {
        match c {
            '[' | '(' | '（' | '【' => depth += 1,
            ']' | ')' | '）' | '】' => depth = (depth - 1).max(0),
            _ if depth == 0 && c.is_alphabetic() && (c.is_ascii() || ('\u{00c0}'..='\u{024f}').contains(&c) || ('\u{1e00}'..='\u{1eff}').contains(&c)) => latin = true,
            _ => {}
        }
    }
    if latin {
        None
    } else if text.chars().any(|c| matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xac00..=0xd7af)) {
        Some("câu còn chữ Hán/Nhật/Hàn chưa dịch sang tiếng Việt")
    } else {
        Some("câu không có chữ để đọc (chỉ có tiếng động hoặc dấu)")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Vị trí câu trong `Project::units`
    pub i: usize,
    pub voice: String,
    pub text: String,
    /// Tên file tiếng (không có đường dẫn)
    pub file: String,
    pub tone: String,
    /// Tốc độ gửi cho dịch vụ giọng đọc (1.0 nếu dịch vụ không chỉnh được)
    pub speed: f32,
    /// Tốc độ phát lại trong game, cho giọng không tự chỉnh tốc độ được (chỉ RPG Maker dùng)
    pub rate: f32,
    /// Âm lượng của nhân vật, phần trăm
    pub volume: u8,
}

/// Câu thứ `i` có cần tiếng không, và nếu có thì đọc gì bằng giọng nào
pub fn line(p: &Project, i: usize) -> Option<Line> {
    let u = p.units.get(i)?;
    if !supported(p.kind) || !is_dialogue(p.kind, u) {
        return None;
    }
    spoken(p, i)
}

/// Như `line` nhưng không hỏi câu có phải lời thoại chèn được vào game không: dùng cho game thay tiếng gốc,
/// nơi câu nào có tiếng là do bảng ghép tiếng gốc quyết định
/// Chữ sẽ đọc của câu (trước khi chỉ đạo): chữ đọc riêng nếu có, không thì bản dịch đã áp cách đọc
fn say_text(p: &Project, u: &super::Unit, o: Option<&LineOpt>) -> String {
    match o.map(|o| o.text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| t.chars().any(char::is_alphanumeric)) {
        Some(t) => t,
        None => {
            // Tên người nói viết ngay đầu câu ("Trưởng lão: ...") thì không đọc lên
            let plain = speech_text(p.kind, &u.dst);
            let plain = if super::casting::name_in_text(p.kind, &u.src).is_some_and(|n| n.2 == "colon") { super::casting::strip_name(&plain) } else { &plain };
            apply_says(plain, &p.dub.says)
        }
    }
}

/// Máy đọc của một câu chỉ đạo: máy riêng của chỉ đạo, không thì giọng của vai (chưa gán thì Google)
pub fn direct_voice(p: &Project, d: &super::direct::Direct, speaker: &str) -> String {
    if d.voice.is_empty() { voice_of(&p.dub, speaker).unwrap_or(GOOGLE).to_string() } else { d.voice.clone() }
}

fn direct_spec_of(p: &Project, i: usize, d: &super::direct::Direct, seed: u32, speaker: &str, text: &str) -> super::direct::Spec {
    let mut d2 = d.clone();
    d2.speed *= clamp_speed(style_of(&p.dub, speaker).speed);
    if !d2.text.trim().is_empty() {
        d2.text = apply_says(&d2.text, &p.dub.says);
    }
    super::direct::spec(p, i, &d2, &direct_voice(p, d, speaker), text, seed)
}

/// Spec để đọc câu `i` theo chỉ đạo `d` với hạt giống `seed`, đúng như khi câu chọn bản đó (để tạo bản mới, và để biết
/// bản đã tạo còn khớp chỉ đạo hiện tại không)
pub fn direct_spec(p: &Project, i: usize, d: &super::direct::Direct, seed: u32) -> Option<super::direct::Spec> {
    let u = p.units.get(i)?;
    if u.dst.is_empty() {
        return None;
    }
    let speaker = super::casting::who(p, u).speaker;
    let text = say_text(p, u, p.dub.lines.get(&unit_id(u)));
    (!text.is_empty()).then(|| direct_spec_of(p, i, d, seed, &speaker, &text))
}

/// Câu sẽ đọc thế nào, kể cả chỉnh sửa ở Bàn chỉnh âm (giọng nội bộ `mix:{…}` bọc tiếng gốc của câu)
pub fn spoken(p: &Project, i: usize) -> Option<Line> {
    let l = spoken_base(p, i)?;
    if p.dub.desk.is_empty() {
        return Some(l);
    }
    let u = &p.units[i];
    let uid = unit_id(u);
    let regions = p.dub.desk.lines.get(&uid).map(|d| d.regions.clone()).unwrap_or_default();
    let speaker = super::casting::who(p, u).speaker;
    let chain = super::desk::chain_of(&p.dub.desk, &uid, &speaker).0.cloned();
    if chain.is_none() && regions.is_empty() {
        return Some(l);
    }
    let o = if chain.as_ref().is_some_and(|c| c.fit) { super::recording::orig_ms(p, &uid) } else { 0 };
    let spec = super::desk::Spec { b: super::desk::Base::of(&l), c: chain, r: regions, o };
    Some(Line { voice: spec.voice(), file: spec.file(), tone: String::new(), speed: 1.0, ..l })
}

/// Câu sẽ đọc thế nào trước Bàn chỉnh âm (giọng máy, bản thu hoặc bản chỉ đạo)
pub fn spoken_base(p: &Project, i: usize) -> Option<Line> {
    let u = p.units.get(i)?;
    if u.dst.is_empty() {
        return None;
    }
    let o = p.dub.lines.get(&unit_id(u));
    let who = super::casting::who(p, u);
    let voice = match o.map(|o| o.voice.as_str()).filter(|v| !v.is_empty()) {
        Some(OFF) => return None,
        Some(v) => v,
        None => voice_of(&p.dub, &who.speaker)?,
    };
    let style = style_of(&p.dub, &who.speaker);
    let tone = tone_ok(o.map(|o| o.tone.as_str()).filter(|t| !t.is_empty()).unwrap_or(&style.tone));
    let text = say_text(p, u, o);
    if text.is_empty() {
        return None;
    }
    // Câu quá ngắn theo quy tắc bỏ qua, trừ khi người làm đã chỉnh riêng câu này
    if o.is_none() && text.chars().filter(|c| c.is_alphanumeric()).count() < p.dub.skip_short as usize {
        return None;
    }
    // Câu dùng bản thu ở Phòng thu: tên file theo lần thu và mọi lựa chọn xử lý, không theo chữ
    if let Some(t) = super::recording::take_of(voice) {
        let spec = super::recording::spec(p, i, &who.speaker, t)?;
        return Some(Line { i, voice: spec.voice(), text, file: super::recording::file_of(&spec), tone: String::new(), speed: 1.0, rate: 1.0, volume: style.volume.min(100) });
    }
    // Câu dùng một bản đọc đã chỉ đạo: tên file theo máy đọc, câu có thẻ, mọi chỉ đạo và hạt giống của bản
    if let Some(id) = super::direct::take_of(voice) {
        let d = p.dub.direct.get(&unit_id(u))?;
        let seed = d.takes.iter().find(|t| t.id == id)?.seed;
        let spec = direct_spec_of(p, i, d, seed, &who.speaker, &text);
        return Some(Line { i, voice: spec.voice(), text, file: spec.file(), tone: String::new(), speed: 1.0, rate: 1.0, volume: style.volume.min(100) });
    }
    // Giọng Google không chỉnh được tốc độ và sắc thái lúc tạo: tốc độ để game chỉnh lúc phát
    let baked = voice != GOOGLE;
    let speed = clamp_speed(style.speed);
    let (tone, synth_speed, rate) = if baked { (tone, speed, 1.0) } else { ("", 1.0, speed) };
    let take = o.map_or(0, |o| o.take);
    // Câu không chỉnh gì giữ nguyên tên file như trước, để tiếng đã tạo vẫn dùng được
    let mut id = format!("{voice}\n{text}");
    if !tone.is_empty() || synth_speed != 1.0 || take > 0 {
        id.push_str(&format!("\n{tone}|{synth_speed:.2}|{take}"));
    }
    let file = format!("{:016x}.mp3", fnv64(&id));
    Some(Line { i, voice: voice.to_string(), text, file, tone: tone.to_string(), speed: synth_speed, rate, volume: style.volume.min(100) })
}

pub fn lines(p: &Project) -> Vec<Line> {
    (0..p.units.len()).filter_map(|i| line(p, i)).collect()
}

/// Thư mục lưu file tiếng của dự án
pub fn audio_dir(projects: &Path, id: &str) -> PathBuf {
    projects.join(format!("{id}.voice"))
}

/// Tên các file tiếng đang có
pub fn existing(dir: &Path) -> HashSet<String> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(".mp3")).collect()
}

/// Xoá file tiếng không còn câu nào dùng (do sửa bản dịch hoặc đổi giọng). Trả về số file đã xoá.
pub fn prune(p: &Project, dir: &Path) -> usize {
    // Tiếng gốc của câu đã chỉnh ở Bàn chỉnh âm vẫn giữ, để chỉnh lại hoặc bỏ chỉnh sửa
    let used: HashSet<String> = lines(p).into_iter().flat_map(|l| std::iter::once(l.file.clone()).chain(super::desk::spec_of(&l.voice).map(|s| s.b.f))).collect();
    let mut n = 0;
    for name in existing(dir) {
        if !used.contains(&name) && std::fs::remove_file(dir.join(&name)).is_ok() {
            super::wave::forget(dir, &name);
            n += 1;
        }
    }
    n
}

/// Một dòng trong bảng phân vai
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CastRow {
    /// Tên người nói như trong game (rỗng = lời dẫn)
    pub speaker: String,
    /// Giọng gán riêng (rỗng = dùng giọng mặc định)
    pub voice: String,
    /// Số câu thoại đã dịch của người này
    pub lines: usize,
    /// Số ký tự cần đọc của những câu chưa có tiếng (để ước tính chi phí)
    pub chars_todo: usize,
    /// Số câu đã có tiếng
    pub done: usize,
    /// Một câu mẫu để nghe thử
    pub sample: usize,
    /// File (cảnh) chứa câu mẫu
    pub file: String,
    /// Cách đọc riêng của người này (None = theo mặc định)
    pub style: Option<Style>,
}

/// Bảng phân vai: mỗi người nói một dòng, nhiều câu nhất lên đầu
pub fn cast(p: &Project, have: &HashSet<String>) -> Vec<CastRow> {
    let mut rows: BTreeMap<String, CastRow> = BTreeMap::new();
    if !supported(p.kind) {
        return vec![];
    }
    for (i, u) in p.units.iter().enumerate() {
        if !is_dialogue(p.kind, u) || u.dst.is_empty() || speech_text(p.kind, &u.dst).is_empty() {
            continue;
        }
        let sp = super::casting::who(p, u).speaker;
        let r = rows.entry(sp.clone()).or_insert_with(|| CastRow { voice: p.dub.voices.get(&sp).cloned().unwrap_or_default(), lines: 0, chars_todo: 0, done: 0, sample: i, file: u.file.clone(), style: p.dub.styles.get(&sp).cloned(), speaker: sp });
        r.lines += 1;
        if let Some(l) = line(p, i) {
            if have.contains(&l.file) {
                r.done += 1;
            } else {
                r.chars_todo += l.text.chars().count();
            }
        }
    }
    let mut out: Vec<CastRow> = rows.into_values().collect();
    out.sort_by(|a, b| b.lines.cmp(&a.lines).then(a.speaker.cmp(&b.speaker)));
    out
}

/// Trạng thái tiếng của một câu thoại trên timeline
pub const CLIP_UNTRANSLATED: u8 = 0;
pub const CLIP_OFF: u8 = 1;
pub const CLIP_TODO: u8 = 2;
pub const CLIP_READY: u8 = 3;

/// Một cảnh = một file của game có lời thoại
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scene {
    pub file: String,
    /// Số câu thoại trong cảnh
    pub lines: usize,
    /// Số câu sẽ có tiếng (đã dịch, không tắt tiếng)
    pub voiced: usize,
    /// Số câu đã có tiếng
    pub done: usize,
}

/// Các cảnh của game theo thứ tự file
pub fn scenes(p: &Project, have: &HashSet<String>) -> Vec<Scene> {
    let mut out: Vec<Scene> = Vec::new();
    if !supported(p.kind) {
        return out;
    }
    for (i, u) in p.units.iter().enumerate() {
        if !is_dialogue(p.kind, u) {
            continue;
        }
        if out.last().is_none_or(|s| s.file != u.file) {
            match out.iter().position(|s| s.file == u.file) {
                // File đã gặp: đưa về cuối để cộng tiếp (các câu của một file luôn liền nhau, đây chỉ là phòng hờ)
                Some(k) => {
                    let s = out.remove(k);
                    out.push(s);
                }
                None => out.push(Scene { file: u.file.clone(), lines: 0, voiced: 0, done: 0 }),
            }
        }
        let s = out.last_mut().unwrap();
        s.lines += 1;
        if let Some(l) = line(p, i) {
            s.voiced += 1;
            if have.contains(&l.file) {
                s.done += 1;
            }
        }
    }
    out
}

/// Một câu thoại trên timeline của cảnh
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Clip {
    /// Vị trí câu trong dự án
    pub i: usize,
    pub speaker: String,
    pub src: String,
    pub dst: String,
    /// `CLIP_*`
    pub state: u8,
    /// Giọng sẽ đọc ("" nếu câu không có tiếng)
    pub voice: String,
    /// File tiếng ("" nếu câu không có tiếng)
    pub file: String,
    /// Câu này đang chỉnh riêng (giọng, chữ đọc, sắc thái)
    pub custom: bool,
}

/// Các câu thoại của một cảnh, theo thứ tự trong game
pub fn timeline(p: &Project, file: &str, have: &HashSet<String>) -> Vec<Clip> {
    if !supported(p.kind) {
        return vec![];
    }
    p.units
        .iter()
        .enumerate()
        .filter(|(_, u)| u.file == file && is_dialogue(p.kind, u))
        .map(|(i, u)| {
            let l = line(p, i);
            let state = match &l {
                _ if u.dst.is_empty() => CLIP_UNTRANSLATED,
                None => CLIP_OFF,
                Some(l) if have.contains(&l.file) => CLIP_READY,
                Some(_) => CLIP_TODO,
            };
            Clip {
                i,
                speaker: super::casting::who(p, u).speaker,
                src: speech_text(p.kind, &u.src),
                dst: speech_text(p.kind, &u.dst),
                state,
                voice: l.as_ref().map(|l| l.voice.clone()).unwrap_or_default(),
                file: l.map(|l| l.file).unwrap_or_default(),
                custom: p.dub.lines.contains_key(&unit_id(u)),
            }
        })
        .collect()
}

/// Các câu đã có file tiếng, kèm nội dung file, để đóng vào bản cài
pub fn ready(p: &Project, dir: &Path) -> Vec<(Line, Vec<u8>)> {
    let have = existing(dir);
    lines(p).into_iter().filter(|l| have.contains(&l.file)).filter_map(|l| std::fs::read(dir.join(&l.file)).ok().map(|d| (l, d))).collect()
}

/// File tiếng của bản cài (mỗi file một lần dù nhiều câu dùng chung)
pub fn out_files(voiced: &[(Line, Vec<u8>)]) -> Vec<OutFile> {
    let mut seen = HashSet::new();
    voiced.iter().filter(|(l, _)| seen.insert(l.file.as_str())).map(|(l, d)| OutFile { rel: format!("{VOICE_DIR}/{}", l.file), data: d.clone() }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn unspeakable_lines() {
        assert_eq!(super::unspeakable("Đi thôi, đường còn dài."), None);
        assert!(super::unspeakable("土地公在此").is_some());
        assert!(super::unspeakable("[coughing] ...").is_some());
        assert_eq!(super::unspeakable("[ho] Đi thôi"), None);
    }
    use super::*;

    fn project() -> Project {
        let mut p = Project { id: "x".into(), name: "X".into(), kind: EngineKind::Renpy, root: "/x".into(), prefix: String::new(), marker: String::new(), notes: vec![], units: vec![], replace_font: true, loader_zips: vec![], dub: DubPlan::default(), pack: Default::default(), gone: vec![], settings: Default::default() };
        let mut add = |ctx: &str, src: &str, dst: &str| {
            let mut u = Unit::new("script.rpy", "1", ctx, src);
            u.dst = dst.into();
            p.units.push(u);
        };
        add("e", "Hello, [player]! {b}Welcome{/b}.", "Chào [player]! {b}Mừng bạn{/b}.");
        add("e", "Bye.", "Tạm biệt.");
        add("", "It rains.", "Trời mưa.");
        add("Lựa chọn", "Go left", "Rẽ trái");
        add("e", "...", "...");
        add("m", "Not yet", "");
        p
    }

    #[test]
    fn speech_text_drops_game_codes() {
        assert_eq!(speech_text(EngineKind::Renpy, "Chào [player]! {b}Mừng bạn{/b}.\nNhé"), "Chào! Mừng bạn. Nhé");
        assert_eq!(speech_text(EngineKind::RpgMv, "\\C[2]Trưởng lão\\C[0]: Đi đi\\!"), "Trưởng lão: Đi đi");
        assert_eq!(speech_text(EngineKind::Renpy, "{i}...{/i}"), "");
    }

    #[test]
    fn timeline_and_skip_rule() {
        let mut p = project();
        let have: HashSet<String> = lines(&p).into_iter().take(1).map(|l| l.file).collect();
        let sc = scenes(&p, &have);
        assert_eq!(sc, vec![Scene { file: "script.rpy".into(), lines: 5, voiced: 3, done: 1 }]);
        let t = timeline(&p, "script.rpy", &have);
        assert_eq!(t.iter().map(|c| c.state).collect::<Vec<_>>(), vec![CLIP_READY, CLIP_TODO, CLIP_TODO, CLIP_OFF, CLIP_UNTRANSLATED]);
        assert_eq!(t[0].dst, "Chào! Mừng bạn.");
        assert!(timeline(&p, "khac.rpy", &have).is_empty());
        // Bỏ câu dưới 8 chữ: "Tạm biệt." (7 chữ) và "Trời mưa." (7 chữ) không còn tiếng
        p.dub.skip_short = 8;
        assert_eq!(lines(&p).len(), 1);
        // Câu đã chỉnh riêng thì không bị quy tắc bỏ qua
        p.units[1].key = "2".into();
        p.dub.lines.insert(unit_id(&p.units[1]), LineOpt { tone: "calm".into(), ..Default::default() });
        assert_eq!(lines(&p).len(), 2);
    }

    #[test]
    fn lines_follow_voice_choices() {
        let mut p = project();
        let all = lines(&p);
        // Lựa chọn, câu chỉ có dấu chấm, câu chưa dịch: không có tiếng
        assert_eq!(all.iter().map(|l| l.i).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert!(all.iter().all(|l| l.voice == GOOGLE));
        let before = all[0].file.clone();

        p.dub.voices.insert("e".into(), "el:abc".into());
        p.dub.voices.insert(String::new(), OFF.into());
        let now = lines(&p);
        assert_eq!(now.iter().map(|l| (l.i, l.voice.as_str())).collect::<Vec<_>>(), vec![(0, "el:abc"), (1, "el:abc")]);
        // Đổi giọng thì tên file đổi: tiếng cũ không bị dùng nhầm
        assert_ne!(now[0].file, before);
        // Sửa bản dịch cũng vậy
        p.units[0].dst = "Xin chào [player]!".into();
        assert_ne!(lines(&p)[0].file, now[0].file);
    }

    #[test]
    fn recorded_lines_use_the_take_and_processing_options() {
        let mut p = project();
        p.dub.voices.insert("e".into(), "gt:lab-0123456789#vc".into());
        p.dub.lines.insert(unit_id(&p.units[1]), LineOpt { voice: "rec:2".into(), ..Default::default() });
        let l = line(&p, 1).unwrap();
        let spec = super::super::recording::spec_of(&l.voice).unwrap();
        assert_eq!((spec.t, spec.v.as_str(), spec.d), (2, "", true));
        assert_eq!(l.text, "Tạm biệt.");
        // Sửa bản dịch không làm mất tiếng đã thu
        p.units[1].dst = "Chào nhé.".into();
        assert_eq!(line(&p, 1).unwrap().file, l.file);
        // Đổi bước xử lý hoặc đổi sang giọng nhân vật thì phải làm lại tiếng
        p.dub.rec.denoise = false;
        let l2 = line(&p, 1).unwrap();
        assert_ne!(l2.file, l.file);
        p.dub.rec.out.insert("e".into(), super::super::recording::RecOut { mode: "convert".into(), target: String::new(), pitch: -3.0 });
        let spec = super::super::recording::spec_of(&line(&p, 1).unwrap().voice).unwrap();
        assert_eq!((spec.v.as_str(), spec.p), ("gt:lab-0123456789#vc", -3.0));
        // Giọng thật được dùng (để nhắc giọng chỉ dùng nội bộ), mã rec: thì không tính
        let used = voices_used(&p);
        assert!(used.contains("gt:lab-0123456789#vc") && !used.iter().any(|v| v.starts_with("rec:")));
        // Giọng gán cho nhân vật không đổi giọng được thì giữ giọng người thu
        p.dub.voices.insert("e".into(), GOOGLE.into());
        assert_eq!(super::super::recording::spec_of(&line(&p, 1).unwrap().voice).unwrap().v, "");
    }

    #[test]
    fn says_replace_whole_words() {
        let says: BTreeMap<String, String> = [("HP".to_string(), "hát pê".to_string()), ("Mr. Fox".to_string(), "ông Phóc".to_string()), ("an".to_string(), "AN".to_string())].into();
        assert_eq!(apply_says("Hồi 50 hp cho Mr. Fox, an toàn. Lan.", &says), "Hồi 50 hát pê cho ông Phóc, AN toàn. Lan.");
        assert_eq!(apply_says("Không đổi", &BTreeMap::new()), "Không đổi");
    }

    #[test]
    fn styles_and_line_options_change_the_file() {
        let mut p = project();
        p.dub.default_voice = "el:abc".into();
        let base = lines(&p);
        // Tốc độ và sắc thái của nhân vật: tiếng phải tạo lại
        p.dub.styles.insert("e".into(), Style { tone: "calm".into(), speed: 1.12, volume: 80 });
        let now = lines(&p);
        assert_ne!(now[0].file, base[0].file);
        assert_eq!((now[0].tone.as_str(), now[0].speed, now[0].rate, now[0].volume), ("calm", 1.1, 1.0, 80));
        // Lời dẫn không đổi
        assert_eq!(now[2].file, base[2].file);
        // Chỉnh riêng một câu: chữ đọc, tạo lại, tắt
        p.units[1].key = "2".into();
        let id = unit_id(&p.units[1]);
        p.dub.lines.insert(id.clone(), LineOpt { text: "Tạm  biệt nhé".into(), ..Default::default() });
        let a = line(&p, 1).unwrap();
        assert_eq!(a.text, "Tạm biệt nhé");
        p.dub.lines.get_mut(&id).unwrap().take = 1;
        assert_ne!(line(&p, 1).unwrap().file, a.file);
        p.dub.lines.get_mut(&id).unwrap().voice = OFF.into();
        assert!(line(&p, 1).is_none());
        p.dub.lines.clear();
        // Từ điển cách đọc
        p.dub.says.insert("mưa".into(), "mư-a".into());
        assert_eq!(line(&p, 2).unwrap().text, "Trời mư-a.");
        // Giọng Google: tốc độ để game chỉnh lúc phát, tên file không đổi theo tốc độ
        p.dub.default_voice = GOOGLE.into();
        p.dub.says.clear();
        let g = line(&p, 2).unwrap();
        p.dub.default_style.speed = 1.2;
        let g2 = line(&p, 2).unwrap();
        assert_eq!((g2.file == g.file, g2.speed, g2.rate), (true, 1.0, 1.2));
    }

    #[test]
    fn cast_counts_and_prune() {
        let dir = std::env::temp_dir().join(format!("gentrans-dub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = project();
        let all = lines(&p);
        std::fs::write(dir.join(&all[0].file), b"a").unwrap();
        std::fs::write(dir.join("0000000000000000.mp3"), b"old").unwrap();
        let c = cast(&p, &existing(&dir));
        assert_eq!(c.iter().map(|r| (r.speaker.as_str(), r.lines, r.done)).collect::<Vec<_>>(), vec![("e", 2, 1), ("", 1, 0)]);
        assert_eq!(c[0].chars_todo, "Tạm biệt.".chars().count());
        assert_eq!(ready(&p, &dir).len(), 1);
        assert_eq!(prune(&p, &dir), 1);
        assert_eq!(existing(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Các giọng dự án đang dùng: giọng mặc định, giọng của từng vai, giọng chỉnh riêng từng câu
pub fn voices_used(p: &Project) -> std::collections::BTreeSet<String> {
    let mut out: std::collections::BTreeSet<String> = p.dub.voices.values().cloned().collect();
    out.insert(p.dub.default_voice.clone());
    out.extend(p.dub.lines.values().map(|o| o.voice.clone()));
    // Bản thu đổi sang giọng nhân vật cũng là dùng giọng đó
    let recorded: std::collections::BTreeSet<String> = p.units.iter().filter_map(|u| p.dub.lines.get(&unit_id(u)).filter(|o| super::recording::take_of(&o.voice).is_some()).map(|_| super::casting::who(p, u).speaker)).collect();
    out.extend(recorded.iter().map(|sp| super::recording::out_of(p, sp)).filter(|o| o.0).map(|o| o.1));
    out.extend(p.dub.direct.values().map(|d| d.voice.clone()));
    out.extend(p.dub.desk.lines.values().flat_map(|d| d.regions.iter().map(|r| r.voice.clone())));
    out.retain(|v| !v.is_empty() && v != OFF && !v.starts_with(super::recording::REC) && !v.starts_with(super::direct::DIR) && !v.starts_with(super::desk::MIX));
    out
}
