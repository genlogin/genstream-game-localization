//! Các engine dịch Anh -> Việt và dịch vụ bọc ngoài (cache, từ điển, ngữ cảnh, dự phòng).

use crate::config::{language_name, Config, TranslateEngine, TranslateSettings};
use crate::memory::TranslationMemory;
use crate::text::{normalize_key, Glossary, LruCache};
use base64::Engine as _;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug)]
pub enum TranslateError {
    Http(String),
    BadResponse(String),
    Config(String),
}

impl std::fmt::Display for TranslateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(e) => write!(f, "Lỗi mạng: {e}"),
            Self::BadResponse(e) => write!(f, "Phản hồi lạ: {e}"),
            Self::Config(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for TranslateError {}

impl From<reqwest::Error> for TranslateError {
    fn from(e: reqwest::Error) -> Self {
        Self::Http(e.to_string())
    }
}

pub type Context = [(String, String)];

#[derive(Debug, Clone)]
pub enum Translator {
    Google,
    Gemini { api_key: String, model: String, style: String },
    Groq { api_key: String, model: String, style: String },
    Deepl { api_key: String },
    Backend { base_url: String },
    /// Cổng chung kiểu OpenAI (Ollama, LM Studio, OpenAI, DeepSeek, OpenRouter...)
    OpenAi { base_url: String, api_key: String, model: String, style: String },
    Claude { api_key: String, model: String, style: String },
    Deepseek { api_key: String, model: String, style: String },
}

/// Một việc gửi cho engine: dịch câu, hoặc soát lại bản dịch nháp
#[derive(Debug, Clone, Default)]
pub struct Job {
    pub text: String,
    pub ctx: Vec<(String, String)>,
    /// Ảnh khung hình (PNG) để AI hiểu ngữ cảnh
    pub image: Option<Arc<Vec<u8>>>,
    pub review: Option<Review>,
    /// Dịch cả lô nhiều câu trong một lần gọi (file phụ đề); khi có thì bỏ qua `text`
    pub batch: Vec<String>,
    /// Chỉ dẫn thêm cho riêng việc này (vd. cách xưng hô của người nói); chỉ engine AI dùng
    pub note: String,
}

/// Soát lại: bản dịch nháp, thuật ngữ bắt buộc (gốc => dịch) và lý do nghi sai
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Review {
    pub draft: String,
    pub terms: Vec<(String, String)>,
    pub reasons: Vec<String>,
}

/// Phong cách dịch (mã, tên hiển thị, chỉ dẫn thêm cho AI).
pub const STYLES: &[(&str, &str, &str)] = &[
    ("tu-nhien", "Tự nhiên", ""),
    ("hien-dai", "Hiện đại, đời thường", "Giọng trẻ trung, đời thường, có thể dùng từ lóng nhẹ."),
    ("giang-ho", "Giang hồ, đường phố", "Giọng bụi bặm, xưng hô kiểu giang hồ (tao/mày, đại ca)."),
    ("quan-doi", "Quân đội", "Giọng mệnh lệnh, ngắn gọn, thuật ngữ quân sự (báo cáo, rõ, tiến lên)."),
    ("kiem-hiep", "Kiếm hiệp, cổ trang", "Văn phong cổ trang Hán Việt (tại hạ, các hạ, ngươi, ta, sư phụ)."),
    ("samurai", "Samurai, Nhật cổ", "Văn phong trang trọng thời phong kiến Nhật (lãnh chúa, võ sĩ, kính thưa)."),
    ("gia-tuong", "Giả tưởng, phép thuật", "Văn phong sử thi giả tưởng, trang trọng."),
    ("khoa-hoc", "Khoa học viễn tưởng", "Giữ thuật ngữ công nghệ, giọng lạnh, chính xác."),
    ("kinh-di", "Kinh dị", "Giọng u ám, căng thẳng, câu ngắn."),
    ("anime", "Anime", "Giọng anime, biểu cảm mạnh, giữ kính ngữ kiểu senpai/sensei nếu có."),
    ("cao-boi", "Cao bồi miền Tây", "Giọng cao bồi bụi bặm, thô mộc."),
];

pub fn style_hint(style: &str) -> &'static str {
    STYLES.iter().find(|(k, _, _)| *k == style).map(|(_, _, h)| *h).unwrap_or("")
}

/// Ngôn ngữ gốc ("auto" = tự nhận diện) và ngôn ngữ dịch sang.
#[derive(Debug, Clone, PartialEq)]
pub struct Langs {
    pub src: String,
    pub dst: String,
}

impl Default for Langs {
    fn default() -> Self {
        Self { src: "en".into(), dst: "vi".into() }
    }
}

/// Lời nhắc chung cho các engine AI.
pub fn build_prompt(style: &str, ctx: &Context, text: &str) -> String {
    build_prompt_for(&Langs::default(), style, ctx, text)
}

pub fn build_prompt_for(langs: &Langs, style: &str, ctx: &Context, text: &str) -> String {
    build_prompt_full(langs, style, ctx, text, false)
}

pub fn build_prompt_full(langs: &Langs, style: &str, ctx: &Context, text: &str, image: bool) -> String {
    let src = if langs.src == "auto" { "ngôn ngữ gốc (tự nhận biết)" } else { language_name(&langs.src) };
    let dst = language_name(&langs.dst);
    let mut prompt = GEMINI_PROMPT.replace("{SRC}", &src.to_lowercase()).replace("{DST}", &dst.to_lowercase());
    if langs.dst != "vi" {
        // Hướng dẫn xưng hô chỉ dành cho tiếng Việt
        prompt = prompt.lines().filter(|l| !l.contains("xưng hô")).collect::<Vec<_>>().join("\n") + "\n";
    }
    let hint = style_hint(style);
    if !hint.is_empty() {
        prompt.push_str(&format!("- Phong cách: {hint}\n"));
    }
    if image {
        prompt.push_str("- Ảnh chụp màn hình game đi kèm chỉ để hiểu ngữ cảnh (đồ vật, nhân vật, tình huống, giới tính người nói); chỉ dịch CÂU CẦN DỊCH, không tả ảnh.\n");
    }
    if !ctx.is_empty() {
        prompt.push_str("Các câu thoại ngay trước (để giữ ngữ cảnh và xưng hô):\n");
        for (en, vi) in ctx {
            prompt.push_str(&format!("- {en} => {vi}\n"));
        }
    }
    prompt.push_str(&format!("CÂU CẦN DỊCH:\n{text}"));
    prompt
}

/// Chèn chỉ dẫn riêng của việc (cách xưng hô của người nói...) vào lời nhắc, ngay trước phần câu cần dịch
pub fn with_note(prompt: String, note: &str) -> String {
    let note = note.trim();
    if note.is_empty() {
        return prompt;
    }
    let at = ["CÁC CÂU CẦN DỊCH:\n", "CÂU CẦN DỊCH:\n", "CÂU GỐC:\n"].iter().find_map(|m| prompt.find(m));
    match at {
        Some(at) => format!("{}{note}\n{}", &prompt[..at], &prompt[at..]),
        None => format!("{prompt}\n{note}"),
    }
}

