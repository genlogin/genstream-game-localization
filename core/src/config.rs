//! Cấu hình Genstream Studio, lưu JSON ở thư mục cấu hình `Gentrans Studio/config.json` (giữ tên thư mục cũ để không mất dự án và cài đặt đã có) (riêng, không đụng cấu hình Gentrans).
//! Mọi trường đều có mặc định: file cũ thiếu khoá hoặc có khoá lạ vẫn đọc được.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    /// Phần giao của hai hình chữ nhật (rỗng nếu không chạm nhau).
    pub fn intersect(&self, o: &Rect) -> Rect {
        let (x0, y0) = (self.x.max(o.x), self.y.max(o.y));
        let (x1, y1) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    }

    pub fn area(&self) -> i64 {
        if self.is_empty() {
            0
        } else {
            self.w as i64 * self.h as i64
        }
    }

    /// Cắt vùng vào màn hình chứa phần lớn nhất của nó.
    /// None nếu vùng nằm gần như ngoài mọi màn hình (dưới 1/4 diện tích còn thấy được),
    /// ví dụ vùng chọn lúc còn cắm màn hình ngoài.
    pub fn fit_to_monitors(&self, monitors: &[Rect]) -> Option<Rect> {
        let best = monitors.iter().map(|m| self.intersect(m)).max_by_key(|r| r.area())?;
        (best.area() * 4 >= self.area() && !best.is_empty()).then_some(best)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    /// Ngay trên chữ gốc, không che chữ gốc
    #[default]
    Above,
    /// Đè lên chữ gốc
    Cover,
    /// Ngay dưới chữ gốc
    Below,
    /// Khung riêng kéo thả được
    Float,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    #[default]
    Auto,
    Hotkey,
}

/// Một vùng chữ cần dịch. Toạ độ là pixel thật của màn hình (không phụ thuộc scale Windows).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Region {
    pub id: String,
    pub name: String,
    pub rect: Rect,
    pub enabled: bool,
    pub speak: bool,
    /// Dịch tự động khi chữ đổi, hay chỉ khi bấm phím "Dịch ngay" (hợp cho menu, vật phẩm)
    pub trigger: Trigger,
    pub placement: Placement,
    pub float_box: Rect,
    /// Vùng tự tìm: mã app (bundle id) mà vùng này thuộc về. Rỗng = vùng chọn tay, dùng cho mọi app.
    pub app: String,
    /// Tên app để hiện
    pub app_name: String,
    /// Vị trí vùng trong cửa sổ app (x, y, w, h theo tỉ lệ 0..1), để đi theo khi cửa sổ di chuyển/đổi cỡ
    pub rel: [f32; 4],
    /// Vùng tự tìm theo từng cỡ cửa sổ (vd. YouTube trong cửa sổ và toàn màn hình có phụ đề ở chỗ khác)
    pub shapes: Vec<Shape>,
}

/// Dải phụ đề đã tìm cho một cỡ cửa sổ (pixel thật)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Shape {
    pub w: i32,
    pub h: i32,
    pub rel: [f32; 4],
    /// Khung video trong cửa sổ lúc tìm (0..1), [0; 4] nếu không rõ
    pub video: [f32; 4],
}

impl Shape {
    /// Cùng cỡ cửa sổ (lệch dưới 3%)
    pub fn fits(&self, win: Rect) -> bool {
        let near = |a: i32, b: i32| (a - b).abs() * 100 <= b.abs().max(1) * 3;
        near(self.w, win.w) && near(self.h, win.h)
    }
}

impl Region {
    /// Vùng tự tìm, gắn với một app
    pub fn is_auto(&self) -> bool {
        !self.app.is_empty() && self.rel[2] > 0.0 && self.rel[3] > 0.0
    }

    /// Khung vùng chữ (pixel) cho cửa sổ app hiện tại, nếu đã tìm dải cho cỡ cửa sổ này.
    /// Vùng từ bản cũ (chưa có `shapes`) trả None để tìm lại một lần theo thuật toán mới.
    pub fn rect_for(&self, win: Rect) -> Option<Rect> {
        self.shapes.iter().find(|s| s.fits(win)).map(|s| rel_rect(s.rel, win))
    }