/// Lời nhắc dịch cả lô câu (file phụ đề): mỗi câu một dòng "số| câu", trả về cùng dạng
pub fn build_batch_prompt(langs: &Langs, style: &str, ctx: &Context, lines: &[String]) -> String {
    let full = build_prompt_full(langs, style, ctx, "", false);
    let mut prompt: String = full.lines().filter(|l| !l.contains("CÂU CẦN DỊCH")).collect::<Vec<_>>().join("\n");
    prompt.push_str(
        "\n- Dưới đây là các câu phụ đề nối tiếp nhau của cùng một cảnh. Dịch TỪNG dòng, giữ xưng hô nhất quán giữa các dòng.\n- Trả về đúng số dòng đó, mỗi dòng dạng `số| bản dịch`, giữ nguyên số, không gộp, không tách, không thêm gì khác.\nCÁC CÂU CẦN DỊCH:\n",
    );
    for (i, l) in lines.iter().enumerate() {
        prompt.push_str(&format!("{}| {}\n", i + 1, l.replace('\n', " ")));
    }
    prompt
}

/// Đọc kết quả dịch lô: dòng "3| bản dịch" (chấp nhận cả "3. ", "3) ", "3: "). Câu nào thiếu thì là None.
pub fn parse_batch(out: &str, n: usize) -> Vec<Option<String>> {
    let mut res: Vec<Option<String>> = vec![None; n];
    for line in out.lines() {
        let t = line.trim().trim_start_matches(['`', '*', '-', ' ']);
        let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() || digits.len() > 4 {
            continue;
        }
        let rest = &t[digits.len()..];
        let Some(body) = rest.strip_prefix('|').or_else(|| rest.strip_prefix(". ")).or_else(|| rest.strip_prefix(") ")).or_else(|| rest.strip_prefix(": ")) else { continue };
        let (Ok(k), body) = (digits.parse::<usize>(), body.trim()) else { continue };
        if (1..=n).contains(&k) && !body.is_empty() && res[k - 1].is_none() {
            res[k - 1] = Some(body.to_string());
        }
    }
    res
}

/// Lời nhắc soát lại một bản dịch nháp
pub fn build_review_prompt(langs: &Langs, style: &str, src: &str, review: &Review) -> String {
    let from = if langs.src == "auto" { "ngôn ngữ gốc" } else { language_name(&langs.src) };
    let to = language_name(&langs.dst);
    let mut p = format!(
        "Bạn là biên tập viên phụ đề game, kiểm tra bản dịch từ {} sang {}.\n",
        from.to_lowercase(),
        to.to_lowercase()
    );
    let hint = style_hint(style);
    if !hint.is_empty() {
        p.push_str(&format!("Phong cách cần giữ: {hint}\n"));
    }
    p.push_str(&format!("CÂU GỐC:\n{src}\nBẢN DỊCH NHÁP:\n{}\n", review.draft));
    if !review.reasons.is_empty() {
        p.push_str(&format!("Nghi có lỗi: {}.\n", review.reasons.join("; ")));
    }
    if !review.terms.is_empty() {
        p.push_str("Thuật ngữ bắt buộc (gốc => dịch):\n");
        for (a, b) in &review.terms {
            p.push_str(&format!("- {a} => {b}\n"));
        }
    }
    p.push_str("Sửa lại bản dịch cho đúng nghĩa, đủ thuật ngữ, tự nhiên. Nếu bản nháp đã đúng thì trả lại y nguyên. Chỉ trả về bản dịch cuối cùng, không giải thích, không ngoặc kép.");
    p
}

/// Lý do nghi bản dịch có vấn đề (rỗng = ổn, không cần soát lại).
/// `terms`: bản dịch bắt buộc của các thuật ngữ có trong câu gốc.
pub fn review_reasons(src: &str, out: &str, terms: &[String], langs: &Langs) -> Vec<String> {
    let mut why = Vec::new();
    let out_t = out.trim();
    let n_src = src.chars().filter(|c| c.is_alphabetic()).count();
    if out_t.is_empty() {
        why.push("bản dịch trống".to_string());
        return why;
    }
    if langs.src != langs.dst && n_src >= 4 && normalize_key(out_t) == normalize_key(src) {
        why.push("chưa được dịch".into());
    }
    if regex::Regex::new(r"\[\s*\d+\s*\]").unwrap().is_match(out_t) {
        why.push("còn sót mã giữ chỗ".into());
    }
    let low = out_t.to_lowercase();
    for t in terms {
        if !low.contains(&t.to_lowercase()) {
            why.push(format!("thiếu thuật ngữ \"{t}\""));
        }
    }
    let (a, b) = (src.chars().count(), out_t.chars().count());
    if b > a * 3 + 20 {
        why.push("dài bất thường (có thể kèm giải thích)".into());
    } else if a > 20 && b * 4 < a {
        why.push("ngắn bất thường (có thể dịch sót)".into());
    }
    if langs.dst == "vi" && langs.src != "vi" && !why.iter().any(|w| w == "chưa được dịch") {
        // Nhiều từ gốc (dài hơn 3 chữ) còn nguyên trong bản dịch
        let words: Vec<String> = normalize_key(src).split(' ').filter(|w| w.chars().count() > 3).map(String::from).collect();
        let out_words: std::collections::HashSet<String> = normalize_key(out_t).split(' ').map(String::from).collect();
        let kept = words.iter().filter(|w| out_words.contains(*w) && !terms.iter().any(|t| t.to_lowercase().contains(w.as_str()))).count();
        if words.len() >= 3 && kept * 2 > words.len() {
            why.push("còn nhiều từ chưa dịch".into());
        }
    }
    why
}

const GOOGLE_URL: &str = "https://translate.googleapis.com/translate_a/single";
const GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";
const GROQ_URL: &str = "https://api.groq.com/openai/v1/chat/completions";
const DEEPSEEK_URL: &str = "https://api.deepseek.com/v1/chat/completions";
const CLAUDE_URL: &str = "https://api.anthropic.com/v1/messages";

const GEMINI_PROMPT: &str = "Bạn là người dịch phụ đề game từ {SRC} sang {DST}.
Yêu cầu:
- Dịch tự nhiên như lời thoại phim, ngắn gọn, đúng giọng nhân vật.
- Chọn xưng hô tiếng Việt hợp ngữ cảnh (anh/em, ta/ngươi, tôi/cậu...).
- Giữ nguyên các mã giữ chỗ dạng [0], [1] và tên riêng.
- Chỉ trả về bản dịch của CÂU CẦN DỊCH, không giải thích, không ngoặc kép.
";