    /// Đoán ngay vị trí phụ đề cho cỡ cửa sổ chưa từng tìm, trong lúc chờ tìm lại:
    /// giữ nguyên vị trí phụ đề trong khung video, coi video nằm giữa cửa sổ mới với cùng tỉ lệ khung hình
    /// (đúng với video toàn màn hình có viền đen).
    pub fn guess_for(&self, win: Rect) -> Option<Rect> {
        let s = self.shapes.iter().rev().find(|s| s.video[2] > 0.0 && s.video[3] > 0.0 && s.w > 0 && s.h > 0)?;
        let [vx, vy, vw, vh] = s.video;
        // Vị trí dải trong khung video cũ
        let b = [(s.rel[0] - vx) / vw, (s.rel[1] - vy) / vh, s.rel[2] / vw, s.rel[3] / vh];
        // Khung video mới: cùng tỉ lệ, lớn nhất vừa cửa sổ, nằm giữa
        let aspect = (vw * s.w as f32) / (vh * s.h as f32);
        let (ww, wh) = (win.w as f32, win.h as f32);
        let (nw, nh) = if ww / wh > aspect { (wh * aspect, wh) } else { (ww, ww / aspect) };
        let (nx, ny) = ((ww - nw) / 2.0, (wh - nh) / 2.0);
        Some(Rect::new(
            win.x + (nx + b[0] * nw).round() as i32,
            win.y + (ny + b[1] * nh).round() as i32,
            (b[2] * nw).round() as i32,
            (b[3] * nh).round() as i32,
        ))
    }

    /// Ghi nhớ dải cho cỡ cửa sổ này (thay dải cũ cùng cỡ), đồng thời đặt làm `rel` hiện tại.
    /// `video`: khung video trong cửa sổ (0..1), [0; 4] nếu không rõ.
    pub fn remember_shape(&mut self, win: Rect, rel: [f32; 4], video: [f32; 4]) {
        self.shapes.retain(|s| !s.fits(win));
        self.shapes.push(Shape { w: win.w, h: win.h, rel, video });
        // Giữ tối đa 6 cỡ gần nhất
        if self.shapes.len() > 6 {
            self.shapes.remove(0);
        }
        self.rel = rel;
    }

    /// Khung vùng chữ (pixel) theo khung cửa sổ hiện tại của app
    pub fn rect_in(&self, win: Rect) -> Rect {
        rel_rect(self.rel, win)
    }
}

fn rel_rect(rel: [f32; 4], win: Rect) -> Rect {
    let [x, y, w, h] = rel;
    Rect::new(
        win.x + (x * win.w as f32).round() as i32,
        win.y + (y * win.h as f32).round() as i32,
        (w * win.w as f32).round() as i32,
        (h * win.h as f32).round() as i32,
    )
}