impl Translator {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Gemini { .. } => "gemini",
            Self::Groq { .. } => "groq",
            Self::Deepl { .. } => "deepl",
            Self::Backend { .. } => "backend",
            Self::OpenAi { .. } => "openai",
            Self::Claude { .. } => "claude",
            Self::Deepseek { .. } => "deepseek",
        }
    }

    /// Engine AI dùng lời nhắc (soát lại được, hiểu phong cách)
    pub fn is_ai(&self) -> bool {
        matches!(self, Self::Gemini { .. } | Self::Groq { .. } | Self::OpenAi { .. } | Self::Claude { .. } | Self::Deepseek { .. })
    }

    /// Nhận được ảnh khung hình
    pub fn sees_images(&self) -> bool {
        matches!(self, Self::Gemini { .. } | Self::OpenAi { .. } | Self::Claude { .. })
    }

    fn style(&self) -> &str {
        match self {
            Self::Gemini { style, .. } | Self::Groq { style, .. } | Self::OpenAi { style, .. } | Self::Claude { style, .. } | Self::Deepseek { style, .. } => style,
            _ => "",
        }
    }

    pub async fn translate(&self, http: &reqwest::Client, text: &str, ctx: &Context) -> Result<String, TranslateError> {
        self.translate_langs(http, text, ctx, &Langs::default()).await
    }

    pub async fn translate_langs(&self, http: &reqwest::Client, text: &str, ctx: &Context, langs: &Langs) -> Result<String, TranslateError> {
        self.run(http, &Job { text: text.to_string(), ctx: ctx.to_vec(), ..Default::default() }, langs).await
    }

    /// Làm một việc: dịch, hoặc soát lại (chỉ engine AI)
    pub async fn run(&self, http: &reqwest::Client, job: &Job, langs: &Langs) -> Result<String, TranslateError> {
        let text = job.text.as_str();
        if !job.batch.is_empty() {
            if !self.is_ai() {
                return Err(TranslateError::Config("engine này không dịch theo lô được".into()));
            }
            return self.chat(http, &with_note(build_batch_prompt(langs, self.style(), &job.ctx, &job.batch), &job.note), None, true).await;
        }
        if self.is_ai() {
            let image = job.image.as_deref().filter(|_| self.sees_images());
            let prompt = with_note(
                match &job.review {
                    Some(r) => build_review_prompt(langs, self.style(), text, r),
                    None => build_prompt_full(langs, self.style(), &job.ctx, text, image.is_some()),
                },
                &job.note,
            );
            return match self.chat(http, &prompt, image.map(|v| v.as_slice()), false).await {
                // Model không nhận ảnh (vd. model chữ trên Ollama): thử lại không kèm ảnh
                Err(e) if image.is_some() => {
                    log::warn!("{} không nhận ảnh ({e}), dịch không kèm ảnh", self.name());
                    let prompt = with_note(build_prompt_full(langs, self.style(), &job.ctx, text, false), &job.note);
                    self.chat(http, &prompt, None, false).await
                }
                r => r,
            };
        }
        if job.review.is_some() {
            return Err(TranslateError::Config("engine này không soát lại được".into()));
        }
        match self {
            Self::Google => {
                // client=gtx hay bị chặn 429 theo IP; dict-chrome-ex trả cùng dạng JSON
                let mut last = None;
                for client in ["dict-chrome-ex", "gtx"] {
                    let res: Result<Value, reqwest::Error> = async {
                        http.get(GOOGLE_URL)
                            .query(&[("client", client), ("sl", google_src(&langs.src, text)), ("tl", langs.dst.as_str()), ("dt", "t"), ("q", text)])
                            .timeout(Duration::from_secs(4))
                            .send()
                            .await?
                            .error_for_status()?
                            .json()
                            .await
                    }
                    .await;
                    match res.map_err(TranslateError::from).and_then(|v| parse_google(&v)) {
                        Ok(t) => return Ok(t),
                        Err(e) => last = Some(e),
                    }
                }
                Err(last.expect("có ít nhất một client"))
            }
            Self::Deepl { api_key } => {
                // Key miễn phí kết thúc bằng ":fx" dùng máy chủ api-free
                let host = if api_key.ends_with(":fx") { "api-free.deepl.com" } else { "api.deepl.com" };
                let resp = http
                    .post(format!("https://{host}/v2/translate"))
                    .header("Authorization", format!("DeepL-Auth-Key {api_key}"))
                    .json(&deepl_body(text, langs))
                    .timeout(Duration::from_secs(5))
                    .send()
                    .await?;
                let status = resp.status();
                let v: Value = resp.json().await?;
                if !status.is_success() {
                    return Err(TranslateError::Http(format!("DeepL HTTP {status}: {}", trunc(&v.to_string()))));
                }
                v.pointer("/translations/0/text")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .ok_or_else(|| TranslateError::BadResponse(trunc(&v.to_string())))
            }
            Self::Backend { base_url } => {
                let v: Value = http
                    .post(format!("{}/translate", base_url.trim_end_matches('/')))
                    .json(&json!({ "text": text, "src": langs.src, "dst": langs.dst }))
                    .timeout(Duration::from_secs(3))
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
                v.get("vi")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .ok_or_else(|| TranslateError::BadResponse(trunc(&v.to_string())))
            }
            _ => unreachable!("engine AI đã xử lý ở trên"),
        }
    }

    /// Gửi lời nhắc (kèm ảnh PNG nếu có) cho engine AI
    /// `big`: dịch cả lô câu, cần trả lời dài và chờ lâu hơn
    async fn chat(&self, http: &reqwest::Client, prompt: &str, image: Option<&[u8]>, big: bool) -> Result<String, TranslateError> {
        let b64 = image.map(|i| base64::engine::general_purpose::STANDARD.encode(i));
        // Có ảnh thì chờ lâu hơn một chút
        let secs = if big { 60 } else if b64.is_some() { 10 } else { 6 };
        let max_tokens = if big { 4096 } else { 256 };
        match self {
            Self::Gemini { api_key, model, .. } => {
                let mut parts = vec![json!({"text": prompt})];
                if let Some(b) = &b64 {
                    parts.insert(0, json!({"inline_data": {"mime_type": "image/png", "data": b}}));
                }
                let body = json!({
                    "contents": [{"role": "user", "parts": parts}],
                    "generationConfig": {"temperature": 0.2, "maxOutputTokens": max_tokens}
                });
                let resp = http
                    .post(format!("{GEMINI_URL}/{model}:generateContent"))
                    .header("x-goog-api-key", api_key)
                    .json(&body)
                    .timeout(Duration::from_secs(secs))
                    .send()
                    .await?;
                let status = resp.status();
                let v: Value = resp.json().await?;
                if !status.is_success() {
                    return Err(TranslateError::Http(format!("Gemini HTTP {status}: {}", trunc(&v.to_string()))));
                }
                parse_gemini(&v)
            }
            Self::Groq { api_key, model, .. } => openai_chat(http, GROQ_URL, api_key, model, prompt, None, secs, max_tokens, "Groq").await,
            Self::Deepseek { api_key, model, .. } => openai_chat(http, DEEPSEEK_URL, api_key, model, prompt, None, secs, max_tokens, "DeepSeek").await,
            Self::OpenAi { base_url, api_key, model, .. } => {
                let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
                // Model chạy trên máy (Ollama, LM Studio) lần đầu nạp model có thể chậm
                let local = base_url.contains("127.0.0.1") || base_url.contains("localhost");
                openai_chat(http, &url, api_key, model, prompt, b64.as_deref(), if local { secs + 14 } else { secs }, max_tokens, "OpenAI").await
            }
            Self::Claude { api_key, model, .. } => {
                let mut content = vec![json!({"type": "text", "text": prompt})];
                if let Some(b) = &b64 {
                    content.insert(0, json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": b}}));
                }
                let body = json!({
                    "model": model,
                    "max_tokens": max_tokens,
                    "temperature": 0.2,
                    "messages": [{"role": "user", "content": content}]
                });
                let resp = http
                    .post(CLAUDE_URL)
                    .header("x-api-key", api_key)
                    .header("anthropic-version", "2023-06-01")
                    .json(&body)
                    .timeout(Duration::from_secs(secs))
                    .send()
                    .await?;
                let status = resp.status();
                let v: Value = resp.json().await?;
                if !status.is_success() {
                    return Err(TranslateError::Http(format!("Claude HTTP {status}: {}", trunc(&v.to_string()))));
                }
                parse_claude(&v)
            }
            _ => Err(TranslateError::Config("engine này không dùng lời nhắc".into())),
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn openai_chat(
    http: &reqwest::Client,
    url: &str,
    api_key: &str,
    model: &str,
    prompt: &str,
    image_b64: Option<&str>,
    secs: u64,
    max_tokens: u32,
    label: &str,
) -> Result<String, TranslateError> {
    let content = match image_b64 {
        Some(b) => json!([
            {"type": "text", "text": prompt},
            {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{b}")}}
        ]),
        None => json!(prompt),
    };
    let body = json!({
        "model": model,
        "temperature": 0.2,
        "max_tokens": max_tokens,
        "messages": [{"role": "user", "content": content}]
    });
    let mut req = http.post(url).json(&body).timeout(Duration::from_secs(secs));
    if !api_key.trim().is_empty() {
        req = req.bearer_auth(api_key.trim());
    }
    let resp = req.send().await?;
    let status = resp.status();
    let v: Value = resp.json().await?;
    if !status.is_success() {
        return Err(TranslateError::Http(format!("{label} HTTP {status}: {}", trunc(&v.to_string()))));
    }
    parse_openai(&v)
}

/// DeepL: bỏ source_lang khi tự nhận diện; mã dạng "ZH" thay cho "zh-CN"
fn deepl_body(text: &str, langs: &Langs) -> Value {
    let code = |c: &str| c.split('-').next().unwrap_or(c).to_uppercase();
    let mut body = json!({ "text": [text], "target_lang": code(&langs.dst) });
    if langs.src != "auto" {
        body["source_lang"] = json!(code(&langs.src));
    }
    body
}

fn trunc(s: &str) -> String {
    s.chars().take(200).collect()
}

pub fn parse_google(v: &Value) -> Result<String, TranslateError> {
    let parts = v
        .get(0)
        .and_then(Value::as_array)
        .ok_or_else(|| TranslateError::BadResponse(trunc(&v.to_string())))?;
    Ok(parts
        .iter()
        .filter_map(|p| p.get(0).and_then(Value::as_str))
        .collect::<String>()
        .trim()
        .to_string())
}

pub fn parse_openai(v: &Value) -> Result<String, TranslateError> {
    v.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_matches(|c| c == '"' || c == '“' || c == '”').trim().to_string())
        .ok_or_else(|| TranslateError::BadResponse(trunc(&v.to_string())))
}

pub fn parse_claude(v: &Value) -> Result<String, TranslateError> {
    v.get("content")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find_map(|p| p.get("text").and_then(Value::as_str)))
        .map(|s| s.trim().trim_matches(|c| c == '"' || c == '“' || c == '”').trim().to_string())
        .ok_or_else(|| TranslateError::BadResponse(trunc(&v.to_string())))
}

pub fn parse_gemini(v: &Value) -> Result<String, TranslateError> {
    v.pointer("/candidates/0/content/parts/0/text")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_matches(|c| c == '"' || c == '“' || c == '”').trim().to_string())
        .ok_or_else(|| TranslateError::BadResponse(trunc(&v.to_string())))
}

#[cfg(not(target_arch = "wasm32"))]
pub type BoxFut = std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, TranslateError>> + Send>>;
/// Trên trình duyệt (WebAssembly) fetch không `Send`, chỉ có một luồng.
#[cfg(target_arch = "wasm32")]
pub type BoxFut = std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, TranslateError>>>>;

fn need_key(key: &str, name: &str) -> Result<String, TranslateError> {
    let k = key.trim();
    if k.is_empty() {
        Err(TranslateError::Config(format!("Chưa nhập {name} API key trong Cài đặt")))
    } else {
        Ok(k.to_string())
    }
}

/// Khoá DeepSeek: ô riêng, hoặc khoá đã nhập ở cổng OpenAI khi cổng đó đang chọn mẫu DeepSeek (cách cũ)
fn deepseek_key(t: &TranslateSettings) -> String {
    if !t.deepseek_api_key.trim().is_empty() {
        t.deepseek_api_key.clone()
    } else if t.openai_preset == "deepseek" {
        t.openai_api_key.clone()
    } else {
        String::new()
    }
}

/// Ngôn ngữ gốc gửi Google cho một câu: bản chữ của game có khi lẫn câu chữ Hán, kana hay Hangul (vd. bản tiếng Anh của
/// Black Myth: Wukong giữ nguyên lời Trung ở vài đoạn). Câu như vậy mà ngôn ngữ gốc đặt là ngôn ngữ chữ Latin thì Google
/// trả lại nguyên văn, nên để Google tự nhận diện.
pub fn google_src<'a>(src: &'a str, text: &str) -> &'a str {
    if matches!(src, "auto" | "ja" | "ko") || src.starts_with("zh") {
        return src;
    }
    let (mut cjk, mut letters) = (0usize, 0usize);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        if matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff) {
            cjk += 1;
        }
    }
    if letters > 0 && cjk * 3 >= letters { "auto" } else { src }
}

/// "Tự chọn": engine tốt nhất trong số đã nhập key.
/// Tiếng Việt: Claude và Gemini giữ giọng và xưng hô tốt nhất, rồi tới model qua cổng OpenAI có key, Groq, DeepL, cuối cùng Google.
pub fn resolve_auto(t: &TranslateSettings) -> TranslateEngine {
    let has = |k: &str| !k.trim().is_empty();
    let order: &[TranslateEngine] = if t.target_lang == "vi" {
        &[TranslateEngine::Claude, TranslateEngine::Gemini, TranslateEngine::Deepseek, TranslateEngine::Openai, TranslateEngine::Groq, TranslateEngine::Deepl]
    } else {
        &[TranslateEngine::Deepl, TranslateEngine::Claude, TranslateEngine::Gemini, TranslateEngine::Deepseek, TranslateEngine::Openai, TranslateEngine::Groq]
    };
    order
        .iter()
        .copied()
        .find(|e| match e {
            TranslateEngine::Claude => has(&t.claude_api_key),
            TranslateEngine::Gemini => has(&t.gemini_api_key),
            TranslateEngine::Deepseek => has(&deepseek_key(t)),
            TranslateEngine::Openai => has(&t.openai_api_key),
            TranslateEngine::Groq => has(&t.groq_api_key),
            TranslateEngine::Deepl => has(&t.deepl_api_key),
            _ => false,
        })
        .unwrap_or(TranslateEngine::Google)
}