impl Default for Region {
    fn default() -> Self {
        Self {
            id: "main".into(),
            name: "Phụ đề".into(),
            rect: Rect::default(),
            enabled: true,
            speak: true,
            trigger: Trigger::Auto,
            placement: Placement::Above,
            float_box: Rect::default(),
            app: String::new(),
            app_name: String::new(),
            rel: [0.0; 4],
            shapes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleStyle {
    pub font_family: String,
    pub font_size: u32,
    pub color: String,
    pub outline_color: String,
    pub background: String,
    pub background_opacity: f32,
    pub hide_after_ms: u32,
}

impl Default for SubtitleStyle {
    fn default() -> Self {
        Self {
            font_family: "Segoe UI".into(),
            font_size: 24,
            color: "#FFFFFF".into(),
            outline_color: "#000000".into(),
            background: "#000000".into(),
            background_opacity: 0.65,
            hide_after_ms: 6000,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TranslateEngine {
    /// Google Dịch miễn phí (endpoint không chính thức, dùng tạm)
    #[default]
    Google,
    /// Gemini API (key miễn phí từ Google AI Studio)
    Gemini,
    /// Groq (key miễn phí, rất nhanh)
    Groq,
    /// DeepL (key miễn phí 500.000 ký tự/tháng)
    Deepl,
    /// Backend AI local (xem docs/YEU-CAU-BACKEND.md)
    Backend,
    /// Cổng chung kiểu OpenAI: Ollama, LM Studio (máy này), OpenAI, DeepSeek, OpenRouter...
    Openai,
    /// Claude (Anthropic)
    Claude,
    /// DeepSeek (cổng kiểu OpenAI, trả phí theo lượng chữ, rẻ)
    Deepseek,
    /// Tự chọn engine tốt nhất trong số đã nhập key, theo ngôn ngữ dịch sang
    Auto,
}

/// Mẫu cổng kiểu OpenAI: (mã, tên, địa chỉ, model gợi ý, cần key)
pub const OPENAI_PRESETS: &[(&str, &str, &str, &str, bool)] = &[
    ("ollama", "Ollama (máy này)", "http://127.0.0.1:11434/v1", "qwen2.5:7b", false),
    ("lmstudio", "LM Studio (máy này)", "http://127.0.0.1:1234/v1", "local-model", false),
    ("openai", "OpenAI", "https://api.openai.com/v1", "gpt-4o-mini", true),
    ("deepseek", "DeepSeek", "https://api.deepseek.com/v1", "deepseek-chat", true),
    ("openrouter", "OpenRouter", "https://openrouter.ai/api/v1", "google/gemini-2.5-flash", true),
    ("custom", "Tuỳ chỉnh", "", "", false),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TranslateSettings {
    pub engine: TranslateEngine,
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub groq_api_key: String,
    pub groq_model: String,
    pub deepl_api_key: String,
    /// Phong cách dịch cho engine AI (Gemini/Groq), xem `translate::STYLES`
    pub style: String,
    pub context_lines: usize,
    pub fallback_to_google: bool,
    /// Ngôn ngữ gốc: mã trong `LANGUAGES` hoặc "auto" (tự nhận diện)
    pub source_lang: String,
    /// Ngôn ngữ dịch sang, xem `TARGETS`
    pub target_lang: String,
    /// Cổng kiểu OpenAI: mẫu đang chọn (xem `OPENAI_PRESETS`), địa chỉ, key, model
    pub openai_preset: String,
    pub openai_base_url: String,
    pub openai_api_key: String,
    pub openai_model: String,
    pub claude_api_key: String,
    pub claude_model: String,
    pub deepseek_api_key: String,
    pub deepseek_model: String,
    /// Gửi kèm ảnh khung hình cho AI để hiểu ngữ cảnh (Gemini, Claude, OpenAI và model có thị giác)
    pub vision: bool,
    /// Tự soát lại: câu dịch nghi sai (sót thuật ngữ, chưa dịch, quá dài/ngắn) được AI xem lại một lượt
    pub reflect: bool,
}

/// Ngôn ngữ gốc chọn được: (mã dịch, tên, mã OCR)
pub const LANGUAGES: &[(&str, &str, &str)] = &[
    ("auto", "Tự nhận diện", ""),
    ("en", "Tiếng Anh", "en-US"),
    ("ja", "Tiếng Nhật", "ja-JP"),
    ("ko", "Tiếng Hàn", "ko-KR"),
    ("zh-CN", "Tiếng Trung", "zh-Hans"),
    ("fr", "Tiếng Pháp", "fr-FR"),
    ("de", "Tiếng Đức", "de-DE"),
    ("es", "Tiếng Tây Ban Nha", "es-ES"),
    ("pt", "Tiếng Bồ Đào Nha", "pt-BR"),
    ("it", "Tiếng Ý", "it-IT"),
    ("ru", "Tiếng Nga", "ru-RU"),
];

/// Ngôn ngữ đích chọn được: (mã, tên)
pub const TARGETS: &[(&str, &str)] = &[("vi", "Tiếng Việt"), ("en", "Tiếng Anh"), ("id", "Tiếng Indonesia"), ("th", "Tiếng Thái"), ("tr", "Tiếng Thổ Nhĩ Kỳ")];

/// Ngôn ngữ giao diện của Studio: (mã, tên viết bằng chính ngôn ngữ đó)
pub const UI_LANGS: &[(&str, &str)] = &[("en", "English"), ("vi", "Tiếng Việt"), ("id", "Bahasa Indonesia"), ("th", "ไทย"), ("tr", "Türkçe")];

/// Chữ riêng của một ngôn ngữ đích mà phông phải có (rỗng: chữ Latin thường là đủ)
pub fn needed_chars(lang: &str) -> &'static str {
    match lang {
        "vi" => "ăâđêôơưĂÂĐÊÔƠƯáàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ",
        "tr" => "çÇğĞıİöÖşŞüÜ",
        "th" => "กขฃคฅฆงจฉชซฌญฎฏฐฑฒณดตถทธนบปผฝพฟภมยรลวศษสหฬอฮะัาำิีึืุู฿เแโใไๅๆ็่้๊๋์ํ๐๑๒๓๔๕๖๗๘๙",
        _ => "",
    }
}

/// Mã ngôn ngữ đích hợp lệ
pub fn is_target(code: &str) -> bool {
    TARGETS.iter().any(|(c, _)| *c == code)
}

/// Tên tiếng Việt của một mã ngôn ngữ (cho lời nhắc AI và giao diện)
pub fn language_name(code: &str) -> &'static str {
    LANGUAGES
        .iter()
        .map(|(c, n, _)| (*c, *n))
        .chain(TARGETS.iter().copied())
        .find(|(c, _)| *c == code)
        .map(|(_, n)| n)
        .unwrap_or("Tiếng Anh")
}

/// Mã OCR cho ngôn ngữ gốc; rỗng nghĩa là tự nhận diện
pub fn ocr_lang_for(source: &str) -> &'static str {
    LANGUAGES.iter().find(|(c, _, _)| *c == source).map(|(_, _, o)| *o).unwrap_or("en-US")
}

impl Default for TranslateSettings {
    fn default() -> Self {
        Self {
            engine: TranslateEngine::Google,
            gemini_api_key: String::new(),
            gemini_model: "gemini-2.5-flash".into(),
            groq_api_key: String::new(),
            groq_model: "llama-3.3-70b-versatile".into(),
            deepl_api_key: String::new(),
            style: "tu-nhien".into(),
            context_lines: 4,
            fallback_to_google: true,
            source_lang: "en".into(),
            target_lang: "vi".into(),
            openai_preset: "ollama".into(),
            openai_base_url: OPENAI_PRESETS[0].2.into(),
            openai_api_key: String::new(),
            openai_model: OPENAI_PRESETS[0].3.into(),
            claude_api_key: String::new(),
            claude_model: "claude-haiku-5-5".into(),
            deepseek_api_key: String::new(),
            deepseek_model: "deepseek-chat".into(),
            vision: false,
            reflect: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TtsEngine {
    #[default]
    Google,
    Backend,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TtsSettings {
    pub enabled: bool,
    pub engine: TtsEngine,
    pub rate: f32,
    pub volume: f32,
    pub max_queue: usize,
    pub max_delay_ms: u64,
    /// Ngôn ngữ giọng đọc, theo ngôn ngữ dịch sang
    pub lang: String,
    /// Khớp thời lượng: câu Việt đọc lâu hơn câu gốc thì đọc nhanh lên một chút cho kịp
    pub match_duration: bool,
}

impl Default for TtsSettings {
    fn default() -> Self {
        Self { enabled: true, engine: TtsEngine::Google, rate: 1.0, volume: 1.0, max_queue: 3, max_delay_ms: 4000, lang: "vi".into(), match_duration: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureSettings {
    pub fps: f32,
    /// % điểm ảnh đổi rõ rệt để coi là chữ đã đổi
    pub diff_threshold: f32,
    /// Chờ chữ hiện xong (chữ chạy dần) trước khi OCR
    pub settle_ms: u64,
    pub ocr_lang: String,
    pub min_chars: usize,
}

impl Default for CaptureSettings {
    fn default() -> Self {
        Self { fps: 6.0, diff_threshold: 0.5, settle_ms: 150, ocr_lang: "en-US".into(), min_chars: 3 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackendSettings {
    pub url: String,
}

impl Default for BackendSettings {
    fn default() -> Self {
        Self { url: "http://127.0.0.1:47800".into() }
    }
}

/// Icon nổi "G" luôn nằm trên game: bấm để chỉnh nhanh mà không phải thoát game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BubbleSettings {
    pub enabled: bool,
    /// Vị trí (pixel thật); âm = góc trên bên phải màn hình chính
    pub x: i32,
    pub y: i32,
}

impl Default for BubbleSettings {
    fn default() -> Self {
        // macOS: app nằm trên thanh menu nên mặc định không cần icon nổi
        Self { enabled: !cfg!(target_os = "macos"), x: -1, y: -1 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle_translate: String,
    pub translate_now: String,
    pub toggle_overlay: String,
    pub add_region: String,
    pub toggle_tts: String,
    pub replay_last: String,
    /// Hiện/ẩn icon nổi
    pub toggle_bubble: String,
    /// Mở/đóng bảng chỉnh nhanh ở bất cứ đâu, kể cả khi game toàn màn hình
    pub quick_panel: String,
}

impl Hotkeys {
    /// Bộ phím Windows: dùng phím F vì game trên PC ít dùng
    pub fn windows() -> Self {
        Self {
            toggle_translate: "F8".into(),
            translate_now: "F7".into(),
            toggle_overlay: "F9".into(),
            add_region: "Ctrl+F8".into(),
            toggle_tts: "Ctrl+F9".into(),
            replay_last: "Ctrl+F10".into(),
            toggle_bubble: "Ctrl+F7".into(),
            quick_panel: "Ctrl+Shift+G".into(),
        }
    }

    /// Bộ phím macOS: phím F trên Mac phải giữ fn nên dùng Control+Shift+chữ (⌃⇧), không đụng phím ⌘ của hệ thống
    pub fn mac() -> Self {
        Self {
            toggle_translate: "Ctrl+Shift+D".into(),
            translate_now: "Ctrl+Shift+N".into(),
            toggle_overlay: "Ctrl+Shift+H".into(),
            add_region: "Ctrl+Shift+R".into(),
            toggle_tts: "Ctrl+Shift+V".into(),
            replay_last: "Ctrl+Shift+L".into(),
            toggle_bubble: "Ctrl+Shift+B".into(),
            quick_panel: "Ctrl+Shift+G".into(),
        }
    }

    /// Đổi các phím còn đúng mặc định cũ `from` sang mặc định `to`; phím người dùng đã tự đặt thì giữ nguyên.
    pub fn migrate_defaults(&mut self, from: &Hotkeys, to: &Hotkeys) {
        let pairs: [(&mut String, &String, &String); 8] = [
            (&mut self.toggle_translate, &from.toggle_translate, &to.toggle_translate),
            (&mut self.translate_now, &from.translate_now, &to.translate_now),
            (&mut self.toggle_overlay, &from.toggle_overlay, &to.toggle_overlay),
            (&mut self.add_region, &from.add_region, &to.add_region),
            (&mut self.toggle_tts, &from.toggle_tts, &to.toggle_tts),
            (&mut self.replay_last, &from.replay_last, &to.replay_last),
            (&mut self.toggle_bubble, &from.toggle_bubble, &to.toggle_bubble),
            (&mut self.quick_panel, &from.quick_panel, &to.quick_panel),
        ];
        for (cur, old, new) in pairs {
            if cur.trim().eq_ignore_ascii_case(old) {
                *cur = new.clone();
            }
        }
    }
}

impl Default for Hotkeys {
    fn default() -> Self {
        if cfg!(target_os = "macos") {
            Self::mac()
        } else {
            Self::windows()
        }
    }
}

/// Hiện phím tắt theo kiểu của hệ điều hành: trên Mac "Ctrl+Shift+D" thành "⌃⇧D".
pub fn display_hotkey(combo: &str, mac: bool) -> String {
    if !mac {
        return combo.to_string();
    }
    combo
        .split('+')
        .map(|k| match k.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "⌃".to_string(),
            "shift" => "⇧".to_string(),
            "alt" | "option" => "⌥".to_string(),
            "cmd" | "command" | "super" | "meta" | "cmdorctrl" => "⌘".to_string(),
            _ => k.trim().to_uppercase(),
        })
        .collect()
}

/// Phiên bản cấu hình hiện tại, để chuyển đổi cấu hình cũ khi nâng cấp
pub const CONFIG_REV: u32 = 2;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub regions: Vec<Region>,
    pub style: SubtitleStyle,
    pub translate: TranslateSettings,
    pub tts: TtsSettings,
    pub capture: CaptureSettings,
    pub backend: BackendSettings,
    pub hotkeys: Hotkeys,
    pub bubble: BubbleSettings,
    /// Thuyết minh theo nhân vật (mỗi nhân vật một giọng thư viện theo nam/nữ): tắt mặc định
    pub dub: crate::voice::DubSettings,
    /// Thuật ngữ game: tiếng Anh -> tiếng Việt
    pub glossary: BTreeMap<String, String>,
    /// Phiên bản cấu hình (0 = bản 0.5 trở về trước)
    pub rev: u32,
    /// Ngôn ngữ giao diện (mã trong `UI_LANGS`). Rỗng: chưa chọn, Studio hỏi ở lần mở đầu tiên.
    pub ui_lang: String,
    /// Mã bộ nhớ dịch ép dùng (Studio: mỗi dự án Việt hoá một bộ nhớ riêng). Không lưu ra file.
    #[serde(skip)]
    pub memory_key: String,
}

impl Config {
    /// Bộ nhớ dịch đang dùng: của dự án đang mở, hoặc bộ nhớ chung
    pub fn memory_id(&self) -> String {
        if self.memory_key.is_empty() { "chung".into() } else { self.memory_key.clone() }
    }
}

pub fn app_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("Gentrans Studio")
}

impl Config {
    pub fn default_path() -> PathBuf {
        app_dir().join("config.json")
    }

    /// Đọc cấu hình; file hỏng hoặc thiếu thì dùng mặc định (không làm app chết).
    pub fn load_from(path: &std::path::Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| match serde_json::from_str::<Config>(&s) {
                Ok(mut c) => {
                    c.migrate(cfg!(target_os = "macos"));
                    Some(c)
                }
                Err(e) => {
                    // Giữ bản lỗi lại trước khi lần lưu sau ghi đè bằng mặc định (mất vùng chữ, key...)
                    let bak = path.with_extension(format!(
                        "json.broken-{}",
                        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
                    ));
                    let _ = std::fs::copy(path, &bak);
                    log::warn!("config.json lỗi, dùng mặc định, bản cũ giữ ở {}: {e}", bak.display());
                    None
                }
            })
            .unwrap_or_else(|| Config { rev: CONFIG_REV, ..Default::default() })
    }

    /// Nâng cấu hình cũ lên bản hiện tại.
    /// rev 1: trên Mac đổi phím F mặc định sang ⌃⇧ + chữ, và tắt icon nổi vì app đã nằm trên thanh menu.
    pub fn migrate(&mut self, mac: bool) {
        if self.rev < 1 && mac {
            self.hotkeys.migrate_defaults(&Hotkeys::windows(), &Hotkeys::mac());
            self.bubble.enabled = false;
        }
        if self.rev < 2 {
            // Phụ đề dịch mặc định nằm ngay trên chữ gốc thay vì che mất chữ gốc
            for r in &mut self.regions {
                if r.placement == Placement::Cover {
                    r.placement = Placement::Above;
                }
            }
        }
        self.rev = self.rev.max(CONFIG_REV);
    }

    pub fn load() -> Self {
        Self::load_from(&Self::default_path())
    }

    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("config serialise"))?;
        std::fs::rename(tmp, path)
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::default_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_regions_to_monitors() {
        let mac = Rect::new(0, 0, 3024, 1964);
        let ext = Rect::new(3024, 0, 1920, 1080);
        // Nằm trọn trong màn hình: giữ nguyên
        assert_eq!(Rect::new(100, 1700, 800, 80).fit_to_monitors(&[mac]), Some(Rect::new(100, 1700, 800, 80)));
        // Lố mép dưới: cắt lại
        assert_eq!(Rect::new(100, 1900, 800, 100).fit_to_monitors(&[mac]), Some(Rect::new(100, 1900, 800, 64)));
        // Nằm dưới đáy màn hình (chọn lúc còn màn hình ngoài): bỏ
        assert_eq!(Rect::new(100, 2100, 800, 80).fit_to_monitors(&[mac]), None);
        // Có màn hình ngoài: chọn đúng màn hình
        assert_eq!(Rect::new(3100, 900, 600, 60).fit_to_monitors(&[mac, ext]), Some(Rect::new(3100, 900, 600, 60)));
        assert_eq!(Rect::new(0, 0, 10, 10).fit_to_monitors(&[]), None);
    }

    #[test]
    fn migrate_mac_hotkeys() {
        let mut c = Config { hotkeys: Hotkeys::windows(), ..Default::default() };
        c.bubble.enabled = true;
        c.hotkeys.toggle_overlay = "Alt+S".into(); // người dùng tự đặt: giữ
        c.migrate(true);
        assert_eq!(c.hotkeys.toggle_translate, "Ctrl+Shift+D");
        assert_eq!(c.hotkeys.toggle_overlay, "Alt+S");
        assert!(!c.bubble.enabled);
        assert_eq!(c.rev, CONFIG_REV);
        // Chạy lại không đổi gì nữa
        c.hotkeys.toggle_translate = "F8".into();
        c.migrate(true);
        assert_eq!(c.hotkeys.toggle_translate, "F8");
        // Windows giữ nguyên phím F
        let mut w = Config { hotkeys: Hotkeys::windows(), ..Default::default() };
        w.migrate(false);
        assert_eq!(w.hotkeys, Hotkeys::windows());
        assert_eq!(display_hotkey("Ctrl+Shift+D", true), "⌃⇧D");
        assert_eq!(display_hotkey("Ctrl+Shift+D", false), "Ctrl+Shift+D");
    }

    #[test]
    fn migrate_cover_to_above_and_languages() {
        let mut c = Config { rev: 1, ..Default::default() };
        c.regions = vec![Region { placement: Placement::Cover, ..Default::default() }, Region { placement: Placement::Below, ..Default::default() }];
        c.migrate(true);
        assert_eq!(c.regions[0].placement, Placement::Above);
        assert_eq!(c.regions[1].placement, Placement::Below);
        assert_eq!((c.translate.source_lang.as_str(), c.translate.target_lang.as_str()), ("en", "vi"));
        assert_eq!(ocr_lang_for("auto"), "");
        assert_eq!(Region::default().placement, Placement::Above);
        let r: Region = serde_json::from_str(r#"{"id":"r1","rect":{"x":0,"y":0,"w":10,"h":10}}"#).unwrap();
        assert_eq!(r.placement, Placement::Above);
        assert!(!r.is_auto());
        let a = Region { app: "com.google.Chrome".into(), rel: [0.2, 0.8, 0.6, 0.1], ..Default::default() };
        assert!(a.is_auto());
        // Mỗi cỡ cửa sổ một dải; cỡ lạ thì chưa có vùng (cần tìm lại)
        let mut b = a.clone();
        let small = Rect::new(0, 68, 3024, 1736);
        let full = Rect::new(0, 0, 3024, 1964);
        b.remember_shape(small, [0.1, 0.78, 0.5, 0.08], [0.0, 0.216, 0.703, 0.676]);
        assert_eq!(b.rect_for(Rect::new(10, 70, 3030, 1740)).map(|r| r.y), Some(70 + (0.78f32 * 1740.0).round() as i32));
        assert!(b.rect_for(full).is_none());
        // Đoán cho toàn màn hình: video 16:9 nằm giữa màn 3024x1964, phụ đề giữ vị trí trong video
        let g = b.guess_for(full).expect("đoán được");
        let mid = g.x + g.w / 2;
        assert!((mid - 1512).abs() < 40, "{g:?}");
        assert!(g.y > 1964 * 7 / 10 && g.y + g.h < 1964 * 95 / 100, "{g:?}");
        b.remember_shape(full, [0.14, 0.77, 0.72, 0.08], [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(b.rect_for(full).map(|r| r.x), Some((0.14f32 * 3024.0).round() as i32));
        assert_eq!(b.shapes.len(), 2);
        assert_eq!(a.rect_in(Rect::new(100, 50, 1000, 600)), Rect::new(300, 530, 600, 60));
        assert_eq!(ocr_lang_for("ja"), "ja-JP");
        assert_eq!(language_name("vi"), "Tiếng Việt");
    }

    #[test]
    fn roundtrip_and_tolerant_load() {
        let dir = std::env::temp_dir().join(format!("gentrans-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let mut cfg = Config { rev: CONFIG_REV, ..Default::default() };
        cfg.regions.push(Region { id: "r1".into(), rect: Rect::new(1, 2, 300, 40), ..Default::default() });
        cfg.glossary.insert("Rune".into(), "Rune".into());
        cfg.style.font_size = 30;
        cfg.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path), cfg);

        // thiếu khoá + khoá lạ -> giữ mặc định
        std::fs::write(&path, r#"{"style":{"font_size":40,"unknown":1},"regions":[{"id":"x"}],"zzz":true}"#).unwrap();
        let c = Config::load_from(&path);
        assert_eq!(c.style.font_size, 40);
        assert_eq!(c.style.color, "#FFFFFF");
        assert_eq!(c.regions[0].id, "x");
        assert!(c.regions[0].enabled);

        // file hỏng -> mặc định
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Config::load_from(&path), Config { rev: CONFIG_REV, ..Default::default() });
        let _ = std::fs::remove_dir_all(dir);
    }
}