/// Tạo engine theo cài đặt
pub fn translator_for(cfg: &Config, engine: TranslateEngine) -> Result<Translator, TranslateError> {
    let t = &cfg.translate;
    Ok(match engine {
        TranslateEngine::Auto => return translator_for(cfg, resolve_auto(t)),
        TranslateEngine::Google => Translator::Google,
        TranslateEngine::Gemini => Translator::Gemini { api_key: need_key(&t.gemini_api_key, "Gemini")?, model: t.gemini_model.clone(), style: t.style.clone() },
        TranslateEngine::Groq => Translator::Groq { api_key: need_key(&t.groq_api_key, "Groq")?, model: t.groq_model.clone(), style: t.style.clone() },
        TranslateEngine::Deepl => Translator::Deepl { api_key: need_key(&t.deepl_api_key, "DeepL")? },
        TranslateEngine::Backend => Translator::Backend { base_url: cfg.backend.url.clone() },
        TranslateEngine::Claude => Translator::Claude { api_key: need_key(&t.claude_api_key, "Claude")?, model: t.claude_model.clone(), style: t.style.clone() },
        TranslateEngine::Deepseek => {
            let model = if t.deepseek_model.trim().is_empty() { "deepseek-chat" } else { t.deepseek_model.trim() };
            Translator::Deepseek { api_key: need_key(&deepseek_key(t), "DeepSeek")?, model: model.to_string(), style: t.style.clone() }
        }
        TranslateEngine::Openai => {
            let base = t.openai_base_url.trim();
            if base.is_empty() || t.openai_model.trim().is_empty() {
                return Err(TranslateError::Config("Chưa nhập địa chỉ và tên model cho cổng OpenAI/Ollama".into()));
            }
            let needs_key = crate::config::OPENAI_PRESETS.iter().any(|p| p.0 == t.openai_preset && p.4);
            if needs_key {
                need_key(&t.openai_api_key, "OpenAI")?;
            }
            Translator::OpenAi { base_url: base.to_string(), api_key: t.openai_api_key.trim().to_string(), model: t.openai_model.trim().to_string(), style: t.style.clone() }
        }
    })
}

/// Bọc engine dịch: cache, bộ nhớ dịch, từ điển, ngữ cảnh, soát lại, tự chuyển sang Google khi engine chính lỗi.
pub struct TranslationService {
    http: reqwest::Client,
    primary: Translator,
    fallback: Option<Translator>,
    glossary: Glossary,
    context_lines: usize,
    langs: Langs,
    /// Soát lại câu nghi sai (chỉ engine AI)
    reflect: bool,
    /// Gửi kèm ảnh khung hình (chỉ engine nhận ảnh)
    vision: bool,
    state: Mutex<(LruCache, VecDeque<(String, String)>)>,
    memory: Mutex<TranslationMemory>,
}

#[derive(Debug, Clone)]
pub struct Translation {
    pub vi: String,
    pub engine: &'static str,
    /// Đã qua lượt soát lại và được sửa
    pub reviewed: bool,
}

impl TranslationService {
    pub fn new(http: reqwest::Client, primary: Translator, fallback: Option<Translator>, glossary: Glossary, context_lines: usize) -> Self {
        Self {
            http,
            primary,
            fallback,
            glossary,
            context_lines,
            langs: Langs::default(),
            reflect: false,
            vision: false,
            state: Mutex::new((LruCache::new(5000), VecDeque::new())),
            memory: Mutex::new(TranslationMemory::in_memory()),
        }
    }

    pub fn from_config(cfg: &Config, http: reqwest::Client) -> Result<Self, TranslateError> {
        let t = &cfg.translate;
        let primary = translator_for(cfg, t.engine)?;
        let fallback = (t.fallback_to_google && !matches!(primary, Translator::Google)).then_some(Translator::Google);
        let mut svc = Self::new(http, primary, fallback, Glossary::new(&cfg.glossary), t.context_lines);
        svc.langs = Langs { src: t.source_lang.clone(), dst: t.target_lang.clone() };
        svc.reflect = t.reflect;
        svc.vision = t.vision;
        Ok(svc)
    }

    /// Dùng bộ nhớ dịch lưu trên đĩa
    pub fn with_memory(mut self, tm: TranslationMemory) -> Self {
        self.memory = Mutex::new(tm);
        self
    }

    /// Gửi thẳng cho model AI một lời nhắc tự soạn (không qua bộ nhớ dịch). Chỉ engine AI làm được.
    pub async fn ask(&self, prompt: &str) -> Result<String, TranslateError> {
        if !self.primary.is_ai() {
            return Err(TranslateError::Config("Model dịch đang chọn không phải model AI nên không làm được việc này. Chọn Gemini, Claude, OpenAI hoặc Groq trong Cài đặt.".into()));
        }
        self.primary.chat(&self.http, prompt, None, true).await
    }

    pub fn primary_name(&self) -> &'static str {
        self.primary.name()
    }

    /// Engine chính nhận ảnh và người dùng đã bật dịch có nhìn hình
    pub fn wants_image(&self) -> bool {
        self.vision && self.primary.sees_images()
    }

    pub fn langs(&self) -> &Langs {
        &self.langs
    }

    /// Ghi bộ nhớ dịch xuống đĩa
    pub fn flush(&self) {
        self.memory.lock().unwrap().flush();
    }

    pub fn memory_len(&self) -> usize {
        self.memory.lock().unwrap().len()
    }

    pub async fn translate(&self, text: &str) -> Result<Translation, TranslateError> {
        self.translate_image(text, None).await
    }

    /// Dịch, kèm ảnh khung hình nếu có (chỉ gửi khi bật dịch có nhìn hình)
    pub async fn translate_image(&self, text: &str, image: Option<Arc<Vec<u8>>>) -> Result<Translation, TranslateError> {
        let (http, langs) = (self.http.clone(), self.langs.clone());
        let image = image.filter(|_| self.wants_image());
        self.translate_with(text, image, move |tr, job| {
            let (tr, http, langs) = (tr.clone(), http.clone(), langs.clone());
            Box::pin(async move { tr.run(&http, &job, &langs).await })
        })
        .await
    }

    /// Như `translate_image` nhưng cho phép thay hàm gọi engine (để test không cần mạng).
    pub async fn translate_with<F>(&self, text: &str, image: Option<Arc<Vec<u8>>>, call: F) -> Result<Translation, TranslateError>
    where
        F: Fn(&Translator, Job) -> BoxFut,
    {
        self.translate_inner(text, image, &call, false, "").await
    }

    /// Dịch lại từ đầu, bỏ qua cache và bộ nhớ dịch (bản mới ghi đè bản cũ)
    pub async fn translate_fresh(&self, text: &str) -> Result<Translation, TranslateError> {
        let (http, langs) = (self.http.clone(), self.langs.clone());
        let call = move |tr: &Translator, job: Job| -> BoxFut {
            let (tr, http, langs) = (tr.clone(), http.clone(), langs.clone());
            Box::pin(async move { tr.run(&http, &job, &langs).await })
        };
        self.translate_inner(text, None, &call, true, "").await
    }

    /// Engine chính là AI (dịch được cả lô câu trong một lần gọi)
    pub fn is_ai(&self) -> bool {
        self.primary.is_ai()
    }

    /// Ghi bản sửa tay vào cache và bộ nhớ dịch: từ nay câu này luôn dịch như vậy
    pub fn remember_edit(&self, src: &str, dst: &str) {
        let mut st = self.state.lock().unwrap();
        st.0.put(normalize_key(src), dst.trim().to_string());
        self.memory.lock().unwrap().edit(src, dst);
    }

    fn lookup(&self, text: &str) -> Option<Translation> {
        let key = normalize_key(text);
        let mut st = self.state.lock().unwrap();
        if let Some(hit) = st.0.get(&key) {
            return Some(Translation { vi: hit, engine: "cache", reviewed: false });
        }
        let hit = self.memory.lock().unwrap().get(text)?;
        st.0.put(key, hit.clone());
        Some(Translation { vi: hit, engine: "memory", reviewed: false })
    }

    fn context(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().1.iter().cloned().collect()
    }

    /// Soát lại bản nháp nếu bật và có dấu hiệu sai; trả về (bản dịch, đã sửa)
    async fn review<F>(&self, text: &str, vi: String, found: &[String], used: &Translator, call: &F, note: &str) -> (String, bool)
    where
        F: Fn(&Translator, Job) -> BoxFut,
    {
        if !(self.reflect && used.is_ai()) {
            return (vi, false);
        }
        let reasons = review_reasons(text, &vi, found, &self.langs);
        if reasons.is_empty() {
            return (vi, false);
        }
        let terms = self.glossary.terms_in(text);
        log::info!("Soát lại \"{text}\" -> \"{vi}\": {}", reasons.join("; "));
        let review = Review { draft: vi.clone(), terms, reasons };
        match call(used, Job { text: text.to_string(), review: Some(review), note: note.to_string(), ..Default::default() }).await {
            Ok(fixed) if !fixed.trim().is_empty() => {
                let changed = fixed.trim() != vi.trim();
                (fixed.trim().to_string(), changed)
            }
            Ok(_) => (vi, false),
            Err(e) => {
                log::warn!("Soát lại lỗi, giữ bản nháp: {e}");
                (vi, false)
            }
        }
    }

    fn remember(&self, text: &str, vi: &str) {
        let mut st = self.state.lock().unwrap();
        st.0.put(normalize_key(text), vi.to_string());
        self.memory.lock().unwrap().put(text, vi);
        if self.context_lines > 0 {
            st.1.push_back((text.to_string(), vi.to_string()));
            while st.1.len() > self.context_lines {
                st.1.pop_front();
            }
        }
    }

    async fn translate_inner<F>(&self, text: &str, image: Option<Arc<Vec<u8>>>, call: &F, fresh: bool, note: &str) -> Result<Translation, TranslateError>
    where
        F: Fn(&Translator, Job) -> BoxFut,
    {
        if !fresh {
            if let Some(hit) = self.lookup(text) {
                return Ok(hit);
            }
        }
        let ctx = self.context();
        let (protected, found) = self.glossary.protect(text);
        let job = Job { text: protected.clone(), ctx: ctx.clone(), image, note: note.to_string(), ..Default::default() };
        let (vi, used) = match call(&self.primary, job.clone()).await {
            Ok(v) => (v, &self.primary),
            Err(e) => match &self.fallback {
                Some(fb) => {
                    log::warn!("Engine {} lỗi ({e}), chuyển sang {}", self.primary.name(), fb.name());
                    (call(fb, Job { image: None, ..job }).await?, fb)
                }
                None => return Err(e),
            },
        };
        let vi = Glossary::restore(&vi, &found);
        let (vi, reviewed) = self.review(text, vi, &found, used, call, note).await;
        self.remember(text, &vi);
        Ok(Translation { vi, engine: used.name(), reviewed })
    }

    /// Dịch một lô câu nối tiếp nhau (file phụ đề). Engine AI dịch cả lô trong một lần gọi nên nhanh hơn nhiều
    /// và giữ xưng hô nhất quán; câu nào đã có trong bộ nhớ thì lấy luôn, câu nào lô trả thiếu thì dịch riêng.
    pub async fn translate_batch(&self, texts: &[String], fresh: bool) -> Vec<Result<Translation, TranslateError>> {
        self.translate_batch_note(texts, fresh, "").await
    }

    /// Như `translate_batch`, kèm chỉ dẫn riêng cho cả lô (vd. cách xưng hô của người nói các câu này).
    /// Engine không phải AI bỏ qua chỉ dẫn và dịch từng câu.
    pub async fn translate_batch_note(&self, texts: &[String], fresh: bool, note: &str) -> Vec<Result<Translation, TranslateError>> {
        let (http, langs) = (self.http.clone(), self.langs.clone());
        self.translate_batch_note_with(texts, fresh, note, move |tr, job| {
            let (tr, http, langs) = (tr.clone(), http.clone(), langs.clone());
            Box::pin(async move { tr.run(&http, &job, &langs).await })
        })
        .await
    }

    /// `fresh`: bỏ qua cache và bộ nhớ dịch, dịch lại hết
    pub async fn translate_batch_with<F>(&self, texts: &[String], fresh: bool, call: F) -> Vec<Result<Translation, TranslateError>>
    where
        F: Fn(&Translator, Job) -> BoxFut,
    {
        self.translate_batch_note_with(texts, fresh, "", call).await
    }

    pub async fn translate_batch_note_with<F>(&self, texts: &[String], fresh: bool, note: &str, call: F) -> Vec<Result<Translation, TranslateError>>
    where
        F: Fn(&Translator, Job) -> BoxFut,
    {
        let mut out: Vec<Option<Result<Translation, TranslateError>>> = texts.iter().map(|t| if fresh { None } else { self.lookup(t).map(Ok) }).collect();
        // Câu trùng nhau trong lô chỉ gửi một lần
        let mut miss: Vec<usize> = Vec::new();
        for i in 0..texts.len() {
            if out[i].is_none() && !miss.iter().any(|&j| normalize_key(&texts[j]) == normalize_key(&texts[i])) {
                miss.push(i);
            }
        }
        if self.primary.is_ai() && miss.len() >= 2 {
            let prot: Vec<(String, Vec<String>)> = miss.iter().map(|&i| self.glossary.protect(&texts[i])).collect();
            let job = Job { batch: prot.iter().map(|p| p.0.clone()).collect(), ctx: self.context(), note: note.to_string(), ..Default::default() };
            match call(&self.primary, job).await {
                Ok(raw) => {
                    let parsed = parse_batch(&raw, miss.len());
                    for (k, &i) in miss.iter().enumerate() {
                        let Some(v) = &parsed[k] else { continue };
                        let vi = Glossary::restore(v, &prot[k].1);
                        let (vi, reviewed) = self.review(&texts[i], vi, &prot[k].1, &self.primary, &call, note).await;
                        self.remember(&texts[i], &vi);
                        out[i] = Some(Ok(Translation { vi, engine: self.primary.name(), reviewed }));
                    }
                }
                Err(e) => log::warn!("Dịch lô {} câu lỗi ({e}), dịch từng câu", miss.len()),
            }
        }
        // Còn lại (engine không phải AI, lô trả thiếu, câu trùng): dịch từng câu
        for i in 0..texts.len() {
            if out[i].is_none() {
                // Câu trùng với câu vừa dịch trong lô thì lấy lại từ cache
                let again = fresh && !miss.contains(&i);
                out[i] = Some(self.translate_inner(&texts[i], None, &call, fresh && !again, note).await);
            }
        }
        out.into_iter().map(|r| r.expect("đã điền đủ")).collect()
    }
}

impl Drop for TranslationService {
    fn drop(&mut self) {
        if let Ok(mut m) = self.memory.lock() {
            m.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn google_src_detects_cjk_lines() {
        assert_eq!(super::google_src("en", "孙悟空，你在哪里"), "auto");
        assert_eq!(super::google_src("en", "Wukong said 走"), "en");
        assert_eq!(super::google_src("zh-CN", "孙悟空"), "zh-CN");
        assert_eq!(super::google_src("en", "123 ..."), "en");
    }
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn note_goes_before_the_text() {
        let langs = Langs::default();
        let one = with_note(build_prompt_full(&langs, "", &[], "Hello", false), "- Người nói là Ngộ Không: tự xưng \"ta\".");
        assert!(one.find("tự xưng \"ta\"").unwrap() < one.find("CÂU CẦN DỊCH:").unwrap() && one.ends_with("CÂU CẦN DỊCH:\nHello"));
        let many = with_note(build_batch_prompt(&langs, "", &[], &["A".into(), "B".into()]), "- GHI CHÚ");
        assert!(many.find("- GHI CHÚ").unwrap() < many.find("CÁC CÂU CẦN DỊCH:").unwrap() && many.ends_with("1| A\n2| B\n"));
        assert_eq!(with_note("x".into(), "  "), "x");
    }

    #[tokio::test]
    async fn batch_note_reaches_every_job() {
        let seen: Arc<Mutex<Vec<String>>> = Default::default();
        let s2 = seen.clone();
        let fake = move |_: &Translator, job: Job| -> BoxFut {
            s2.lock().unwrap().push(job.note.clone());
            Box::pin(async move { Ok(if job.batch.is_empty() { format!("vi {}", job.text) } else { job.batch.iter().enumerate().map(|(i, t)| format!("{}| vi {t}", i + 1)).collect::<Vec<_>>().join("\n") }) })
        };
        let svc = TranslationService::new(reqwest::Client::new(), Translator::Gemini { api_key: "k".into(), model: "m".into(), style: String::new() }, None, Glossary::new(&std::collections::BTreeMap::<String, String>::new()), 0);
        let texts = vec!["One line here".to_string(), "Two lines here".to_string()];
        let r = svc.translate_batch_note_with(&texts, true, "- XƯNG TA", &fake).await;
        assert!(r.iter().all(|x| x.is_ok()));
        let seen = seen.lock().unwrap();
        assert!(!seen.is_empty() && seen.iter().all(|n| n == "- XƯNG TA"), "{seen:?}");
    }

    #[test]
    fn parse_responses() {
        let g = json!([[["Giữ vững ", "Hold ", null], ["trận tuyến!", "the line!", null]], null, "en"]);
        assert_eq!(parse_google(&g).unwrap(), "Giữ vững trận tuyến!");
        assert!(parse_google(&json!(null)).is_err());
        let m = json!({"candidates":[{"content":{"parts":[{"text":" \"Ta phải đi thôi.\"\n"}]}}]});
        assert_eq!(parse_gemini(&m).unwrap(), "Ta phải đi thôi.");
    }

    #[tokio::test]
    async fn cache_fallback_glossary_context() {
        let mut g = std::collections::BTreeMap::new();
        g.insert("Kratos".to_string(), "Kratos".to_string());
        let svc = TranslationService::new(
            reqwest::Client::new(),
            Translator::Gemini { api_key: "k".into(), model: "m".into(), style: "tu-nhien".into() },
            Some(Translator::Google),
            Glossary::new(&g),
            2,
        );
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let seen = std::sync::Arc::new(Mutex::new(Vec::<(String, Vec<(String, String)>)>::new()));
        let fake = {
            let calls = calls.clone();
            let seen = seen.clone();
            move |tr: &Translator, job: Job| -> BoxFut {
                let calls = calls.clone();
                let seen = seen.clone();
                let (t, ctx) = (job.text, job.ctx);
                let gemini = matches!(tr, Translator::Gemini { .. });
                Box::pin(async move {
                    if gemini {
                        return Err(TranslateError::Http("down".into()));
                    }
                    calls.fetch_add(1, Ordering::SeqCst);
                    seen.lock().unwrap().push((t.clone(), ctx));
                    Ok(format!("vi:{t}"))
                })
            }
        };
        let r = svc.translate_with("Kratos, wait!", None, &fake).await.unwrap();
        assert_eq!(r.vi, "vi:Kratos, wait!");
        assert_eq!(r.engine, "google");
        assert_eq!(seen.lock().unwrap()[0].0, "[0], wait!");
        let r = svc.translate_with("kratos wait", None, &fake).await.unwrap();
        assert_eq!(r.engine, "cache");
        svc.translate_with("Next line", None, &fake).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(seen.lock().unwrap()[1].1, vec![("Kratos, wait!".to_string(), "vi:Kratos, wait!".to_string())]);
    }

    #[test]
    fn from_config_requires_key() {
        let mut cfg = Config::default();
        assert_eq!(TranslationService::from_config(&cfg, reqwest::Client::new()).unwrap().primary_name(), "google");
        cfg.translate.engine = TranslateEngine::Gemini;
        assert!(TranslationService::from_config(&cfg, reqwest::Client::new()).is_err());
        cfg.translate.gemini_api_key = "k".into();
        let s = TranslationService::from_config(&cfg, reqwest::Client::new()).unwrap();
        assert_eq!(s.primary_name(), "gemini");
        assert!(s.fallback.is_some());
        cfg.translate.engine = TranslateEngine::Groq;
        assert!(TranslationService::from_config(&cfg, reqwest::Client::new()).is_err());
        cfg.translate.groq_api_key = "g".into();
        assert_eq!(TranslationService::from_config(&cfg, reqwest::Client::new()).unwrap().primary_name(), "groq");
    }

    #[test]
    fn prompt_and_openai() {
        let p = build_prompt("kiem-hiep", &[("Hi".into(), "Chào".into())], "Who are you?");
        assert!(p.contains("tại hạ") && p.contains("Hi => Chào") && p.ends_with("Who are you?"));
        assert!(!build_prompt("khong-co", &[], "x").contains("Phong cách"));
        let auto = Langs { src: "auto".into(), dst: "vi".into() };
        assert!(build_prompt_for(&auto, "", &[], "x").contains("sang tiếng việt"));
        let ja_en = Langs { src: "ja".into(), dst: "en".into() };
        let p = build_prompt_for(&ja_en, "", &[], "x");
        assert!(p.contains("từ tiếng nhật sang tiếng anh") && !p.contains("xưng hô"));
        assert_eq!(deepl_body("x", &auto), json!({"text": ["x"], "target_lang": "VI"}));
        assert_eq!(deepl_body("x", &Langs { src: "zh-CN".into(), dst: "vi".into() })["source_lang"], "ZH");
        let v = json!({"choices":[{"message":{"content":"Ngươi là ai?"}}]});
        assert_eq!(parse_openai(&v).unwrap(), "Ngươi là ai?");
    }

    #[tokio::test]
    async fn memory_and_reflection() {
        let mut g = std::collections::BTreeMap::new();
        g.insert("Tarnished".to_string(), "Kẻ Ô Nhục".to_string());
        let mut svc = TranslationService::new(
            reqwest::Client::new(),
            Translator::Claude { api_key: "k".into(), model: "m".into(), style: "".into() },
            None,
            Glossary::new(&g),
            0,
        );
        svc.reflect = true;
        let mut tm = TranslationMemory::in_memory();
        tm.edit("Welcome back", "Mừng ngươi trở lại");
        let svc = svc.with_memory(tm);
        let reviews = std::sync::Arc::new(Mutex::new(Vec::<Review>::new()));
        let fake = {
            let reviews = reviews.clone();
            move |_tr: &Translator, job: Job| -> BoxFut {
                let reviews = reviews.clone();
                Box::pin(async move {
                    match job.review {
                        Some(r) => {
                            reviews.lock().unwrap().push(r);
                            Ok("Kẻ Ô Nhục, hãy đứng dậy.".to_string())
                        }
                        // Bản nháp làm rơi mã giữ chỗ của thuật ngữ
                        None => Ok("Đứng dậy đi.".to_string()),
                    }
                })
            }
        };
        let r = svc.translate_with("Welcome back!", None, &fake).await.unwrap();
        assert_eq!((r.vi.as_str(), r.engine), ("Mừng ngươi trở lại", "memory"));
        let r = svc.translate_with("Tarnished, rise.", None, &fake).await.unwrap();
        assert_eq!(r.vi, "Kẻ Ô Nhục, hãy đứng dậy.");
        assert!(r.reviewed);
        let rv = reviews.lock().unwrap()[0].clone();
        assert_eq!(rv.terms, vec![("Tarnished".to_string(), "Kẻ Ô Nhục".to_string())]);
        assert!(rv.reasons.iter().any(|w| w.contains("thiếu thuật ngữ")));
        assert_eq!(svc.memory_len(), 2);
        // Câu ổn thì không soát lại
        let before = reviews.lock().unwrap().len();
        let ok = |_: &Translator, _job: Job| -> BoxFut { Box::pin(async { Ok("Chào".to_string()) }) };
        svc.translate_with("Hi", None, ok).await.unwrap();
        assert_eq!(reviews.lock().unwrap().len(), before);
    }

    #[tokio::test]
    async fn batch() {
        let mut g = std::collections::BTreeMap::new();
        g.insert("Tarnished".to_string(), "Kẻ Ô Nhục".to_string());
        let svc = TranslationService::new(reqwest::Client::new(), Translator::Claude { api_key: "k".into(), model: "m".into(), style: "".into() }, None, Glossary::new(&g), 2);
        let mut tm = TranslationMemory::in_memory();
        tm.edit("Welcome back", "Mừng ngươi trở lại");
        let svc = svc.with_memory(tm);
        let calls = std::sync::Arc::new(Mutex::new(Vec::<Job>::new()));
        let fake = {
            let calls = calls.clone();
            move |_tr: &Translator, job: Job| -> BoxFut {
                calls.lock().unwrap().push(job.clone());
                Box::pin(async move {
                    if job.batch.is_empty() {
                        Ok(format!("riêng: {}", job.text))
                    } else {
                        // Lô trả thiếu câu 3, câu 1 có mã giữ chỗ thuật ngữ
                        Ok("1| [0], đứng dậy.\n2. Đi thôi.\nGhi chú thừa\n9| lạc số".to_string())
                    }
                })
            }
        };
        let texts: Vec<String> = ["Tarnished, rise.", "Welcome back", "Let's go.", "Hold on.", "Let's go."].iter().map(|s| s.to_string()).collect();
        let r: Vec<Translation> = svc.translate_batch_with(&texts, false, &fake).await.into_iter().map(|x| x.unwrap()).collect();
        assert_eq!(r[0].vi, "Kẻ Ô Nhục, đứng dậy.");
        assert_eq!((r[1].vi.as_str(), r[1].engine), ("Mừng ngươi trở lại", "memory"));
        assert_eq!(r[2].vi, "Đi thôi.");
        assert_eq!(r[3].vi, "riêng: Hold on.");
        assert_eq!((r[4].vi.as_str(), r[4].engine), ("Đi thôi.", "cache"));
        let c = calls.lock().unwrap();
        // Một lần gọi lô (3 câu khác nhau chưa có), một lần dịch riêng câu bị thiếu
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].batch, vec!["[0], rise.", "Let's go.", "Hold on."]);
        let p = build_batch_prompt(&Langs::default(), "", &[], &c[0].batch);
        assert!(p.contains("1| [0], rise.\n2| Let's go.\n3| Hold on.") && !p.contains("CÂU CẦN DỊCH:\n1|") || p.contains("CÁC CÂU CẦN DỊCH"));
        drop(c);
        // Dịch lại từ đầu bỏ qua bộ nhớ
        assert_eq!(parse_batch("1) a\n2: b\n**3| c**", 3), vec![Some("a".into()), Some("b".into()), Some("c**".into())]);
    }

    #[test]
    fn reasons() {
        let l = Langs::default();
        assert!(review_reasons("Hello", "Xin chào", &[], &l).is_empty());
        assert!(!review_reasons("Open the gate now", "Open the gate now", &[], &l).is_empty());
        assert!(review_reasons("Go", "", &[], &l)[0].contains("trống"));
        assert!(review_reasons("Find [0]", "Tìm [0]", &[], &l).iter().any(|w| w.contains("mã giữ chỗ")));
        assert!(review_reasons("Hi", "Chào. (Ghi chú: đây là lời chào thân mật dùng giữa bạn bè với nhau trong game)", &[], &l).iter().any(|w| w.contains("dài")));
        assert!(review_reasons("Collect the ancient dragon scales quickly", "Thu thập ancient dragon scales nhanh", &[], &l).iter().any(|w| w.contains("chưa dịch")));
    }

    #[test]
    fn auto_and_new_engines() {
        let mut cfg = Config::default();
        cfg.translate.engine = TranslateEngine::Auto;
        assert_eq!(TranslationService::from_config(&cfg, reqwest::Client::new()).unwrap().primary_name(), "google");
        cfg.translate.groq_api_key = "g".into();
        assert_eq!(resolve_auto(&cfg.translate), TranslateEngine::Groq);
        cfg.translate.gemini_api_key = "m".into();
        assert_eq!(resolve_auto(&cfg.translate), TranslateEngine::Gemini);
        cfg.translate.claude_api_key = "c".into();
        assert_eq!(TranslationService::from_config(&cfg, reqwest::Client::new()).unwrap().primary_name(), "claude");
        cfg.translate.target_lang = "en".into();
        cfg.translate.deepl_api_key = "d".into();
        assert_eq!(resolve_auto(&cfg.translate), TranslateEngine::Deepl);
        // Ollama mặc định không cần key; OpenAI thật thì cần
        cfg.translate.engine = TranslateEngine::Openai;
        let s = TranslationService::from_config(&cfg, reqwest::Client::new()).unwrap();
        assert_eq!(s.primary_name(), "openai");
        cfg.translate.openai_preset = "openai".into();
        assert!(TranslationService::from_config(&cfg, reqwest::Client::new()).is_err());
        cfg.translate.vision = true;
        cfg.translate.engine = TranslateEngine::Claude;
        assert!(TranslationService::from_config(&cfg, reqwest::Client::new()).unwrap().wants_image());
        cfg.translate.engine = TranslateEngine::Groq;
        assert!(!TranslationService::from_config(&cfg, reqwest::Client::new()).unwrap().wants_image());
        let v = json!({"content":[{"type":"text","text":"“Đi thôi.”"}]});
        assert_eq!(parse_claude(&v).unwrap(), "Đi thôi.");
        let p = build_prompt_full(&Langs::default(), "", &[], "Chest", true);
        assert!(p.contains("Ảnh chụp màn hình"));
        let rp = build_review_prompt(&Langs::default(), "kiem-hiep", "Rise", &Review { draft: "Dậy".into(), terms: vec![("Rise".into(), "Trỗi dậy".into())], reasons: vec!["x".into()] });
        assert!(rp.contains("BẢN DỊCH NHÁP:\nDậy") && rp.contains("Rise => Trỗi dậy") && rp.contains("tại hạ"));
    }
}
